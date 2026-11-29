// Requests to the Janus service that serves this page: same origin, the paired device's cookie goes
// along. A 401 means this browser is not paired (or no longer is): the page shows how to pair.

import { signal } from "@preact/signals";
import { lang } from "./i18n.ts";

// The service's JSON, read as the service writes it: the pages only draw it.
export type Json = any;

/** This browser has no valid pairing. */
export const unpaired = signal(false);

export class ApiError extends Error {
  readonly status: number;
  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

async function call(method: string, path: string, body?: unknown): Promise<Json> {
  const init: RequestInit = { method, credentials: "same-origin" };
  if (body !== undefined) {
    init.headers = { "content-type": "application/json" };
    init.body = JSON.stringify(body);
  }
  const res = await fetch(path, init);
  if (res.status === 401) unpaired.value = true;
  const text = await res.text();
  if (!res.ok) throw new ApiError(res.status, text.trim() || `${res.status}`);
  return text ? JSON.parse(text) : null;
}

/** `path` with the language the service writes its words in. */
export function worded(path: string): string {
  return `${path}${path.includes("?") ? "&" : "?"}lang=${lang}`;
}

export const get = (path: string) => call("GET", path);
export const post = (path: string, body: unknown) => call("POST", path, body);

/** A random id for an action's `commandId`. The UUID helper of `crypto` is missing on a page served over
 * plain HTTP (a phone at a LAN or Tailscale address), `getRandomValues` is not. */
export function randomId(): string {
  return [...crypto.getRandomValues(new Uint8Array(16))].map((x) => x.toString(16).padStart(2, "0")).join("");
}

/** Do something to a run (`POST /api/runs/{id}/actions`): answer, approve, fill in, message, interrupt. */
export function act(run: string, body: Json): Promise<Json> {
  return post(`/api/runs/${encodeURIComponent(run)}/actions`, { ...body, commandId: randomId() });
}
