// The translations the Mac app and the web client share: the Mac app's
// `en.lproj/Localizable.strings`, keyed by the Chinese text with Foundation format specifiers, the
// English as the value. Read at build time (`strings-plugin.ts`) and by the tests.
// See docs/architecture/20261126-web.md#i18n.

/** Parse an Apple `.strings` file: `"key" = "value";` lines, comments, `\n` `\"` `\\` escapes. */
export function parseStrings(text: string): Record<string, string> {
  const out: Record<string, string> = {};
  const entry = /"((?:[^"\\]|\\.)*)"\s*=\s*"((?:[^"\\]|\\.)*)"\s*;/g;
  const plain = text.replace(/\/\*[\s\S]*?\*\//g, "").replace(/^\s*\/\/.*$/gm, "");
  for (const m of plain.matchAll(entry)) out[unescape(m[1]!)] = unescape(m[2]!);
  return out;
}

function unescape(s: string): string {
  return s.replace(/\\(.)/g, (_m, c: string) => (c === "n" ? "\n" : c === "t" ? "\t" : c === "r" ? "\r" : c));
}

/** A value put into a translated text: a whole number is `%lld`, anything else `%@`. */
export type Arg = string | number;

/** The key Swift's `L.text("…\(x)…")` looks up for these parts and values. */
export function keyOf(parts: readonly string[], args: readonly Arg[]): string {
  if (args.length === 0) return parts[0] ?? "";
  return parts
    .map((p, i) => p.replace(/%/g, "%%") + (i < args.length ? (Number.isInteger(args[i]) ? "%lld" : "%@") : ""))
    .join("");
}

/** Fill a format (`%@`, `%lld`, `%1$@`, `%%`) with `args`; with no args the format is the text. */
export function fill(format: string, args: readonly Arg[]): string {
  if (args.length === 0) return format;
  let next = 0;
  return format.replace(/%(?:(\d+)\$)?(@|lld|ld|d|%)/g, (_m, pos: string | undefined, kind: string) => {
    if (kind === "%") return "%";
    const a = pos ? args[Number(pos) - 1] : args[next++];
    return a === undefined ? "" : String(a);
  });
}
