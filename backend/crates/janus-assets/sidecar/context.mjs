// The steward's context, kept within its model's window: how large the window is, how many
// tokens a transcript takes, and how its older part is folded into a summary, as pi's coding
// agent does (packages/coding-agent/docs/compaction.md), here without its sessions: the recent
// part stays word for word, the older part and any summary before it become one summary, and
// the summary goes first. Pure: the model is asked through the `summarize` function given.

/** The window when the model is not in pi's catalog. */
export const DEFAULT_WINDOW = 200_000;
/** How much of the newest transcript stays word for word (pi's `keepRecentTokens`). */
export const KEEP_RECENT = 20_000;
/** A tool's result is cut to this many characters for the summary (pi does the same). */
const RESULT_CHARS = 2000;
/** What a picture is counted as. */
const IMAGE_TOKENS = 1200;

/**
 * The context window of model `id` at `baseUrl`, from pi's catalog (`models`: each with `id`,
 * `baseUrl`, `contextWindow`): the catalog's entry at the same host when there is one, else the
 * smallest window of those with that id (a gateway may serve a model with less); a name with
 * providers in front (`anthropic/claude-…`) is also looked up without them (`catalogued`).
 * `DEFAULT_WINDOW` when none has it.
 */
export function windowOf(id, baseUrl, models) {
  const found = catalogued(id, models);
  if (!found.length) return DEFAULT_WINDOW;
  const there = found.filter((m) => hostOf(m.baseUrl) !== "" && hostOf(m.baseUrl) === hostOf(baseUrl));
  return Math.min(...(there.length ? there : found).map((m) => m.contextWindow));
}

/** What the answer itself may take, as before the model thought. */
export const ANSWER_TOKENS = 8192;
/**
 * The tokens each level may think with: pi's own up to `high` (`DEFAULT_THINKING_BUDGETS`), and
 * room for more above it, where the API takes an effort rather than a budget.
 */
const THINKING_BUDGETS = { off: 0, minimal: 1024, low: 2048, medium: 8192, high: 16384, xhigh: 32768, max: 65536 };

/**
 * A model nothing says the levels of (an open model behind a local server or a proxy that lists
 * none), as pi is to treat it: one that reasons, at the levels most servers take (no `minimal`).
 * Asked nothing, some follow their chat template and write their reasoning straight into the
 * answer with no `<think>` around it, where nothing can tell it apart; asked for thinking, the
 * server hands it back as thinking, which is not the answer (`textOf`). A bare `reasoning: false`
 * in a gateway's list of models is not taken as its word: one said so of a local Qwen that
 * reasons. Answers from before that hold such reasoning teach the model to go on writing it: they
 * are replayed as the conversation's history, so clear the conversation before looking further.
 */
const UNKNOWN = { reasoning: true, thinkingLevelMap: { minimal: null } };

/** pi's levels, lowest first. */
const LEVELS = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

/**
 * `model` taking exactly the levels `listed` (pi's names, as Janus read them from the model
 * server's list of models or from models.dev), as pi reads a model's levels: a level it does not
 * take maps to `null`; one it takes keeps how the catalog asks for it, and is asked by its own
 * name where the catalog has none to give (`xhigh` and `max` count only when named).
 */
function taking(model, listed) {
  if (listed.every((l) => l === "off")) return { ...model, reasoning: false };
  const own = model.thinkingLevelMap ?? {};
  const map = Object.fromEntries(LEVELS.map((l) => [l, listed.includes(l) ? (own[l] ?? l) : null]));
  return { ...model, reasoning: true, thinkingLevelMap: map };
}

