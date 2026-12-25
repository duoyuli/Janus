// Tests of the lines between Janus and the sidecar: the real script (sidecar.mjs) in a process of
// its own, spoken to as Janus does, with the pi SDK's packages stood in for (pi.stand-in.mjs), so
// nothing is installed. Run with context.test.mjs.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { test } from "node:test";

const at = (name) => new URL(name, import.meta.url);
const HOOK = `import { registerHooks } from "node:module";
registerHooks({ resolve: (name, context, next) =>
  name.startsWith("@earendil-works/") ? { url: ${JSON.stringify(at("pi.stand-in.mjs").href)}, shortCircuit: true } : next(name, context) });`;

// What JSON leaves unescaped and some readers take for the end of a line, and characters of two,
// three and four bytes.
const ODD = "一\u2028二\u2029三\u0085é\r\n四🙂";

// A sidecar: `lines` are what it wrote so far, `next()` waits for one more, `ended` for its exit.
function sidecar(t) {
  const p = spawn(process.execPath, ["--import", `data:text/javascript,${encodeURIComponent(HOOK)}`, at("sidecar.mjs").pathname]);
  t.after(() => p.kill("SIGKILL"));
  const out = { p, err: "", ended: once(p, "close") };
  p.stderr.on("data", (d) => (out.err += d));
  const lines = [];
  let more = () => {};
  let rest = "";
  p.stdout.setEncoding("utf8").on("data", (d) => {
    const parts = (rest + d).split("\n");
    rest = parts.pop();
    lines.push(...parts);
    more();
  });
  out.next = async () => {
    while (!lines.length) await new Promise((r) => (more = r));
    return JSON.parse(lines.shift());
  };
  out.send = (obj) => p.stdin.write(`${JSON.stringify(obj)}\n`);
  return out;
}

const START = { type: "start", api: "openai", baseUrl: "http://127.0.0.1:9/v1", model: "m", key: "k", thinking: "off" };
const TOOL = { name: "read_item", description: "", parameters: {} };
const LIMIT = { timeout: 20_000 };

// One run of the conversation, each tool call answered with `result`: what the model was sent.
async function run(s, prompt, result = "") {
  s.send({ type: "prompt", system: "s", tools: [TOOL], before: [], ...prompt });
  for (let sent; ; ) {
    const line = await s.next();
    if (line.type === "tool") s.send({ type: "result", id: line.id, text: result, error: false });
    else if (line.type === "reply") {
      sent = JSON.parse(line.text);
      s.send({ type: "result", id: line.id, text: "a1", error: false });
    } else {
      assert.deepEqual(line, { type: "done" });
      return sent;
    }
  }
}

test("a line ends at \\n alone: any text reaches the model as it was, wherever it stands", LIMIT, async (t) => {
  const s = sidecar(t);
  s.send({ ...START, conversation: true, summary: null });
  const before = [
    { id: "u0", role: "user", text: `before ${ODD}` },
    { id: "a0", role: "assistant", text: `said ${ODD}` },
  ];
  const sent = await run(s, { system: `system ${ODD}`, before, messages: [{ id: "u1", text: `call read_item ${ODD}` }] }, `result ${ODD}`);
  assert.deepEqual(sent, [
    ["system", `system ${ODD}`],
    ["user", `before ${ODD}`],
    ["assistant", `said ${ODD}`],
    ["user", `call read_item ${ODD}`],
    ["toolResult", `result ${ODD}`],
  ]);
  const next = await run(s, { messages: [{ id: "u2", text: "next" }] });
  assert.deepEqual(next.at(-1), ["user", "next"], "and the conversation goes on");
});

test("a wake of its own takes any text too", LIMIT, async (t) => {
  const s = sidecar(t);
  s.send({ ...START, system: `system ${ODD}`, prompt: `prompt ${ODD}`, tools: [] });
  const done = await s.next();
  assert.deepEqual(JSON.parse(done.text), [["system", `system ${ODD}`], ["user", `prompt ${ODD}`]]);
});

test("a line that arrives a byte at a time, and two that arrive at once, are read whole", LIMIT, async (t) => {
  const s = sidecar(t);
  const line = (obj) => Buffer.from(`${JSON.stringify(obj)}\n`);
  const prompt = line({ type: "prompt", system: "s", messages: [{ id: "u1", text: ODD }] });
  s.p.stdin.write(Buffer.concat([line({ ...START, conversation: true }), prompt.subarray(0, 1)]));
  for (const byte of prompt.subarray(1)) {
    s.p.stdin.write(Buffer.from([byte]));
    await new Promise((r) => setImmediate(r));
  }
  assert.deepEqual(JSON.parse((await s.next()).text).at(-1), ["user", ODD]);
});

test("half an emoji the model wrote goes out as text Janus can read", LIMIT, async (t) => {
  const s = sidecar(t);
  s.send({ ...START, prompt: "half" });
  assert.ok((await s.next()).text.endsWith("\ufffd"));
});

for (const [what, line] of [
  ["is cut short", '{"type":"prompt","messages":[{"text":"SECRET'],
  ["is not an object", "null"],
  ["is of no kind it knows", '{"type":"SECRET"}'],
]) {
  test(`a line that ${what} ends the run at once, and what it held is said nowhere`, LIMIT, async (t) => {
    const s = sidecar(t);
    s.send({ ...START, conversation: true });
    s.p.stdin.write(`${line}\n`);
    assert.deepEqual(await s.next(), { type: "unreadable" });
    assert.deepEqual(await s.ended, [1, null]);
    assert.match(s.err, /could not make out a line of \d+ bytes/);
    assert.doesNotMatch(s.err, /SECRET/);
  });
}
