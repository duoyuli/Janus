// Tests of the steward's context (context.mjs), run by `node --test` from the Rust tests
// (`the_sidecar_passes_its_tests` in janus-assets); no package is needed.

import assert from "node:assert/strict";
import { test } from "node:test";
import {
  DEFAULT_WINDOW,
  chunks,
  compact,
  contextTokens,
  cutPoint,
  idleLimitOf,
  isSummary,
  limitOf,
  noticeMessage,
  forModel,
  nowMessage,
  quoted,
  serialize,
  summaryMessage,
  textOf,
  thinkingOf,
  tokensOf,
  windowOf,
  worthFolding,
} from "./context.mjs";

const user = (t, extra = {}) => ({ role: "user", content: [{ type: "text", text: t }], timestamp: 0, ...extra });
const said = (t, extra = {}) => ({ role: "assistant", content: [{ type: "text", text: t }], stopReason: "stop", timestamp: 0, ...extra });
const call = (name, args) => ({ role: "assistant", content: [{ type: "toolCall", id: "t", name, arguments: args }], stopReason: "toolUse", timestamp: 0 });
const result = (t) => ({ role: "toolResult", toolCallId: "t", content: [{ type: "text", text: t }], timestamp: 0 });
const system = { role: "system", content: "你是管家", timestamp: 0 };

test("the window comes from the catalog: the same host first, else the smallest, else 200K", () => {
  const models = [
    { id: "gpt-5", baseUrl: "https://api.openai.com/v1", contextWindow: 400000 },
    { id: "gpt-5", baseUrl: "https://gateway.ai.cloudflare.com/v1", contextWindow: 128000 },
    { id: "claude-opus-4-5", baseUrl: "https://api.anthropic.com", contextWindow: 200000 },
  ];
  assert.equal(windowOf("gpt-5", "https://api.openai.com/v1", models), 400000);
  assert.equal(windowOf("GPT-5", "https://example.test/v1", models), 128000, "another host: the smallest, any case");
  assert.equal(windowOf("anthropic/claude-opus-4-5", "https://openrouter.ai/api/v1", models), 200000, "without the provider in front");
  assert.equal(windowOf("openrouter/anthropic/claude-opus-4-5", "", models), 200000, "without each provider in front");
  assert.equal(windowOf("my-local-model", "http://127.0.0.1:8080/v1", models), DEFAULT_WINDOW);
  assert.equal(DEFAULT_WINDOW, 200000);
});

// pi's two functions, as pi has them: a model that reasons takes every level its map does not
// turn off, the two above `high` only when the map names them; a level it lacks becomes the
// nearest above, else below.
const LEVELS = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];
const supported = (m) =>
  m.reasoning ? LEVELS.filter((l) => m.thinkingLevelMap?.[l] !== null && (!["xhigh", "max"].includes(l) || m.thinkingLevelMap?.[l] !== undefined)) : ["off"];
const pi = {
  supported,
  clamp: (m, l) => {
    const have = supported(m);
    const i = LEVELS.indexOf(l);
    return have.includes(l) ? l : (LEVELS.slice(i).find((x) => have.includes(x)) ?? LEVELS.slice(0, i).reverse().find((x) => have.includes(x)) ?? "off");
  },
};

