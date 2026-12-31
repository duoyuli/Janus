//! The project Loops. Data version 134: a Loop says who watches and who gets what it finds, and a chat may
//! be one a Loop opened. Data version 168: the liaison does what every Loop is for, and hands work out as
//! in a chat. Data version 171: a team's goal keeps what the Loop that handed it out is called.

use super::super::try_edit_configs;
use super::add_columns;
use anyhow::Result;
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};

/// A Loop was watched by whoever was in charge of its project when it was made, and gave what it
/// found to its team (data version 132 says so in `to`), or to whom the project's work went to. Its session kept the one it was made with, so that is
/// who watches now; the project's says so only where the session names nobody who is still there.
pub fn loops_say_who_watches_and_who_gets_it(tx: &Transaction) -> Result<usize> {
    add_columns(tx, "solos", &[("loop_id", "TEXT"), ("dispatch_key", "TEXT"), ("source_url", "TEXT")])?;
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS solos_loop ON solos (loop_id, created_at) WHERE loop_id IS NOT NULL;
         CREATE UNIQUE INDEX IF NOT EXISTS solos_dispatch_key
           ON solos (CASE WHEN json_valid(snapshot) THEN json_extract(snapshot, '$.project.id') END, origin, dispatch_key) WHERE dispatch_key IS NOT NULL;",
    )?;
    let config = |kind: &str, id: &str| -> Result<Option<Value>> {
        let data: Option<String> = tx
            .query_row("SELECT data FROM configs WHERE kind = ?1 AND id = ?2", params![kind, id], |r| r.get(0))
            .optional()?;
        Ok(data.and_then(|d| serde_json::from_str(&d).ok()))
    };
    try_edit_configs(tx, "loop", |_, def| {
        if def.contains_key("by") {
            return Ok(false);
        }
        let text = |k: &str| def.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let who = match def.get("to") {
            Some(to) => to.clone(),
            None => config("project", &text("project"))?.map(|p| p["who"].clone()).unwrap_or_default(),
        };
        let by = match session_member(tx, &text("solo"))? {
            Some((kind, id)) if config(kind, &id)?.is_some() => json!({ kind: id }),
            _ => match who["preset"].as_str() {
                Some(id) => config("preset", id)?.map(|p| p["lead"].clone()).unwrap_or_default(),
                None if who["team"].is_object() => who["team"]["lead"].clone(),
                None => who.clone(),
            },
        };
        def.insert("by".into(), if by.is_object() { by } else { json!({ "employee": "" }) });
        def.insert("to".into(), who);
        Ok(true)
    })
}

/// Who holds session `solo`: a digital employee or an Agent itself, by kind and id.
fn session_member(tx: &Transaction, solo: &str) -> Result<Option<(&'static str, String)>> {
    let snapshot: Option<String> =
        tx.query_row("SELECT snapshot FROM solos WHERE id = ?1", [solo], |r| r.get(0)).optional()?;
    let snapshot: Value = snapshot.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let member = &snapshot["members"][0];
    let of = |kind| member[kind].as_str().filter(|id| !id.is_empty()).map(|id| (kind, id.to_string()));
    Ok(of("employee").or_else(|| of("agent")))
}

/// The liaison does what every Loop is for, so none says who watches (`by`) or who gets what it finds
/// (`to`). One that only told the person says so in its prompt, where they can take it out. One the liaison
/// watched already opens a new session at its next wake, as the others do by themselves: the old one was
/// told of tools that are not there now. What came back to a Loop before reads as what comes back now.
/// Done already, nothing is left to do, so it can run again.
pub fn the_liaison_does_them(tx: &Transaction) -> Result<usize> {
    let mut told_anew = vec![];
    let changed = try_edit_configs(tx, "loop", |_, def| {
        let (by, to) = (def.remove("by"), def.remove("to"));
        if by.is_none() && to.is_none() {
            return Ok(false);
        }
        let solo = def.get("solo").and_then(Value::as_str).unwrap_or_default().to_string();
        let snapshot: Option<String> =
            tx.query_row("SELECT snapshot FROM solos WHERE id = ?1", [&solo], |r| r.get(0)).optional()?;
        let snapshot: Value = snapshot.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        if to.is_none_or(|to| to.is_null()) {
            let only = match snapshot["language"].as_str() {
                Some("en") => "Only tell me; do not hand work out.",
                _ => "只告诉我，不派活。",
            };
            let prompt = def.get("prompt").and_then(Value::as_str).unwrap_or_default();
            let prompt = format!("{}\n\n{only}", prompt.trim_end());
            def.insert("prompt".into(), json!(prompt));
        }
        if snapshot["members"][0]["fixed"] == "liaison" {
            told_anew.push((solo, by.unwrap_or_default(), snapshot["members"][0]["name"].clone()));
        }
        Ok(true)
    })?;
    for (solo, by, name) in told_anew {
        let data = json!({ "by": by, "name": name, "why": "dispatches" });
        tx.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner)
             SELECT record_id, MAX(seq) + 1, MAX(ts), 'loop.handed_over', 'janus', '改了怎么派活，用新的会话，带上之前的对话', ?2, 'solo'
             FROM events WHERE record_id = ?1 AND EXISTS (SELECT 1 FROM events WHERE record_id = ?1 AND type = 'loop.woke')
             GROUP BY record_id",
            params![solo, data.to_string()],
        )?;
    }
    Ok(changed + what_came_back_reads_as_now(tx)?)
}

