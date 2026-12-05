//! The briefs, for looking back: every one is kept. The page shows one at a time with what it
//! read, what its wake did, and what happened after it until the next one: the follow-ups noted
//! then and how many are done, the folder changes approved, what the person told it. Under the
//! latest one Janus lists, without the model, what the person may act on: the follow-ups that can
//! go to a team, the suggestions on what they wrote in the wiki, and what changed in the wiki.
// @project-doc docs/domains/20261202-assistant.md#briefs

use super::view::joined;
use crate::db::{LogEntry, LogKind, Message};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::text::Clock;
use anyhow::Result;
use serde_json::{Value, json};
use std::collections::HashMap;

const DAY_MS: i64 = 24 * 3600 * 1000;

/// A brief's name by its day: 「今天的简报」, 「12月1日的简报」.
pub(super) fn title(at: i64, c: &Clock, l: Lang) -> String {
    let day = c.day(at, l);
    if c.day(c.now, l) == day {
        return tr!(l, "今天的简报", "Today's brief");
    }
    tr!(l, "{day}的简报", "The brief of {day}")
}

/// The list of briefs, newest first: the day, the weekday, and its first line.
pub(super) fn brief_list(briefs: &[Message], c: &Clock, l: Lang) -> Vec<Value> {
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
                "day": c.day(b.at, l),
                "weekday": c.weekday(b.at, l),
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
        c: &Clock,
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
        let (noted, proposed) = (count(LogKind::FollowUp), count(LogKind::Proposed));
        let result = joined(
            vec![
                (noted, tr!(l, "记了 {noted} 条跟进", "noted {noted} follow-ups")),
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
        let noted: Vec<crate::db::FollowUp> = since
            .iter()
            .filter(|e| e.kind == LogKind::FollowUp)
            .filter_map(|e| e.data["followUp"].as_str())
            .filter_map(|t| self.db.follow_up(t).ok().flatten())
            .collect();
        if !noted.is_empty() {
            let done = noted.iter().filter(|f| f.done_at.is_some()).count();
            let sent = noted.iter().filter(|f| f.done_at.is_none() && f.run.is_some()).count();
            let open = noted.len() - done - sent;
            lines.push(tr!(
                l,
                "跟进：记了 {} 条，完成 {done} 条、派给团队 {sent} 条、还开着 {open} 条",
                "Follow-ups: {} noted, {done} done, {sent} passed to a team, {open} open",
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
        let told = since
            .iter()
            .filter(|e| e.kind == LogKind::Wiki && e.data["author"] == super::wiki::store::Author::Relayed.email())
            .count();
        if told > 0 {
            lines.push(tr!(
                l,
                "你在对话里告诉它的，它写进了 Wiki {told} 次",
                "What you told it went into the wiki {told} times"
            ));
        }

        let when = format!("{} {}", c.weekday(b.at, l), c.time(b.at));
        let meta = match read {
            Some(r) => format!("{when} · {r}"),
            None => when,
        };
        Ok(json!({
            "id": b.id,
            "title": title(b.at, c, l),
            "at": c.time(b.at),
            "meta": meta,
            "text": b.text,
            // Whether it went to WeChat; none when it was not to go there.
            "sent": self.db.weixin_brief(&b.id)?.map(|d| super::view::brief_delivery(d, l)),
            "result": result,
            "after": lines,
            // What changed in the wiki in its time, and, under the latest brief, what waits on
            // the person: follow-ups a team can take, suggestions on what they wrote.
            "changes": self.wiki_changes(start, end, c, l),
            "send": if newer.is_none() { self.sendable_follow_ups(c, l)? } else { vec![] },
            "review": if newer.is_none() { self.suggestion_rows(None, l)? } else { vec![] },
        }))
    }
}