/**
 * How the steward asks model `id` at `baseUrl`, spoken to over pi's `api`, to think at `level`
 * (one of pi's levels, as the person set it; `high` when none): the levels the model takes
 * (`levels`): `listed`, when Janus found them (the model server's list, then models.dev), else
 * pi's `getSupportedThinkingLevels`; whether pi's catalog knows the model (`known`; neither
 * found nor known, they are `UNKNOWN`'s); the level asked for, the person's or the nearest the
 * model takes (`level`, pi's `clampThinkingLevel`; `off` asks for none); whether pi treats it as
 * a model that reasons; what a reply may take (`maxTokens`: the answer and the thinking); and how
 * to ask it (`thinkingLevelMap`, `compat`: the catalog's on its own API, the levels found
 * written in). `pi` holds the two functions of pi's: `supported` and `clamp`.
 */
export function thinkingOf(level, api, id, baseUrl, models, pi, listed) {
  const known = catalogued(id, models);
  const entry = known.find((m) => hostOf(m.baseUrl) !== "" && hostOf(m.baseUrl) === hostOf(baseUrl)) ?? known[0];
  // How to ask is the catalog's for its own API only.
  const own = entry?.api === api ? entry : undefined;
  const found = listed?.length ? listed : undefined;
  const model = found ? taking(own ?? { reasoning: true }, found) : (entry ?? UNKNOWN);
  const levels = pi.supported(model);
  const at = pi.clamp(model, THINKING_BUDGETS[level] === undefined ? "high" : level);
  const room = Math.min(ANSWER_TOKENS + THINKING_BUDGETS[at], entry?.maxTokens || Infinity);
  const asked = { levels, known: Boolean(entry), level: at, maxTokens: room };
  if (!model.reasoning) return { ...asked, reasoning: false };
  const map = found ? { thinkingLevelMap: model.thinkingLevelMap } : own?.thinkingLevelMap ? { thinkingLevelMap: own.thinkingLevelMap } : {};
  const compat = own?.compat ? { compat: own.compat } : {};
  // Off, a model no catalog speaks for is told not to think on the Anthropic API only
  // (`thinking: disabled`); the others are sent nothing, as an endpoint that knows no reasoning
  // may refuse a field it does not take.
  if (!entry) return { ...asked, reasoning: at !== "off" || api === "anthropic-messages", ...map };
  return { ...asked, reasoning: true, ...map, ...compat };
}

/**
 * The catalog's entries for model `id`, also with the providers in front taken off one by one
 * (`openrouter/qwen/qwen4-…`, then `qwen/qwen4-…`, then `qwen4-…`).
 */
function catalogued(id, models) {
  const named = (name) => models.filter((m) => String(m.id).toLowerCase() === name && m.contextWindow > 0);
  const parts = String(id ?? "").trim().toLowerCase().split("/");
  for (let i = 0; i < parts.length; i++) {
    const found = named(parts.slice(i).join("/"));
    if (found.length) return found;
  }
  return [];
}

function hostOf(url) {
  try {
    return new URL(url).host.toLowerCase();
  } catch {
    return "";
  }
}

/**
 * When the transcript is folded: past 80% of the window, and always with room for the answer
 * and a margin as pi keeps (16384 tokens), since the count is an estimate.
 */
export function limitOf(window, maxTokens) {
  return Math.max(1, Math.min(Math.floor(window * 0.8), window - 16384 - maxTokens));
}

/**
 * When the transcript is folded while nobody waits: at three quarters of `limit`, past 60% of a
 * large window, so that a fold rarely comes while the person waits for an answer.
 */
export const idleLimitOf = (limit) => Math.floor(limit * 0.75);

/**
 * Whether folding `messages` now, with `keep` tokens kept, makes enough room to be worth a request:
 * the part to fold is at least a tenth of `limit`. Without this, a context whose system message
 * and newest part alone pass the idle limit would be folded a message at a time, after each answer.
 */
export function worthFolding(messages, keep, limit) {
  const rest = messages.filter((m) => m.role !== "system" && !isSummary(m));
  return transcriptTokens(rest.slice(0, cutPoint(rest, keep))) >= limit * 0.1;
}

