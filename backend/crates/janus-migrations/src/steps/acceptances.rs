//! Data version 140, after the results (`steps::results`): a run ends with its delivery, and
//! nobody accepts one any more. An accepted run is a delivered one the person has seen. The
//! acceptance that brought a result back is a merge the person asked for (`run.merged`), one that
//! brought none is them having asked (`run.merge_asked`); either names the issues open then, which
//! stay let be. No event is added or removed: the places in a run's log (`seq`) are taken.

use anyhow::Result;
use rusqlite::{Transaction, params};
use serde_json::{Map, Value, json};

pub fn deliveries_are_not_accepted(tx: &Transaction) -> Result<usize> {
    let mut changed = seen(tx)?;
    changed += tx.execute("UPDATE runs SET status = 'delivered' WHERE status = 'accepted'", [])?;
    changed += tx.execute(
        "UPDATE events SET text = replace(text, 'accepted', 'delivered'), data = json_set(data, '$.status', 'delivered')
         WHERE type = 'loop.dispatch_ended' AND json_valid(data) AND json_extract(data, '$.status') = 'accepted'",
        [],
    )?;
    changed += tx.execute(
        "UPDATE events SET data = json_remove(data, '$.reason')
         WHERE type = 'decision.withdrawn' AND json_valid(data) AND json_extract(data, '$.reason') = 'accepted'",
        [],
    )?;
    changed += tx.execute(
        "UPDATE events SET data = json_remove(data, '$.at')
         WHERE type = 'run.merge_handed_back' AND json_valid(data) AND json_extract(data, '$.at') IS NOT NULL",
        [],
    )?;
    let runs: Vec<(String, bool)> = tx
        .prepare(
            "SELECT DISTINCT e.record_id, COALESCE(CASE WHEN json_valid(r.snapshot) THEN json_extract(r.snapshot, '$.language') END = 'en', 0)
             FROM events e LEFT JOIN runs r ON r.id = e.record_id WHERE e.type = 'run.accepted'",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (run, en) in runs {
        changed += acceptances(tx, &run, en)?;
    }
    Ok(changed)
}

/// The person accepted these runs, so they know of their latest delivery: its inbox entry is one
/// they have looked at.
fn seen(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute(
        "INSERT OR REPLACE INTO inbox_marks (key, run, state, snoozed_until)
         SELECT r.id || '/delivered-' || COUNT(*), r.id, 'ignored', NULL
         FROM runs r JOIN events e ON e.record_id = r.id AND e.type = 'run.delivered'
         WHERE r.status = 'accepted' GROUP BY r.id",
        [],
    )?)
}

/// Write each `run.accepted` of `run` as what it did.
fn acceptances(tx: &Transaction, run: &str, en: bool) -> Result<usize> {
    let rows: Vec<(i64, String, Option<String>)> = tx
        .prepare(
            "SELECT rowid, type, data FROM events WHERE record_id = ?1 AND type IN
             ('issue.raised', 'issue.resolved', 'run.delivered', 'run.merged', 'run.accepted') ORDER BY seq",
        )?
        .query_map([run], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut open: Vec<String> = vec![];
    // Whether the latest delivery left its result on no branch.
    let mut waiting = false;
    let mut changed = 0;
    for (rowid, kind, data) in rows {
        let data = data.and_then(|d| serde_json::from_str::<Value>(&d).ok());
        let mut d = data.and_then(|d| d.as_object().cloned()).unwrap_or_default();
        let id = d.get("id").and_then(Value::as_str).unwrap_or_default();
        match kind.as_str() {
            "issue.raised" => open.push(id.to_owned()),
            "issue.resolved" => open.retain(|i| i != id),
            "run.delivered" => {
                let state = d.get("merge").and_then(|m| m["state"].as_str()).unwrap_or_default();
                waiting = matches!(state, "held" | "conflict" | "blocked" | "resolving");
            }
            "run.merged" => waiting = false,
            _ => {
                let kind = if d.get("result").is_some_and(Value::is_string) {
                    if waiting {
                        d.insert("note".into(), json!(note(&d, en)));
                    }
                    waiting = false;
                    "run.merged"
                } else {
                    "run.merge_asked"
                };
                d.insert("acceptedIssues".into(), json!(open));
                changed += tx.execute(
                    "UPDATE events SET type = ?1, data = ?2 WHERE rowid = ?3",
                    params![kind, Value::Object(d).to_string(), rowid],
                )?;
                open.clear();
            }
        }
    }
    Ok(changed)
}

/// Where the result that waited is since, in place of what its delivery said.
fn note(d: &Map<String, Value>, en: bool) -> String {
    let text = |key: &str| d.get(key).and_then(Value::as_str).unwrap_or_default();
    let (branch, commit) = (text("branch"), text("result").chars().take(8).collect::<String>());
    match en {
        true => format!("The result is merged into {branch} (commit {commit})."),
        false => format!("结果已合并到 {branch}（提交 {commit}）。"),
    }
}
