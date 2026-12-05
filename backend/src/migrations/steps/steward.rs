//! The steward's data, called the assistant's (`assistant_*`, `data/assistant`) until version 53.

use anyhow::Result;
use rusqlite::Transaction;
use std::path::Path;

/// Version 44: each message of the conversation says where it was said (`via`, the app for every
/// one before).
pub fn messages_say_where(tx: &Transaction) -> Result<usize> {
    super::add_columns(tx, "assistant_messages", &[("via", "TEXT NOT NULL DEFAULT 'app'")])
}

/// Version 47: each message of the conversation says which pictures came with it (none for every
/// one before).
pub fn messages_say_their_pictures(tx: &Transaction) -> Result<usize> {
    super::add_columns(tx, "assistant_messages", &[("images", "TEXT NOT NULL DEFAULT '[]'")])
}

/// Version 52: each todo becomes a follow-up (no team, page or run), and the todos' table goes.
pub fn todos_become_follow_ups(tx: &Transaction) -> Result<usize> {
    let had: bool = tx.query_row(
        "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'assistant_todos'",
        [],
        |r| r.get(0),
    )?;
    if !had {
        return Ok(0);
    }
    let n = tx.execute(
        "INSERT OR IGNORE INTO assistant_follow_ups (id, text, due, done_at, created_at)
         SELECT id, text, due, done_at, created_at FROM assistant_todos",
        [],
    )?;
    tx.execute_batch("DROP TABLE assistant_todos;")?;
    Ok(n)
}

/// Version 53: the assistant is the steward. Its tables and their indexes, its settings and
/// sources, the runs it passed on and their events take the new name.
pub fn assistant_becomes_steward(tx: &Transaction) -> Result<usize> {
    let named = |kind: &str| -> Result<Vec<(String, Option<String>)>> {
        Ok(tx
            .prepare("SELECT name, sql FROM sqlite_master WHERE type = ?1 AND name LIKE 'assistant\\_%' ESCAPE '\\' ORDER BY name")?
            .query_map([kind], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    };
    let tables = named("table")?;
    let indexes = named("index")?;
    for (name, _) in &indexes {
        tx.execute_batch(&format!("DROP INDEX \"{name}\";"))?;
    }
    for (name, _) in &tables {
        let new = name.replacen("assistant_", "steward_", 1);
        let there: bool =
            tx.query_row("SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = ?1", [&new], |r| {
                r.get(0)
            })?;
        // Run again on a database that has both (its version set back), the rows join the new table.
        if there {
            tx.execute_batch(&format!(
                "INSERT OR IGNORE INTO \"{new}\" SELECT * FROM \"{name}\"; DROP TABLE \"{name}\";"
            ))?;
        } else {
            tx.execute_batch(&format!("ALTER TABLE \"{name}\" RENAME TO \"{new}\";"))?;
        }
    }
    for (_, sql) in &indexes {
        if let Some(sql) = sql {
            let sql = sql.replace("assistant_", "steward_");
            let sql = sql.replacen("CREATE INDEX ", "CREATE INDEX IF NOT EXISTS ", 1);
            tx.execute_batch(&sql.replacen("CREATE UNIQUE INDEX ", "CREATE UNIQUE INDEX IF NOT EXISTS ", 1))?;
        }
    }
    let mut changed = tables.len();
    changed += tx.execute(
        "UPDATE OR REPLACE configs SET kind = 'steward', id = CASE id WHEN 'assistant' THEN 'steward' ELSE id END
         WHERE kind = 'assistant'",
        [],
    )?;
    changed +=
        tx.execute("UPDATE OR REPLACE configs SET kind = 'steward_source' WHERE kind = 'assistant_source'", [])?;
    changed += tx.execute(
        "UPDATE runs SET origin = 'steward',
             dispatch_key = CASE WHEN dispatch_key LIKE 'assistant:%' THEN 'steward:' || substr(dispatch_key, 11) ELSE dispatch_key END
         WHERE origin = 'assistant'",
        [],
    )?;
    changed += tx.execute("UPDATE events SET actor = 'steward' WHERE actor = 'assistant'", [])?;
    changed += tx.execute(
        "UPDATE events SET data = json_set(data, '$.origin.kind', 'steward')
         WHERE data IS NOT NULL AND json_valid(data) AND json_extract(data, '$.origin.kind') = 'assistant'",
        [],
    )?;
    Ok(changed)
}

/// Version 53: the steward's files leave `assistant` for `steward` (its wiki and pictures, its
/// key and WeChat token, its log); its sidecar is installed again under the new name.
pub fn assistant_files_become_steward(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    // The dry run looks at a copy of the database only; there is nothing to move.
    let Some(home) = home else { return Ok(0) };
    // The paths as they are at version 53.
    let at = |p: &str| home.join(p);
    let mut plan = super::super::relocate::Relocation::default();
    plan.mv(at("data/assistant"), at("data/steward"));
    plan.mv(at("data/secrets/assistant"), at("data/secrets/steward"));
    plan.mv(at("logs/assistant.log"), at("logs/steward.log"));
    plan.drop(at("cache/assistant"));
    plan.drop(at("tmp/assistant"));
    plan.apply(tx, home, &[], &[])
}
