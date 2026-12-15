// What the pages share, kept current by the service's global stream (`GET /api/stream`) instead of
// polling: a notice says what changed and only that is read again; notices that come together are
// read once, 300 ms later. The stream opens once per page (a browser keeps only six connections to
// a host). When it drops, the page asks whether it is still paired, then reconnects; when it opens
// again or lags, everything shown is read again, since notices may have been missed meanwhile.
// See docs/architecture/20261126-web.md#live.

import { signal } from "@preact/signals";
import { useEffect, useMemo } from "preact/hooks";
import { type Json, get, unpaired } from "./api.ts";
import { Remote } from "./remote.ts";

/** What waits on the person (`GET /api/inbox`): `pending`, newest first, and `byRun`, what waits
 * in each run by its id, `{count, label}`, the label shown in place of the run's own. */
export const inbox = new Remote<{ pending: Json[]; byRun: Record<string, Json> }>(() => get("/api/inbox"));
/** The newest goals (`GET /api/runs`), newest first. */
export const runs = new Remote<Json[]>(async () => (await get("/api/runs?limit=30")).runs);
/** The time zone Janus keeps time in (`GET /api/time-zone`'s `using`): dates are written in it, as
 * the Mac app writes them, not in the phone's own. */
export const zone = new Remote<string>(async () => (await get("/api/time-zone")).using);
/** The stream is open. */
export const connected = signal(false);

/** What the newest batch of notices changed: runs by id, or everything (`"all"`: the stream opened
 * again or lagged). `n` counts the batches, so a page knows which it has seen. */
export type Touched = { n: number; runs: ReadonlySet<string> | "all" };
export const touched = signal<Touched>({ n: 0, runs: new Set() });

function touch(runs: Touched["runs"]) {
  touched.value = { n: touched.peek().n + 1, runs };
}

function loadAll() {
  void inbox.load();
  void runs.load();
  void zone.load();
  touch("all");
}

let pending: { lists: boolean; runs: Set<string> } = { lists: false, runs: new Set() };
let batch: ReturnType<typeof setTimeout> | undefined;

function note(run: string | undefined, lists: boolean) {
  pending.lists ||= lists;
  if (run) pending.runs.add(run);
  batch ??= setTimeout(() => {
    const { lists, runs: changed } = pending;
    pending = { lists: false, runs: new Set() };
    batch = undefined;
    void inbox.load();
    if (lists) void runs.load();
    if (changed.size) touch(changed);
  }, 300);
}

let source: EventSource | undefined;

export function follow() {
  source?.close();
  const s = new EventSource("/api/stream");
  source = s;
  const on = (name: string, f: (d: Json) => void) => s.addEventListener(name, (e) => f(JSON.parse((e as MessageEvent).data || "{}")));
  on("ready", () => {
    connected.value = true;
    loadAll();
  });
  on("lagged", loadAll);
  on("event", (d) => note(d.run, false));
  // The lists changed (a record made, deleted, given another status or title): the service says so.
  on("run", (d) => note(d.run, true));
  on("inbox", () => note(undefined, false));
  on("timeZone", () => void zone.load());
  s.onerror = () => {
    s.close();
    connected.value = false;
    // A stream the service ended for an unpaired device: show how to pair instead of reconnecting.
    get("/api/devices/me").then(
      () => setTimeout(follow, 2000),
      () => {
        if (!unpaired.value) setTimeout(follow, 2000);
      },
    );
  };
}

/** Keep `remote` current while a page shows it: read it now, again when a batch of notices touches
 * record `run`, and again when everything is read anew. Returns how to stop. */
export function keepFresh(remote: Remote<unknown>, run?: string): () => void {
  void remote.load();
  let seen = touched.peek().n;
  return touched.subscribe((t) => {
    if (t.n === seen) return;
    seen = t.n;
    if (t.runs === "all" || (run !== undefined && t.runs.has(run))) void remote.load();
  });
}

/** `path` read from the service for the page showing it, kept current (`keepFresh`, `run` being
 * the record it is about). Another `path` starts from nothing: what was read for the one before
 * never shows for it, nor does an answer for it that comes late. */
export function useResource<T = Json>(path: string, run?: string): Remote<T> {
  const remote = useMemo(() => new Remote<T>(() => get(path)), [path]);
  useEffect(() => keepFresh(remote, run), [remote, run]);
  return remote;
}