/// `loop.dispatch_ended` said which run or chat it was, its key, and how it ended; now it says what a chat
/// is told of work that came back (`HandedBack`). `until` is the last of the work's log before the Loop said
/// more there, so none of what a Loop heard is told it again.
fn what_came_back_reads_as_now(tx: &Transaction) -> Result<usize> {
    let ended: Vec<(String, i64, i64, String)> = tx
        .prepare("SELECT record_id, seq, ts, data FROM events WHERE type = 'loop.dispatch_ended' AND json_valid(data)")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = 0;
    for (record, seq, ts, data) in ended {
        let was: Value = serde_json::from_str(&data)?;
        let Some(id) = was["run"].as_str().or(was["chat"].as_str()) else { continue };
        let work: Option<(String, String)> = tx
            .query_row(
                "SELECT COALESCE(NULLIF(title, ''), goal), snapshot FROM runs WHERE id = ?1
                 UNION ALL SELECT title, snapshot FROM solos WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (title, snapshot) = work.unwrap_or_default();
        let snapshot: Value = serde_json::from_str(&snapshot).unwrap_or_default();
        let until: i64 = tx.query_row(
            "SELECT COALESCE(
               (SELECT MIN(seq) - 1 FROM events WHERE record_id = ?1 AND ts > ?2 AND type = 'user.message' AND actor != 'user'),
               (SELECT MAX(seq) FROM events WHERE record_id = ?1), 0)",
            params![id, ts],
            |r| r.get(0),
        )?;
        let why = match was["end"].as_str().or(was["status"].as_str()) {
            Some("replied" | "delivered") => "done",
            Some("stopped" | "cancelled") => "stopped",
            _ => "failed",
        };
        let back = json!({
            "id": id, "title": title.trim().lines().next().unwrap_or_default(), "who": snapshot["members"][0]["name"].as_str().unwrap_or_default(),
            "why": why, "until": until, "said": was["text"].as_str().unwrap_or_default(),
        });
        tx.execute(
            "UPDATE events SET data = ?1 WHERE record_id = ?2 AND seq = ?3",
            params![back.to_string(), record, seq],
        )?;
        changed += 1;
    }
    Ok(changed)
}

/// A Loop's prompt as its title had it then: at most 30 characters, marked when cut.
fn opening(line: &str) -> String {
    let cut: String = line.chars().take(30).collect();
    if cut.len() == line.len() { cut } else { format!("{}…", cut.trim_end()) }
}

/// Data version 171: the goal of each team a Loop handed work to says what that Loop is called (`run.queued`'s
/// `data.origin.name`), as an Agent's messages do: by the name it has now, for one still there.
pub fn goals_name_their_loop(tx: &Transaction) -> Result<usize> {
    let queued: Vec<(i64, String, String)> = tx
        .prepare(
            "SELECT e.rowid, e.data, c.data FROM events e
             JOIN runs r ON r.id = e.record_id AND r.origin = 'loop'
             JOIN configs c ON c.kind = 'loop' AND c.id = r.loop_id
             WHERE e.type = 'run.queued' AND json_valid(e.data) AND json_valid(c.data)
               AND json_extract(e.data, '$.origin.name') IS NULL",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut named = 0;
    for (rowid, data, def) in queued {
        let (mut data, def): (Value, Value) = (serde_json::from_str(&data)?, serde_json::from_str(&def)?);
        // As it was called then (`LoopDef::title`): its name, or the first line of its prompt.
        let text = |k: &str| def[k].as_str().unwrap_or_default().trim();
        let first = || text("prompt").lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
        let title = if text("name").is_empty() { opening(first()) } else { text("name").to_string() };
        if title.is_empty() || !data["origin"].is_object() {
            continue;
        }
        data["origin"]["name"] = json!(title);
        named += tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![data.to_string(), rowid])?;
    }
    Ok(named)
}
