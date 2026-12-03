// The personal assistant's agent: the pi SDK, driven by Janus over standard input and output, one
// JSON object a line. Janus starts one process per wake (a brief, a message) and sends `start`:
//
//   {"type":"start","api":"openai"|"openai_responses"|"anthropic","baseUrl":"…","model":"…","key":"…",
//    "system":"…","history":[{"role":"user"|"assistant","text":"…"}],"prompt":"…",
//    "tools":[{"name":"…","description":"…","parameters":{…JSON Schema…}}],"maxTurns":12}
//
// Every tool runs in Janus: a call goes out as {"type":"tool","id":"…","name":"…","args":{…}} and
// waits for {"type":"result","id":"…","text":"…","error":false}. The sidecar has no tools of its
// own, reads no files and no environment for keys, and talks to nothing but the model endpoint.
// It ends with {"type":"done","text":"…"} or {"type":"error","message":"…"}, then exits.
//
// With "admit":true in `start` (a judgment of what came in), every model request first asks
// {"type":"admit","id":"…"} and waits for {"type":"admitted","id":"…","ok":true|false,"reason":"…"};
// the SDK makes no retries of its own, so a retry is another request Janus lets through or not.
// Janus may end the process at any line.
// @project-doc docs/domains/20261202-assistant.md#sidecar

import { Agent } from "@earendil-works/pi-agent-core";
import { createModels, createProvider } from "@earendil-works/pi-ai";
import { anthropicMessagesApi } from "@earendil-works/pi-ai/api/anthropic-messages.lazy";
import { openAICompletionsApi } from "@earendil-works/pi-ai/api/openai-completions.lazy";
import { openAIResponsesApi } from "@earendil-works/pi-ai/api/openai-responses.lazy";
import { createInterface } from "node:readline";

const send = (obj) => process.stdout.write(JSON.stringify(obj) + "\n");

const lines = createInterface({ input: process.stdin });
const waiting = new Map();
let started = null;
lines.on("line", (line) => {
  let msg;
  try {
    msg = JSON.parse(line);
  } catch {
    return;
  }
  if (msg.type === "start" && !started) {
    started = run(msg).catch((err) => send({ type: "error", message: String(err?.message ?? err) }));
    // Writes to a pipe are asynchronous on macOS: exit once the last line is out.
    started.then(() => process.stdout.write("", () => process.exit(0)));
  } else if ((msg.type === "result" || msg.type === "admitted") && waiting.has(msg.id)) {
    waiting.get(msg.id)(msg);
    waiting.delete(msg.id);
  }
});
lines.on("close", () => {
  if (!started) process.exit(0);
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

// Each request is let through by Janus first, and the SDK does not retry on its own.
function admitted(stream) {
  return async (model, context, options) => {
    const r = await ask({ type: "admit" });
    if (!r.ok) throw new Error(r.reason || "Janus stopped this request");
    return stream(model, context, { ...options, maxRetries: 0 });
  };
}

// The format the person chose, as pi names it, and the SDK's code for it.
const APIS = {
  openai: ["openai-completions", openAICompletionsApi],
  openai_responses: ["openai-responses", openAIResponsesApi],
  anthropic: ["anthropic-messages", anthropicMessagesApi],
};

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
    contextWindow: 128000,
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

  const tools = (start.tools ?? []).map((t) => ({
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

  // pi has no limit on turns: a model that keeps calling tools is stopped here.
  let turns = 0;
  const maxTurns = start.maxTurns ?? 12;
  const agent = new Agent({
    initialState: {
      systemPrompt: start.system,
      model: models.getModel("janus", start.model),
      tools,
      messages: (start.history ?? []).map((m) =>
        m.role === "user"
          ? { role: "user", content: m.text, timestamp: 0 }
          : {
              role: "assistant",
              content: [{ type: "text", text: m.text }],
              api,
              provider: "janus",
              model: start.model,
              usage: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, totalTokens: 0, cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 } },
              stopReason: "stop",
              timestamp: 0,
            },
      ),
    },
    streamFn: start.admit ? admitted(models.streamSimple.bind(models)) : models.streamSimple.bind(models),
    identity: { userAgent: "short", attribution: null },
    beforeToolCall: async () => {
      if (++turns > maxTurns) return { block: true, reason: "Too many tool calls in one wake. Answer with what you have." };
      return undefined;
    },
  });

  let last = "";
  agent.subscribe((event) => {
    if (event.type === "message_end" && event.message.role === "assistant") {
      const text = (event.message.content ?? [])
        .filter((c) => c.type === "text")
        .map((c) => c.text)
        .join("");
      if (text.trim()) last = text;
    }
  });

  const timer = setTimeout(() => agent.abort(), (start.timeoutSecs ?? 240) * 1000);
  // The pictures of the message being answered, if any (pi's image content).
  await agent.prompt(start.prompt, start.images ?? []);
  clearTimeout(timer);
  if (agent.state.errorMessage) {
    send({ type: "error", message: agent.state.errorMessage });
  } else {
    send({ type: "done", text: last });
  }
}
