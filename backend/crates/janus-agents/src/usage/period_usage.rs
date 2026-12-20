//! The usage over a period, across runs, for the app's 「用量」 settings pane. It applies the
//! run ledger's rules (`backend/crates/janus-agents/src/usage/mod.rs`) to every run with usage in the period and keeps only
//! what happened inside it: the turns in the period, and the part of each session's running cost
//! reached in the period. Payers are Agents (a member's runtime, such as Codex or Claude Code),
//! each with its models. Read-only, computed from the event log on request; nothing is stored.
//! It reads of each run only the events sessions are made of (`usage::SESSION_KINDS`), not the
//! conversations around them.
//! See `docs/interfaces/20261213-usage.md#period_usage`.

use crate::usage::prices::{Estimate, Table};
use crate::usage::store::UsageDb;
use crate::usage::{self, Cost, Tokens, UsageGroup};
use anyhow::Result;
use janus_kernel::records::RecordsDb;
use janus_store::Db;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;

/// The usage of `[from, to)`.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodUsage {
    pub from: i64,
    pub to: i64,
    /// Runs with at least one turn in the period.
    pub runs: usize,
    /// Turns (prompts) that reported tokens.
    pub turns: usize,
    /// Sessions active in the period, and those of them that reported no tokens in it.
    pub sessions: usize,
    pub unreported_sessions: usize,
    /// Days with at least one turn, counted in Janus's time zone, out of the period's days.
    pub active_days: usize,
    pub days: usize,
    pub tokens: Tokens,
    pub cache_hit_rate: Option<f64>,
    pub cost: Cost,
    pub agents: Vec<UsageGroup>,
    /// What the tokens would cost at models.dev list prices; `None` before prices were synced.
    pub estimate: Option<Estimate>,
}

/// The usage of `[from, to)` (milliseconds), priced with `prices` when there are any. Its days are
/// the days of `zone` (Janus's time zone) that it touches, and so are the active days.
// @project-doc docs/interfaces/20261213-usage.md#period_usage
pub fn of(db: &Db, from: i64, to: i64, zone: &TimeZone, prices: Option<&Table>) -> Result<PeriodUsage> {
    let day = |ms: i64| Timestamp::from_millisecond(ms).ok().map(|t| t.to_zoned_datetime(zone.clone()).date());
    let span = day(from).zip(day(to - 1)).and_then(|(a, b)| b.since(a).ok()).map_or(0, |s| s.get_days() + 1);
    let mut sum = PeriodUsage { from, to, days: span.max(0) as usize, ..Default::default() };
    let mut days: HashSet<Date> = HashSet::new();
    for (run, config) in db.runs_with_usage(from, to)? {
        let ledger = usage::ledger(&db.events_of_kinds(&run, &usage::SESSION_KINDS)?);
        let mut counted = false;
        for s in &ledger.sessions {
            let spend: Vec<&usage::Spend> = s.spend.iter().filter(|x| x.ts >= from && x.ts < to).collect();
            let cost = s.cost_between(from, to);
            if spend.is_empty() && cost.is_empty() && (s.last_ms < from || s.first_ms >= to) {
                continue;
            }
            sum.sessions += 1;
            sum.unreported_sessions += usize::from(spend.is_empty());
            let (id, name) = agent_of(&config, &s.actor);
            let i = match sum.agents.iter().position(|g| g.id == id) {
                Some(i) => i,
                None => {
                    sum.agents.push(UsageGroup::new(&id, &name));
                    sum.agents.len() - 1
                }
            };
            for x in spend {
                sum.agents[i].spend(x);
                sum.tokens.add(&x.tokens);
                sum.turns += usize::from(x.first);
                days.extend(day(x.ts));
                counted = true;
            }
            sum.agents[i].cost.add(&cost);
            sum.cost.add(&cost);
        }
        sum.runs += usize::from(counted);
    }
    UsageGroup::sort(&mut sum.agents);
    sum.estimate = prices.map(|t| t.price(&mut sum.agents));
    sum.active_days = days.len();
    sum.cache_hit_rate = sum.tokens.cache_hit_rate();
    Ok(sum)
}

