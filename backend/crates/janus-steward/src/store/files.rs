//! The files that go through the chat channels (`crate::channels::files`): those the person sent, listed
//! with their message (`Message::files`), and those the steward sends them (`steward_sent_files`), each
//! with how far it got. Where a channel has a file, and the key to it, are in neither.

use crate::store::channels::{ChannelKind, Delivery};
use anyhow::{Context, Result};
use janus_base::wire_enum;
use janus_store::{Db, wire};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};

wire_enum! {
    /// How far taking in a file the person sent got.
    pub enum Receipt {
        /// Being fetched from the channel; Janus stopped meanwhile, where it is fetched from is gone.
        Coming = "coming",
        /// Here, in the message's folder (`Layout::steward_files`).
        Kept = "kept",
        /// Larger than the channel lets a bot fetch, or than Janus takes (`Traits::take_max`).
        TooBig = "too_big",
        /// Past the files one message may have (`channels::files::MAX_FILES`).
        TooMany = "too_many",
        /// Fetching or keeping it failed.
        Failed = "failed",
    }
}

/// A file the person sent with a message from a chat channel: what they see of it, and what came of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Received {
    /// What they called it, without what could be taken for a path: only shown.
    pub name: String,
    /// In bytes: as the channel said, until it is here; 0 when it said nothing.
    pub size: u64,
    pub state: Receipt,
}

/// A file the person sent, as the steward names it: the message that brought it, and which of its files
/// (from 1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct FileId {
    pub message: String,
    pub n: usize,
}

impl std::fmt::Display for FileId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.message, self.n)
    }
}

impl From<FileId> for String {
    fn from(id: FileId) -> String {
        id.to_string()
    }
}

impl TryFrom<String> for FileId {
    type Error = anyhow::Error;

    fn try_from(s: String) -> Result<FileId> {
        FileId::parse(&s).with_context(|| format!("不是文件的编号：{s}"))
    }
}

impl FileId {
    pub fn parse(s: &str) -> Option<FileId> {
        let (message, n) = s.trim().split_once('/')?;
        let n = n.parse().ok().filter(|n| *n > 0)?;
        (!message.is_empty()).then(|| FileId { message: message.into(), n })
    }
}

/// A file the person sent, handed on with work: which, and what it is called.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HandedFile {
    pub id: FileId,
    pub name: String,
    pub size: u64,
}

/// A file the steward sends the person, while it answers what they wrote from a channel.
#[derive(Clone, Debug, PartialEq)]
pub struct SentFile {
    /// Names its copy too, which is what goes (`Layout::steward_outgoing`).
    pub id: String,
    /// The person's message that asked for it: where it goes, and whose answer it follows.
    pub asked: String,
    pub channel: ChannelKind,
    pub name: String,
    pub size: u64,
    /// Where it is on this computer; none for an artifact, which is made into a file to go.
    pub path: Option<String>,
    pub outcome: Delivery,
    pub at: i64,
}

fn sent_of(r: &rusqlite::Row) -> rusqlite::Result<SentFile> {
    Ok(SentFile {
        id: r.get(0)?,
        asked: r.get(1)?,
        channel: wire(r, 2, ChannelKind::parse)?,
        name: r.get(3)?,
        size: r.get::<_, i64>(4)? as u64,
        path: r.get(5)?,
        outcome: wire(r, 6, Delivery::parse)?,
        at: r.get(7)?,
    })
}

const SENT: &str = "SELECT id, asked, channel, name, size, path, outcome, at FROM steward_sent_files";

/// The queries of the files that go through the chat channels.
pub trait FilesDb {
    /// What became of the files of message `id`, and it as it now is; none when it is gone (the
    /// conversation was cleared meanwhile).
    fn set_message_files(&self, id: &str, files: &[Received]) -> Result<Option<super::Message>>;

    /// Keep that `f` is to go: whether the message that asked for it is still there; nothing is kept
    /// when it is not.
    fn add_sent_file(&self, f: &SentFile) -> Result<bool>;

    /// The files asked for by any of `asked`, in the order they go.
    fn sent_files(&self, asked: &[&str]) -> Result<Vec<SentFile>>;

    /// What became of file `id`; nothing when it is gone.
    fn set_sent_file(&self, id: &str, outcome: Delivery, at: i64) -> Result<()>;

    /// Whether file `id` is still to go.
    fn file_waits(&self, id: &str) -> Result<bool>;

    /// The messages from `channel` with files still to go.
    fn files_waiting(&self, channel: ChannelKind) -> Result<Vec<String>>;