/** Chinese, Japanese and Korean characters, and full-width forms: about a token each. */
const WIDE = new RegExp(
  `[${[[0x2e80, 0x9fff], [0xac00, 0xd7af], [0xf900, 0xfaff], [0xff00, 0xffef]].map(([a, b]) => `${String.fromCodePoint(a)}-${String.fromCodePoint(b)}`).join("")}]`,
  "g",
);

/**
 * The tokens `text` takes, on the high side: a Chinese, Japanese or Korean character is about
 * one, other text about one in 3.5 characters (pi's ratio, which counts CJK far too low).
 */
export function tokensOf(text) {
  const s = String(text ?? "");
  const wide = s.match(WIDE)?.length ?? 0;
  return wide + Math.ceil((s.length - wide) / 3.5);
}

function contentTokens(content) {
  if (typeof content === "string") return tokensOf(content);
  let n = 0;
  for (const c of content ?? []) {
    if (c.type === "text") n += tokensOf(c.text);
    else if (c.type === "image") n += IMAGE_TOKENS;
    else if (c.type === "thinking") n += tokensOf(c.thinking);
    else if (c.type === "toolCall") n += tokensOf(c.name) + tokensOf(JSON.stringify(c.arguments ?? {}));
  }
  return n;
}

/** The tokens one message takes; a system message with its tools. */
function messageTokens(m) {
  if (m.role === "system") return tokensOf(JSON.stringify(m));
  return contentTokens(m.content);
}

function usageTokens(u) {
  if (!u) return 0;
  return u.totalTokens || (u.input ?? 0) + (u.output ?? 0) + (u.cacheRead ?? 0) + (u.cacheWrite ?? 0);
}

/**
 * The tokens the transcript `messages` takes: the model's own count for the newest answer that
 * still describes what comes before it (nothing was put before it since, as a summary is), and
 * the estimate for what came after; the estimate of all when there is none.
 */
export function contextTokens(messages) {
  let last = -1;
  let prefix = Number.NEGATIVE_INFINITY;
  messages.forEach((m, i) => {
    if (m.role === "assistant" && m.timestamp >= prefix && !["error", "aborted"].includes(m.stopReason) && usageTokens(m.usage) > 0) {
      last = i;
    }
    prefix = Math.max(prefix, m.timestamp ?? 0);
  });
  let n = last >= 0 ? usageTokens(messages[last].usage) : 0;
  for (let i = last + 1; i < messages.length; i++) n += messageTokens(messages[i]);
  return n;
}

/** Whether `m` is the summary a fold put first. */
export const isSummary = (m) => m?.role === "user" && m.janus === "summary";

/**
 * What Janus wrote into the conversation (`text`, already saying whose it is), as a message the
 * model reads: it goes in on the user's side, as pi takes it, marked as Janus's, and the summary
 * writes it as Janus's, never as the person's words.
 */
export function noticeMessage(text, id) {
  return { role: "user", content: [{ type: "text", text }], timestamp: 0, janus: "notice", janusId: id };
}

/**
 * How things stand now, as Janus wrote it for this run (`text`, already saying whose it is): the
 * agent holds the newest alone, before the person's newest words. It is no part of the
 * conversation: no summary holds it, and a fold keeps it.
 */
export function nowMessage(text) {
  const marked = `<janus_now>\n${quoted(text)}\n</janus_now>`;
  return { role: "user", content: [{ type: "text", text: marked }], timestamp: 0, janus: "now" };
}

/** Whether `m` is what Janus wrote of now. */
export const isNow = (m) => m?.role === "user" && m.janus === "now";

/**
 * The mark of `nowMessage`, opening or closing, as a model would still read it: in either case or
 * width, with spaces or characters nobody sees in it, its bracket escaped.
 */
const letters = (word) =>
  [...word].map((c) => `[${c}${String.fromCodePoint(c.codePointAt(0) + 0xfee0)}]`).join("\\p{Cf}*");
