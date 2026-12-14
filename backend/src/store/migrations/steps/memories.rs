//! The team memory's data versions: where a memory came from and what it rests on (34), the
//! event its writes are announced by (96), and the record that wrote it named as one (98).

use anyhow::Result;
use rusqlite::Transaction;

/// Data version 22.
pub(crate) const MEMORIES_TABLE: &str = "CREATE TABLE IF NOT EXISTS memories (
               id TEXT PRIMARY KEY,
               workspace TEXT NOT NULL,
               kind TEXT NOT NULL,
               title TEXT NOT NULL,
               hook TEXT NOT NULL,
               body TEXT NOT NULL,
               run_id TEXT,
               who TEXT NOT NULL,
               author TEXT NOT NULL,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS memories_workspace ON memories (workspace, updated_at);";

/// Data version 34: a note records the files it rests on (`refs`) and whether its writer had read
/// outside content (`external`); the versions a note had before a rewrite, and the notes a
/// consolidation took out, are kept in `memory_revisions`. Notes so far rest on no file, are not
/// marked and have no earlier versions. What is there already is left alone, so it can run again.
// @project-doc docs/architecture/20261213-data_migrations.md#migrations
pub(crate) fn add_note_history(tx: &Transaction) -> Result<usize> {
    let added = super::add_columns(
        tx,
        "memories",
        &[("refs", "TEXT NOT NULL DEFAULT '[]'"), ("external", "INTEGER NOT NULL DEFAULT 0")],
    )?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_revisions (
           seq INTEGER PRIMARY KEY,
           memory_id TEXT NOT NULL,
           workspace TEXT NOT NULL,
           kind TEXT NOT NULL,
           title TEXT NOT NULL,
           hook TEXT NOT NULL,
           body TEXT NOT NULL,
           refs TEXT NOT NULL,
           external INTEGER NOT NULL,
           run_id TEXT,
           who TEXT NOT NULL,
           author TEXT NOT NULL,
           created_at INTEGER NOT NULL,
           written_at INTEGER NOT NULL,
           change TEXT NOT NULL,
           changed_at INTEGER NOT NULL,
           changed_in TEXT,
           reason TEXT NOT NULL,
           into_id TEXT
         );
         CREATE INDEX IF NOT EXISTS memory_revisions_memory ON memory_revisions (memory_id, seq);
         CREATE INDEX IF NOT EXISTS memory_revisions_workspace ON memory_revisions (workspace, change);
         CREATE INDEX IF NOT EXISTS memory_revisions_changed_in ON memory_revisions (changed_in);",
    )?;
    Ok(added)
}

/// Data version 96: a memory is a memory where the screens say so, and what `remember` writes is
/// announced as `memory.remembered`, beside `memory.recalled` and `memory.forgotten`: the
/// `memory.saved` events already in each run's log are renamed. Their data is unchanged.
pub(crate) fn saved_memories_are_remembered(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute("UPDATE events SET type = 'memory.remembered' WHERE type = 'memory.saved'", [])?)
}

/// Data version 98: a memory, and each of its earlier versions, is written in a run or in a Solo
/// (a consolidation), so the column naming it is `record_id`, where it was `run_id`. How many
/// columns were renamed; none when they already were.
pub(crate) fn memories_name_their_record(tx: &Transaction) -> Result<usize> {
    Ok(super::rename_column(tx, "memories", "run_id", "record_id")?
        + super::rename_column(tx, "memory_revisions", "run_id", "record_id")?)
}

/// Data version 103: each memory, and each version it had, says what it rests on (`basis`: the
/// person said it, its writer checked it, or inferred it). What is there was never asked, so it
/// is inferred. Columns already there are left alone, so it can run again.
// @project-doc docs/architecture/20261213-data_migrations.md#migrations
pub(crate) fn add_memory_basis(tx: &Transaction) -> Result<usize> {
    let column = [("basis", "TEXT NOT NULL DEFAULT 'inferred'")];
    Ok(super::add_columns(tx, "memories", &column)? + super::add_columns(tx, "memory_revisions", &column)?)
}