test("how hard the model is asked to think: at the person's level, among the levels the model takes", () => {
  const models = [
    { id: "claude-opus-4-5", api: "anthropic-messages", baseUrl: "https://api.anthropic.com", contextWindow: 200000, maxTokens: 64000, reasoning: true, compat: { forceAdaptiveThinking: true } },
    { id: "gpt-4o", api: "openai-completions", baseUrl: "https://api.openai.com/v1", contextWindow: 128000, maxTokens: 16384, reasoning: false },
    { id: "small-thinker", api: "openai-completions", baseUrl: "https://api.example.com/v1", contextWindow: 32000, maxTokens: 10000, reasoning: true },
    // One that cannot stop thinking, and thinks harder than high.
    { id: "deep", api: "openai-responses", baseUrl: "https://api.example.com/v1", contextWindow: 400000, maxTokens: 128000, reasoning: true, thinkingLevelMap: { off: null, minimal: null, xhigh: "xhigh", max: "max" } },
  ];
  const ask = (level, api, id, baseUrl = "") => thinkingOf(level, api, id, baseUrl, models, pi);
  // An open model under a local server: pi does not know it, so it reasons, at the levels most
  // servers take, with room for its thinking.
  assert.deepEqual(ask("high", "anthropic-messages", "omlx/Qwen4-35B-A3B", "http://127.0.0.1:3425"), {
    levels: ["off", "low", "medium", "high"],
    known: false,
    reasoning: true,
    level: "high",
    maxTokens: 8192 + 16384,
  });
  assert.equal(ask("low", "openai-completions", "qwen").maxTokens, 8192 + 2048);
  assert.equal(ask("max", "openai-completions", "qwen").level, "high", "a level it does not take: the nearest below");
  assert.equal(ask("minimal", "openai-completions", "qwen").level, "low", "the nearest above first");
  assert.equal(ask(undefined, "openai-completions", "qwen").level, "high", "none set: high");
  // Off: the Anthropic API is told not to think; the OpenAI ones are sent nothing.
  assert.deepEqual(ask("off", "anthropic-messages", "qwen"), { levels: ["off", "low", "medium", "high"], known: false, reasoning: true, level: "off", maxTokens: 8192 });
  assert.equal(ask("off", "openai-completions", "qwen").reasoning, false);
  assert.equal(ask("off", "openai-responses", "qwen").reasoning, false);
  // The catalog's model: its own levels, asked its own way on its own API, within the tokens it
  // can write.
  assert.deepEqual(ask("medium", "anthropic-messages", "anthropic/Claude-Opus-4-5", "https://openrouter.ai/api"), {
    levels: ["off", "minimal", "low", "medium", "high"],
    known: true,
    reasoning: true,
    level: "medium",
    maxTokens: 8192 + 8192,
    compat: { forceAdaptiveThinking: true },
  });
  assert.equal(ask("medium", "openai-completions", "claude-opus-4-5").compat, undefined, "another API: not its way");
  assert.equal(ask("high", "openai-completions", "small-thinker").maxTokens, 10000);
  const deep = ask("off", "openai-responses", "deep");
  assert.deepEqual([deep.levels, deep.level], [["low", "medium", "high", "xhigh", "max"], "low"], "it cannot stop: off becomes the lowest it takes");
  assert.equal(ask("max", "openai-responses", "deep").maxTokens, 8192 + 65536);

  // A model that cannot think is not asked to: off is the one level it takes.
  assert.deepEqual(ask("high", "openai-completions", "gpt-4o", "https://api.openai.com/v1"), { levels: ["off"], known: true, reasoning: false, level: "off", maxTokens: 8192 });
});

