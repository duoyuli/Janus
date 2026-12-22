//! Data version 137: what the independent verifications and the acceptance checks of goal runs left
//! in the log becomes what the critiques write today. A verification (a subtask with `verifies`)
//! is a critique of that subtask; one that did not approve the work raised an issue, which a later
//! one that approved it, or that found something else, resolved. The result check of an ordinary
//! subtask is no event of its own any more: what failed it is said where the attempt failed. What
//! a verification judged stays readable, in its summary.
//!
//! No event is added, since the places in a run's log (`seq`) are taken: an issue is written over
//! one of the two events the verification's own result check left just before its conclusion.

use anyhow::Result;
use rusqlite::{Transaction, params};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// One event this step reads, and may write over or remove.
struct Row {
    rowid: i64,
    kind: String,
    actor: String,
    subtask: Option<String>,
    attempt: Option<i64>,
    text: String,
    data: Value,
    /// Not in the log any more.
    gone: bool,
    changed: bool,
}

/// What a verification judged, as it is said in front of its summary.
fn judged(verdict: &str) -> &'static str {
    match verdict {
        "approved" => "判定：通过",
        "rejected" => "判定：需要修改",
        _ => "判定：证据不足",
    }
}

pub fn verifications_become_critiques(tx: &Transaction) -> Result<usize> {
    let runs: Vec<String> = tx
        .prepare(
            "SELECT DISTINCT record_id FROM events WHERE type LIKE 'verification.%' OR type = 'orchestration.accepted'
             OR (type IN ('result.submitted', 'subtask.succeeded', 'context.handoff', 'subtask.blocked')
                 AND data LIKE '%\"verdict\"%')
             OR (type IN ('subtask.reopened', 'attempt.started') AND data LIKE '%\"target.reworked\"%')
             OR (type = 'run.delivered' AND data LIKE '%\"verifications\"%')",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for run in runs {
        let mut log = Log::read(tx, &run)?;
        log.rewrite();
        changed += log.write(tx)?;
    }
    tx.execute_batch("DROP TABLE IF EXISTS verifications;")?;
    Ok(changed)
}

/// One run's events of the kinds above, in order, and what they say so far.
#[derive(Default)]
struct Log {
    rows: Vec<Row>,
    /// Each verification: the subtask it verifies and who is on it.
    verifies: HashMap<String, (String, String)>,
    /// The issues raised and not resolved yet, with the verification that raised each.
    open: Vec<(String, Value)>,
    issues: usize,
}

