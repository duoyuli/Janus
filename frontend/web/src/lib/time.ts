// Times written as the Mac app writes them (`L.ago`, `L.dateTime` in Format.swift): seconds,
// minutes and hours ago within a day; past a day「昨天 09:05」, the date and time, and the year when
// it is not this year, in the time zone Janus keeps time in. The date patterns are the Mac app's
// own keys, so their English comes from the shared table.

import type { Arg } from "./strings.ts";

/** The interface text for these parts and values, as `i18n.ts` gives it. */
export type Words = (parts: TemplateStringsArray, ...args: Arg[]) => string;

/** How long ago `ts` (ms) was at `now`, in `zone` (the browser's own when unset). */
export function ago(ts: number, now: number, zone: string | undefined, t: Words): string {
  const s = Math.max(0, Math.round((now - ts) / 1000));
  if (s < 10) return t`刚刚`;
  if (s < 60) return t`${s} 秒前`;
  if (s < 3600) return t`${Math.floor(s / 60)} 分钟前`;
  if (s < 86400) return t`${Math.floor(s / 3600)} 小时前`;
  const at = parts(ts, zone);
  const today = parts(now, zone);
  const time = `${at.HH}:${at.mm}`;
  const yesterday = new Date(Date.UTC(Number(today.yyyy), Number(today.M) - 1, Number(today.d) - 1));
  if (at.yyyy === String(yesterday.getUTCFullYear()) && at.M === String(yesterday.getUTCMonth() + 1) && at.d === String(yesterday.getUTCDate())) return t`昨天 ${time}`;
  const pattern = at.yyyy === today.yyyy ? t`M月d日 HH:mm` : t`yyyy年M月d日 HH:mm`;
  return pattern.replace(/yyyy|MMM|M|d|HH|mm/g, (token) => at[token as keyof Parts]);
}

type Parts = { yyyy: string; MMM: string; M: string; d: string; HH: string; mm: string };

function parts(ms: number, zone: string | undefined): Parts {
  const read = (options: Intl.DateTimeFormatOptions) => {
    const out: Record<string, string> = {};
    for (const p of new Intl.DateTimeFormat("en-US", { ...options, timeZone: zone }).formatToParts(ms)) out[p.type] = p.value;
    return out;
  };
  const n = read({ year: "numeric", month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
  return { yyyy: n.year!, MMM: read({ month: "short" }).month!, M: n.month!, d: n.day!, HH: n.hour!, mm: n.minute! };
}
