//! The personal assistant's tables.

use anyhow::Result;
use rusqlite::Transaction;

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
