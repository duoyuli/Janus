//! How the tokens a session used are on record (180).

use anyhow::Result;
use rusqlite::{Transaction, params};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

const COUNTS: [&str; 6] =
    ["inputTokens", "outputTokens", "totalTokens", "cachedReadTokens", "cachedWriteTokens", "thoughtTokens"];

/// A session of a record: whose, and its native id.
type Session = (String, String);

/// Data version 180: a `session.usage` says what was used since the one before. Up to then the sessions of
/// Claude Code and Codex had readings of the agent's own records (`source: "records"`), running totals by
/// model, beside which what their prompts' responses said did not count.
pub fn readings_say_what_was_used(tx: &Transaction) -> Result<usize> {
    let mut records = tx.prepare(
        "SELECT DISTINCT record_id FROM events WHERE type = 'session.usage'
           AND CASE WHEN json_valid(data) THEN json_extract(data, '$.source') = 'records' ELSE 0 END",
    )?;
    let records: Vec<String> = records.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for record in records {
        for (rowid, data) in of_record(tx, &record)? {
            tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![data.to_string(), rowid])?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// The usage events of `record` that read otherwise now.
fn of_record(tx: &Transaction, record: &str) -> Result<Vec<(i64, Value)>> {
    let mut events = tx.prepare(
        "SELECT rowid, type, actor, to_member, subtask, attempt, data FROM events WHERE record_id = ?1
           AND type IN ('session.usage', 'attempt.started', 'member.status') AND json_valid(data) ORDER BY seq",
    )?;
    let mut usage: Vec<(i64, Option<Session>, Value)> = vec![];
    // The session each actor is in, by subtask and attempt: events that name none are of that one.
    let mut current: HashMap<(String, Option<String>, Option<i64>), String> = HashMap::new();
    let mut rows = events.query([record])?;
    while let Some(r) = rows.next()? {
        let (rowid, kind, actor, to): (i64, String, String, Option<String>) =
            (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
        let (subtask, attempt): (Option<String>, Option<i64>) = (r.get(4)?, r.get(5)?);
        let data: Value = serde_json::from_str(&r.get::<_, String>(6)?)?;
        let starts = kind == "attempt.started";
        let actor = if starts { to.unwrap_or(actor) } else { actor };
        let sid = data["session"].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        let place = (actor.clone(), subtask, attempt);
        if kind == "session.usage" {
            let sid = sid.or_else(|| current.get(&place).cloned());
            usage.push((rowid, sid.map(|sid| (actor, sid)), data));
        } else if let Some(sid) = sid {
            current.insert(place, sid);
        } else if starts {
            current.remove(&place);
        }
    }
    let read = |d: &Value| d["source"] == "records";
    let recorded: HashSet<Session> = usage.iter().filter(|(.., d)| read(d)).filter_map(|(_, s, _)| s.clone()).collect();
    let mut before: HashMap<(Session, String), Map<String, Value>> = HashMap::new();
    let mut open: HashSet<Session> = HashSet::new();
    let mut out = vec![];
    for (rowid, session, mut data) in usage {
        let Some(session) = session.filter(|s| recorded.contains(s)) else { continue };
        if !read(&data) {
            // What the response said again. Its context and cost stay.
            let d = data.as_object_mut();
            let had = d.map_or(0, |d| COUNTS.iter().chain(&["models"]).filter(|k| d.remove(**k).is_some()).count());
            if had > 0 {
                out.push((rowid, data));
            }
            continue;
        }
        let mut models = vec![];
        for row in data["models"].as_array().into_iter().flatten() {
            let model = row["model"].as_str().unwrap_or_default().to_owned();
            let more = rise(before.entry((session.clone(), model)).or_default(), row);
            if more["totalTokens"].as_i64().unwrap_or(0) > 0 {
                models.push(more);
            }
        }
        let used = !models.is_empty();
        let mut now = json!({ "session": session.1, "models": models });
        if used && !open.insert(session.clone()) {
            now["sameTurn"] = json!(true);
        }
        if data["turnEnded"] == true {
            open.remove(&session);
        }
        out.push((rowid, now));
    }
    Ok(out)
}

/// What `reading`, a model's running total, says was used since the one `before`, which it becomes: a count
/// below the one before started again, and a zero after one is no count.
fn rise(before: &mut Map<String, Value>, reading: &Value) -> Value {
    let mut more = json!({ "model": reading["model"] });
    for key in COUNTS {
        let Some(now) = reading[key].as_i64() else {
            more[key] = Value::Null;
            continue;
        };
        let was = before.get(key).and_then(Value::as_i64).unwrap_or(0);
        if now <= 0 && was > 0 {
            more[key] = json!(0);
            continue;
        }
        more[key] = json!(if now < was { now } else { now - was });
        before.insert(key.into(), json!(now));
    }
    more
}
