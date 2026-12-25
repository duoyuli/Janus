// A stand-in for the pi SDK in the sidecar's tests (`sidecar.test.mjs`), every package of it at once.
// Its agent asks no model: a message 「call <tool>」 calls that tool, and each run is answered with the
// texts a model would have been sent, as JSON: `[[role, text], …]`.

const text = (m) => (typeof m.content === "string" ? m.content : m.content.map((c) => c.text ?? "").join(""));

export class Agent {
  constructor({ initialState }) {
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
    // Asked for it, half an emoji: what a model that is cut off can write.
    const half = text(messages.at(-1)) === "half" ? "\ud83d" : "";
    const sent = JSON.stringify(this.state.messages.map((m) => [m.role, text(m)])) + half;
    await this.add({ role: "assistant", stopReason: "stop", content: [{ type: "text", text: sent }] });
  }
  hasQueuedMessages() {
    return false;
  }
  clearAllQueues() {}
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
    streamSimple: () => {},
  };
}
export const anthropicMessagesApi = () => ({});
export const openAICompletionsApi = () => ({});
export const openAIResponsesApi = () => ({});