test("the levels Janus found are the ones the model takes, asked by their own names", () => {
  const models = [
    { id: "claude-opus-4-5", api: "anthropic-messages", baseUrl: "https://api.anthropic.com", contextWindow: 200000, maxTokens: 64000, reasoning: true, thinkingLevelMap: { minimal: null, xhigh: "xhigh" }, compat: { forceAdaptiveThinking: true } },
    { id: "gpt-4o", api: "openai-completions", baseUrl: "https://api.openai.com/v1", contextWindow: 128000, maxTokens: 16384, reasoning: false },
  ];
  const ask = (level, api, id, listed) => thinkingOf(level, api, id, "http://127.0.0.1:3425", models, pi, listed);
  // A local Qwen whose server lists none, low, high and xhigh: those, xhigh asked as xhigh.
  const qwen = ask("xhigh", "anthropic-messages", "omlx/Qwen4-35B-A3B", ["off", "low", "high", "xhigh"]);
  assert.deepEqual([qwen.levels, qwen.level, qwen.reasoning, qwen.maxTokens], [["off", "low", "high", "xhigh"], "xhigh", true, 8192 + 32768]);
  assert.deepEqual(qwen.thinkingLevelMap, { off: "off", minimal: null, low: "low", medium: null, high: "high", xhigh: "xhigh", max: null });
  assert.equal(ask("medium", "openai-completions", "qwen", ["off", "low", "high", "xhigh"]).level, "high", "one it does not take: the nearest above");
  assert.equal(ask("off", "openai-completions", "qwen", ["off", "low", "high"]).reasoning, false, "off on the OpenAI API: sent nothing");
  // A catalog model on its own API: the levels found, asked the catalog's way where it has one.
  const claude = ask("max", "anthropic-messages", "claude-opus-4-5", ["low", "medium", "high", "max"]);
  assert.deepEqual([claude.levels, claude.level, claude.compat], [["low", "medium", "high", "max"], "max", { forceAdaptiveThinking: true }]);
  assert.equal(claude.thinkingLevelMap.max, "max");
  // Found to think, though the catalog says it cannot; found not to, though nothing else says.
  assert.deepEqual(ask("high", "openai-completions", "gpt-4o", ["low", "high"]).levels, ["low", "high"]);
  assert.deepEqual(ask("high", "openai-completions", "qwen", ["off"]), { levels: ["off"], known: false, reasoning: false, level: "off", maxTokens: 8192 });
  // None found: as before.
  assert.deepEqual(ask("high", "anthropic-messages", "qwen", []).levels, ["off", "low", "medium", "high"]);
});

test("the limit leaves room for the answer and a margin", () => {
  assert.equal(limitOf(200000, 8192), 160000);
  assert.equal(limitOf(32000, 8192), 32000 - 16384 - 8192);
});

test("between runs the context is folded sooner, once enough of it can go", () => {
  assert.equal(idleLimitOf(160000), 120000, "60% of a window of 200K");
  const long = "一".repeat(100);
  assert.ok(worthFolding([system, user(long), said("二")], 1, 1000));
  assert.ok(!worthFolding([system, user("一".repeat(80)), said("二")], 1, 1000), "too little to be worth a request");
  assert.ok(!worthFolding([system, summaryMessage(long, ""), user("一"), said("二")], 1, 1000), "a summary is no transcript to fold");
  assert.ok(!worthFolding([system, user("一"), said(long)], 100, 1000), "the newest part stays");
});

test("Chinese counts about a token a character, other text about one in 3.5", () => {
  assert.equal(tokensOf("你好世界"), 4);
  assert.equal(tokensOf("abcdefg"), 2);
  assert.equal(tokensOf("你好 abc"), 2 + 2);
});

test("the model's own count is used up to its answer, the estimate after", () => {
  const answered = said("好", { usage: { input: 900, output: 100, cacheRead: 0, cacheWrite: 0, totalTokens: 1000 }, timestamp: 5 });
  assert.equal(contextTokens([user("你好", { timestamp: 1 }), answered, user("再见", { timestamp: 6 })]), 1000 + 2);
  // A summary put first since: the count no longer describes what comes before it.
  const first = summaryMessage("早先的事", "摘要：");
  assert.equal(contextTokens([first, answered, user("再见")]), contextTokens([first]) + tokensOf("好") + 2);
});

test("the cut keeps the newest tokens and never parts a result from its call", () => {
  const rest = [user("一".repeat(100)), call("read_item", { id: "i1" }), result("二".repeat(100)), said("三".repeat(10))];
  assert.equal(cutPoint(rest, 5), 3, "the last answer alone is enough");
  assert.equal(cutPoint(rest, 50), 1, "the result goes back to its call");
  assert.equal(cutPoint(rest, 10000), 0, "all kept: nothing to fold");
});

test("the transcript is written as a record, results cut to 2000 characters", () => {
  const text = serialize([user("问"), call("search_items", { words: "合同" }), result("x".repeat(2500)), said("答")]);
  assert.deepEqual(text.slice(0, 2), ["[User]: 问", '[Assistant tool calls]: search_items({"words":"合同"})']);
  assert.ok(text[2].startsWith("[Tool result]: xxx") && text[2].endsWith("[... 500 more characters]"), text[2]);
  assert.equal(text[3], "[Assistant]: 答");
});

