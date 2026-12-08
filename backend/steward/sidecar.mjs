// The steward's agent: the pi SDK, driven by Janus over standard input and output, one
// JSON object a line. Janus starts a process and sends `start`:
//
//   {"type":"start","api":"openai"|"openai_responses"|"anthropic","baseUrl":"…","model":"…","key":"…",
//    "compaction":{"system":"…","prompt":"…","intro":"…"},"maxTurns":12,"timeoutSecs":240, …}
//
// A wake of its own (a look over what came in, a collection, a merge) is one run: `start` also holds "system",
// "prompt", "images" and "tools", and the process ends with {"type":"done","text":"…"} or
// {"type":"error","message":"…"}, then exits.
//
// The conversation is one agent that stays: `start` holds "conversation":true and the summary
// Janus kept ("summary":"…"|null), and each run begins with
//
//   {"type":"prompt","system":"…","tools":[…],"before":[{"id":"…","role":"user"|"assistant","text":"…"}],
//    "messages":[{"id":"…","text":"…","images":[…]}]}
//
// (`before`: what came into the conversation since, the agent's own words aside). A message the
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
// The context stays within the model's window (context.mjs): before each request past the limit,
// and once more when the provider says the context is too long, the older part is folded into a
// summary, and Janus is told {"type":"compacted","summary":"…","through":"<message id>"|null};
// only when `start` says how (`compaction`). Janus may end the process at any line.
// @project-doc docs/domains/20261202-steward.md#sidecar

import { Agent } from "@earendil-works/pi-agent-core";
import { createInitialSystemMessage, createModels, createProvider, isContextOverflow, toToolDeclaration } from "@earendil-works/pi-ai";
import { anthropicMessagesApi } from "@earendil-works/pi-ai/api/anthropic-messages.lazy";
import { openAICompletionsApi } from "@earendil-works/pi-ai/api/openai-completions.lazy";
import { openAIResponsesApi } from "@earendil-works/pi-ai/api/openai-responses.lazy";
import { getAllBuiltinModels, getBuiltinProviders } from "@earendil-works/pi-ai/providers/all";
import { createInterface } from "node:readline";
import { KEEP_RECENT, compact, contextTokens, limitOf, summaryMessage, transcriptTokens, windowOf } from "./context.mjs";

const send = (obj) => process.stdout.write(JSON.stringify(obj) + "\n");

