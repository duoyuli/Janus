// The steward's agent: the pi SDK, driven by Janus over standard input and output, one
// JSON object a line, ended by "\n" and by nothing else (`eachLine`). Janus starts a process and
// sends `start`:
//
//   {"type":"start","api":"openai"|"openai_responses"|"anthropic","baseUrl":"…","model":"…","key":"…",
//    "thinking":"off"|"minimal"|"low"|"medium"|"high"|"xhigh"|"max","levels":[…]|absent,
//    "compaction":{"system":"…","prompt":"…","intro":"…","idleMs":…}, "patience":{"ms":…,"firstMs":…}, …}
//
// (`levels`: the levels the model takes, as Janus found them in the model server's list of
// models or on models.dev; absent, pi's catalog says.) Asked which levels pi's catalog gives a
// model, with {"type":"levels","api":…,"baseUrl":…,"model":…} in place of `start`, it answers
// {"type":"levels","levels":[…],"known":true|false} (`thinkingOf`) and exits, with no key and no
// request to the model.
//
// A wake of its own (a look over what came in, a collection, a merge) is one run: `start` also holds "system",
// "prompt", "images" and "tools", and the process ends with {"type":"done","text":"…"} or
// {"type":"error","message":"…"}, then exits.
//
// The conversation is one agent that stays: `start` holds "conversation":true and the summary
// Janus kept ("summary":"…"|null), and each run begins with
//
//   {"type":"prompt","system":"…","tools":[…],"before":[{"id":"…","role":"user"|"assistant"|"notice","text":"…"}],
//    "now":"…","messages":[{"id":"…","text":"…","images":[…]}],"patience":{…}|absent}
//
// (`before`: what came into the conversation since, the agent's own words aside; a `notice` is what
// Janus wrote in, such as a team's message: neither the person's words nor the agent's; `now`: how
// things stand, in Janus's words, for this run alone, put before its messages in a mark that no
// other text the model is sent can carry: `forModel`). A message the
// person writes while a run goes is put into it ({"type":"steer","message":{…},"patience":{…}|absent}), answered with
// {"type":"steered","id":"…","ok":true|false} (false once the run is over: Janus prompts it next).
// Each answer the model finishes goes to Janus as {"type":"reply","id":"…","to":"<message id>",
// "text":"…"} and waits for its id ({"type":"result","id":"…","text":"<reply id>"}); the run ends
// with {"type":"done"} or {"type":"error","message":"…"}, and the agent waits for the next.
//
// Every tool runs in Janus: a call goes out as {"type":"tool","id":"…","name":"…","args":{…}} and
// waits for {"type":"result","id":"…","text":"…","error":false}. The sidecar has no tools of its
// own, reads no files and no environment for keys, and talks to nothing but the model endpoint.
//
// What passes by itself (the model server fails or is overloaded, limits the rate, or the
// connection breaks) is waited out, whoever asks the model, a summary too (`patiently`): the same
// request goes again from where the context stands, so a tool that ran does not run again and half
// an answer goes nowhere. Before each wait goes {"type":"waiting","ms":…,"tries":…,"message":"…",
// "status":…,"reason":"…"}, and {"type":"working"} once the model writes again. Past `patience.ms` in
// all, or for an error that stays, it ends as an `error` that says the same of its last request
// (`failureOf`). With no `patience` nothing is waited out. A `prompt` may say its run's own, and a
// `steer` a shorter one for what is left of it: somebody waits for that answer who cannot see the wait.
//
// A line it cannot make out is never passed over, which would leave Janus waiting for an answer
// to it: it says {"type":"unreadable"} and exits. What the line held is said nowhere.
//
// The context stays within the model's window (context.mjs): before each request past the limit,
// and once more when the provider says the context is too long, the older part is folded into a
// summary, and Janus is told {"type":"compacted","summary":"…","through":"<message id>"|null};
// only when `start` says how (`compaction`). The conversation also folds between its runs, sooner
// (`idleLimitOf`), once `idleMs` went by with nothing asked: a `prompt` that comes meanwhile gives the
// fold up and is answered at once from the context as it was. What such a fold wrote goes out as
// `compacted` like any other, and Janus reads it at the start of the next run: an agent ended
// before then (cleared, consent withdrawn, another model) takes its summary with it. One that
// failed is not tried again before a fold went well. While the model writes, {"type":"working"} goes out
// at most every half minute: Janus stops a run only once it goes quiet, or round in circles, and
// may end the process at any line. Nothing here limits how many tools a run calls.

