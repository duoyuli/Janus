//! What each data version does beyond adding or dropping a field: the SQL and the steps
//! `MIGRATIONS` names, by the part of Janus they change. They exist only to bring old data to the
//! current shape, so the rest of Janus keeps only today's logic. A new version's step goes in the
//! file of what it changes.

pub mod acceptances;
pub mod agents;
pub mod calls;
pub mod employees;
pub mod issues;
pub mod library;
pub mod loops;
pub mod memories;
pub mod project_hub;
pub mod projects;
mod projects_steward;
pub mod results;
pub mod runs;
pub mod settings;
pub mod steward;
pub mod steward_briefs;
pub mod steward_channels;
pub mod steward_words;
pub mod teams;
pub mod usage;
pub mod verifications;

use anyhow::Result;
use rusqlite::Transaction;

/// Drop the columns `columns` a table still has, so a version that drops them can run again; how
/// many it dropped.
fn drop_columns(tx: &Transaction, table: &str, columns: &[&str]) -> Result<usize> {
    let has: Vec<String> = tx
        .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut dropped = 0;
    for column in columns {
        if has.iter().any(|c| c == column) {
            tx.execute_batch(&format!("ALTER TABLE {table} DROP COLUMN {column};"))?;
            dropped += 1;
        }
    }
    Ok(dropped)
}

/// Rename column `from` of a table `to`, when it still has `from` and not `to`, so a version that
/// renames it can run again; how many it renamed.
fn rename_column(tx: &Transaction, table: &str, from: &str, to: &str) -> Result<usize> {
    let has: Vec<String> = tx
        .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if !has.iter().any(|c| c == from) || has.iter().any(|c| c == to) {
        return Ok(0);
    }
    tx.execute_batch(&format!("ALTER TABLE {table} RENAME COLUMN {from} TO {to};"))?;
    Ok(1)
}

/// Rename table `from` to `to`, when there is `from` and not `to`, so a version that renames it
/// can run again; how many it renamed. Its indexes keep their names; the version names them again.
fn rename_table(tx: &Transaction, from: &str, to: &str) -> Result<usize> {
    let has = |name: &str| -> Result<bool> {
        Ok(tx.query_row("SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = ?1", [name], |r| {
            r.get(0)
        })?)
    };
    if !has(from)? || has(to)? {
        return Ok(0);
    }
    tx.execute_batch(&format!("ALTER TABLE {from} RENAME TO {to};"))?;
    Ok(1)
}

/// Add the columns `columns` (name, type) a table does not have yet, so a version that adds them
/// can run again; how many it added.
fn add_columns(tx: &Transaction, table: &str, columns: &[(&str, &str)]) -> Result<usize> {
    let has: Vec<String> = tx
        .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut added = 0;
    for (column, ty) in columns {
        if !has.iter().any(|c| c == column) {
            tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {ty};"))?;
            added += 1;
        }
    }
    Ok(added)
}
