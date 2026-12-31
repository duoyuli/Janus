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
/// none, it is not sure to be over all of it, or there is nothing else.
fn untitled(text: &str) -> Option<&str> {
    let (first, rest) = text.trim_start().split_once('\n')?;
    let (first, rest) = (first.trim(), rest.trim_start());
    let level = heading_level(first)?;
    let mut left = first.to_lowercase();
    // One with a time in it is about something at that time.
    if rest.is_empty() || left.contains([':', '：']) {
        return None;
    }
    let brief = left.contains("简报") || left.contains("brief");
    // A day alone may be over a part of it as well: only the one heading of the highest level is a title.
    let day = level == 1 && is_a_day(&left) && !rest.lines().any(|line| heading_level(line.trim()) == Some(1));
    for word in TITLE_WORDS {
        left = left.replace(word, "");
    }
    ((brief || day) && !left.contains(char::is_alphabetic)).then_some(rest)
}

/// How deep a heading `line` is, a bold line under all of them; none when it is no heading.
fn heading_level(line: &str) -> Option<usize> {
    let marks = line.chars().take_while(|c| *c == '#').count();
    match marks {
        0 => (line.len() > 4 && line.starts_with("**") && line.ends_with("**")).then_some(7),
        1..=6 if line[marks..].starts_with(' ') => Some(marks),
        _ => None,
    }
}

/// Whether `line`, in small letters, names one day and no other number: its month and its day, with or
/// without the year.
fn is_a_day(line: &str) -> bool {
    let numbers: Vec<u32> =
        line.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).map(|n| n.parse().unwrap_or(0)).collect();
    let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let (year, day) = (|n: u32| (1900..2200).contains(&n), |n: u32| (1..=31).contains(&n));
    if months.iter().any(|m| line.contains(m)) {
        return matches!(numbers[..], [d] if day(d)) || matches!(numbers[..], [d, y] if day(d) && year(y));
    }
    let month = |n: u32| (1..=12).contains(&n);
    match numbers[..] {
        [y, m, d] => year(y) && month(m) && day(d),
        [m, d] => month(m) && day(d) && (line.contains('月') || line.contains('/') || line.contains('-')),
        _ => false,
    }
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

#[cfg(test)]
mod tests {
    use super::untitled;

    /// A heading that only says it is the brief and of what day goes. Any other stays, one over the first of
    /// several days or times among them, and so does a brief of nothing but its title.
    #[test]
    fn only_the_title_of_all_of_it_goes() {
        for title in [
            "# 简报 · 2026-12-31",
            "## 今天的简报（12 月 31 日，周四）",
            "**每日简报**",
            "# Daily Brief — Thursday, December 31",
            "# 12/31",
            "# 2026 年 12 月 31 日 星期四",
            "# Thursday, December 31, 2026",
        ] {
            let text = format!("{title}\n\n## 今天\n- 回复接口文档");
            assert_eq!(untitled(&text), Some("## 今天\n- 回复接口文档"), "{title}");
        }
        for kept in [
            "## 今天要做的\n- 一",
            "简报：今天没有新东西\n再说",
            "# 简报的改版\n- 一",
            "# 简报",
            "- 12-31 交稿\n- 二",
            "## 12 月 31 日\n- 交稿\n\n## 1 月 1 日\n- 休息",
            "# 12 月 31 日\n- 交稿\n\n# 1 月 1 日\n- 休息",
            "## 12 月 31 日\n- 交稿",
            "**12 月 31 日**\n- 交稿\n\n1 月 1 日休息",
            "**今天 10:00**\n- 评审",
            "**9:30**\n- 站会\n\n**14:00**\n- 评审",
            "**10:00 Daily briefing**\n- 会议室 3",
            "# 12/31-1/2\n- 放假",
            "# 2026-12\n- 月底",
            "# 3\n- 三件事",
        ] {
            assert_eq!(untitled(kept), None, "{kept}");
        }
    }
}
