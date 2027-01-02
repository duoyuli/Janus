// A stand-in for the pi SDK in the sidecar's tests (`sidecar.test.mjs`), every package of it at once.
// A message 「call <tool>」 calls that tool, and the model answers each run with the texts it was sent, as
// JSON: `[[role, text], …]`. Asked for a summary, it says so on
// stderr (「summary asked」) and does what the last line of what it was asked says: 「say <words>」
// writes that, 「fail」 fails, 「hang」 writes nothing until it is given up (「summary given up」), and
// 「late <words>」 writes that all the same once it is. A last line (of a message: after 「call <tool>」)
// that begins with 「fails <how>,<how>…」 has the next requests fail first, each as its `how` says (`FAILS`).

const text = (m) => (typeof m.content === "string" ? m.content : m.content.map((c) => c.text ?? "").join(""));

export class Agent {
  constructor({ initialState, convertToLlm, streamFn }) {
    this.sent = convertToLlm;
    this.ask = streamFn;
    this.state = { ...initialState };
    if (initialState.systemPrompt) this.state.messages = [createInitialSystemMessage(initialState.systemPrompt), ...initialState.messages];
  }
  subscribe(listener) {
    this.listener = listener;
  }
  async add(message) {
    this.state.messages.push(message);
    if (message.stopReason === "error") this.state.errorMessage = message.errorMessage;
    await this.listener({ type: "message_end", message });
  }
  async prompt(given) {
    const messages = typeof given === "string" ? [{ role: "user", content: given }] : given;
    this.state.errorMessage = undefined;
    for (const m of messages) await this.add(m);
    const tool = /^call (\w+)/.exec(text(messages.at(-1)))?.[1];
    if (tool) {
      const r = await this.state.tools.find((t) => t.name === tool).execute("t1", {});
      await this.add({ role: "toolResult", content: r.content });
    }
    await this.answer(messages);
  }
  // Asks the model again from where the conversation stands.
  async continue() {
    await this.answer(this.state.messages);
  }
  async answer(messages) {
    // 「wordless <n>」: the first n answers are thinking alone.
    this.wordless ??= Number(/^wordless (\d)/.exec(text(messages.at(-1)))?.[1] ?? 0);
    if (this.wordless-- > 0) return this.add({ role: "assistant", stopReason: "stop", content: [{ type: "thinking", thinking: "the answer" }] });
    this.wordless = undefined;
    const answer = await this.ask(this.state.model, { messages: this.sent(this.state.messages) }, {});
    for await (const _ of answer);
    await this.add(await answer.result());
  }
  steer() {}
  hasQueuedMessages() {
    return false;
  }
  clearAllQueues() {}
}

const wrote = (words) => ({ role: "assistant", stopReason: "stop", content: [{ type: "text", text: words }] });
const failed = (errorMessage) => ({ role: "assistant", stopReason: "error", errorMessage, content: [] });

// How a request can fail: the HTTP error it is answered with, if it is, its headers, and pi's words for it.
const FAILS = {
  502: { status: 502, says: "502 <html>Bad Gateway</html>" },
  "429": { status: 429, headers: { "retry-after-ms": "150" }, says: '429 {"error":{"type":"rate_limit_error","message":"slow down"}}' },
  hour: { status: 429, headers: { "retry-after": "3600" }, says: '429 {"error":{"type":"rate_limit_error"}}' },
  // The answer breaks off: what was written of it is in the message that failed.
  cut: { writes: "half an ans", says: "Anthropic stream ended before message_stop" },
  key: { status: 401, says: '401 {"error":{"type":"authentication_error","message":"invalid x-api-key: k-SECRET"}}' },
  quota: { status: 429, says: '429 {"error":{"code":"insufficient_quota","message":"You exceeded your current quota"}}' },
  balance: { status: 429, says: '429 {"error":{"code":"1113","message":"余额不足或无可用资源包,请充值。"}}' },
  // A request that is wrong, whose words hold a number that looks like a passing status.
  invalid: { status: 400, says: '400 {"error":{"type":"invalid_request_error","message":"at most 500 tools"}}' },
  long: { status: 413, says: "413 too long" },
  silent: { status: 500, says: "" },
  // pi's words for an error that came in an answer that had begun well, each way it does: the `error` and
  // `response.failed` of the Responses format, the same from a server that names its events, and the `error`
  // of Chat Completions, with no word of pi's own; Anthropic's.
  responses_error: { says: "Error Code server_error: cannot answer 「SECRET」" },
  responses_failed: { raw: "failed", says: "rate_limit_exceeded: the text SECRET is too long, timed out" },
  responses_uncoded: { raw: "failed", says: "my SECRET is: 42, timed out" },
  chat_error: { says: "upstream timed out answering: SECRET" },
  chat_body: { says: 'timed out with {"type":"SECRET"}' },
  anthropic_error: { says: '{"type":"error","error":{"type":"overloaded_error","message":"SECRET, timed out"}}' },
  refusal: { raw: "refusal", says: "I won't write about SECRET" },
  finish: { raw: "network_error", says: "Provider finish_reason: network_error" },
  socket: { says: "terminated: other side closed (UND_ERR_SOCKET)" },
  like_ours: { says: "terminated: SECRET" },
  // No answer at all: the words are the connection's.
  refused: { unanswered: true, says: "Connection error.: connect ECONNREFUSED 127.0.0.1:9" },
  // The request sent back, as some servers do for one they cannot read.
  echo: { status: 422, says: '422 {"detail":[{"type":"missing","input":{"code":"SECRET","type":"SECRET"}}]}' },
  midline: { says: 'Could not parse Anthropic SSE event content_block_delta: Unexpected token, "SECRET is not JSON; data={"text":"SECRET' },
};
let fails = [];
// Whose 「fails …」 these are: asked again, the same message has no more of them.
let seen;