impl Log {
    fn read(tx: &Transaction, run: &str) -> Result<Log> {
        let rows = tx
            .prepare(
                "SELECT rowid, type, actor, subtask, attempt, text, data FROM events WHERE record_id = ?1 AND type IN
                 ('orchestration.accepted', 'verification.started', 'verification.passed', 'verification.failed',
                  'attempt.started', 'attempt.failed', 'result.submitted', 'subtask.succeeded', 'subtask.reopened',
                  'subtask.blocked', 'context.handoff', 'run.delivered') ORDER BY seq",
            )?
            .query_map([run], |r| {
                Ok(Row {
                    rowid: r.get(0)?,
                    kind: r.get(1)?,
                    actor: r.get(2)?,
                    subtask: r.get(3)?,
                    attempt: r.get(4)?,
                    text: r.get(5)?,
                    data: r
                        .get::<_, Option<String>>(6)?
                        .and_then(|d| serde_json::from_str(&d).ok())
                        .unwrap_or(Value::Null),
                    gone: false,
                    changed: false,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Log { rows, ..Log::default() })
    }

    fn write(self, tx: &Transaction) -> Result<usize> {
        let mut changed = 0;
        for r in self.rows {
            changed += match (r.gone, r.changed) {
                (true, _) => tx.execute("DELETE FROM events WHERE rowid = ?1", [r.rowid])?,
                (false, true) => tx.execute(
                    "UPDATE events SET type = ?1, actor = ?2, subtask = ?3, attempt = ?4, text = ?5, data = ?6
                     WHERE rowid = ?7",
                    params![r.kind, r.actor, r.subtask, r.attempt, r.text, r.data.to_string(), r.rowid],
                )?,
                (false, false) => 0,
            };
        }
        Ok(changed)
    }

    fn rewrite(&mut self) {
        for i in 0..self.rows.len() {
            match self.rows[i].kind.as_str() {
                "orchestration.accepted" => self.accepted(i),
                "verification.failed" => self.failed_check(i),
                "subtask.succeeded" => self.concluded(i),
                "result.submitted" => _ = self.judgement_in_words(i),
                "context.handoff" | "subtask.blocked" => self.drop_field(i, "verdict"),
                "attempt.started" => {
                    if let Some(reopen) = self.rows[i].data.get_mut("reopen").and_then(Value::as_object_mut)
                        && reopened(reopen, false)
                    {
                        self.rows[i].changed = true;
                    }
                }
                "subtask.reopened" => self.reopened(i),
                "run.delivered" => self.delivered(i),
                _ => {}
            }
        }
        // The events of the result checks that no issue took the place of.
        for r in self.rows.iter_mut().filter(|r| r.kind.starts_with("verification.")) {
            r.gone = true;
        }
    }

    fn drop_field(&mut self, i: usize, field: &str) {
        let r = &mut self.rows[i];
        r.changed |= r.data.as_object_mut().and_then(|d| d.remove(field)).is_some();
    }

    fn accepted(&mut self, i: usize) {
        self.drop_field(i, "plannedSeq");
        let r = &mut self.rows[i];
        for def in r.data.get_mut("subtasks").and_then(Value::as_array_mut).into_iter().flatten() {
            let id = def["id"].as_str().unwrap_or_default().to_string();
            let member = def["member"].as_str().unwrap_or("janus").to_string();
            let Some(verifies) = def.as_object_mut().and_then(|d| d.remove("verifies")) else { continue };
            r.changed = true;
            if let Some(target) = verifies.as_str().filter(|t| !t.is_empty()) {
                def["critique"] = json!({ "round": 1, "target": target });
                self.verifies.insert(id, (target.to_string(), member));
            }
        }
    }

    /// What failed a result check goes to the attempt it failed.
    fn failed_check(&mut self, i: usize) {
        let failures = self.rows[i].data["failures"].clone();
        let (subtask, attempt) = (self.rows[i].subtask.clone(), self.rows[i].attempt);
        let same = |r: &&mut Row| r.subtask == subtask && r.attempt == attempt && r.kind == "attempt.failed";
        if let Some(r) = self.rows[i..].iter_mut().find(same)
            && failures.is_array()
            && let Some(d) = r.data.as_object_mut()
        {
            d.entry("failures").or_insert(failures);
            r.changed = true;
        }
    }

    /// What a verification judged goes in front of its summary.
    fn judgement_in_words(&mut self, i: usize) -> Option<String> {
        let r = &mut self.rows[i];
        let verdict = r.data.as_object_mut()?.remove("verdict")?.as_str().map(str::to_owned);
        r.changed = true;
        let verdict = verdict?;
        let said = r.data["summary"].as_str().unwrap_or_default();
        r.data["summary"] = json!(match said.is_empty() {
            true => judged(&verdict).to_string(),
            false => format!("{}。{said}", judged(&verdict)),
        });
        Some(verdict)
    }

    /// A finished subtask: when it is a verification, what it judged becomes the state of the
    /// issue it raised, over the two events its own result check left.
    fn concluded(&mut self, i: usize) {
        let said = self.rows[i].data["summary"].as_str().unwrap_or_default().to_string();
        let basis = basis(&self.rows[i].data);
        let Some(verdict) = self.judgement_in_words(i) else { return };
        let Some(id) = self.rows[i].subtask.clone() else { return };
        let Some((target, member)) = self.verifies.get(&id).cloned() else { return };
        let attempt = self.rows[i].attempt;
        let place = |rows: &[Row], kind: &str| {
            rows[..i]
                .iter()
                .rposition(|r| r.kind == kind && r.subtask.as_deref() == Some(id.as_str()) && r.attempt == attempt)
        };
        let (Some(started), Some(passed)) =
            (place(&self.rows, "verification.started"), place(&self.rows, "verification.passed"))
        else {
            return;
        };
        let approved = verdict == "approved";
        if let Some(at) = self.open.iter().position(|(by, _)| *by == id) {
            let (_, issue) = self.open.remove(at);
            let issue = issue["id"].as_str().unwrap_or_default().to_string();
            let at = if approved { passed } else { started };
            let data = json!({ "id": issue, "critique": id });
            self.write_over(at, "issue.resolved", &member, format!("{issue} 已经解决"), data);
        }
        if approved {
            return;
        }
        self.issues += 1;
        let issue = format!("I{}", self.issues);
        let what = if said.trim().is_empty() { format!("{id} 没有确认 {target} 的结果") } else { said };
        let basis = basis.unwrap_or_else(|| format!("见 {id} 的结果"));
        let text = format!("{issue}：{}", first_words(&what));
        let data = json!({ "id": issue, "what": what, "basis": basis, "subtask": target, "critique": id });
        let mut kept = data.clone();
        kept["by"] = json!(member);
        self.open.push((id, kept));
        self.write_over(passed, "issue.raised", &member, text, data);
    }

    fn write_over(&mut self, at: usize, kind: &str, actor: &str, text: String, data: Value) {
        let r = &mut self.rows[at];
        (r.kind, r.actor, r.text, r.data) = (kind.into(), actor.into(), text, data);
        (r.subtask, r.attempt, r.changed) = (None, None, true);
    }

    fn reopened(&mut self, i: usize) {
        let r = &mut self.rows[i];
        let Some(d) = r.data.as_object_mut() else { return };
        r.changed |= reopened(d, true);
        // Who the lead gave a verification to is who raises what it finds from here on.
        if let (Some(v), Some(m)) =
            (r.subtask.as_ref().and_then(|s| self.verifies.get_mut(s)), r.data["member"].as_str())
        {
            v.1 = m.to_string();
        }
    }

    fn delivered(&mut self, i: usize) {
        let r = &mut self.rows[i];
        let mut unconfirmed: Vec<String> = vec![];
        for a in r.data.get_mut("acceptance").and_then(Value::as_array_mut).into_iter().flatten() {
            let Some(a) = a.as_object_mut() else { continue };
            r.changed |= a.remove("unverified").is_some();
            let Some(verifications) = a.remove("verifications") else { continue };
            r.changed = true;
            let failed = |v: &&Value| v["passed"] != json!(true);
            let names = verifications.as_array().into_iter().flatten().filter(failed);
            unconfirmed.extend(names.filter_map(|v| v["subtask"].as_str().map(str::to_owned)));
        }
        if r.changed && r.data.get("issues").is_none() {
            let open = self.open.iter().filter(|(by, _)| unconfirmed.contains(by)).map(|(_, issue)| issue.clone());
            r.data["issues"] = Value::Array(open.collect());
        }
    }
}

/// What a reopening (`subtask.reopened`, or `attempt.started`'s `reopen`) says of a verification:
/// a verification done again once its subtask was is one whose upstream was, and the one whose
/// findings a rework was about is named in the lead's note, where there is one (`noted`). Whether
/// it said any of it.
fn reopened(d: &mut Map<String, Value>, noted: bool) -> bool {
    if d.get("reason") == Some(&json!("target.reworked")) {
        d.insert("reason".into(), json!("upstream.retry"));
        let target = d.remove("target").unwrap_or_default();
        d.insert("upstream".into(), target);
        return true;
    }
    if d.get("reason").is_none_or(|r| r != "lead.retry" && r != "lead.reassign") {
        return false;
    }
    let Some(from) = d.remove("from") else { return false };
    if let Some(from) = from.as_str().filter(|_| noted) {
        let about = format!("按 {from} 的意见做");
        let note = match d.get("note").and_then(Value::as_str).filter(|n| !n.is_empty()) {
            Some(note) => format!("{about}。{note}"),
            None => about,
        };
        d.insert("note".into(), json!(note));
    }
    true
}

/// The start of what an issue says, on one line, for the log's own line about it.
fn first_words(what: &str) -> String {
    let line = what.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.chars().count() > 80 {
        true => line.chars().take(80).chain(['…']).collect(),
        false => line,
    }
}

/// What a verification's conclusion rests on: the criteria it found unmet with the evidence of
/// each, or else its evidence; none when it kept neither.
fn basis(d: &Value) -> Option<String> {
    let unmet: Vec<String> = d["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["passed"] != json!(true))
        .filter_map(|c| {
            let criterion = c["criterion"].as_str().filter(|s| !s.is_empty())?;
            Some(match c["evidence"].as_str().filter(|s| !s.is_empty()) {
                Some(evidence) => format!("{criterion}：{evidence}"),
                None => criterion.to_string(),
            })
        })
        .collect();
    let lines = match unmet.is_empty() {
        true => d["evidence"].as_array().into_iter().flatten().filter_map(|e| e.as_str().map(str::to_owned)).collect(),
        false => unmet,
    };
    (!lines.is_empty()).then(|| lines.join("；"))
}
