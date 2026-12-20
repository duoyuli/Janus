//! What holding reads across every record: the commands an agent's sessions offered last.

use anyhow::Result;
use janus_kernel::records::sql_kinds;
use janus_model::record::events::EventKind;
use janus_store::Db;
use rusqlite::{OptionalExtension, params};
use serde_json::Value;

/// The queries of holding over every record.
pub trait HoldingDb {
    /// The newest command list (a `session.commands` event's data) that a session on Agent
    /// `agent` offered, in any run: what a conversation's composer offers before
    /// its own session has said. The member that recorded it is found among its run's members.
    // @project-doc docs/architecture/20261213-macos_session_card.md#session_composer
    fn last_commands(&self, agent: &str) -> Result<Option<Value>>;
}

impl HoldingDb for Db {
    fn last_commands(&self, agent: &str) -> Result<Option<Value>> {
        let said = sql_kinds(&[EventKind::SessionCommands]);
        let data: Option<Option<String>> = self.conn()
            .query_row(
                &format!(
                    "SELECT e.data FROM events e
                     JOIN (SELECT id, snapshot FROM runs UNION ALL SELECT id, snapshot FROM solos) r ON r.id = e.record_id
                     WHERE e.type IN ({said}) AND EXISTS (
                         SELECT 1 FROM json_each(r.snapshot, '$.members') m
                          WHERE json_extract(m.value, '$.id') = e.actor
                            AND json_extract(m.value, '$.agent') = ?1)
                     ORDER BY e.ts DESC, e.seq DESC LIMIT 1"
                ),
                params![agent],
                |r| r.get(0),
            )
            .optional()?;
        Ok(data.flatten().and_then(|d| serde_json::from_str(&d).ok()))
    }
}
