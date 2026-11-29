// The interface language follows the browser: its first Chinese or English language, Chinese when
// it lists neither. Interface words are written `t\`…${x}…\`` as Swift's `L.text("…\(x)…")`, so
// both clients look up the same key; what the service words comes in the language `lang` names
// (`?lang=`). The web client never tells the service which language agents get: only the Mac app
// does. See docs/architecture/20261126-web.md#i18n.

import english from "virtual:janus-strings";
import { type Arg, fill, keyOf } from "./strings.ts";

export type Lang = "zh" | "en";

export function browserLang(languages: readonly string[]): Lang {
  for (const l of languages) {
    const s = l.toLowerCase();
    if (s.startsWith("en")) return "en";
    if (s.startsWith("zh")) return "zh";
  }
  return "zh";
}

export const lang: Lang = browserLang(typeof navigator === "undefined" ? [] : (navigator.languages ?? [navigator.language]));

/** The interface text for these parts and values. */
export function t(parts: TemplateStringsArray, ...args: Arg[]): string {
  const key = keyOf(parts, args);
  return fill(lang === "en" ? (english[key] ?? key) : key, args);
}
