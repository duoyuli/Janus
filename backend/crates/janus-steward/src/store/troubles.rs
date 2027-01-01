//! What is wrong with Janus itself (`crate::health`), kept while it is so (`steward_troubles`): the
//! person is told of each once, and again only when it was right in between.

use super::Message;
use super::channels::{ChannelKind, Delivery, OutboxKind, put_outbox_in};
use super::projects::TeamMessageKind;
use anyhow::Result;
use janus_base::wire_enum;
use janus_store::{Db, wire};
use rusqlite::{OptionalExtension, params};

wire_enum! {
    /// What kind of thing is wrong.
    pub enum TroubleKind {
        /// An Agent is not signed in any more.
        SignedOut = "signed_out",
        /// The check Janus made of an Agent after an upgrade failed.
        CheckFailed = "check_failed",
        /// A window of an Agent's quota is almost used up.
        LowQuota = "low_quota",
        /// An Agent's quota, or one window of it, is used up.
        OutOfQuota = "out_of_quota",
        /// A source could not be read.
        Source = "source",
        /// The wiki does not sync with the person's repository.
        WikiSync = "wiki_sync",
        /// The wiki's sync waits for the person's word.
        WikiAsks = "wiki_asks",
        /// The connection of a chat channel lapsed for good.
        Channel = "channel",
        /// The steward's own background work fails.
        Background = "background",
    }
}

/// One thing that is wrong, told apart from the others by all three.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TroubleKey {
    pub kind: TroubleKind,
    /// Whose it is: an Agent's, a source's or a channel's id; empty where there is only one.
    pub subject: String,
    /// Which window of a quota; empty for the others.
    pub part: String,
}

/// A trouble as it is kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub key: TroubleKey,
    /// When it was first seen.
    pub since: i64,
    /// When the person was told.
    pub told_at: Option<i64>,
    /// The message that told them; none when it was not one of these (`told_by_a_run`).
    pub message: Option<String>,
    /// Until when the quota's window it is of runs.
    pub until: Option<i64>,
}

pub trait TroublesDb {
    fn troubles(&self) -> Result<Vec<Kept>>;

    /// Forget the troubles `right`, which are over, and keep those of `new` not kept yet, seen first
    /// at `at`, each with when its quota's window ends.
    fn note_troubles(&self, right: &[TroubleKey], new: &[(TroubleKey, Option<i64>)], at: i64) -> Result<()>;

    /// Write `m`, telling the person of the troubles `of`, into the conversation (and the outbox,
    /// to go to `to`), once: whether it was written. One of them told of or over meanwhile, nothing is.
    fn tell_troubles(&self, m: &Message, of: &[TroubleKey], to: Option<ChannelKind>) -> Result<bool>;

    /// The person heard of trouble `key` otherwise, at `at`.
    fn trouble_known(&self, key: &TroubleKey, at: i64) -> Result<()>;

    /// Whether a run's message in the conversation said since `since` that Agent `agent` is out of
    /// quota.
    fn team_told_out_of_quota(&self, agent: &str, since: i64) -> Result<bool>;

    /// The records whose failure since `since` a message in the conversation told, each with its error.
    fn team_told_failures(&self, since: i64) -> Result<Vec<(String, String)>>;
}

impl TroublesDb for Db {
    fn troubles(&self) -> Result<Vec<Kept>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT kind, subject, part, since, told_at, message, until FROM steward_troubles ORDER BY since, kind, subject, part",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Kept {
                key: TroubleKey { kind: wire(r, 0, TroubleKind::parse)?, subject: r.get(1)?, part: r.get(2)? },
                since: r.get(3)?,
                told_at: r.get(4)?,
                message: r.get(5)?,
                until: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn note_troubles(&self, right: &[TroubleKey], new: &[(TroubleKey, Option<i64>)], at: i64) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for k in right {
            tx.execute(
                "DELETE FROM steward_troubles WHERE kind = ?1 AND subject = ?2 AND part = ?3",
                params![k.kind.as_str(), k.subject, k.part],
            )?;
        }
        for (k, until) in new {
            tx.execute(
                "INSERT OR IGNORE INTO steward_troubles (kind, subject, part, since, until) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![k.kind.as_str(), k.subject, k.part, at, until],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn tell_troubles(&self, m: &Message, of: &[TroubleKey], to: Option<ChannelKind>) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for k in of {
            let n = tx.execute(
                "UPDATE steward_troubles SET told_at = ?4, message = ?5
                 WHERE kind = ?1 AND subject = ?2 AND part = ?3 AND told_at IS NULL",
                params![k.kind.as_str(), k.subject, k.part, m.at, m.id],
            )?;
            if n == 0 {
                return Ok(false);
            }
        }
        super::add_message_in(&tx, m)?;
        if let Some(to) = to {
            put_outbox_in(&tx, &m.id, to, OutboxKind::Trouble, Delivery::Pending, m.at)?;
        }
        tx.commit()?;
        Ok(true)
    }

    fn trouble_known(&self, k: &TroubleKey, at: i64) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_troubles SET told_at = ?4 WHERE kind = ?1 AND subject = ?2 AND part = ?3 AND told_at IS NULL",
            params![k.kind.as_str(), k.subject, k.part, at],
        )?;
        Ok(())
    }

    fn team_told_out_of_quota(&self, agent: &str, since: i64) -> Result<bool> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT 1 FROM steward_team_messages t JOIN events e ON e.record_id = t.run_id AND e.seq = t.seq
                 WHERE t.kind = ?1 AND e.ts >= ?2 AND json_extract(e.data, '$.agent') = ?3 LIMIT 1",
                params![TeamMessageKind::OutOfQuota.as_str(), since, agent],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    fn team_told_failures(&self, since: i64) -> Result<Vec<(String, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT t.run_id, json_extract(e.data, '$.error') FROM steward_team_messages t
             JOIN events e ON e.record_id = t.run_id AND e.seq = t.seq
             WHERE t.kind = ?1 AND e.ts >= ?2 AND json_extract(e.data, '$.error') IS NOT NULL",
        )?;
        let rows = stmt.query_map(params![TeamMessageKind::Failed.as_str(), since], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