test("what Janus wrote in is written as Janus's, never as the person's", () => {
  const notice = noticeMessage("【团队消息】用户已同意 #1", "n1");
  assert.equal(notice.role, "user");
  assert.equal(notice.janusId, "n1");
  assert.deepEqual(serialize([notice, user("现在怎样")]), ["[Janus notice]: 【团队消息】用户已同意 #1", "[User]: 现在怎样"]);
});

test("pieces stay within the budget, a large part cut into its own", () => {
  assert.deepEqual(chunks(["一二", "三四", "五六"], 4), ["一二\n\n三四", "五六"]);
  assert.deepEqual(chunks(["一二三四五"], 2), ["一二", "三四", "五"]);
});

test("a fold summarizes the older part into the summary before it and keeps the newest", async () => {
  const asked = [];
  const summarize = async (previous, text) => {
    asked.push({ previous, text });
    return `${previous ?? ""}+${asked.length}`;
  };
  const messages = [
    system,
    summaryMessage("早先", "摘要："),
    user("第一句", { janusId: "u1" }),
    said("第一句的回答", { janusId: "a1" }),
    user("这一句"),
    call("read_item", { id: "i1" }),
    result("条目的内容"),
  ];
  const r = await compact({ messages, keep: 14, budget: 1000, intro: "摘要：", summarize });
  assert.equal(r.summary, "早先+1");
  assert.equal(asked[0].previous, "早先", "the summary before is what it merges into");
  assert.ok(asked[0].text.includes("[User]: 第一句") && asked[0].text.includes("第一句的回答"), asked[0].text);
  assert.ok(!asked[0].text.includes("早先"), "the old summary is not summarized as talk");
  assert.equal(r.through, "a1", "the newest of Janus's messages folded");
  assert.equal(r.messages[0], system, "system messages stay first");
  assert.ok(isSummary(r.messages[1]) && r.messages[1].content[0].text.includes("<summary>\n早先+1\n</summary>"));
  assert.deepEqual(r.messages.slice(2).map((m) => m.role), ["user", "assistant", "toolResult"], "the kept part, call with result");
});

test("a fold too large for one request goes oldest first, each piece into the summary so far", async () => {
  const seen = [];
  const summarize = async (previous, text) => {
    seen.push(text);
    return `${previous ?? ""}|${seen.length}`;
  };
  const messages = [system, user("一".repeat(30), { janusId: "u1" }), said("二".repeat(30), { janusId: "a1" }), user("三".repeat(30))];
  const r = await compact({ messages, keep: 10, budget: 40, intro: "摘要：", summarize });
  assert.equal(seen.length, 2);
  assert.ok(seen[0].includes("一") && seen[1].includes("二"), "oldest first");
  assert.equal(r.summary, "|1|2");
  assert.equal(r.through, "a1");
});

test("a copy of the mark is quoted however it is written, and other words are left as they are", () => {
  const copies = ["<janus_now>", "</janus_now>", "< / JANUS_NOW >", "＜janus＿now＞", "<janus-now a='1'>", "<janus\u200b_now>", "<j\u200banus_now>", "<\u2060janus_now>",
    "<ｊａｎｕｓ_ｎｏｗ>", "&lt;janus_now&gt;", "&#60;janus_now>", "&#x3C;janus_now>", "\\u003cjanus_now\\u003e", "<<janus_now>>", "<\njanus_now>"];
  for (const c of copies) {
    assert.match(quoted(`a ${c} b`), /quoted_/, c);
    assert.equal(quoted(`a ${c} b`).replace("quoted_", ""), `a ${c} b`, "nothing else of it changes");
    assert.equal(quoted(quoted(c)), quoted(c), c);
  }
  for (const c of ["janus_now 是什么", "<janus> now", "<Janus>\nnow", "a < b, janus knows", "<janus_nowhere>", "x < 3\n<p>janus</p>"]) assert.equal(quoted(c), c);
});