import { Agent } from "@earendil-works/pi-agent-core";
import {
  clampThinkingLevel,
  createInitialSystemMessage,
  createModels,
  createProvider,
  getSupportedThinkingLevels,
  isContextOverflow,
  isRetryableAssistantError,
  toToolDeclaration,
} from "@earendil-works/pi-ai";
import { anthropicMessagesApi } from "@earendil-works/pi-ai/api/anthropic-messages.lazy";
import { openAICompletionsApi } from "@earendil-works/pi-ai/api/openai-completions.lazy";
import { openAIResponsesApi } from "@earendil-works/pi-ai/api/openai-responses.lazy";
import { getAllBuiltinModels, getBuiltinProviders } from "@earendil-works/pi-ai/providers/all";
import { KEEP_RECENT, compact, contextTokens, forModel, idleLimitOf, limitOf, isNow, noticeMessage, nowMessage, quoted, summaryMessage, textOf, thinkingOf, transcriptTokens, windowOf, worthFolding } from "./context.mjs";

// Half a surrogate pair, which a model can write, is no text to Janus's JSON reader: the whole line
// would be lost.
const wellFormed = (_key, value) => (typeof value === "string" ? value.toWellFormed() : value);
const send = (obj) => process.stdout.write(JSON.stringify(obj, wellFormed) + "\n");
// How often, at most, a sign of work goes out while the model writes.
const WORKING_EVERY_MS = 30_000;

// Each line of `input`, whole, to `take`; `ended` once it is closed. Split at the byte "\n" alone:
// `node:readline` also splits at U+2028, U+2029 and "\r", and JSON leaves the first two as they are
// in the person's words.
function eachLine(input, take, ended) {
  let parts = [];
  input.on("data", (chunk) => {
    let from = 0;
    for (let at = chunk.indexOf(10); at >= 0; at = chunk.indexOf(10, from)) {
      const line = Buffer.concat([...parts, chunk.subarray(from, at)]);
      parts = [];
      from = at + 1;
      take(line);
    }
    if (from < chunk.length) parts.push(chunk.subarray(from));
  });
  input.on("end", ended);
}

const waiting = new Map();
let started = null;
// The conversation, once started: what takes Janus's `prompt` and `steer` lines.
let conversation = null;
const early = [];
function take(line) {
  let msg = null;
  try {
    msg = JSON.parse(line.toString("utf8"));
  } catch {
    // Said below, without the error's words: they quote the line.
  }
  if (msg?.type === "levels" && !started) {
    started = Promise.resolve();
    const t = thinkingOf(undefined, (APIS[msg.api] ?? APIS.openai)[0], msg.model, msg.baseUrl, catalog(), PI);
    send({ type: "levels", levels: t.levels, known: t.known });
    process.stdout.write("", () => process.exit(0));
  } else if (msg?.type === "start" && !started) {
    started = run(msg).catch((err) => send({ type: "error", message: String(err?.message ?? err) }));
    // A wake of its own exits once its last line is out (writes to a pipe are asynchronous on macOS).
    if (!msg.conversation) started.then(() => process.stdout.write("", () => process.exit(0)));
  } else if (msg?.type === "result" && waiting.has(msg.id)) {
    waiting.get(msg.id)(msg);
    waiting.delete(msg.id);
  } else if (msg?.type === "prompt" || msg?.type === "steer") {
    if (conversation) conversation(msg);
    else early.push(msg);
  } else {
    process.stderr.write(`steward: could not make out a line of ${line.length} bytes from Janus\n`);
    send({ type: "unreadable" });
    process.stdout.write("", () => process.exit(1));
  }
}
// Janus closing the input ends a conversation, or a process that was never started.
eachLine(process.stdin, take, () => {
  if (!started || conversation) process.exit(0);
});

