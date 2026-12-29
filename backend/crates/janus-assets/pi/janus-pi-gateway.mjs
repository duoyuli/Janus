// Pi on a custom API: the endpoint, wire format, key and default model the agent was saved with
// reach the launcher in JANUS_PI_PROVIDER; this asks the endpoint for its models and registers them
// with Pi as the provider `janus`. The request comes from Pi's own process, as Codex's and Claude
// Code's requests to their gateways do. Pi by itself knows only the vendors' key variables: it reads
// no address from the environment and asks no endpoint for its models.

export const PROVIDER = "janus";

/** Where requests of the format go, and its model list. Anthropic's SDK adds `/v1` itself. */
export function endpoints(api, baseUrl) {
  const base = String(baseUrl).trim().replace(/\/+$/, "");
  if (api === "anthropic-messages") {
    const root = base.replace(/\/v1$/, "");
    return { baseUrl: root, models: `${root}/v1/models`, path: "/messages" };
  }
  return { baseUrl: base, models: `${base}/models`, path: api === "openai-responses" ? "/responses" : "/chat/completions" };
}

function headers(api, key) {
  return api === "anthropic-messages"
    ? { "x-api-key": key, "anthropic-version": "2023-06-01" }
    : { authorization: `Bearer ${key}` };
}

/** Models that do not chat: embeddings, rerankers, speech, moderation and image generation. */
const NOT_CHAT = /embed|rerank|whisper|tts|speech|transcri|moderation|dall-e|gpt-image|imagen|image-gen/i;

function chats(m, path) {
  if (NOT_CHAT.test(`${m.id} ${m.type ?? ""}`)) return false;
  const out = m.modalities?.output ?? m.architecture?.output_modalities;
  if (Array.isArray(out) && out.length && !out.includes("text")) return false;
  // A gateway that says which endpoints serve a model: only those of the chosen format.
  const ends = m.native_endpoints ?? m.endpoints;
  if (Array.isArray(ends) && ends.length && !ends.some((e) => String(e).replace(/^\/v1/, "") === path)) return false;
  return true;
}

const num = (...vs) => vs.map(Number).find((v) => Number.isFinite(v) && v > 0);

/** USD per million tokens from a per-token price, as OpenRouter and many gateways give it. */
const perMillion = (v) => (Number.isFinite(Number(v)) ? Number(v) * 1e6 : undefined);

/** The model's entry for Pi: what the endpoint says about it, then what Pi's own catalog knows
 * about a model of the same name, then Pi's defaults. */
export function entry(m, known) {
  const input = m.modalities?.input ?? m.architecture?.input_modalities ?? m.input_modalities;
  const price = m.pricing ?? {};
  const cost = {
    input: perMillion(price.prompt ?? price.input) ?? known?.cost?.input ?? 0,
    output: perMillion(price.completion ?? price.output) ?? known?.cost?.output ?? 0,
    cacheRead: perMillion(price.input_cache_read ?? price.cache_read) ?? known?.cost?.cacheRead ?? 0,
    cacheWrite: perMillion(price.input_cache_write ?? price.cache_write) ?? known?.cost?.cacheWrite ?? 0,
  };
  const out = {
    id: m.id,
    name: m.display_name ?? m.name ?? known?.name ?? m.id,
    reasoning: typeof m.reasoning === "boolean" ? m.reasoning : (known?.reasoning ?? false),
    input: Array.isArray(input) ? (input.includes("image") ? ["text", "image"] : ["text"]) : (known?.input ?? ["text"]),
    cost,
    contextWindow: num(m.context_window, m.context_length, m.max_input_tokens, m.top_provider?.context_length) ?? known?.contextWindow ?? 128000,
    maxTokens: num(m.max_output_tokens, m.max_completion_tokens, m.max_tokens, m.top_provider?.max_completion_tokens) ?? known?.maxTokens ?? 16384,
  };
  if (known?.thinkingLevelMap) out.thinkingLevelMap = known.thinkingLevelMap;
  return out;
}

/** Pi's own catalog by model name, for the models it knows under another provider. A model
 * offered by several providers is taken from the one whose name it starts with, if any. */
async function catalog(api) {
  try {
    const { getBuiltinProviders, getBuiltinModels } = await import("@earendil-works/pi-ai/providers/all");
    const byId = new Map();
    for (const p of getBuiltinProviders()) {
      for (const m of getBuiltinModels(p)) {
        if (m.api !== api) continue;
        const had = byId.get(m.id);
        if (!had || (!m.id.startsWith(had.provider) && m.id.startsWith(p))) byId.set(m.id, m);
      }
    }
    return byId;
  } catch {
    return new Map();
  }
}

/** The default model's entry, by what Pi's own catalog knows of its name. */
async function named({ api, model }, known) {
  known ??= await catalog(api);
  return entry({ id: model }, known.get(model) ?? known.get(model.split("/").pop()));
}

/** The endpoint's chat models as Pi entries, the default model first. Throws with what the
 * endpoint said when it cannot be read. */
export async function gatewayModels(provider, fetchImpl = fetch) {
  const { api, apiKey, model } = provider;
  const { models: url, path } = endpoints(api, provider.baseUrl);
  const res = await fetchImpl(url, { headers: headers(api, apiKey), signal: AbortSignal.timeout(20000) });
  const text = await res.text();
  if (!res.ok) throw new Error(`${url} ${res.status}: ${text.slice(0, 300)}`);
  let body;
  try {
    body = JSON.parse(text);
  } catch {
    throw new Error(`${url} did not return JSON: ${text.slice(0, 200)}`);
  }
  const listed = Array.isArray(body) ? body : (body.data ?? body.models ?? []);
  const known = await catalog(api);
  const entries = listed
    .filter((m) => m && typeof m.id === "string" && chats(m, path))
    .map((m) => entry(m, known.get(m.id) ?? known.get(m.id.split("/").pop())));
  if (model) {
    const at = entries.findIndex((e) => e.id === model);
    // A default the list leaves out is still the person's choice: the endpoint may serve it.
    const first = at >= 0 ? entries.splice(at, 1)[0] : await named(provider, known);
    entries.unshift(first);
  }
  return entries;
}

/** Registers the endpoint's models with Pi, and starts each new session on the default (or the
 * first) of them. When the list cannot be read, the reason is on stderr, which Janus's check shows, and
 * Pi has the default model alone: a turn then fails with what the endpoint answers, where a session
 * without a model fails as one not signed in. With no default either, Pi starts with no model. */
export async function registerGateway(pi, provider) {
  let models;
  try {
    models = await gatewayModels(provider);
  } catch (err) {
    console.error(`Janus: could not read the model list: ${err.message}`);
    if (!provider.model) return;
    models = [await named(provider)];
  }
  if (!models.length) {
    console.error(`Janus: ${endpoints(provider.api, provider.baseUrl).models} lists no chat model`);
    return;
  }
  const { baseUrl } = endpoints(provider.api, provider.baseUrl);
  // The key goes in as text: `$` and a leading `!` would otherwise read as a variable or a command.
  const apiKey = provider.apiKey.replace(/\$/g, "$$$$").replace(/^!/, "$$!");
  pi.registerProvider(PROVIDER, { name: "Janus", baseUrl, apiKey, api: provider.api, models });
  pi.on("session_start", async (event, ctx) => {
    if (event.reason !== "startup" && event.reason !== "new") return;
    if (ctx.model?.provider === PROVIDER) return;
    const first = ctx.modelRegistry.find(PROVIDER, models[0].id);
    if (first) await pi.setModel(first);
  });
}
