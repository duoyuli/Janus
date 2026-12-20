// The shared translations: keys are made and filled as Foundation does, and every interface text
// the web client writes has its English in the Mac app's table.

import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { fill, keyOf, parseStrings } from "../src/lib/strings.ts";

const STRINGS = fileURLToPath(new URL("../../macos/Sources/JanusBase/en.lproj/Localizable.strings", import.meta.url));
const SRC = fileURLToPath(new URL("../src", import.meta.url));
const english = parseStrings(readFileSync(STRINGS, "utf8"));

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? sources(p) : /\.tsx?$/.test(n) ? [p] : [];
  });
}

test("the strings file parses whole, escapes and all", () => {
  const lines = readFileSync(STRINGS, "utf8").split("\n").filter((l) => /^"(?:[^"\\]|\\.)*" = /.test(l));
  assert.equal(Object.keys(english).length, new Set(lines.map((l) => l.slice(0, l.indexOf('" = ')))).size);
  assert.equal(english["刚刚"], "Just now");
  assert.deepEqual(parseStrings('/* c */\n"a \\"b\\"" = "x\\ny"; // d\n"k" = "v";'), { 'a "b"': "x\ny", k: "v" });
});

test("keys and values are made as Swift and Foundation make them", () => {
  assert.equal(keyOf(["", " 秒前"], [5]), "%lld 秒前");
  assert.equal(keyOf(["和 ", " 的新对话"], ["Ada"]), "和 %@ 的新对话");
  assert.equal(keyOf(["上下文 ", "%"], [80]), "上下文 %lld%%");
  assert.equal(fill("%lld min ago", [5]), "5 min ago");
  assert.equal(fill("%2$@ before %1$@", ["a", "b"]), "b before a");
  assert.equal(fill("75% done", []), "75% done");
});

test("every t`…` in the web client has its English", () => {
  const missing: string[] = [];
  for (const file of sources(SRC)) {
    for (const m of readFileSync(file, "utf8").matchAll(/(?<![\w$.])t`((?:[^`\\]|\\.)*)`/g)) {
      const parts = m[1]!.split(/\$\{[^}]*\}/);
      // A hole's value decides `%lld` or `%@`: either may be the key.
      const keys = [keyOf(parts, parts.slice(1).map(() => 1)), keyOf(parts, parts.slice(1).map(() => "x"))];
      if (!keys.some((k) => k in english)) missing.push(keys[0]!);
    }
  }
  assert.deepEqual(missing, []);
});

test("only randomId touches what a page served over plain HTTP lacks", () => {
  const secureOnly = /crypto\.randomUUID|crypto\.subtle|navigator\.clipboard|navigator\.serviceWorker|Notification\./;
  const found = sources(SRC).filter((p) => secureOnly.test(readFileSync(p, "utf8")));
  assert.deepEqual(found, []);
});