let calls = 0;
function ask(line) {
  const id = `c${++calls}`;
  return new Promise((resolve) => {
    waiting.set(id, resolve);
    send({ ...line, id });
  });
}
const callJanus = (name, args) => ask({ type: "tool", name, args });

// The format the person chose, as pi names it, and the SDK's code for it.
const APIS = {
  openai: ["openai-completions", openAICompletionsApi],
  openai_responses: ["openai-responses", openAIResponsesApi],
  anthropic: ["anthropic-messages", anthropicMessagesApi],
};

// Every model pi knows, for the window of the one the person chose and the levels it thinks at.
const catalog = () => getBuiltinProviders().flatMap((p) => getAllBuiltinModels(p));
const PI = { supported: getSupportedThinkingLevels, clamp: clampThinkingLevel };

// An account with nothing left, in the words of providers pi does not know: no wait helps.
const SPENT = /余额不足|欠费|insufficient.?balance|exceeded_current_quota/i;
// An answer that broke off in the middle of a line, as the providers' SDKs say it: pi does not take it for
// a broken connection.
const BROKEN_OFF = /malformed server-sent event|could not parse .*\bSSE event/i;
// The longest wait of Janus's own choosing; each is twice the one before it.
const LONGEST_WAIT_MS = 30_000;

// Whether what the request ending in `m` failed with may be over by itself; `status`: the HTTP error
// it was answered with, if it was. pi knows the providers' words for it. A status says it alone, so pi
// is then asked with one it takes for passing, and only the words can say otherwise (a quota used up).
function passes(m, status) {
  if (status < 500 && ![408, 409, 425, 429].includes(status)) return false;
  if (SPENT.test(m.errorMessage)) return false;
  return BROKEN_OFF.test(m.errorMessage) || isRetryableAssistantError(status ? { ...m, errorMessage: `503 ${m.errorMessage}` } : m);
}

// How long the provider asks to be left alone, in its headers or its words; NaN when it does not say.
function askedToWait(headers, said) {
  const ms = Number.parseFloat(headers["retry-after-ms"]);
  if (Number.isFinite(ms)) return ms;
  const after = headers["retry-after"];
  const seconds = Number.parseFloat(after);
  if (after) return Number.isNaN(seconds) ? Date.parse(after) - Date.now() : seconds * 1000;
  const [, n, unit] = /(?:try again|retry) (?:in|after) ([\d.]+) ?(ms|s)\b/i.exec(said) ?? [];
  return Number.parseFloat(n) * (unit === "ms" ? 1 : 1000);
}

// What pi, the providers' SDKs and Node say, in words of their own, of an answer that had begun: all the log
// has of one. What follows them may be the provider's, and so the person's, words.
const OWN_WORDS = new RegExp(
  `^(?:${[
    "Anthropic stream ended (?:before message_stop|without a stop reason)",
    "Could not parse Anthropic SSE event (?:message|content_block)_(?:start|delta|stop)",
    "Attempted to iterate over an? (?:Anthropic )?response with no body",
    "Anthropic performed an unsupported mid-output model fallback",
    "Claude's output did not match a strict schema",
    "Error reading response: malformed server-sent event JSON",
    "Stream ended without finish_reason",
    "Provider returned an error stop reason",
    "Provider finish_reason",
    "Provider stopped with",
    "OpenRouter returned an empty response",
    "OpenAI Responses stream ended (?:before a terminal response event|without a stop reason)",
    "OpenAI Responses stream completed with an unfinished tool call",
    "Response incomplete",
    "Unhandled stop reason",
    "Unknown error \\(no error details in response\\)",
    "An unknown error occurred",
    "terminated",
    "the model gave no reason",
  ].join("|")})`,
);
// How a connection broke, as Node names it.
const BROKE = /\b(?:ECONN(?:RESET|REFUSED|ABORTED)|ETIMEDOUT|EPIPE|E(?:HOST|NET)UNREACH|UND_ERR_(?:SOCKET|(?:BODY|HEADERS|CONNECT)_TIMEOUT))\b/g;
// What a provider may name an error by; anything else in its place is not taken for a code.
const CODE = /^[\w.-]{1,60}$/;

