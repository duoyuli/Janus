//! The briefs, for looking back: every one is kept. The page shows one at a time with what it
//! read, what its wake did, and what happened after it until the next one: the todos noted then
//! and how many are done, the folder changes approved, what the person added in the conversation.
// @project-doc docs/domains/20261202-assistant.md#briefs

use super::view::joined;
use crate::db::{LogEntry, LogKind, Message, MessageKind};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::HashMap;

const DAY_MS: i64 = 24 * 3600 * 1000;

/// A brief's name by its day: 「今天的简报」, 「12月1日的简报」.
pub(super) fn title(at: i64, now: i64, l: Lang) -> String {
    let day = crate::text::day(at, now, l);
    if crate::text::day(now, now, l) == day {
        return tr!(l, "今天的简报", "Today's brief");
    }
    tr!(l, "{day}的简报", "The brief of {day}")
}

/// The list of briefs, newest first: the day, the weekday, and its first line.
pub(super) fn brief_list(briefs: &[Message], now: i64, l: Lang) -> Vec<Value> {
    briefs
        .iter()
        .map(|b| {
            let first = b
                .text
                .lines()
                .map(|s| s.trim_start_matches(['#', '-', '*', ' ']))
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            json!({
                "id": b.id,
                "day": crate::text::day(b.at, now, l),
                "weekday": crate::text::weekday(b.at, l),
                "first": crate::text::one_line(first, 60),
            })
        })
        .collect()
}

impl App {
    /// The brief `id` (the latest when none or unknown), or none when there is no brief.
    pub(super) fn brief_detail(
        &self,
        briefs: &[Message],
        id: Option<&str>,
        names: &HashMap<&str, &str>,
        now: i64,
        l: Lang,
    ) -> Result<Value> {
        let Some(i) = id.and_then(|id| briefs.iter().position(|b| b.id == id)).or((!briefs.is_empty()).then_some(0))
        else {
            return Ok(Value::Null);
        };
        let b = &briefs[i];
        let (newer, older) = (i.checked_sub(1).map(|j| &briefs[j]), briefs.get(i + 1));
        let end = newer.map(|n| n.at).unwrap_or(i64::MAX);
        let start = older.map(|o| o.at).unwrap_or(b.at - DAY_MS);

        // What came in for it: the collections since the brief before.
        let mut read: Vec<(String, i64)> = vec![];
        for e in self.db.log_between(start, b.at + 1)?.iter().filter(|e| e.kind == LogKind::Collected) {
            let name =
                e.data["name"].as_str().or_else(|| e.data["source"].as_str().and_then(|s| names.get(s).copied()));
            let (name, n) = (name.unwrap_or_default().to_string(), e.data["count"].as_i64().unwrap_or(0));
            match read.iter_mut().find(|(r, _)| *r == name) {
                Some((_, c)) => *c += n,
                None => read.push((name, n)),
            }
        }
        let read = (!read.is_empty()).then(|| {
            let parts: Vec<String> = read.iter().map(|(name, n)| tr!(l, "{name} {n} 条", "{n} from {name}")).collect();
            tr!(l, "收进了 {}", "Took in {}", parts.join(&tr!(l, "、", ", ")))
        });

        // What its own wake did, and what happened until the next brief.
        let after = self.db.log_between(start, end)?;
        let alive = |e: &&LogEntry| e.undone_at.is_none();
        let mine: Vec<&LogEntry> = after.iter().filter(alive).filter(|e| e.data["by"] == b.id.as_str()).collect();
        let count = |k: LogKind| mine.iter().filter(|e| e.kind == k).count();
        let waiting = mine
            .iter()
            .filter(|e| e.kind == LogKind::Proposed)
            .filter_map(|e| e.data["proposal"].as_str())
            .filter(|p| self.db.proposal(p).ok().flatten().is_some_and(|p| p.status == crate::db::ProposalStatus::Open))
            .count();
        let (todos, memory, proposed) = (count(LogKind::Todo), count(LogKind::Memory), count(LogKind::Proposed));
        let result = joined(
            vec![
                (todos, tr!(l, "记了 {todos} 条待办", "noted {todos} todos")),
                (memory, tr!(l, "更新了 {memory} 条关于你的记忆", "updated {memory} things about you")),
                (proposed, tr!(l, "提了 {proposed} 个整理方案", "proposed {proposed} folder changes")),
                (waiting, tr!(l, "{waiting} 个在等你批", "{waiting} waiting for you")),
            ],
            l,
        )
        .map(|s| tr!(l, "这份简报{s}", "With this brief it {s}"));

        // From the brief on, with what its own wake did just before it was written.
        let since: Vec<&LogEntry> =
            after.iter().filter(alive).filter(|e| e.at >= b.at || e.data["by"] == b.id.as_str()).collect();
        let mut lines = vec![];
        let noted: Vec<&str> =
            since.iter().filter(|e| e.kind == LogKind::Todo).filter_map(|e| e.data["todo"].as_str()).collect();
        if !noted.is_empty() {
            let done =
                noted.iter().filter(|t| self.db.todo(t).ok().flatten().is_some_and(|t| t.done_at.is_some())).count();
            let open =
                noted.iter().filter(|t| self.db.todo(t).ok().flatten().is_some_and(|t| t.done_at.is_none())).count();
            lines.push(tr!(
                l,
                "待办：记了 {} 条，完成 {done} 条、还开着 {open} 条",
                "Todos: {} noted, {done} done, {open} open",
                noted.len()
            ));
        }
        let applied: Vec<String> = since
            .iter()
            .filter(|e| e.kind == LogKind::Applied)
            .map(|e| {
                let n = e.data["done"].as_array().map(Vec::len).unwrap_or(0);
                tr!(l, "「{}」{n} 项", "\"{}\", {n} changes", e.data["title"].as_str().unwrap_or_default())
            })
            .collect();
        if !applied.is_empty() {
            lines.push(tr!(
                l,
                "整理文件夹：按你的批准做了 {} 次（{}）",
                "Folders: changed {} times as you approved ({})",
                applied.len(),
                applied.join(&tr!(l, "；", "; "))
            ));
        }
        let replies: Vec<String> = self
            .db
            .messages(b.at)?
            .into_iter()
            .filter(|m| m.kind == MessageKind::Reply && m.at < end)
            .map(|m| m.id)
            .collect();
        let added: Vec<&str> = since
            .iter()
            .filter(|e| e.kind == LogKind::Memory && e.data["before"].is_null())
            .filter(|e| {
                e.data["byPerson"] == true || e.data["by"].as_str().is_some_and(|by| replies.iter().any(|r| r == by))
            })
            .filter_map(|e| e.data["after"]["text"].as_str())
            .collect();
        if !added.is_empty() {
            lines.push(tr!(
                l,
                "你在对话里补充了 {} 件事：{}",
                "You added {} things in the conversation: {}",
                added.len(),
                added.join(&tr!(l, "；", "; "))
            ));
        }

        let when = format!("{} {}", crate::text::weekday(b.at, l), crate::text::clock(b.at));
        let meta = match read {
            Some(r) => format!("{when} · {r}"),
            None => when,
        };
        Ok(json!({
            "id": b.id,
            "title": title(b.at, now, l),
            "at": crate::text::clock(b.at),
            "meta": meta,
            "text": b.text,
            "result": result,
            "after": lines,
            "newer": newer.map(|n| n.id.clone()),
            "older": older.map(|o| o.id.clone()),
            "latest": i == 0,
        }))
    }
}
