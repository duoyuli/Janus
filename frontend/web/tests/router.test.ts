// The page's path is the page: each path the pages link to, and nothing more.

import assert from "node:assert/strict";
import { test } from "node:test";

// The router reads the page's path and follows back and forward when it loads.
Object.assign(globalThis, { location: { pathname: "/" }, addEventListener: () => {} });
const { match } = await import("../src/lib/router.ts");

test("each page has its path", () => {
  assert.deepEqual(match("/"), { page: "inbox" });
  assert.deepEqual(match(""), { page: "inbox" });
  assert.deepEqual(match("/runs"), { page: "runs" });
  assert.deepEqual(match("/runs/"), { page: "runs" });
  assert.deepEqual(match("/runs/new"), { page: "newRun" });
  assert.deepEqual(match("/runs/r1"), { page: "run", id: "r1", owner: "run" });
  // A chat or a Loop is a Solo: its page is under its own prefix, read from `/api/solos/{id}`.
  assert.deepEqual(match("/solos/c1"), { page: "run", id: "c1", owner: "solo" });
  assert.deepEqual(match("/pair/ABC-123"), { page: "pair", code: "ABC-123" });
});

test("a run's id and a pairing code are read decoded", () => {
  assert.deepEqual(match("/runs/a%20b%2Fc"), { page: "run", id: "a b/c", owner: "run" });
});

test("any other path is missing", () => {
  for (const path of ["/tasks", "/pair", "/new", "/runs/new/x", "/runs/r1/more", "/settings"]) {
    assert.deepEqual(match(path), { page: "missing" }, path);
  }
});
