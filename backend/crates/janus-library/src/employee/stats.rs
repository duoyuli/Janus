//! How each employee's subtasks went in recent runs, for choosing its agent and model or rewriting its
//! instructions.

use crate::Library;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::event_data::failures_in;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;

impl Library {
    /// How each employee's subtasks went in recent runs (the ones `runs()` lists): how many finished,
    /// passed on their first attempt, failed verification, and how long a success took. The
    /// numbers behind choosing an employee's agent and model, or rewriting its instructions.
    // @project-doc docs/domains/20261031-agents_and_employees.md#employee_stats
    pub fn employee_stats(&self) -> Result<Value> {
        let mut out: HashMap<String, EmployeeStat> = HashMap::new();
        let runs = self.k.db.records(RecordKind::Goal)?;
        for r in &runs {
            let run_id = r.id.as_str();
            let employee_of: HashMap<String, String> = r.snapshot["members"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| m["lead"] != true)
                .filter_map(|m| Some((m["id"].as_str()?.to_string(), m["employee"].as_str()?.to_string())))
                .collect();
            let events = self.k.db.events_of_kinds(run_id, OUTCOME_EVENTS)?;
            for stat in subtask_outcomes(&events).into_values() {
                let Some(employee) = stat.member.as_ref().and_then(|a| employee_of.get(a)) else { continue };
                let s = out.entry(employee.clone()).or_default();
                match stat.outcome {
                    Some(true) => {
                        s.succeeded += 1;
                        if stat.attempts == 1 && stat.verification_failures == 0 {
                            s.first_pass += 1;
                        }
                        if let (Some(a), Some(b)) = (stat.started, stat.ended) {
                            s.success_ms += b - a;
                        }
                    }
                    Some(false) => s.failed += 1,
                    None => continue,
                }
                if stat.verification_failures > 0 {
                    s.verification_failed += 1;
                }
            }
        }
        let employees: serde_json::Map<String, Value> = out
            .into_iter()
            .map(|(k, s)| {
                let done = s.succeeded + s.failed;
                (k, json!({
                    "subtasks": done, "succeeded": s.succeeded, "failed": s.failed, "firstPass": s.first_pass,
                    "verificationFailed": s.verification_failed,
                    "avgMinutes": if s.succeeded > 0 { (s.success_ms as f64 / s.succeeded as f64 / 60000.0 * 10.0).round() / 10.0 } else { 0.0 },
                }))
            })
            .collect();
        Ok(json!({ "runs": runs.len(), "employees": employees }))
    }
}

#[derive(Default)]
pub(crate) struct EmployeeStat {
    succeeded: i64,
    failed: i64,
    first_pass: i64,
    verification_failed: i64,
    success_ms: i64,
}

/// How one subtask went, read from a run's events.
#[derive(Default)]
pub(crate) struct SubtaskOutcome {
    member: Option<String>,
    attempts: i64,
    verification_failures: i64,
    started: Option<i64>,
    ended: Option<i64>,
    /// Some(true) succeeded, Some(false) failed or cancelled after trying, None never finished.
    outcome: Option<bool>,
}

/// The events `subtask_outcomes` reads: a run's conversations are most of its log and none of these.
const OUTCOME_EVENTS: &[EventKind] = &[
    EventKind::SubtaskAssigned,
    EventKind::AttemptStarted,
    EventKind::AttemptFailed,
    EventKind::SubtaskSucceeded,
    EventKind::SubtaskFailed,
    EventKind::SubtaskReopened,
];

pub(crate) fn subtask_outcomes(events: &[Event]) -> HashMap<String, SubtaskOutcome> {
    let mut out: HashMap<String, SubtaskOutcome> = HashMap::new();
    for e in events {
        let Some(subtask) = e.subtask.as_deref() else { continue };
        let d = e.data.as_ref().unwrap_or(&Value::Null);
        // Finding fault with others' work is not a subtask of its own.
        if d["critique"].is_object() {
            out.remove(subtask);
            continue;
        }
        let t = out.entry(subtask.to_string()).or_default();
        match e.kind() {
            EventKind::SubtaskAssigned => t.member = e.to.clone().or(t.member.take()),
            EventKind::AttemptStarted => {
                t.attempts += 1;
                t.started.get_or_insert(e.ts);
                if t.member.is_none() {
                    t.member = e.to.clone();
                }
            }
            EventKind::AttemptFailed if !failures_in(d).is_empty() => t.verification_failures += 1,
            EventKind::SubtaskSucceeded => {
                t.outcome = Some(true);
                t.ended = Some(e.ts);
            }
            EventKind::SubtaskFailed => t.outcome = Some(false),
            // A retry starts the count again: what matters is how the subtask finally went.
            EventKind::SubtaskReopened => t.outcome = None,
            _ => {}
        }
    }
    out
}

/// The line under a digital employee's name in its editor: how its subtasks went in the recent
/// runs, e.g. "最近 27 个任务：10 个子任务 · 首次通过 70% · 成功平均 5.2 分钟". None when it had none.
pub fn stat_line(x: &Value, runs: i64, lang: Lang) -> Option<String> {
    let subtasks = x["subtasks"].as_i64().filter(|t| *t > 0)?;
    let pct = (x["firstPass"].as_i64().unwrap_or(0) as f64 / subtasks as f64 * 100.0).round() as i64;
    let mut parts = vec![
        tr!(lang, "{subtasks} 个子任务", "Subtasks: {subtasks}"),
        tr!(lang, "首次通过 {pct}%", "Passed first time: {pct}%"),
    ];
    let failed = x["failed"].as_i64().unwrap_or(0);
    if failed > 0 {
        parts.push(tr!(lang, "失败 {failed}", "Failures: {failed}"));
    }
    let unverified = x["verificationFailed"].as_i64().unwrap_or(0);
    if unverified > 0 {
        parts.push(tr!(lang, "验证没通过 {unverified}", "Verification failures: {unverified}"));
    }
    if let Some(m) = x["avgMinutes"].as_f64().filter(|m| *m > 0.0) {
        parts.push(tr!(lang, "成功平均 {m} 分钟", "Average successful run: {m} min"));
    }
    let parts = parts.join(" · ");
    Some(tr!(lang, "最近 {runs} 个任务：{parts}", "Last {runs} runs: {parts}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::lang::Lang::{En, Zh};

    #[test]
    fn a_stat_line_counts_what_went_well_and_what_did_not() {
        assert_eq!(stat_line(&json!({ "subtasks": 0 }), 3, Zh), None);
        let x = json!({ "subtasks": 10, "firstPass": 7, "failed": 2, "verificationFailed": 0, "avgMinutes": 5.2 });
        assert_eq!(
            stat_line(&x, 27, Zh).unwrap(),
            "最近 27 个任务：10 个子任务 · 首次通过 70% · 失败 2 · 成功平均 5.2 分钟"
        );
        let y = json!({ "subtasks": 3, "firstPass": 1, "failed": 0, "verificationFailed": 1, "avgMinutes": 0.0 });
        assert_eq!(
            stat_line(&y, 5, En).unwrap(),
            "Last 5 runs: Subtasks: 3 · Passed first time: 33% · Verification failures: 1"
        );
    }
}
