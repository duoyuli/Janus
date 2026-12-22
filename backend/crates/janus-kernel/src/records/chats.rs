//! What is read of the chats in `solos`: whom the person chatted with last.

use super::{RecordRow, select_solos, solo_row};
use anyhow::Result;
use janus_model::record::SoloKind;
use janus_model::record::status::RunOrigin;
use janus_store::Db;
use rusqlite::{OptionalExtension, params};

/// The queries of chats.
pub trait ChatsDb {
    /// The person's latest chat with Agent `agent` itself, not one the steward started.
    fn last_chat_with_agent(&self, agent: &str) -> Result<Option<RecordRow>>;

    /// The Agent the person chatted with last, itself or as a digital employee, not in a chat
    /// the steward started; none before their first chat.
    fn last_chat_agent(&self) -> Result<Option<String>>;
}

impl ChatsDb for Db {
    fn last_chat_with_agent(&self, agent: &str) -> Result<Option<RecordRow>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                &select_solos(
                    "WHERE kind = ?2 AND origin = ?3 AND json_extract(snapshot, '$.members[0].employee') = ''
                       AND json_extract(snapshot, '$.members[0].agent') = ?1
                     ORDER BY created_at DESC, id DESC LIMIT 1",
                ),
                params![agent, SoloKind::Chat.as_str(), RunOrigin::User.as_str()],
                solo_row,
            )
            .optional()?)
    }

    fn last_chat_agent(&self) -> Result<Option<String>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT json_extract(snapshot, '$.members[0].agent') FROM solos
                 WHERE kind = ?1 AND origin = ?2 ORDER BY created_at DESC, id DESC LIMIT 1",
                params![SoloKind::Chat.as_str(), RunOrigin::User.as_str()],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten())
    }
}
