// A stand-in for the pi SDK in the sidecar's tests (`sidecar.test.mjs`), every package of it at once.
// Its agent asks no model: a message 「call <tool>」 calls that tool, and each run is answered with the
// texts a model would have been sent, as JSON: `[[role, text], …]`. Asked for a summary, it says so on
// stderr (「summary asked」) and does what the last line of what it was asked says: 「say <words>」
// writes that, 「fail」 fails, 「hang」 writes nothing until it is given up (「summary given up」), and
// 「late <words>」 writes that all the same once it is.

const text = (m) => (typeof m.content === "string" ? m.content : m.content.map((c) => c.text ?? "").join(""));

export class Agent {
  constructor({ initialState, convertToLlm }) {
    this.sent = convertToLlm;
    this.state = { ...initialState };
    if (initialState.systemPrompt) this.state.messages = [createInitialSystemMessage(initialState.systemPrompt), ...initialState.messages];
  }
  subscribe(listener) {
    this.listener = listener;
  }
  async add(message) {
    this.state.messages.push(message);
    await this.listener({ type: "message_end", message });
  }
  async prompt(given) {
    const messages = typeof given === "string" ? [{ role: "user", content: given }] : given;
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
    // Asked for it, half an emoji: what a model that is cut off can write.
    const half = text(messages.at(-1)) === "half" ? "\ud83d" : "";
    const sent = JSON.stringify(this.sent(this.state.messages).map((m) => [m.role, text(m)])) + half;
    await this.add({ role: "assistant", stopReason: "stop", content: [{ type: "text", text: sent }] });
  }
  hasQueuedMessages() {
    return false;
  }
  clearAllQueues() {}
}

async function summary(asked, signal) {
  process.stderr.write("summary asked\n");
  const [, how, words] = /(\w+) ?(.*)$/.exec(asked);
  if (how === "hang" || how === "late") {
    await new Promise((r) => signal.addEventListener("abort", r));
    process.stderr.write("summary given up\n");
  }
  if (how === "say" || how === "late") return { stopReason: "stop", content: [{ type: "text", text: words }] };
  return { stopReason: how === "hang" ? "aborted" : "error", errorMessage: "no summary", content: [] };
}

export const createInitialSystemMessage = (content) => ({ role: "system", content });
export const toToolDeclaration = (tool) => tool;
export const isContextOverflow = () => false;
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
    streamSimple: (_model, context, { signal }) => ({ result: () => summary(text(context.messages.at(-1)), signal) }),
  };
}
export const anthropicMessagesApi = () => ({});
export const openAICompletionsApi = () => ({});
export const openAIResponsesApi = () => ({});