const lines = createInterface({ input: process.stdin });
const waiting = new Map();
let started = null;
// The conversation, once started: what takes Janus's `prompt` and `steer` lines.
let conversation = null;
const early = [];
lines.on("line", (line) => {
  let msg;
  try {
    msg = JSON.parse(line);
  } catch {
    return;
  }
  if (msg.type === "start" && !started) {
    started = run(msg).catch((err) => send({ type: "error", message: String(err?.message ?? err) }));
    // A wake of its own exits once its last line is out (writes to a pipe are asynchronous on macOS).
    if (!msg.conversation) started.then(() => process.stdout.write("", () => process.exit(0)));
  } else if (msg.type === "result" && waiting.has(msg.id)) {
    waiting.get(msg.id)(msg);
    waiting.delete(msg.id);
  } else if (msg.type === "prompt" || msg.type === "steer") {
    if (conversation) conversation(msg);
    else early.push(msg);
  }
});
// Janus closing the input ends a conversation, or a process that was never started.
lines.on("close", () => {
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

// Every model pi knows, for the window of the one the person chose.
const catalog = () => getBuiltinProviders().flatMap((p) => getAllBuiltinModels(p));

const textOf = (message) =>
  (message.content ?? [])
    .filter((c) => c.type === "text")
    .map((c) => c.text)
    .join("");

async function run(start) {
  const [api, apiOf] = APIS[start.api] ?? APIS.openai;
  // Janus sends the address the person saved, or the provider's own when they left it empty.
  const baseUrl = start.baseUrl;
  const model = {
    id: start.model,
    name: start.model,
    api,
    provider: "janus",
    baseUrl,
    reasoning: false,
    input: ["text", "image"],
    cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
    contextWindow: windowOf(start.model, baseUrl, catalog()),
    maxTokens: 8192,
    ...(api === "openai-completions" ? { compat: { supportsDeveloperRole: false, supportsReasoningEffort: false } } : {}),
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
      `<conversation>\n${text}\n</conversation>\n\n${folding.prompt}`;
    const context = { systemPrompt: folding.system, messages: [{ role: "user", content: [{ type: "text", text: ask }], timestamp: Date.now() }] };
    const r = await (await streamFn(chosen, context, { maxTokens: chosen.maxTokens, signal })).result();
    if (r.stopReason === "error" || r.stopReason === "aborted") throw new Error(r.errorMessage || "the summary failed");
    // A summary cut off is not kept: every later request would carry what it lost.
    if (r.stopReason === "length") throw new Error("the summary was cut off");
    const t = textOf(r).trim();
    if (!t) throw new Error("the summary is empty");
    return t;
  };
  const fold = async (messages, keep, signal) => {
    const r = await compact({ messages, keep, budget: Math.floor(limit / 2), intro: folding.intro, summarize: summarize(signal) });
    if (r) send({ type: "compacted", summary: r.summary, through: r.through });
    return r;
  };

  // pi has no limit on turns: a model that keeps calling tools is stopped here, each run anew.
  let turns = 0;
  const maxTurns = start.maxTurns ?? 12;
  const agent = new Agent({
    initialState: {
      systemPrompt: start.system ?? "",
      model: chosen,
      tools: toolsOf(start.tools),
      // What Janus kept of the conversation from before: its summary goes first.
      messages: start.summary && folding ? [summaryMessage(start.summary, folding.intro)] : [],
    },
    streamFn,
    identity: { userAgent: "short", attribution: null },
    beforeToolCall: async () => {
      if (++turns > maxTurns) return { block: true, reason: "Too many tool calls in one wake. Answer with what you have." };
      return undefined;
    },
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

  // A run, however long: ended once its time is up, which a message put into it gives anew.
  let timer = null;
  const due = () => {
    clearTimeout(timer);
    timer = setTimeout(() => agent.abort(), (start.timeoutSecs ?? 240) * 1000);
  };
  // Go until nothing is left: the provider said the context is too long (the estimate fell
  // short), so fold harder, keeping less, and go on, once; a message put in as the run was
  // ending is taken in.
  const settle = async (begin) => {
    turns = 0;
    due();
    await begin();
    let refolded = false;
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
      } else {
        break;
      }
    }
    clearTimeout(timer);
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
  // One run at a time; Janus prompts the next once it was told the last is done.
  let open = false;
  let runs = Promise.resolve();
  conversation = (msg) => {
    if (msg.type === "steer") {
      const ok = open;
      if (ok) {
        agent.steer(said(msg.message));
        due();
      }
      send({ type: "steered", id: msg.message?.id, ok });
      return;
    }
    open = true;
    runs = runs.then(async () => {
      // What Janus says of now (the time, the follow-ups, where the teams stand) and the tools
      // replace the leading system message; the conversation after it stays as it is.
      const tools = toolsOf(msg.tools);
      const head = createInitialSystemMessage(msg.system ?? "", tools.map(toToolDeclaration));
      const rest = agent.state.messages.filter((m) => m.role !== "system");
      agent.state.tools = tools;
      agent.state.messages = [...(head ? [head] : []), ...rest, ...(msg.before ?? []).map(earlier)];
      try {
        await settle(() => agent.prompt((msg.messages ?? []).map(said)));
      } catch (err) {
        agent.state.errorMessage = String(err?.message ?? err);
      }
      open = false;
      if (agent.state.errorMessage) send({ type: "error", message: agent.state.errorMessage });
      else send({ type: "done" });
    });
  };
  for (const msg of early.splice(0)) conversation(msg);
  // The process stays until Janus ends it.
  await new Promise(() => {});
}
