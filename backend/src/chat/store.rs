//! What the chats' own lists read from `solos`: the projects chats were started in, and whom the
//! person chatted with last.

use anyhow::Result;
use janus_kernel::records::{RecordRow, select_solos, solo_row};
use janus_model::chat::{ChatDir, ChatWith};
use janus_model::record::SoloKind;
use janus_model::record::status::RunOrigin;
use janus_store::Db;
use rusqlite::{OptionalExtension, params};

/// The queries of chats.
pub trait ChatsDb {
    /// The projects chats were started in (`ChatDir::Project`), the most recent first, at
    /// most `limit` of them.
    fn chat_projects(&self, limit: usize) -> Result<Vec<String>>;

    /// The person's latest chat with Agent `agent` itself, not one the steward started.
    fn last_chat_with_agent(&self, agent: &str) -> Result<Option<RecordRow>>;

    /// The Agent the person chatted with last, itself or as a digital employee, not in a chat
    /// the steward started; none before their first chat.
    fn last_chat_agent(&self) -> Result<Option<String>>;
}

impl ChatsDb for Db {
    fn chat_projects(&self, limit: usize) -> Result<Vec<String>> {
        self.rows(
            "SELECT workdir FROM solos WHERE kind = ?2 AND json_extract(snapshot, '$.chat.dir') = ?3
             GROUP BY workdir ORDER BY MAX(created_at) DESC LIMIT ?1",
            params![limit as i64, SoloKind::Chat.as_str(), ChatDir::Project.as_str()],
            |r| r.get(0),
        )
    }

    fn last_chat_with_agent(&self, agent: &str) -> Result<Option<RecordRow>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                &select_solos(
                    "WHERE kind = ?2 AND origin = ?3 AND json_extract(snapshot, '$.chat.with') = ?4
                       AND json_extract(snapshot, '$.members[0].agent') = ?1
                     ORDER BY created_at DESC, id DESC LIMIT 1",
                ),
                params![agent, SoloKind::Chat.as_str(), RunOrigin::User.as_str(), ChatWith::Agent.as_str()],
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
