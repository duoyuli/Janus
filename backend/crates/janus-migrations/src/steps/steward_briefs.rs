//! What the steward writes for the person over time, once all of it is on the briefs page (version 174).

use super::add_columns;
use anyhow::Result;
use rusqlite::{Transaction, params};
use serde_json::json;

/// The time the daily brief had until the person chose another: what one that was off comes back to.
const BRIEF_AT: i64 = 510;

/// Data version 174: whether the person looked at a brief and at what a routine wrote (`seen`), as they did
/// at all there was; which items a routine wrote for (`items`), which nobody noted before; the daily brief's
/// switch apart from its time; and the briefs without the title some began with, which is over them.
pub fn all_on_the_briefs_page(tx: &Transaction) -> Result<usize> {
    add_columns(tx, "steward_messages", &[("seen", "INTEGER NOT NULL DEFAULT 1")])?;
    let runs = [("seen", "INTEGER NOT NULL DEFAULT 1"), ("items", "TEXT NOT NULL DEFAULT '[]'")];
    add_columns(tx, "steward_routine_runs", &runs)?;
    Ok(switches(tx)? + titles(tx)?)
}

fn switches(tx: &Transaction) -> Result<usize> {
    super::super::edit_configs(tx, "steward", |_, o| {
        if o.contains_key("briefOn") {
            return false;
        }
        let at = o.get("briefAt").filter(|at| at.is_i64()).cloned();
        o.insert("briefOn".into(), json!(at.is_some()));
        o.insert("briefAt".into(), at.unwrap_or(json!(BRIEF_AT)));
        true
    })
}

fn titles(tx: &Transaction) -> Result<usize> {
    let briefs: Vec<(String, String)> = tx
        .prepare("SELECT id, text FROM steward_messages WHERE kind = 'brief'")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (id, text) in briefs {
        if let Some(body) = untitled(&text) {
            changed += tx.execute("UPDATE steward_messages SET text = ?2 WHERE id = ?1", params![id, body])?;
        }
    }
    Ok(changed)
}

/// `text` without a heading at its top that only says it is the brief, and of what day; none when it has
/// none, or nothing else.
fn untitled(text: &str) -> Option<&str> {
    let (first, rest) = text.trim_start().split_once('\n')?;
    let first = first.trim();
    if !first.starts_with('#') && !(first.starts_with("**") && first.ends_with("**")) {
        return None;
    }
    let mut left = first.to_lowercase();
    let names = left.contains("简报") || left.contains("brief") || left.contains(|c: char| c.is_ascii_digit());
    for word in TITLE_WORDS {
        left = left.replace(word, "");
    }
    let rest = rest.trim_start();
    (names && !rest.is_empty() && !left.contains(char::is_alphabetic)).then_some(rest)
}

/// The words such a heading is made of, a longer one before one it holds.
const TITLE_WORDS: &[&str] = &[
    "简报",
    "今天的",
    "今日",
    "今天",
    "每日",
    "星期",
    "周",
    "年",
    "月",
    "日",
    "一",
    "二",
    "三",
    "四",
    "五",
    "六",
    "today's",
    "today’s",
    "briefing",
    "brief",
    "daily",
    "the",
    "for",
    "of",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "mon",
    "tue",
    "wed",
    "thu",
    "fri",
    "sat",
    "sun",
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "jan",
    "feb",
    "mar",
    "apr",
    "jun",
    "jul",
    "aug",
    "sept",
    "sep",
    "oct",
    "nov",
    "dec",
];
