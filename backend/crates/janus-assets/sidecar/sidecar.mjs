// The steward's agent: the pi SDK, driven by Janus over standard input and output, one
// JSON object a line, ended by "\n" and by nothing else (`eachLine`). Janus starts a process and
// sends `start`:
//
//   {"type":"start","api":"openai"|"openai_responses"|"anthropic","baseUrl":"…","model":"…","key":"…",
//    "thinking":"off"|"minimal"|"low"|"medium"|"high"|"xhigh"|"max","levels":[…]|absent,
//    "compaction":{"system":"…","prompt":"…","intro":"…","idleMs":…}, …}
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
//    "now":"…","messages":[{"id":"…","text":"…","images":[…]}]}
//
// (`before`: what came into the conversation since, the agent's own words aside; a `notice` is what
// Janus wrote in, such as a team's message: neither the person's words nor the agent's; `now`: how
// things stand, in Janus's words, for this run alone, put before its messages in a mark that no
// other text the model is sent can carry: `forModel`). A message the
// person writes while a run goes is put into it ({"type":"steer","message":{…}}), answered with
// {"type":"steered","id":"…","ok":true|false} (false once the run is over: Janus prompts it next).
// Each answer the model finishes goes to Janus as {"type":"reply","id":"…","to":"<message id>",
// "text":"…"} and waits for its id ({"type":"result","id":"…","text":"<reply id>"}); the run ends
// with {"type":"done"} or {"type":"error","message":"…"}, and the agent waits for the next.
//
// Every tool runs in Janus: a call goes out as {"type":"tool","id":"…","name":"…","args":{…}} and
// waits for {"type":"result","id":"…","text":"…","error":false}. The sidecar has no tools of its
// own, reads no files and no environment for keys, and talks to nothing but the model endpoint.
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
  const streamFn = models.streamSimple.bind(models);

  // The context within the window: past the limit, the older part is folded into a summary the
  // model writes (one request a piece, asked like any other), and Janus is told. Only a wake
  // that says how (`compaction`) folds.
  const folding = start.compaction;
  const limit = limitOf(chosen.contextWindow, chosen.maxTokens);
  const summarize = (signal) => async (previous, text) => {
    const ask =
      (previous ? `<previous-summary>\n${previous}\n</previous-summary>\n\n` : "") +
      `<conversation>\n${quoted(text)}\n</conversation>\n\n${folding.prompt}`;
    const context = { systemPrompt: folding.system, messages: [{ role: "user", content: [{ type: "text", text: ask }], timestamp: Date.now() }] };
    const reasoning = thinking === "off" ? undefined : thinking;
    const r = await (await streamFn(chosen, context, { maxTokens: chosen.maxTokens, reasoning, signal })).result();
    if (r.stopReason === "error" || r.stopReason === "aborted") throw new Error(r.errorMessage || "the summary failed");
    // A summary cut off is not kept: every later request would carry what it lost.
    if (r.stopReason === "length") throw new Error("the summary was cut off");
    const t = textOf(r).trim();
    if (!t) throw new Error("the summary is empty");
    return t;
  };
  // Folds between runs stop after one failed, until one goes well.
  let idleFailed = false;
  const fold = async (messages, keep, signal) => {
    const r = await compact({ messages, keep, budget: Math.floor(limit / 2), intro: folding.intro, summarize: summarize(signal) });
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
    streamFn,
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
  // A sign of work while the model writes, for Janus, which stops a run only once it goes quiet:
  // at most one a while, however many pieces stream in.
  let signed = Date.now();
  agent.subscribe(async (event) => {
    if (Date.now() - signed >= WORKING_EVERY_MS) {
      signed = Date.now();
      send({ type: "working" });
    }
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
    if (agent.state.errorMessage) send({ type: "error", message: agent.state.errorMessage });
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
        const r = await fold(context, KEEP_RECENT, stop.signal);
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
      send({ type: "steered", id: msg.message?.id, ok });
      return;
    }
    open = true;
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
      try {
        await settle(() => agent.prompt([...(msg.now ? [nowMessage(msg.now)] : []), ...(msg.messages ?? []).map(said)]));
      } catch (err) {
        agent.state.errorMessage = String(err?.message ?? err);
      }
      open = false;
      if (agent.state.errorMessage) send({ type: "error", message: agent.state.errorMessage });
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
