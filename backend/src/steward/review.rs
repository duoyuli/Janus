//! The briefs, for looking back: every one is kept. The page shows one at a time with what it
//! read, what its wake did, and what happened after it until the next one: the follow-ups noted
//! then and how many are done, the folder changes approved, what the person told it. Under the
//! latest one Janus lists, without the model, what the person may act on: the follow-ups that can
//! go to a team, the suggestions on what they wrote in the wiki, and what changed in the wiki.
// @project-doc docs/domains/20261206-steward_judging.md#briefs

use super::view::joined;
use crate::db::{LogData, LogEntry, LogKind, Message};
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
        names: &HashMap<&str, String>,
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

        // What came in for it since the brief before, as its log row kept it.
        let collected = self.db.log_between(b.at, b.at + 1)?.into_iter().find_map(|e| match e.data {
            LogData::Brief(brief) if brief.brief == b.id => Some(brief.collected),
            _ => None,
        });
        let mut read: Vec<(String, usize)> = vec![];
        for c in collected.unwrap_or_default() {
            let name = names.get(c.source.as_str()).cloned().unwrap_or(c.name);
            read.push((name, c.count));
        }
        let read = (!read.is_empty()).then(|| {
            let parts: Vec<String> = read.iter().map(|(name, n)| tr!(l, "{name} {n} 条", "{n} from {name}")).collect();
            tr!(l, "收进了 {}", "Took in {}", parts.join(&tr!(l, "、", ", ")))
        });

        // What its own wake did, and what happened until the next brief.
        let after = self.db.log_between(start, end)?;
        let alive = |e: &&LogEntry| e.undone_at.is_none();
        let by_it = |e: &&LogEntry| e.by.as_deref() == Some(b.id.as_str());
        let noted = after.iter().filter(alive).filter(by_it).filter(|e| e.kind() == LogKind::FollowUp).count();
        let result = joined(vec![(noted, tr!(l, "记了 {noted} 条跟进", "noted {noted} follow-ups"))], l)
            .map(|s| tr!(l, "这份简报{s}", "With this brief it {s}"));

        // From the brief on, with what its own wake did just before it was written.
        let since: Vec<&LogEntry> = after.iter().filter(alive).filter(|e| e.at >= b.at || by_it(e)).collect();
        let mut lines = vec![];
        let noted: Vec<crate::db::FollowUp> = since
            .iter()
            .filter_map(|e| match &e.data {
                LogData::FollowUp(f) => self.db.follow_up(&f.follow_up).ok().flatten(),
                _ => None,
            })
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
        let told = since
            .iter()
            .filter(|e| matches!(&e.data, LogData::Wiki(w) if w.author == super::wiki::store::Author::Relayed))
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
            "sent": self.db.outbox(&b.id)?.map(|(d, _)| super::view::brief_delivery(d, l)),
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
