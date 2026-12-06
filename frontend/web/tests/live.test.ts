// When the stream drops, the page asks whether it is still paired: it reconnects two seconds later
// unless the service said it is not (docs/architecture/20261126-web.md#live).

import assert from "node:assert/strict";
import { beforeEach, mock, test } from "node:test";

/** The streams the page opened, newest last. */
const opened: FakeSource[] = [];

class FakeSource {
  closed = false;
  onerror: (() => void) | null = null;
  readonly url: string;
  constructor(url: string) {
    this.url = url;
    opened.push(this);
  }
  addEventListener() {}
  close() {
    this.closed = true;
  }
}

/** What `GET /api/devices/me` answers: a status, or a failed request. */
let me: number | "down" = 200;

Object.assign(globalThis, {
  EventSource: FakeSource,
  fetch: async (path: string) => {
    if (!path.startsWith("/api/devices/me")) return new Response("{}");
    if (me === "down") throw new TypeError("network");
    return new Response("{}", { status: me });
  },
});

const { follow, connected } = await import("../src/lib/live.ts");
const { unpaired } = await import("../src/lib/api.ts");

/** Let the pairing check finish. */
const settle = () => new Promise((done) => setImmediate(done));

beforeEach(() => {
  opened.length = 0;
  unpaired.value = false;
  mock.timers.reset();
  mock.timers.enable({ apis: ["setTimeout"] });
});

/** Drop the stream that is open and say how many are open two seconds later. */
async function dropAndWait(): Promise<number> {
  const s = opened.at(-1)!;
  s.onerror!();
  assert.equal(s.closed, true);
  assert.equal(connected.value, false);
  for (let i = 0; i < 5; i++) await settle();
  mock.timers.tick(1999);
  const before = opened.length;
  mock.timers.tick(1);
  assert.equal(before, 1, "not before two seconds");
  return opened.length;
}

test("still paired: it reconnects", async () => {
  me = 200;
  follow();
  assert.equal(await dropAndWait(), 2);
  assert.equal(opened[1]!.url, "/api/stream");
});

test("the service unreachable: it keeps trying", async () => {
  me = "down";
  follow();
  assert.equal(await dropAndWait(), 2);
});

test("no longer paired: it stops and the page shows how to pair", async () => {
  me = 401;
  follow();
  assert.equal(await dropAndWait(), 1);
  assert.equal(unpaired.value, true);
});
