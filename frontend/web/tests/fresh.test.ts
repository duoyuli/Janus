// What a page shows is read again when the stream says it changed, and only the newest read
// counts (docs/architecture/20261126-web.md#live): every run a batch of notices names is read
// again, not just the last one; when the stream opens again or lags, the page shown is read
// again; an answer that comes late is dropped, and a failed read keeps what was read before.

import assert from "node:assert/strict";
import { beforeEach, mock, test } from "node:test";

/** The stream the page opened, which the tests send notices on. */
let stream: FakeSource | undefined;

class FakeSource {
  readonly listeners = new Map<string, (e: { data: string }) => void>();
  onerror: (() => void) | null = null;
  constructor() {
    stream = this;
  }
  addEventListener(name: string, f: (e: { data: string }) => void) {
    this.listeners.set(name, f);
  }
  close() {}
}

/** Send notice `name` with `data` on the open stream. */
function notice(name: string, data: unknown = {}) {
  stream!.listeners.get(name)!({ data: JSON.stringify(data) });
}

/** The paths the page asked for, without the language. */
const asked: string[] = [];

Object.assign(globalThis, {
  EventSource: FakeSource,
  fetch: async (path: string) => {
    asked.push(path.replace(/[?&]lang=.*$/, ""));
    if (path.startsWith("/api/runs?")) return Response.json({ runs: [{ id: "a" }, { id: "b" }] });
    if (path.startsWith("/api/inbox")) return Response.json({ pending: [], byRun: {} });
    return Response.json({});
  },
});

const { follow, keepFresh, touched } = await import("../src/lib/live.ts");
const { Remote } = await import("../src/lib/remote.ts");

/** Let the reads in flight finish. */
const settle = async () => {
  for (let i = 0; i < 5; i++) await new Promise((done) => setImmediate(done));
};

beforeEach(() => {
  asked.length = 0;
  mock.timers.reset();
  mock.timers.enable({ apis: ["setTimeout"] });
});

/** How many times run `id`'s page read its view. */
const reads = (id: string) => asked.filter((p) => p === `/api/runs/${id}/view`).length;

/** A page showing run `id`, kept current as the run page keeps it. */
function page(id: string) {
  const view = new Remote(() => fetch(`/api/runs/${id}/view`).then((r) => r.json()));
  return keepFresh(view, id);
}

test("a batch that names two runs reads both pages again", async () => {
  follow();
  notice("ready");
  await settle();
  const stop = [page("a"), page("b")];
  await settle();
  assert.deepEqual([reads("a"), reads("b")], [1, 1], "each read once when shown");
  const told: unknown[] = [];
  const quiet = touched.subscribe((t) => told.push(t.runs));
  notice("event", { run: "a" });
  notice("event", { run: "b" });
  mock.timers.tick(300);
  await settle();
  quiet();
  assert.deepEqual(told.slice(1), [new Set(["a", "b"])], "one change naming both, as a page rendering once sees it");
  assert.deepEqual([reads("a"), reads("b")], [2, 2], "the first run of the batch too");
  notice("event", { run: "b" });
  mock.timers.tick(300);
  await settle();
  assert.deepEqual([reads("a"), reads("b")], [2, 3], "a run the batch does not name is left alone");
  stop.forEach((f) => f());
});

test("the stream opening again or lagging reads the page shown again", async () => {
  follow();
  notice("ready");
  const stop = page("a");
  await settle();
  assert.equal(reads("a"), 1);
  stream!.onerror!();
  await settle();
  mock.timers.tick(2000);
  notice("ready");
  await settle();
  assert.equal(reads("a"), 2, "after reconnecting: what changed meanwhile was not told");
  notice("lagged");
  await settle();
  assert.equal(reads("a"), 3, "after notices were missed");
  stop();
  notice("lagged");
  await settle();
  assert.equal(reads("a"), 3, "a page no longer shown is not read");
});

test("only the newest read counts, and a failed one keeps what was read", async () => {
  const answers: { resolve: (v: string) => void; reject: (e: Error) => void }[] = [];
  const r = new Remote<string>(() => new Promise((resolve, reject) => answers.push({ resolve, reject })));
  assert.deepEqual(r.current.value, { state: "loading" });

  const first = r.load();
  const second = r.load();
  answers[1]!.resolve("new");
  await second;
  answers[0]!.resolve("old");
  await first;
  assert.deepEqual(r.current.value, { state: "ready", value: "new" }, "the answer that came late is dropped");

  const third = r.load();
  answers[2]!.reject(new Error("连不上 Janus"));
  await third;
  assert.deepEqual(r.current.value, { state: "ready", value: "new", error: "连不上 Janus" }, "what was read stays, with what went wrong");

  const fourth = r.load();
  answers[3]!.resolve("newer");
  await fourth;
  assert.deepEqual(r.current.value, { state: "ready", value: "newer" });

  const fresh = new Remote<string>(() => Promise.reject(new Error("任务不存在")));
  await fresh.load();
  assert.deepEqual(fresh.current.value, { state: "failed", error: "任务不存在" }, "nothing read yet: the read failed");
});
