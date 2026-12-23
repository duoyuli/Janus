//! Data version 134: a Loop says who watches and who gets what it finds, and a chat may be one a
//! Loop opened.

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
