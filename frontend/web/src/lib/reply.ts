// A card's answer as the service lays it out (`card.reply`): the body to send with the person's
// values still empty, the field each value goes into, and what must be filled first. The page
// only puts the values where the reply says and reads `ok`; the rules are the service's.

export type Need = { at: string[]; title: string };
export type Reply = { body: Record<string, unknown>; pick?: string; text?: string; free?: string; form?: string; needs: Need[] };
/** What the person gave: the option picked, the text written, the form's values. */
export type Given = { pick?: string; text?: string; form?: Record<string, unknown> };

const blank = (v: unknown) => v === undefined || v === null || v === "" || (Array.isArray(v) && v.length === 0);

/** The body with the person's values in it, whether every need is filled, and the ones that are not. */
export function fill(reply: Reply, given: Given): { body: Record<string, unknown>; ok: boolean; missing: Need[] } {
  const body: Record<string, unknown> = { ...reply.body };
  const pick = given.pick ?? "";
  if (reply.pick && pick) body[reply.pick] = pick;
  if (reply.text) body[!pick && reply.free ? reply.free : reply.text] = (given.text ?? "").trim();
  if (reply.form) body[reply.form] = Object.fromEntries(Object.entries(given.form ?? {}).filter(([, v]) => !blank(v)));
  const missing = reply.needs.filter((n) => blank(n.at.reduce<unknown>((v, k) => (v && typeof v === "object" ? (v as Record<string, unknown>)[k] : undefined), body)));
  return { body, ok: missing.length === 0, missing };
}
