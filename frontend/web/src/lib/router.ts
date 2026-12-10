// The page's path is the page: links, back and reload all land on the same one. The service answers
// every non-API path with this page.

import { signal } from "@preact/signals";
import type { Owner } from "./api.ts";

type Route = { page: "inbox" } | { page: "runs" } | { page: "run"; id: string; owner: Owner } | { page: "newRun" } | { page: "pair"; code: string } | { page: "missing" };

export function match(path: string): Route {
  const [first = "", second = "", ...rest] = path.split("/").filter(Boolean).map(decodeURIComponent);
  if (rest.length) return { page: "missing" };
  if (!first) return { page: "inbox" };
  if (first === "runs" && !second) return { page: "runs" };
  if (first === "runs" && second === "new") return { page: "newRun" };
  if (first === "runs" && second) return { page: "run", id: second, owner: "run" };
  if (first === "solos" && second) return { page: "run", id: second, owner: "solo" };
  if (first === "pair" && second) return { page: "pair", code: second };
  return { page: "missing" };
}

export const route = signal<Route>(match(location.pathname));

export function go(path: string, replace = false) {
  if (replace) history.replaceState(null, "", path);
  else history.pushState(null, "", path);
  route.value = match(location.pathname);
  window.scrollTo(0, 0);
}

addEventListener("popstate", () => (route.value = match(location.pathname)));

/** The page of record `id`: a goal's under `/runs/`, a Solo's (a chat, a Loop) under `/solos/`. */
export function recordPage(owner: Owner, id: string): string {
  return `/${owner === "solo" ? "solos" : "runs"}/${encodeURIComponent(id)}`;
}

/** A link that changes the page without loading it again. */
export function link(path: string) {
  return {
    href: path,
    onClick: (e: MouseEvent) => {
      if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
      e.preventDefault();
      go(path);
    },
  };
}