/// The Agent a run's member runs on, from the run's members snapshot: its agent id and name.
/// Every session's actor is one of its run's members.
fn agent_of(config: &Value, actor: &str) -> (String, String) {
    let member = config["members"].as_array().into_iter().flatten().find(|m| m["id"] == actor);
    match member {
        Some(m) => (m["agent"].as_str().unwrap_or_default().into(), m["agentName"].as_str().unwrap_or_default().into()),
        None => (actor.to_string(), actor.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_kernel::testkit::TestRecords;
    use janus_model::record::{RecordKind, SoloKind};

    const DAY_MS: i64 = 24 * 60 * 60 * 1000;
    use janus_model::record::log::Event;
    use serde_json::json;

    fn ev(seq: i64, ts: i64, kind: &str, actor: &str, to: Option<&str>, subtask: Option<&str>, data: Value) -> Event {
        Event {
            owner: janus_model::record::LogOwner::Run,
            record_id: "r1".into(),
            seq,
            ts,
            kind: kind.into(),
            actor: actor.into(),
            to: to.map(str::to_owned),
            subtask: subtask.map(str::to_owned),
            attempt: subtask.map(|_| 1),
            text: String::new(),
            data: Some(data),
        }
    }

    fn snapshot() -> Value {
        json!({ "members": [
            { "id": "lead", "agent": "codex", "agentName": "Codex" },
            { "id": "m1", "agent": "claude", "agentName": "Claude Code" },
            { "id": "m2", "agent": "codex", "agentName": "Codex" }
        ] })
    }

    #[test]
    fn period_usage_counts_only_its_turns_and_its_part_of_the_cost() {
        let path = janus_base::testkit::scratch::dir("period-usage");
        let db = crate::testkit::db(&janus_base::layout::Layout::new(&path));
        let day = DAY_MS;
        db.insert_record("r1", RecordKind::Goal, "g", "/tmp", &snapshot(), 0).unwrap();
        let events = [
            ev(1, 0, "run.created", "user", None, None, json!({ "goal": "g" })),
            ev(2, 10, "member.status", "lead", None, None, json!({ "session": "lead-1" })),
            ev(3, 20, "session.controls", "lead", None, None, json!({ "model": { "current": "gpt-6" } })),
            // Before the period: not counted.
            ev(
                4,
                day - 1,
                "session.usage",
                "lead",
                None,
                None,
                json!({ "inputTokens": 900, "outputTokens": 100, "totalTokens": 1000 }),
            ),
            ev(
                5,
                day + 10,
                "session.usage",
                "lead",
                None,
                None,
                json!({ "inputTokens": 100, "cachedReadTokens": 800, "outputTokens": 100, "totalTokens": 1000 }),
            ),
            ev(6, day + 20, "attempt.started", "janus", Some("m1"), Some("T1"), json!({ "session": "s1" })),
            ev(
                7,
                day + 30,
                "session.usage",
                "m1",
                None,
                Some("T1"),
                json!({ "used": 100, "size": 1000, "cost": { "amount": 0.5, "currency": "USD" } }),
            ),
            ev(
                8,
                3 * day + 30,
                "session.usage",
                "m1",
                None,
                Some("T1"),
                json!({ "totalTokens": 600, "models": [
                { "model": "opus", "inputTokens": 100, "cachedReadTokens": 300, "outputTokens": 100, "totalTokens": 500 },
                { "model": "haiku", "inputTokens": 80, "outputTokens": 20, "totalTokens": 100 }
            ] }),
            ),
            ev(
                9,
                3 * day + 40,
                "session.usage",
                "m1",
                None,
                Some("T1"),
                json!({ "used": 200, "size": 1000, "cost": { "amount": 0.8, "currency": "USD" } }),
            ),
            ev(10, 3 * day + 50, "attempt.started", "janus", Some("m2"), Some("T2"), json!({ "session": "s2" })),
            // After the period: not counted.
            ev(11, 9 * day, "session.usage", "m1", None, Some("T1"), json!({ "totalTokens": 5000 })),
        ];
        for e in &events {
            db.insert_event(e).unwrap();
        }
        // A run without usage in the period is not read.
        db.insert_record("r2", RecordKind::Goal, "g", "/tmp", &snapshot(), 0).unwrap();
        db.insert_event(&Event {
            record_id: "r2".into(),
            ..ev(1, 0, "session.usage", "lead", None, None, json!({ "totalTokens": 77 }))
        })
        .unwrap();

        let usage = of(&db, day, 8 * day, &TimeZone::UTC, None).unwrap();
        assert!(usage.estimate.is_none(), "no prices synced yet");
        assert_eq!((usage.runs, usage.days, usage.active_days, usage.turns), (1, 7, 2, 2));
        assert_eq!(
            usage.tokens.total,
            Some(1600),
            "one lead turn and one turn by two models; the turns outside are left out"
        );
        assert_eq!((usage.sessions, usage.unreported_sessions), (3, 1), "m2 opened a session and reported nothing");
        assert_eq!(usage.agents.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Codex", "Claude Code"]);
        let codex = &usage.agents[0];
        assert_eq!((codex.tokens.total, codex.models[0].model.as_str(), codex.turns), (Some(1000), "gpt-6", 1));
        let claude = &usage.agents[1];
        assert_eq!(
            claude.models.iter().map(|m| (m.model.as_str(), m.tokens.total)).collect::<Vec<_>>(),
            [("opus", Some(500)), ("haiku", Some(100))]
        );
        assert_eq!(
            (claude.cost.lines[0].currency.as_str(), claude.cost.lines[0].amount),
            ("USD", 0.8),
            "both readings fall in the period"
        );
        // The cache hit rate: 1,100 cache reads of 1,380 prompt tokens.
        assert!((usage.cache_hit_rate.unwrap() - 1100.0 / 1380.0).abs() < 1e-9, "{:?}", usage.cache_hit_rate);

        // A later period starts from the running cost reached before it, and a time zone moves days.
        let late = of(&db, 3 * day + 35, 8 * day, &TimeZone::UTC, None).unwrap();
        assert!(
            (late.cost.lines[0].amount - 0.3).abs() < 1e-9,
            "0.8 reached in it minus 0.5 before it: {:?}",
            late.cost
        );
        assert_eq!(late.tokens.total, None, "no turn in it");
        assert_eq!(of(&db, day, 8 * day, &TimeZone::fixed(jiff::tz::offset(23)), None).unwrap().active_days, 2);
        // With prices, each model line is priced at its list price and the rest are counted.
        let table = Table::from_models_dev(
            &json!({ "anthropic": { "models": { "opus": { "cost": { "input": 5, "output": 25, "cache_read": 0.5 } } } } }),
            1,
        );
        let priced = of(&db, day, 8 * day, &TimeZone::UTC, Some(&table)).unwrap();
        let e = priced.estimate.unwrap();
        let opus = (100.0 * 5.0 + 100.0 * 25.0 + 300.0 * 0.5) / 1e6;
        assert!((e.amount - opus).abs() < 1e-12, "{e:?}");
        assert_eq!((e.unpriced_turns, e.unpriced_models.len()), (2, 2), "gpt-6 and haiku have no price here: {e:?}");
        assert_eq!(priced.agents[1].estimate, Some(opus));
        let _ = std::fs::remove_dir_all(path);
    }

    /// A session that never reported usage still counts in the period's usage, as not reported,
    /// the way the run's own ledger counts it (FL-16).
    #[test]
    fn a_session_that_reported_nothing_counts_as_not_reported() {
        let path = janus_base::testkit::scratch::dir("period-usage-silent");
        let db = crate::testkit::db(&janus_base::layout::Layout::new(&path));
        db.insert_record("r1", RecordKind::Solo(SoloKind::Chat), "", "/tmp", &snapshot(), 0).unwrap();
        let t = 10 * DAY_MS;
        for e in [
            ev(1, t, "run.created", "user", None, None, json!({ "kind": "chat" })),
            ev(2, t + 1, "member.status", "lead", None, None, json!({ "status": "thinking", "session": "s1" })),
            ev(
                3,
                t + 2,
                "session.prompt",
                "janus",
                Some("lead"),
                None,
                json!({ "channel": "followup", "session": "s1", "prompt": "你好" }),
            ),
            ev(4, t + 3, "member.message", "lead", None, None, json!({ "text": "回复" })),
        ] {
            db.insert_event(&e).unwrap();
        }
        let ledger = crate::usage::ledger(&db.events("r1", 0).unwrap());
        let usage = of(&db, t - DAY_MS, t + DAY_MS, &TimeZone::UTC, None).unwrap();
        assert_eq!(ledger.sessions.len(), 1, "the run's own ledger has the session");
        assert_eq!((usage.sessions, usage.unreported_sessions), (1, 1), "and so does the usage, as not reported");
        let _ = std::fs::remove_dir_all(path);
    }
}
