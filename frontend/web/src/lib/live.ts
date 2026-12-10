// What the pages share, kept current by the service's global stream (`GET /api/stream`) instead of
// polling: a notice says what changed and only that is read again; notices that come together are
// read once, 300 ms later. The stream opens once per page (a browser keeps only six connections to
// a host). When it drops, the page asks whether it is still paired, then reconnects.
// See docs/architecture/20261126-web.md#live.

import { signal } from "@preact/signals";
import { type Json, get, unpaired } from "./api.ts";

/** What waits on the person (the inbox's `pending`, `GET /api/inbox`), newest first. */
export const inbox = signal<Json[]>([]);
/** What waits in each run, by its id (the inbox's `byRun`): `{count, label}`, the label shown in
 * place of the run's own while something waits. */
export const waiting = signal<Record<string, Json>>({});
/** The newest goals (`GET /api/runs`), newest first. */
export const runs = signal<Json[]>([]);
/** The teams a goal can go to: `{id, name}`. */
export const teams = signal<Json[]>([]);
/** The time zone Janus keeps time in (`GET /api/time-zone`'s `using`): dates are written in it, as
 * the Mac app writes them, not in the phone's own. */
export const zone = signal<string | undefined>(undefined);
/** The stream is open. */
export const connected = signal(false);
/** Bumped when a run changes, by its id: a page showing it reads it again. */
export const touched = signal<{ run: string; n: number }>({ run: "", n: 0 });

export async function loadInbox() {
  const read = await get("/api/inbox");
  inbox.value = read.pending;
  waiting.value = read.byRun;
}

export async function loadRuns() {
  runs.value = (await get("/api/runs?kind=goal&limit=30")).runs;
}

export async function loadTeams() {
  teams.value = (await get("/api/setup")).teams.map((team: Json) => ({ id: team.id, name: team.name }));
}

async function loadZone() {
  zone.value = (await get("/api/time-zone")).using;
}

function loadAll() {
  void loadInbox();
  void loadRuns();
  void loadZone();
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
    void loadInbox();
    if (lists) void loadRuns();
    for (const run of changed) touched.value = { run, n: touched.value.n + 1 };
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
  on("event", (d) => note(d.run, !runs.value.some((r) => r.id === d.run)));
  on("run", (d) => note(d.run, true));
  on("inbox", () => note(undefined, false));
  on("timeZone", () => void loadZone());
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
