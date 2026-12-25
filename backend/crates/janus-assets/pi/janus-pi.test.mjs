// Tests of the Pi launcher (janus-pi.mjs), run by `node --test` from the Rust tests
// (`the_pi_launcher_passes_its_tests` in janus-assets), with a stand-in for Pi.

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { test } from "node:test";

test("what Pi writes reaches a reader that splits at U+2028 and U+2029 whole, as pi-acp's does", async (t) => {
  const dir = mkdtempSync(join(tmpdir(), "janus-pi-"));
  t.after(() => rmSync(dir, { recursive: true }));
  copyFileSync(new URL("janus-pi.mjs", import.meta.url), join(dir, "janus-pi.mjs"));
  const pi = join(dir, "node_modules/@earendil-works/pi-coding-agent/dist/bundle");
  mkdirSync(pi, { recursive: true });
  writeFileSync(join(dir, "package.json"), '{"type":"module"}');
  const said = [{ text: "一\u2028二\u2029三🙂" }, { text: 'a \\u2028 "typed" one' }];
  writeFileSync(join(pi, "cli.js"), `for (const m of ${JSON.stringify(said)}) await new Promise((r) => process.stdout.write(JSON.stringify(m) + "\\n", r));`);
  const got = [];
  for await (const line of createInterface({ input: spawn(process.execPath, [join(dir, "janus-pi.mjs")]).stdout })) got.push(JSON.parse(line));
  assert.deepEqual(got, said);
});