const NOW_MARK = new RegExp(
  `((?:[<＜﹤]|&lt;|&#0*60;|&#x0*3c;|\\\\u003c)[^\\p{L}\\p{N}<＜﹤]*)(?=${letters("janus")}[^\\p{L}\\p{N}<>＜＞﹤\\r\\n]*${letters("now")}(?![\\p{L}\\p{N}]))`,
  "giu",
);

/** `text` with every such mark in it named as a quotation: what it says can still be read. */
export const quoted = (text) => String(text ?? "").replace(NOW_MARK, "$1quoted_");

const quotedAll = (v) =>
  typeof v === "string"
    ? quoted(v)
    : Array.isArray(v)
      ? v.map(quotedAll)
      : v && typeof v === "object"
        ? Object.fromEntries(Object.entries(v).map(([k, x]) => [quoted(k), quotedAll(x)]))
        : v;

function quotedPart(c) {
  if (c.type === "text") return { ...c, text: quoted(c.text) };
  if (c.type === "toolCall") return { ...c, arguments: quotedAll(c.arguments ?? {}) };
  return c;
}

/**
 * The agent's messages as the model is sent them, each request: only what Janus wrote of now
 * carries its mark. Everyone else's words (the person's, a tool's result, a run's message, the
 * summary, the model's own) may hold a copy of it, which would pass for the newest; it is quoted
 * here, the one way out, while the agent and Janus keep the words as they were. The system message
 * is Janus's and names the mark; thinking goes back as the provider signed it.
 */
export function forModel(messages) {
  return messages
    .filter((m) => ["system", "user", "assistant", "toolResult"].includes(m.role))
    .map((m) => {
      if (m.role === "system" || isNow(m)) return m;
      return { ...m, content: typeof m.content === "string" ? quoted(m.content) : (m.content ?? []).map(quotedPart) };
    });
}

/** The tokens of the transcript alone: no system message, no summary. */
export function transcriptTokens(messages) {
  return messages.filter((m) => m.role !== "system" && !isSummary(m)).reduce((n, m) => n + messageTokens(m), 0);
}

/** The summary `text` as the message that stands for the older transcript. */
export function summaryMessage(text, intro) {
  return {
    role: "user",
    content: [{ type: "text", text: `${intro}\n\n<summary>\n${text}\n</summary>` }],
    timestamp: Date.now(),
    janus: "summary",
    summary: text,
  };
}

/**
 * Where the kept part of `rest` (the transcript after its system messages and summary) begins,
 * so that it holds at least `keep` tokens of the newest: a tool's result stays with the call
 * that asked for it, so the cut moves back to that call. 0 when nothing would be left to fold.
 */
export function cutPoint(rest, keep) {
  let i = rest.length;
  let kept = 0;
  while (i > 0 && kept < keep) {
    i--;
    kept += messageTokens(rest[i]);
  }
  while (i > 0 && rest[i].role === "toolResult") i--;
  return i;
}

/**
 * What an assistant message says: its text, without reasoning a model let slip into it. A
 * reasoning model (Qwen, DeepSeek) thinks between `<think>` and `</think>`; a provider or proxy
 * normally hands that back as thinking, but when its chat template opens `<think>` itself and the
 * proxy misses it, the text starts with the reasoning and only `</think>` shows. So the text up to
 * the first `</think>` is dropped when nothing before it but reasoning could be: the text starts
 * with `<think>`, or has no `<think>` before that `</think>`.
 */
export function textOf(message) {
  const t = (message.content ?? [])
    .filter((c) => c.type === "text")
    .map((c) => c.text)
    .join("");
  const end = t.indexOf("</think>");
  if (end < 0) return t;
  const open = t.indexOf("<think>");
  if (open >= 0 && open < end && t.slice(0, open).trim()) return t;
  return t.slice(end + "</think>".length).replace(/^\s+/, "");
}