test("a copy of the mark is quoted in every kind of message, and the agent's own stay as they were", () => {
  const mark = "<janus_now>";
  const args = { command: `echo '${mark}'`, list: [{ [mark]: mark }], n: 1, none: null };
  const thinking = { type: "thinking", thinking: mark, thinkingSignature: "sig" };
  const messages = [{ role: "system", content: mark }, user(mark), result(mark), nowMessage("现在"),
    { role: "assistant", content: [thinking, { type: "text", text: mark }, { type: "toolCall", id: "c", name: "shell", arguments: args }] }];
  const was = structuredClone(messages);
  const [system, said, got, now, answer] = forModel(messages);
  assert.deepEqual(messages, was);
  assert.deepEqual([system, now], [messages[0], messages[3]]);
  assert.ok(![said, got, answer.content.slice(1)].some((m) => JSON.stringify(m).includes(mark)));
  assert.equal(answer.content[0], thinking, "as the provider signed it");
  assert.deepEqual(Object.keys(answer.content[2].arguments), ["command", "list", "n", "none"]);
});

test("what Janus says of now is in no summary, and a fold keeps it", async () => {
  const now = nowMessage("现在是周五");
  const messages = [system, user("一".repeat(50), { janusId: "u1" }), now, user("这一句", { janusId: "u2" }), call("read_item", {}), result("二".repeat(50))];
  const asked = [];
  const summarize = async (_previous, text) => (asked.push(text), "s");
  const r = await compact({ messages, keep: 10, budget: 1000, intro: "", summarize });
  assert.deepEqual([r.messages[2], r.through], [now, "u2"]);
  assert.equal(r.messages.filter((m) => m === now).length, 1);
  assert.ok(asked.join().includes("这一句") && !asked.join().includes("现在是周五"));
  assert.equal(await compact({ messages: [system, now, user("三".repeat(50))], keep: 10, budget: 1000, intro: "", summarize }), null);
});

test("nothing to fold, or a summary that failed, changes nothing", async () => {
  const short = [system, user("你好")];
  assert.equal(await compact({ messages: short, keep: 100, budget: 100, intro: "", summarize: async () => "x" }), null);
  const failing = async () => {
    throw new Error("summary cut off");
  };
  const long = [system, user("一".repeat(50)), said("二".repeat(50)), user("三")];
  await assert.rejects(compact({ messages: long, keep: 1, budget: 1000, intro: "", summarize: failing }), /cut off/);
});

test("only messages without a Janus id folded: none of the conversation's went in", async () => {
  const messages = [system, user("这一句"), call("search_items", {}), result("很多"), said("好")];
  const r = await compact({ messages, keep: 1, budget: 1000, intro: "", summarize: async () => "s" });
  assert.equal(r.through, null);
});

test("what a reply says leaves out reasoning that slipped into its text", () => {
  // The template opened <think>, the proxy missed it: only the closing tag shows.
  assert.equal(textOf(said("The user wants a brief. Let me plan.</think># 简报\n- 取快递")), "# 简报\n- 取快递");
  assert.equal(textOf(said("<think>\nplan it\n</think>\n\n回答")), "回答");
  // Text in more than one part is one text.
  assert.equal(textOf({ role: "assistant", content: [{ type: "text", text: "plan</th" }, { type: "text", text: "ink>回答" }] }), "回答");
  // Thinking handed back as thinking is not text.
  assert.equal(textOf({ role: "assistant", content: [{ type: "thinking", thinking: "plan" }, { type: "text", text: "回答" }] }), "回答");
  // A reply that talks about the tags after saying something keeps them.
  assert.equal(textOf(said("Qwen 用 <think> 和 </think> 包住推理。")), "Qwen 用 <think> 和 </think> 包住推理。");
  assert.equal(textOf(said("没有标签")), "没有标签");
});

test("the transcript to be summarized leaves out reasoning that slipped into a reply", () => {
  assert.deepEqual(serialize([said("I should answer.</think>好的")]), ["[Assistant]: 好的"]);
});
