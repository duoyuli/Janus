// Markdown from someone else cannot run as the page that shows it: what `marked.js` is built with
// (`added/marked.js`) holds, and what an article is written with still comes out.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { createContext, runInContext } from "node:vm";
import { gunzipSync } from "node:zlib";

const page = createContext({});
runInContext(gunzipSync(readFileSync(new URL("marked.js.gz", import.meta.url))).toString(), page);
const html = (md) => page.marked.parse(md);

test("raw HTML is text, a few bare tags aside", () => {
  assert.match(html('<img src=x onerror="alert(1)">'), /&lt;img/);
  assert.doesNotMatch(html("<script>alert(1)</script>"), /<script/i);
  assert.doesNotMatch(html("a <b onclick=alert(1)>b</b>"), /<b on/);
  assert.match(html("H<sub>2</sub>O"), /H<sub>2<\/sub>O/);
});

test("a link that could be a script is dropped", () => {
  for (const to of ["javascript:alert(1)", "java&#115;cript:alert(1)", "javascript&colon;alert(1)", "data:text/html,x"]) {
    assert.doesNotMatch(html(`[a](${to})`), /href/, to);
    assert.doesNotMatch(html(`![a](${to})`), /<img/, to);
  }
  assert.match(html("[a](https://example.com)"), /href="https:\/\/example.com"/);
});

test("an image's words cannot close its attribute", () => {
  assert.doesNotMatch(html('![x" onload="alert(1)](a.png)'), /" onload/);
});

test("a renderer the page makes is guarded too", () => {
  const made = runInContext("marked.parse('<img src=x onerror=alert(1)>', { renderer: new marked.Renderer() })", page);
  assert.match(made, /&lt;img/);
});
