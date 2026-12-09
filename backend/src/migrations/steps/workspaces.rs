//! Workspaces' data versions: how many sessions a collaborator may have at once called its
//! `clones` (82), and the shared context called `sharedContext`, with what the lead suggests for
//! it (85).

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

/// A workspace's `brief` renamed `sharedContext`; whether it changed.
fn has_shared_context(ws: &mut Map<String, Value>) -> bool {
    let Some(text) = ws.remove("brief") else { return false };
    ws.entry("sharedContext").or_insert(text);
    true
}

/// Data version 85: the text every run of a workspace is given is its `sharedContext`, as the
/// screens call it (共享资料, Shared Context); it was `brief`, the word the steward's daily brief
/// uses. Workspaces, the copy of its workspace each run keeps (`runs.config.workspace`), the line
/// a lead's `remember` suggests for it (`memory.saved`) and a delivery's list of those lines
/// (`run.delivered`'s `briefSuggestions`) all change.
pub(crate) fn workspaces_have_shared_context(tx: &Transaction) -> Result<usize> {
    let mut changed = edit_configs(tx, "workspace", |_, ws| has_shared_context(ws))?;
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, config FROM runs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, config) in rows {
        let Ok(mut config) = serde_json::from_str::<Value>(&config) else { continue };
        let Some(ws) = config.get_mut("workspace").and_then(Value::as_object_mut) else { continue };
        if has_shared_context(ws) {
            changed += tx.execute("UPDATE runs SET config = ?1 WHERE id = ?2", params![config.to_string(), id])?;
        }
    }
    changed += tx.execute(
        "UPDATE events SET data = json_remove(json_set(data, '$.sharedContext', json_extract(data, '$.brief')), '$.brief')
         WHERE type = 'memory.saved' AND json_valid(data) AND json_type(data, '$.brief') IS NOT NULL",
        [],
    )?;
    changed += tx.execute(
        "UPDATE events SET data = json_remove(
           json_set(data, '$.sharedContextSuggestions', json_extract(data, '$.briefSuggestions')), '$.briefSuggestions')
         WHERE type = 'run.delivered' AND json_valid(data) AND json_type(data, '$.briefSuggestions') IS NOT NULL",
        [],
    )?;
    Ok(changed)
}
