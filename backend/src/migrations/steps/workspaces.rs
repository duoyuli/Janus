//! Workspaces' data versions: how many sessions a collaborator may have at once called its
//! `clones` (82).

use super::super::edit_configs;
use anyhow::Result;
use rusqlite::{Transaction, params};
use serde_json::{Map, Value};

/// A workspace member's `slots` renamed `clones`; whether it changed.
fn member_has_clones(m: &mut Value) -> bool {
    let Some(m) = m.as_object_mut() else { return false };
    let Some(n) = m.remove("slots") else { return false };
    m.entry("clones").or_insert(n);
    true
}

/// Every member of the workspace `ws`; whether any changed.
fn members_have_clones(ws: &mut Map<String, Value>) -> bool {
    let mut any = false;
    for m in ws.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
        any |= member_has_clones(m);
    }
    any
}

/// Data version 82: the number of sessions a collaborator may have at once is `clones`, as the
/// screens call them (分身); it was `slots`, a word the dispatch queue uses for its own places.
/// Workspaces and the copy of its workspace each run keeps (`runs.config.workspace`) both change.
pub(crate) fn workspace_members_have_clones(tx: &Transaction) -> Result<usize> {
    let mut changed = edit_configs(tx, "workspace", |_, ws| members_have_clones(ws))?;
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, config FROM runs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, config) in rows {
        let Ok(mut config) = serde_json::from_str::<Value>(&config) else { continue };
        let Some(ws) = config.get_mut("workspace").and_then(Value::as_object_mut) else { continue };
        if members_have_clones(ws) {
            changed += tx.execute("UPDATE runs SET config = ?1 WHERE id = ?2", params![config.to_string(), id])?;
        }
    }
    Ok(changed)
}
