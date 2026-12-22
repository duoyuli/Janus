//! How much each digital employee is used: for the settings to show who is idle, and for the
//! recruiter to say who could be archived.

use crate::Library;
use crate::store::LibraryDb;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::tr;
use serde::Serialize;
use std::collections::HashMap;

/// The days `runs30` counts back, and after which someone not used since is idle.
const DAYS: i64 = 30;

/// The work of one digital employee, counted and in words.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    /// The runs, chats and Loops it did something in over the last 30 days.
    pub runs30: u64,
    /// When it last did something; `None` when it never did.
    pub last_used_at: Option<i64>,
    /// Used before, but not in the last 30 days. One never used yet is new, not idle.
    pub idle: bool,
    /// When it was last used, in words.
    pub last: String,
    /// Both, in words.
    pub line: String,
}

/// The work of every digital employee, read once for a page.
pub struct Usages {
    uses: HashMap<String, (u64, i64)>,
    clock: Clock,
    lang: Lang,
}

impl Library {
    // @project-doc docs/domains/20261031-agents_and_employees.md#employee_usage
    pub fn employee_usages(&self, lang: Lang) -> Result<Usages> {
        let clock = self.k.clock();
        let uses = self.k.db.employee_uses(clock.now - DAYS * 24 * 60 * 60 * 1000)?;
        Ok(Usages { uses, clock, lang })
    }
}

impl Usages {
    pub fn of(&self, employee: &str) -> Usage {
        usage(self.uses.get(employee).copied(), &self.clock, self.lang)
    }
}

fn usage(used: Option<(u64, i64)>, clock: &Clock, lang: Lang) -> Usage {
    let Some((runs30, at)) = used else {
        let never = lang.pick("还没用过", "Not used yet").to_string();
        return Usage { runs30: 0, last_used_at: None, idle: false, last: never.clone(), line: never };
    };
    let days = clock.days_ago(at);
    let idle = days >= DAYS;
    let last = match days {
        ..=0 => lang.pick("今天用过", "Used today").to_string(),
        1 => lang.pick("昨天用过", "Used yesterday").to_string(),
        _ if idle => tr!(lang, "{days} 天没用", "Not used for {days} days"),
        _ => tr!(lang, "{days} 天前用过", "Used {days} days ago"),
    };
    let line = match runs30 {
        0 => last.clone(),
        n => tr!(lang, "最近 30 天 {n} 件活，{last}", "{last} · Work in the last 30 days: {n}"),
    };
    Usage { runs30, last_used_at: Some(at), idle, last, line }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::library;
    use janus_base::util::now_ms;
    use serde_json::json;

    const DAY: i64 = 24 * 60 * 60 * 1000;

    /// The words count days by the calendar, and someone not used for a month is idle; someone
    /// never used is not.
    #[test]
    fn usage_reads_in_days() {
        let clock = Clock { now: 1_798_000_000_000, zone: jiff::tz::TimeZone::UTC };
        let at = |days: i64, n| usage(Some((n, clock.now - days * DAY)), &clock, Lang::Zh);
        assert_eq!(at(0, 31).line, "最近 30 天 31 件活，今天用过");
        assert_eq!((at(1, 1).last.as_str(), at(12, 1).last.as_str()), ("昨天用过", "12 天前用过"));
        assert!(!at(29, 1).idle);
        assert_eq!((at(45, 0).line.as_str(), at(45, 0).idle), ("45 天没用", true));
        let never = usage(None, &clock, Lang::Zh);
        assert_eq!((never.line.as_str(), never.idle, never.last_used_at), ("还没用过", false, None));
        assert_eq!(usage(Some((2, clock.now)), &clock, Lang::En).line, "Used today · Work in the last 30 days: 2");
    }

    /// Work is a goal led, a subtask, a message or a Loop's round, each record counted once however
    /// much was done in it; a consolidation, and a Loop that has not woken, are none.
    #[test]
    fn runs_chats_and_loops_count_and_consolidations_do_not() {
        let app = library(&janus_base::testkit::scratch::dir("employee-uses"));
        let now = now_ms();
        let conn = app.k.db.conn();
        let members = |lead: &str| {
            json!({ "members": [{ "id": "lead", "employee": lead }, { "id": "dev", "employee": "dev" }, { "id": "a", "employee": "" }] })
                .to_string()
        };
        for (id, at) in [("r1", now), ("r2", now - 40 * DAY)] {
            conn.execute(
                "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES (?1, '', '', ?2, 'done', ?3)",
                rusqlite::params![id, members("pm"), at],
            )
            .unwrap();
        }
        for (id, kind) in [("c1", "chat"), ("l1", "loop"), ("m1", "consolidation")] {
            conn.execute(
                "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES (?1, ?2, '', '', ?3, 'idle', ?4)",
                rusqlite::params![id, kind, members(kind), now],
            )
            .unwrap();
        }
        for (i, (record, kind, to, owner, ts)) in [
            ("r1", "run.created", None, "run", now - 9),
            ("r1", "attempt.started", Some("dev"), "run", now - 5),
            ("r1", "attempt.started", Some("dev"), "run", now - 3),
            ("r1", "attempt.started", Some("a"), "run", now - 3),
            ("r2", "attempt.started", Some("dev"), "run", now - 40 * DAY),
            ("c1", "user.message", Some("lead"), "solo", now - 2),
            ("l1", "run.created", None, "solo", now - 2),
            ("m1", "user.message", Some("lead"), "solo", now - 2),
        ]
        .into_iter()
        .enumerate()
        {
            conn.execute(
                "INSERT INTO events (record_id, seq, ts, type, actor, to_member, text, owner) VALUES (?1, ?2, ?3, ?4, 'janus', ?5, '', ?6)",
                rusqlite::params![record, i as i64, ts, kind, to, owner],
            )
            .unwrap();
        }
        drop(conn);
        let uses = app.k.db.employee_uses(now - DAYS * DAY).unwrap();
        assert_eq!(uses["pm"], (1, now - 9));
        assert_eq!(uses["dev"], (1, now - 3), "one run, however many attempts; the old one is not recent");
        assert_eq!(uses["chat"], (1, now - 2));
        assert_eq!(uses.len(), 3, "{uses:?}");
    }
}