function text(content) {
  if (typeof content === "string") return content;
  return (content ?? [])
    .map((c) => (c.type === "text" ? c.text : c.type === "image" ? "[image]" : ""))
    .filter(Boolean)
    .join("\n");
}

/**
 * The transcript as text to be summarized, a line a part as pi writes it, so the model reads it
 * as a record and does not go on with it; thinking is left out and each tool's result cut to
 * `RESULT_CHARS`. One string a message.
 */
export function serialize(messages) {
  return messages.flatMap((m) => {
    if (m.role === "user" && m.janus === "notice") return [`[Janus notice]: ${text(m.content)}`];
    if (m.role === "user") return [`[User]: ${text(m.content)}`];
    if (m.role === "toolResult") {
      const t = text(m.content);
      const cut = t.length > RESULT_CHARS ? `${t.slice(0, RESULT_CHARS)}\n[... ${t.length - RESULT_CHARS} more characters]` : t;
      return [`[Tool result]: ${cut}`];
    }
    if (m.role === "assistant") {
      const parts = [];
      const said = textOf(m);
      if (said.trim()) parts.push(`[Assistant]: ${said}`);
      const calls = (m.content ?? []).filter((c) => c.type === "toolCall");
      if (calls.length) parts.push(`[Assistant tool calls]: ${calls.map((c) => `${c.name}(${JSON.stringify(c.arguments ?? {})})`).join("; ")}`);
      return parts.length ? [parts.join("\n")] : [];
    }
    return [];
  });
}

/**
 * `parts` in order, joined into pieces of at most `budget` tokens each; a part larger than that
 * is cut into pieces of its own.
 */
export function chunks(parts, budget) {
  const out = [];
  let at = "";
  let n = 0;
  const flush = () => {
    if (at) out.push(at);
    at = "";
    n = 0;
  };
  for (const part of parts) {
    const t = tokensOf(part);
    if (t > budget) {
      flush();
      // At most one token a character, so `budget` characters never take more than `budget`.
      for (let i = 0; i < part.length; i += budget) out.push(part.slice(i, i + budget));
      continue;
    }
    if (n + t > budget) flush();
    at = at ? `${at}\n\n${part}` : part;
    n += t;
  }
  flush();
  return out;
}

/**
 * Fold the older part of `messages` (as the agent holds them: system messages first, maybe a
 * summary, then the transcript) into a summary, keeping the newest `keep` tokens word for word.
 * `summarize(previous, text)` asks the model for the summary of `text` merged into `previous`
 * (null for none) and fails when it cannot; the older part goes to it oldest first, in pieces of
 * at most `budget` tokens. What comes back: the new `messages` (system messages, the summary,
 * the kept part), the `summary`, and `through`, the `janusId` of the newest message of the
 * conversation (as Janus keeps it) that went into the summary, null when none did. Null when nothing could be
 * folded. What Janus wrote of now stays, however old the part it stands in.
 */
export async function compact({ messages, keep, budget, intro, summarize }) {
  let head = 0;
  while (head < messages.length && messages[head].role === "system") head++;
  const system = messages.slice(0, head);
  let rest = messages.slice(head);
  let summary = null;
  if (isSummary(rest[0])) {
    summary = rest[0].summary;
    rest = rest.slice(1);
  }
  const cut = cutPoint(rest, keep);
  if (cut === 0) return null;
  const older = rest.slice(0, cut).filter((m) => !isNow(m));
  const now = rest.slice(0, cut).filter(isNow);
  if (!older.length) return null;
  for (const piece of chunks(serialize(older), budget)) {
    summary = await summarize(summary, piece);
  }
  if (!summary) return null;
  const through = older.filter((m) => m.janusId).at(-1)?.janusId ?? null;
  return { messages: [...system, summaryMessage(summary, intro), ...now, ...rest.slice(cut)], summary, through };
}
