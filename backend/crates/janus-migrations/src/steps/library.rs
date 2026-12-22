//! The library's data versions: items no longer saying who may use them (11), command servers no
//! longer saying how the MCP router runs them (29), and code mode's settings and the library's
//! resources named as the app names them (96), and a source's failed update kept apart from its
//! failed check (108), and code mode without a switch and
//! sources kept updating themselves (137).

use anyhow::Result;
use serde_json::Value;

/// Data version 11: every item is for every digital employee, so items, and the items pinned in
/// runs' member snapshots, no longer say who may use them.
pub fn drop_reach(tx: &rusqlite::Transaction) -> Result<usize> {
    edit_items(tx, |o| o.remove("reach").is_some())
}

/// Data version 29: the MCP router runs every server once per run, so a command server no longer
/// says how it is run (`process`, which version 8 added).
pub fn drop_mcp_process(tx: &rusqlite::Transaction) -> Result<usize> {
    edit_items(tx, |o| {
        o.get_mut("server").and_then(Value::as_object_mut).is_some_and(|s| s.remove("process").is_some())
    })
}

/// Data version 96: code mode's one row of settings is named after it, as the library's switch
/// 「代码模式」 is: the kind `mcp_router` becomes `code_mode`, and its `code` becomes `enabled`.
pub fn code_mode_is_named_so(tx: &rusqlite::Transaction) -> Result<usize> {
    let changed = super::super::edit_configs(tx, "mcp_router", |_, o| match o.remove("code") {
        Some(on) => {
            o.insert("enabled".into(), on);
            true
        }
        None => false,
    })?;
    tx.execute(
        "UPDATE configs SET kind = 'code_mode' WHERE kind = 'mcp_router'
           AND NOT EXISTS (SELECT 1 FROM configs c WHERE c.kind = 'code_mode' AND c.id = configs.id)",
        [],
    )?;
    Ok(changed)
}

/// Data version 137: code mode has no switch, so its one row of settings goes, on or off.
pub fn code_mode_has_no_switch(tx: &rusqlite::Transaction) -> Result<usize> {
    Ok(tx.execute("DELETE FROM configs WHERE kind = 'code_mode'", [])?)
}

/// Data version 137: a source no longer updates itself unless the person turns that on. Where it
/// was never set it was on, so that is written down for the data already there.
pub fn sources_keep_updating_themselves(tx: &rusqlite::Transaction) -> Result<usize> {
    Ok(tx.execute(
        "INSERT OR IGNORE INTO configs (kind, id, data, updated_at)
         VALUES ('library_settings', 'app', '{\"autoUpdate\":true}', ?1)",
        [janus_base::util::now_ms()],
    )?)
}

/// Data version 96: a resource of the library is stored as one, as the app's 「资源」 names it: the
/// kind `library_item` becomes `resource`.
pub fn resources_are_named_so(tx: &rusqlite::Transaction) -> Result<usize> {
    Ok(tx.execute(
        "UPDATE configs SET kind = 'resource' WHERE kind = 'library_item'
           AND NOT EXISTS (SELECT 1 FROM configs r WHERE r.kind = 'resource' AND r.id = configs.id)",
        [],
    )?)
}

/// Apply `fill` to every library item: the library's own, and the copies pinned in runs' team
/// snapshots (read back when a run resumes). Returns how many objects it changed.
pub fn edit_items(
    tx: &rusqlite::Transaction,
    fill: impl Fn(&mut serde_json::Map<String, Value>) -> bool,
) -> Result<usize> {
    let mut changed = super::super::edit_configs(tx, "library_item", |_, o| fill(o))?;
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, config FROM runs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, config) in rows {
        let Ok(mut config) = serde_json::from_str::<Value>(&config) else { continue };
        let mut any = false;
        for m in config["team"].as_array_mut().into_iter().flatten() {
            for r in m["resources"].as_array_mut().into_iter().flatten() {
                if let Some(o) = r.as_object_mut()
                    && fill(o)
                {
                    any = true;
                    changed += 1;
                }
            }
        }
        if any {
            tx.execute("UPDATE runs SET config = ?1 WHERE id = ?2", rusqlite::params![config.to_string(), id])?;
        }
    }
    Ok(changed)
}

/// Data version 108: a Git source keeps why its last update made on its own failed apart from why
/// its last check failed (`updateError`), so a check that goes through no longer wipes it. A check
/// error that was an update's (written then as 「自动更新失败：…」) moves there.
pub fn sources_keep_update_errors(tx: &rusqlite::Transaction) -> Result<usize> {
    const UPDATE: &str = "自动更新失败：";
    super::super::edit_configs(tx, "library_source", |_, o| {
        if o.contains_key("updateError") {
            return false;
        }
        let check = o.get("checkError").and_then(Value::as_str).unwrap_or_default().to_string();
        let update = match check.strip_prefix(UPDATE) {
            Some(why) => {
                o.insert("checkError".into(), Value::String(String::new()));
                why.to_string()
            }
            None => String::new(),
        };
        o.insert("updateError".into(), Value::String(update));
        true
    })
}
