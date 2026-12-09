// A refused request reads as the service words it (`{"error": Problem, "message": …}`,
// docs/interfaces/20261031-http_api.md#errors): what happened, then what to do, on one line.

import assert from "node:assert/strict";
import { test } from "node:test";
import { refusal } from "../src/lib/api.ts";

test("the service's problem is shown as its one line", () => {
  const body = JSON.stringify({ message: "任务不存在：它可能刚被删掉了。", error: { title: "任务不存在", fix: "它可能刚被删掉了。" } });
  assert.equal(refusal(body, 404), "任务不存在：它可能刚被删掉了。");
});

test("a body that is not the service's is kept as it is", () => {
  assert.equal(refusal("Bad Gateway\n", 502), "Bad Gateway");
  assert.equal(refusal("", 503), "503");
});