    /// Forget the files asked for by `asked`: it is asked again.
    fn drop_sent_files(&self, asked: &str) -> Result<()>;

    /// The files that were to go and did not, settled at `since` or later, oldest first.
    fn files_unsent(&self, since: i64) -> Result<Vec<SentFile>>;

    /// What became of the last file settled for `channel` at `since` or later, of those that got as far as being sent.
    fn last_file_outcome(&self, channel: ChannelKind, since: i64) -> Result<Option<Delivery>>;

    /// The answer kept to the person's message `asked`.
    fn answer_of(&self, asked: &str) -> Result<Option<String>>;

    /// Every copy a file still to go needs, by its id.
    fn copies_needed(&self) -> Result<Vec<String>>;
}

impl FilesDb for Db {
    fn set_message_files(&self, id: &str, files: &[Received]) -> Result<Option<super::Message>> {
        self.conn().execute(
            "UPDATE steward_messages SET files = ?2 WHERE id = ?1",
            params![id, serde_json::to_string(files)?],
        )?;
        super::StewardDb::message(self, id)
    }

    fn add_sent_file(&self, f: &SentFile) -> Result<bool> {
        let n = self.conn().execute(
            "INSERT INTO steward_sent_files (id, asked, channel, name, size, path, outcome, at)
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8 WHERE EXISTS (SELECT 1 FROM steward_messages WHERE id = ?2)",
            params![f.id, f.asked, f.channel.as_str(), f.name, f.size as i64, f.path, f.outcome.as_str(), f.at],
        )?;
        Ok(n > 0)
    }

    fn sent_files(&self, asked: &[&str]) -> Result<Vec<SentFile>> {
        self.rows(
            &format!("{SENT} WHERE asked IN (SELECT value FROM json_each(?1)) ORDER BY rowid"),
            params![serde_json::to_string(asked)?],
            sent_of,
        )
    }

    fn set_sent_file(&self, id: &str, outcome: Delivery, at: i64) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_sent_files SET outcome = ?2, at = ?3 WHERE id = ?1",
            params![id, outcome.as_str(), at],
        )?;
        Ok(())
    }

    fn file_waits(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let waits = conn.query_row(
            "SELECT outcome = ?2 FROM steward_sent_files WHERE id = ?1",
            params![id, Delivery::Pending.as_str()],
            |r| r.get(0),
        );
        Ok(waits.optional()?.unwrap_or(false))
    }

    fn files_waiting(&self, channel: ChannelKind) -> Result<Vec<String>> {
        self.rows(
            "SELECT asked FROM steward_sent_files WHERE channel = ?1 AND outcome = ?2 GROUP BY asked ORDER BY MIN(rowid)",
            params![channel.as_str(), Delivery::Pending.as_str()],
            |r| r.get(0),
        )
    }

    fn drop_sent_files(&self, asked: &str) -> Result<()> {
        self.conn().execute("DELETE FROM steward_sent_files WHERE asked = ?1", params![asked])?;
        Ok(())
    }

    fn files_unsent(&self, since: i64) -> Result<Vec<SentFile>> {
        self.rows(
            &format!("{SENT} WHERE at >= ?1 AND outcome NOT IN (?2, ?3) ORDER BY rowid"),
            params![since, Delivery::Pending.as_str(), Delivery::Sent.as_str()],
            sent_of,
        )
    }

    fn last_file_outcome(&self, channel: ChannelKind, since: i64) -> Result<Option<Delivery>> {
        let of = [Delivery::Sent, Delivery::NotAllowed].map(Delivery::as_str);
        let conn = self.conn();
        let last = conn.query_row(
            "SELECT outcome FROM steward_sent_files WHERE channel = ?1 AND at >= ?2 AND outcome IN (?3, ?4)
             ORDER BY at DESC, rowid DESC LIMIT 1",
            params![channel.as_str(), since, of[0], of[1]],
            |r| wire(r, 0, Delivery::parse),
        );
        Ok(last.optional()?)
    }

    fn answer_of(&self, asked: &str) -> Result<Option<String>> {
        let conn = self.conn();
        let reply = conn.query_row("SELECT reply FROM steward_outbox WHERE message = ?1", params![asked], |r| r.get(0));
        Ok(reply.optional()?.flatten())
    }

    fn copies_needed(&self) -> Result<Vec<String>> {
        self.rows("SELECT id FROM steward_sent_files WHERE outcome = ?1", params![Delivery::Pending.as_str()], |r| {
            r.get(0)
        })
    }
}