async function asked(context, { signal, onResponse }, event) {
  const last = context.messages.at(-1).role === "toolResult" ? context.messages.at(-2) : context.messages.at(-1);
  const [, hows, ...rest] = /(?:^|\n)(?:call \w+ )?fails (\S+) ?(.*)$/.exec(text(last)) ?? [];
  if (hows && seen !== text(last)) {
    fails = hows.split(",");
    seen = text(last);
  }
  const how = FAILS[fails.shift()];
  if (how) {
    if (how.status) onResponse?.({ status: how.status, headers: how.headers ?? {} });
    else if (!how.unanswered) onResponse?.({ status: 200, headers: {} });
    if (how.writes) event({ type: "start" });
    return { ...failed(how.says), rawStopReason: how.raw, content: how.writes ? [{ type: "text", text: how.writes }] : [] };
  }
  onResponse?.({ status: 200, headers: {} });
  event({ type: "start" });
  if ("systemPrompt" in context) return summary(rest[0] ?? text(last), signal);
  // Asked for it, half an emoji: what a model that is cut off can write.
  const half = text(last) === "half" ? "\ud83d" : "";
  return wrote(JSON.stringify(context.messages.map((m) => [m.role, text(m)])) + half);
}

async function summary(asked, signal) {
  process.stderr.write("summary asked\n");
  const [, how, words] = /(\w+) ?(.*)$/.exec(asked);
  if (how === "hang" || how === "late") {
    await new Promise((r) => signal.addEventListener("abort", r));
    process.stderr.write("summary given up\n");
  }
  if (how === "say" || how === "late") return wrote(words);
  return how === "hang" ? { stopReason: "aborted", content: [] } : failed("no summary");
}

export const createInitialSystemMessage = (content) => ({ role: "system", content });
export const toToolDeclaration = (tool) => tool;
export const isContextOverflow = (m) => m.errorMessage?.startsWith("413");
// A few of the words pi goes by (its `utils/retry.js`).
export const isRetryableAssistantError = (m) => !/insufficient_quota/.test(m.errorMessage) && /\b(429|5\d\d)\b|stream ended|fetch failed|timed out|terminated|network_error|Connection error|overloaded/.test(m.errorMessage);
export const clampThinkingLevel = (_model, level) => level;
export const getSupportedThinkingLevels = () => ["off", "high"];
export const getBuiltinProviders = () => [];
export const getAllBuiltinModels = () => [];
export const createProvider = (provider) => provider;
export function createModels() {
  let provider;
  return {
    setProvider: (p) => (provider = p),
    getModel: (_provider, id) => provider.models.find((m) => m.id === id),
    streamSimple: (_model, context, options) => {
      const events = [];
      const message = asked(context, options, (e) => events.push(e));
      const all = async function* () {
        const m = await message;
        yield* events;
        if (m.stopReason === "error") yield { type: "error", error: m };
      };
      return { [Symbol.asyncIterator]: all, result: () => message };
    },
  };
}
export const anthropicMessagesApi = () => ({});
export const openAICompletionsApi = () => ({});
export const openAIResponsesApi = () => ({});
