// Requests to the Janus service that serves this page: same origin, the paired device's cookie goes
// along. A 401 means this browser is not paired (or no longer is): the page shows how to pair.

import { signal } from "@preact/signals";
import { lang } from "./i18n.ts";

// The service's JSON, read as the service writes it: the pages only draw it.
export type Json = any;

/** This browser has no valid pairing. */
export const unpaired = signal(false);

/** `method` on `path`, with the language the service writes its words and errors in. */
async function call(method: string, path: string, body?: unknown): Promise<Json> {
  const init: RequestInit = { method, credentials: "same-origin" };
  if (body !== undefined) {
    init.headers = { "content-type": "application/json" };
    init.body = JSON.stringify(body);
  }
  const res = await fetch(`${path}${path.includes("?") ? "&" : "?"}lang=${lang}`, init);
  if (res.status === 401) unpaired.value = true;
  const text = await res.text();
  if (!res.ok) throw new Error(refusal(text, res.status));
  return text ? JSON.parse(text) : null;
}

/** What a refused request says, as one line: the service's `{"error": Problem, "message": …}`
 * (what happened, then what to do), or the body's text from anything else. */
export function refusal(text: string, status: number): string {
  try {
    const said = JSON.parse(text);
    if (typeof said?.message === "string" && said.message) return said.message;
  } catch {
    // Not the service's JSON: a proxy's page, or nothing.
  }
  return text.trim() || `${status}`;
}

export const get = (path: string) => call("GET", path);
export const post = (path: string, body: unknown) => call("POST", path, body);

/** A random id for an action's `commandId`. The UUID helper of `crypto` is missing on a page served over
 * plain HTTP (a phone at a LAN or Tailscale address), `getRandomValues` is not. */
export function randomId(): string {
  return [...crypto.getRandomValues(new Uint8Array(16))].map((x) => x.toString(16).padStart(2, "0")).join("");
}

/** Whose a record is (`owner` in the service's answers): a goal run's or a Solo's (a chat, a Loop). */
export type Owner = "run" | "solo";

/** Where record `id` is read and acted on: `/api/runs/{id}` or `/api/solos/{id}`. */
export function record(owner: Owner, id: string): string {
  return `/api/${owner === "solo" ? "solos" : "runs"}/${encodeURIComponent(id)}`;
}

/** Do something to a run or a Solo (`POST /api/runs/{id}/actions`, `/api/solos/{id}/actions`; `at`
 * is the record's path, `record`): answer, approve, fill in, message, interrupt. Without
 * `expectedSequence`: the page follows no run's own events, so it has no exact newest seq; what an
 * action must not do twice the service checks itself (docs/architecture/20261126-web.md#pages). */
export function act(at: string, body: Json): Promise<Json> {
  return post(`${at}/actions`, { ...body, commandId: randomId() });
}
