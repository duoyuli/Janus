// Tests of the Pi launcher (janus-pi.mjs), run by `node --test` from the Rust tests
// (`the_pi_launcher_passes_its_tests` in janus-assets), with a stand-in for Pi.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { test } from "node:test";
import { registerGateway } from "./janus-pi-gateway.mjs";
import { reporter } from "./janus-pi-report.mjs";

test("what Pi writes reaches a reader that splits at U+2028 and U+2029 whole, as pi-acp's does", async (t) => {
  const dir = mkdtempSync(join(tmpdir(), "janus-pi-"));
  t.after(() => rmSync(dir, { recursive: true }));
  for (const f of ["janus-pi.mjs", "janus-pi-report.mjs"]) copyFileSync(new URL(f, import.meta.url), join(dir, f));
  const pi = join(dir, "node_modules/@earendil-works/pi-coding-agent/dist/bundle");
  mkdirSync(pi, { recursive: true });
  writeFileSync(join(dir, "package.json"), '{"type":"module"}');
  const said = [{ text: "一\u2028二\u2029三🙂" }, { text: 'a \\u2028 "typed" one' }];
  writeFileSync(join(pi, "cli.js"), `for (const m of ${JSON.stringify(said)}) await new Promise((r) => process.stdout.write(JSON.stringify(m) + "\\n", r));`);
  const got = [];
  for await (const line of createInterface({ input: spawn(process.execPath, [join(dir, "janus-pi.mjs")]).stdout })) got.push(JSON.parse(line));
  assert.deepEqual(got, said);
});

/** What the reporter makes of these events, each written as a line. */
const reported = (events) => {
  const report = reporter();
  return events.flatMap((e) => report(`${JSON.stringify(e)}\n`).split("\n").filter(Boolean).map((l) => JSON.parse(l)));
};
const ended = (stopReason, errorMessage) => ({ type: "agent_end", messages: [{ role: "user" }, { role: "assistant", stopReason, ...(errorMessage && { errorMessage }) }] });
const settled = { type: "agent_settled", aborted: false };
const notices = (events) => reported(events).filter((e) => e.method === "notify").map((e) => [e.notifyType, JSON.parse(e.message.slice("janus:".length))]);

test("a request that failed is told before the turn settles", () => {
  const out = reported([ended("error", "401: no"), settled]);
  assert.deepEqual(out.map((e) => e.type), ["agent_end", "extension_ui_request", "agent_settled"]);
  assert.deepEqual(notices([ended("error", "401: no"), settled]), [["error", { failed: "401: no" }]]);
  assert.deepEqual(notices([ended("error"), settled]), [["error", { failed: "error" }]]);
});

test("Pi's retries are notices, and only the last failure ends the turn", () => {
  const retry = { type: "auto_retry_start", attempt: 1, maxAttempts: 3, delayMs: 2000, errorMessage: "503: busy" };
  const over = { type: "auto_retry_end", success: true };
  const first = ["warning", { retrying: { step: "1/3", reason: "503: busy" } }];
  assert.deepEqual(notices([ended("error", "503: busy"), retry, over, ended("stop"), settled]), [first]);
  assert.deepEqual(notices([ended("error", "503: busy"), retry, over, ended("error", "500: boom"), settled]), [first, ["error", { failed: "500: boom" }]]);
  assert.ok(!reported([retry, over]).some((e) => e.type.startsWith("auto_retry")));
});

test("a turn that answered, one stopped by the person and other lines say nothing more", () => {
  const said = { type: "message_update", text: 'the "type":"agent_settled" in a reply' };
  assert.deepEqual(reported([said, ended("stop"), settled]), [said, ended("stop"), settled]);
  assert.deepEqual(notices([ended("error", "terminated"), { ...settled, aborted: true }, settled]), []);
  assert.equal(reporter()("not JSON"), "not JSON");
});

test("a list that cannot be read leaves the default model, and none without a default", async (t) => {
  t.mock.method(console, "error", () => {});
  t.mock.method(globalThis, "fetch", async () => new Response("no", { status: 401 }));
  const registered = async (model) => {
    const got = [];
    await registerGateway({ registerProvider: (_, p) => got.push(...p.models.map((m) => m.id)), on() {} }, { api: "openai-completions", baseUrl: "http://127.0.0.1:9/v1", apiKey: "k", model });
    return got;
  };
  assert.deepEqual(await registered("m"), ["m"]);
  assert.deepEqual(await registered(""), []);
});