// The codes in the body of an error, which `said` is or holds after the status, where providers put them:
// nowhere deeper, since some send back the request, which holds what was said.
function codesIn(said) {
  const body = /^(?:\d{3}:? |\w+ API error \(\d{3}\): )?(\{[^]*)/.exec(said)?.[1];
  for (const text of body ? [body, body.split("\n")[0]] : []) {
    try {
      const all = JSON.parse(text);
      const e = all.error && typeof all.error === "object" ? all.error : all;
      return [e.type, e.code, e.status].filter((c) => ["string", "number"].includes(typeof c)).map(String);
    } catch {
      // pi cuts a long body short, and may put more after it.
    }
  }
  return [];
}

// What `m` failed with, for a log: enough to tell one cause from another, and nothing of the key or
// of what was said. `response`: what the provider answered with, if it did. What it wrote itself, with an HTTP error
// or in the middle of an answer, is never here, only its codes; words are, where it cannot have written them.
function reasonOf(m, response, key) {
  const said = m.errorMessage;
  const codes = codesIn(said);
  let words = "";
  if (!response) words = said.split(/[{<]/)[0].replaceAll(/"[^"]*"?/g, "…");
  else if (response.status >= 400) codes.unshift(String(response.status));
  else {
    // The Responses format's errors: pi puts the code before the provider's words.
    const before = /^Error Code ([^:]*): /.exec(said) ?? (m.rawStopReason === "failed" && /^([^:]*): /.exec(said));
    codes.push(m.rawStopReason, before?.[1], ...(said.match(BROKE) ?? []));
    words = OWN_WORDS.exec(said)?.[0] ?? "";
  }
  const named = new Set(codes.filter((c) => CODE.test(c ?? "")));
  const line = [...named, words.replaceAll(/\s+/g, " ").trim().slice(0, 160)].filter(Boolean).join(" ");
  const shown = line || (response ? "an error in the provider's own words" : "no reason given");
  return key ? shown.replaceAll(key, "…") : shown;
}

// Wait `ms`; false when `signal` gives it up before.
function slept(ms, signal) {
  return new Promise((resolve) => {
    if (signal?.aborted) return resolve(false);
    const end = (whole) => {
      clearTimeout(timer);
      signal?.removeEventListener("abort", givenUp);
      resolve(whole);
    };
    const givenUp = () => end(false);
    const timer = setTimeout(() => end(true), ms);
    signal?.addEventListener("abort", givenUp, { once: true });
  });
}

async function run(start) {
  const [api, apiOf] = APIS[start.api] ?? APIS.openai;
  // Janus sends the address the person saved, or the provider's own when they left it empty.
  const baseUrl = start.baseUrl;
  // How hard it thinks before it answers, as the person set it, asked the way the model takes it.
  const thinks = thinkingOf(start.thinking, api, start.model, baseUrl, catalog(), PI, start.levels);
  const thinking = thinks.level;
  const compat = {
    ...thinks.compat,
    // Most servers behind Chat Completions take no developer role; and a model asked not to
    // think is sent no reasoning effort at all.
    ...(api === "openai-completions" ? { supportsDeveloperRole: false, ...(thinking === "off" ? { supportsReasoningEffort: false } : {}) } : {}),
  };
  const model = {
    id: start.model,
    name: start.model,
    api,
    provider: "janus",
    baseUrl,
    reasoning: thinks.reasoning,
    ...(thinks.thinkingLevelMap ? { thinkingLevelMap: thinks.thinkingLevelMap } : {}),
    // Said of every model, on purpose with no setting: one that takes no pictures answers with an
    // error the person reads in the conversation.
    input: ["text", "image"],
    cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
    contextWindow: windowOf(start.model, baseUrl, catalog()),
    maxTokens: thinks.maxTokens,
    ...(Object.keys(compat).length ? { compat } : {}),
  };
  const models = createModels();
  models.setProvider(
    createProvider({
      id: "janus",
      baseUrl,
      // The key comes from Janus, never from the environment or a credential store.
      auth: { apiKey: { name: "Janus", resolve: async () => ({ auth: { apiKey: start.key }, source: "janus" }) } },
      models: [model],
      api: apiOf(),
    }),
  );

  const toolsOf = (defs) =>
    (defs ?? []).map((t) => ({
      name: t.name,
      label: t.name,
      description: t.description,
      parameters: t.parameters,
      execute: async (_id, args) => {
        const r = await callJanus(t.name, args ?? {});
        if (r.error) throw new Error(r.text);
        return { content: [{ type: "text", text: r.text }], details: {} };
      },
    }));

  const chosen = models.getModel("janus", start.model);

  // A sign of work while the model writes, for Janus, which stops a run only once it goes quiet:
  // at most one a while, however many pieces stream in.
  let signed = Date.now();
  const sign = () => {
    if (Date.now() - signed < WORKING_EVERY_MS) return;
    signed = Date.now();
    send({ type: "working" });
  };
  // What keeps the model from answering a run, over all its requests: since when, how many failed,
  // and the last failure. A request that goes well ends it.
  const calm = () => ({ since: null, tries: 0, last: null });
  let trouble = calm();
  // How long the run under way waits that out.
  let patience = start.patience;
  // Ask the model through pi, and again while what went wrong passes by itself (`passes`): after as
  // long as the provider says, else longer each time. pi's own `retryAssistantCall` does not hear how
  // long a provider says, and counts tries where a run has so much time. `told`: Janus hears of it,
  // as it does only while a run goes. No piece of an answer is passed on, so one that broke off is gone.
  const patiently = (trouble, told) => (model, context, options) => {
    const answer = async () => {
      for (;;) {
        let response = null;
        const onResponse = (r) => void (response = r);
        const stream = await models.streamSimple(model, context, { ...options, onResponse });
        for await (const event of stream) if (told && event.type !== "error") sign();
        const m = await stream.result();
        if (m.stopReason !== "error") {
          Object.assign(trouble, calm());
          return m;
        }
        const status = response?.status >= 400 ? response.status : undefined;
        // With no words the agent would take the failure for an answer.
        m.errorMessage ||= status ? `${status} (no body)` : "the model gave no reason";
        trouble.since ??= performance.now();
        trouble.tries += 1;
        const passing = !isContextOverflow(m, chosen.contextWindow) && passes(m, status);
        const last = { message: m.errorMessage, status, passing, tries: trouble.tries, reason: reasonOf(m, response, start.key) };
        trouble.last = last;
        const whole = told ? patience : start.patience;
        if (!whole || !passing) return m;
        const { ms: most, firstMs } = whole;
        const asked = askedToWait(response?.headers ?? {}, m.errorMessage);
        const own = Math.min(firstMs * 2 ** (trouble.tries - 1), LONGEST_WAIT_MS) * (1 - Math.random() * 0.25);
        const ms = Math.round(Number.isNaN(asked) ? own : Math.max(asked, firstMs));
        if (performance.now() - trouble.since + ms > most) {
          // Longer than a run may take: the person is told how long.
          if (!Number.isNaN(asked)) last.ms = ms;
          return m;
        }
        if (told) send({ type: "waiting", ...last, ms });
        if (!(await slept(ms, options?.signal))) return { ...m, stopReason: "aborted" };
        // So that Janus hears at once that the model writes again.
        signed = 0;
      }
    };
    const answered = answer();
    return { async *[Symbol.asyncIterator]() {}, result: () => answered };
  };
  // A run that ended with `message`: the request that failed with it, or what else went wrong.
  const failureOf = (message) => ({ type: "error", ...(trouble.last?.message === message ? trouble.last : { message }) });

  // The context within the window: past the limit, the older part is folded into a summary the
  // model writes (one request a piece, asked like any other), and Janus is told. Only a wake
  // that says how (`compaction`) folds.
  const folding = start.compaction;
  const limit = limitOf(chosen.contextWindow, chosen.maxTokens);
  const summarize = (trouble, told, signal) => async (previous, text) => {
    const ask =
      (previous ? `<previous-summary>\n${previous}\n</previous-summary>\n\n` : "") +
      `<conversation>\n${quoted(text)}\n</conversation>\n\n${folding.prompt}`;
    const context = { systemPrompt: folding.system, messages: [{ role: "user", content: [{ type: "text", text: ask }], timestamp: Date.now() }] };
    const reasoning = thinking === "off" ? undefined : thinking;
    const r = await patiently(trouble, told)(chosen, context, { maxTokens: chosen.maxTokens, reasoning, signal }).result();
    if (r.stopReason === "aborted") throw new Error("the summary was given up");
    // It goes into the log, so without the provider's own words.
    if (r.stopReason === "error") throw new Error(trouble.last.reason);
    // A summary cut off is not kept: every later request would carry what it lost.
    if (r.stopReason === "length") throw new Error("the summary was cut off");
    const t = textOf(r).trim();
    if (!t) throw new Error("the summary is empty");
    return t;
  };
  // Folds between runs stop after one failed, until one goes well.
  let idleFailed = false;
  // `idle`: between runs, when Janus does not listen and nobody waits.
  const fold = async (messages, keep, signal, idle = false) => {
    const summary = idle ? summarize(calm(), false, signal) : summarize(trouble, true, signal);
    const r = await compact({ messages, keep, budget: Math.floor(limit / 2), intro: folding.intro, summarize: summary });
    // Given up while the summary came in: it is no longer wanted, though it was written.
    if (signal?.aborted) return null;
    if (r) {
      send({ type: "compacted", summary: r.summary, through: r.through });
      idleFailed = false;
    }
    return r;
  };

  const agent = new Agent({
    initialState: {
      systemPrompt: start.system ?? "",
      model: chosen,
      thinkingLevel: thinking,
      tools: toolsOf(start.tools),
      // What Janus kept of the conversation from before: its summary goes first.
      messages: start.summary && folding ? [summaryMessage(start.summary, folding.intro)] : [],
    },
    streamFn: (...request) => patiently(trouble, true)(...request),
    convertToLlm: forModel,
    identity: { userAgent: "short", attribution: null },
    // Before each request: past the limit, fold. A fold that fails leaves the context as it is
    // (the hook must not throw); the provider may still take it, or say it is too long.
    prepareRequest: async ({ context }, signal) => {
      if (!folding || contextTokens(context.messages) <= limit) return undefined;
      try {
        const r = await fold(context.messages, KEEP_RECENT, signal);
        if (!r) return undefined;
        agent.state.messages = r.messages;
        return { context: { ...context, messages: r.messages } };
      } catch (err) {
        process.stderr.write(`steward: folding the context failed: ${err?.message ?? err}\n`);
        return undefined;
      }
    },
  });

  // The last words, for a wake of its own. In the conversation, each answer the model finishes
  // (not words before a tool call) goes to Janus as it ends, answering the newest message the
  // agent has taken in, and carries the id Janus kept it under from then on.
  let last = "";
  let heard = null;
  agent.subscribe(async (event) => {
    if (event.type !== "message_end") return;
    const m = event.message;
    if (m.role === "user" && m.janusId) heard = m.janusId;
    if (m.role !== "assistant") return;
    const text = textOf(m);
    if (!text.trim()) return;
    last = text;
    if (start.conversation && !["toolUse", "error", "aborted"].includes(m.stopReason)) {
      const r = await ask({ type: "reply", to: heard, text });
      m.janusId = r.text;
    }
  });

  // Go until nothing is left: the provider said the context is too long (the estimate fell
  // short), so fold harder, keeping less, and go on, once; a message put in as the run was
  // ending is taken in; an answer in the conversation that ended with no words (some models now
  // and then write it in their thinking alone) is dropped and asked for again, once.
  const settle = async (begin) => {
    await begin();
    let refolded = false;
    let reasked = false;
    for (;;) {
      const failed = agent.state.messages.at(-1);
      if (folding && !refolded && agent.state.errorMessage && failed?.role === "assistant" && isContextOverflow(failed, chosen.contextWindow)) {
        refolded = true;
        const before = agent.state.messages.slice(0, -1);
        try {
          const r = await fold(before, Math.min(KEEP_RECENT, Math.floor(transcriptTokens(before) * 0.3)));
          if (!r) break;
          agent.state.messages = r.messages;
          await agent.continue();
        } catch (err) {
          process.stderr.write(`steward: folding the context after it was too long failed: ${err?.message ?? err}\n`);
          break;
        }
      } else if (!agent.state.errorMessage && agent.hasQueuedMessages()) {
        await agent.continue();
      } else if (start.conversation && !reasked && failed?.role === "assistant" && failed.stopReason === "stop" && !textOf(failed).trim()) {
        reasked = true;
        agent.state.messages = agent.state.messages.slice(0, -1);
        await agent.continue();
      } else {
        break;
      }
    }
    agent.clearAllQueues();
  };

  if (!start.conversation) {
    // The pictures of the message being answered, if any (pi's image content).
    await settle(() => agent.prompt(start.prompt, start.images ?? []));
    if (agent.state.errorMessage) send(failureOf(agent.state.errorMessage));
    else send({ type: "done", text: last });
    return;
  }

  const said = (m) => ({
    role: "user",
    content: [{ type: "text", text: m.text }, ...(m.images ?? [])],
    timestamp: Date.now(),
    janusId: m.id,
  });
  const earlier = (m) =>
    m.role === "user"
      ? { role: "user", content: m.text, timestamp: 0, janusId: m.id }
      : m.role === "notice"
        ? noticeMessage(m.text, m.id)
        : {
          role: "assistant",
          content: [{ type: "text", text: m.text }],
          api,
          provider: "janus",
          model: start.model,
          usage: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, totalTokens: 0, cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 } },
          stopReason: "stop",
          timestamp: 0,
          janusId: m.id,
        };
  // The fold between runs, waiting for its time or under way: `giveUp` ends either at once.
  let giveUp = () => {};
  const foldWhenIdle = () => {
    const context = agent.state.messages;
    if (!folding || idleFailed || contextTokens(context) <= idleLimitOf(limit) || !worthFolding(context, KEEP_RECENT, limit)) return;
    const stop = new AbortController();
    const timer = setTimeout(async () => {
      try {
        const r = await fold(context, KEEP_RECENT, stop.signal, true);
        // No run began meanwhile, or it would have given this up: the context is still the one folded.
        if (r) agent.state.messages = r.messages;
      } catch (err) {
        if (stop.signal.aborted) return;
        idleFailed = true;
        process.stderr.write(`steward: folding the context between runs failed: ${err?.message ?? err}\n`);
      }
    }, folding.idleMs);
    giveUp = () => {
      clearTimeout(timer);
      stop.abort();
    };
  };
  // One run at a time; Janus prompts the next once it was told the last is done.
  let open = false;
  let runs = Promise.resolve();
  conversation = (msg) => {
    if (msg.type === "steer") {
      const ok = open;
      if (ok) agent.steer(said(msg.message));
      if (ok && msg.patience && patience) patience = { ...patience, ms: Math.min(patience.ms, msg.patience.ms) };
      send({ type: "steered", id: msg.message?.id, ok });
      return;
    }
    open = true;
    patience = msg.patience ?? start.patience;
    giveUp();
    runs = runs.then(async () => {
      // The system message is the run's own; the conversation after it stays as it is, but for
      // what Janus said of now (`now`): the last run's goes, this run's stands before the newest
      // messages. So a run differs from the one before only at its end, and the model server
      // reads the rest from its cache.
      const tools = toolsOf(msg.tools);
      const head = createInitialSystemMessage(msg.system ?? "", tools.map(toToolDeclaration));
      const rest = agent.state.messages.filter((m) => m.role !== "system" && !isNow(m));
      agent.state.tools = tools;
      agent.state.messages = [...(head ? [head] : []), ...rest, ...(msg.before ?? []).map(earlier)];
      trouble = calm();
      try {
        await settle(() => agent.prompt([...(msg.now ? [nowMessage(msg.now)] : []), ...(msg.messages ?? []).map(said)]));
      } catch (err) {
        agent.state.errorMessage = String(err?.message ?? err);
      }
      open = false;
      if (agent.state.errorMessage) send(failureOf(agent.state.errorMessage));
      else {
        send({ type: "done" });
        foldWhenIdle();
      }
    });
  };
  for (const msg of early.splice(0)) conversation(msg);
  // The process stays until Janus ends it.
  await new Promise(() => {});
}
