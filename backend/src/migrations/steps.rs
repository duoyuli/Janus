//! What each data version does beyond adding, dropping or changing a column or a field: the steps
//! `MIGRATIONS` names, by the part of Janus they change. They exist only to bring old data to the
//! current shape, so the rest of Janus keeps only today's logic. A new version's step goes in the
//! file of what it changes.

pub(super) mod agents;
pub(super) mod assistant;
pub(super) mod library;
pub(super) mod memories;
pub(super) mod roles;
pub(super) mod runs;
pub(super) mod settings;

use anyhow::Result;
use rusqlite::Transaction;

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
