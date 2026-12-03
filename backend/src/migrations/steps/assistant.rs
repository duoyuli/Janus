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
