// Times read as the Mac app writes them (`L.ago` in Format.swift), past a day in Janus's time zone.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { STRINGS } from "../strings-plugin.ts";
import { fill, keyOf, parseStrings } from "../src/lib/strings.ts";
import { ago, type Words } from "../src/lib/time.ts";

const english = parseStrings(readFileSync(STRINGS, "utf8"));
const zh: Words = (parts, ...args) => fill(keyOf(parts, args), args);
const en: Words = (parts, ...args) => fill(english[keyOf(parts, args)] ?? keyOf(parts, args), args);

const SHANGHAI = "Asia/Shanghai";
// 2026-12-06 12:00 in Shanghai.
const now = Date.UTC(2026, 11, 6, 4, 0);

test("within a day, how long ago", () => {
  assert.equal(ago(now - 5_000, now, SHANGHAI, zh), "刚刚");
  assert.equal(ago(now + 60_000, now, SHANGHAI, zh), "刚刚");
  assert.equal(ago(now - 30_000, now, SHANGHAI, zh), "30 秒前");
  assert.equal(ago(now - 5 * 60_000, now, SHANGHAI, zh), "5 分钟前");
  assert.equal(ago(now - 3 * 3_600_000, now, SHANGHAI, en), "3 hr ago");
});

test("past a day, yesterday or the date, with the year only when it is not this one", () => {
  const yesterday = Date.UTC(2026, 11, 5, 1, 5);
  assert.equal(ago(yesterday, now, SHANGHAI, zh), "昨天 09:05");
  assert.equal(ago(yesterday, now, SHANGHAI, en), "Yesterday at 09:05");
  const earlier = Date.UTC(2026, 11, 3, 1, 5);
  assert.equal(ago(earlier, now, SHANGHAI, zh), "12月3日 09:05");
  assert.equal(ago(earlier, now, SHANGHAI, en), "Dec 3, 09:05");
  const lastYear = Date.UTC(2025, 2, 1, 1, 5);
  assert.equal(ago(lastYear, now, SHANGHAI, zh), "2025年3月1日 09:05");
  assert.equal(ago(lastYear, now, SHANGHAI, en), "Mar 1, 2025, 09:05");
});

test("the day is Janus's time zone's, across a year's end too", () => {
  // 17:00 UTC on the 4th is 01:00 on the 5th in Shanghai.
  const late = Date.UTC(2026, 11, 4, 17, 0);
  assert.equal(ago(late, now, SHANGHAI, zh), "昨天 01:00");
  assert.equal(ago(late, now, "UTC", zh), "12月4日 17:00");
  const newYear = Date.UTC(2027, 0, 1, 2, 0);
  assert.equal(ago(Date.UTC(2026, 11, 31, 0, 0), newYear, SHANGHAI, zh), "昨天 08:00");
});
