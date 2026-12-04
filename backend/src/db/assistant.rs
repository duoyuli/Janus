//! What the assistant keeps in Janus's database, besides its settings and sources (`configs`):
//! the items its sources collected, its memory of the person, the folder changes it proposed, the
//! todos it noted, its conversation and briefs, and the log of everything it did.
// @project-doc docs/domains/20261202-assistant.md#storage

use super::Db;
use crate::wire::wire_enum;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One thing a source collected: a file, a session's words, a notification (its latest version).
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub source: String,
    /// What names it within its source: a file's path, a record file's path, a notification's id
    /// (`Evidence::record`).
    pub key: String,
    pub title: String,
    pub body: String,
    /// When it happened: the file's or record's last change, the notification's delivery.
    pub at: i64,
}

/// One thing the assistant keeps about the person.
#[derive(Clone, Debug, PartialEq)]
pub struct MemoryEntry {
    pub id: String,
    /// What it is about, in a few words: "工作", "偏好", "家人"…
    pub topic: String,
    pub text: String,
    /// The items it rests on.
    pub basis: Vec<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// One change in a folder: a new folder, or a file or folder moved (a rename is a move in place).
/// Paths are relative to the source's folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum FolderOp {
    Mkdir { path: String },
    Move { from: String, to: String },
}

wire_enum! {
    /// Where a proposal is: waiting for the person, approved (some or all of its changes made),
    /// or set aside.
    pub enum ProposalStatus {
        Open = "open",
        Approved = "approved",
        Dismissed = "dismissed",
    }
}

/// Folder changes the assistant proposed, waiting for the person.
#[derive(Clone, Debug)]
pub struct Proposal {
    pub id: String,
    pub source: String,
    pub title: String,
    pub why: String,
    pub ops: Vec<FolderOp>,
    pub status: ProposalStatus,
    pub created_at: i64,
    pub decided_at: Option<i64>,
}

/// A todo the assistant noted for the person.
#[derive(Clone, Debug)]
pub struct Todo {
    pub id: String,
    pub text: String,
    pub due: Option<i64>,
    pub done_at: Option<i64>,
    pub created_at: i64,
}

wire_enum! {
    /// Who wrote a message of the assistant's conversation.
    pub enum MessageKind {
        /// The person.
        User = "user",
        /// The assistant, answering.
        Reply = "reply",
        /// The assistant's brief of the day.
        Brief = "brief",
        /// The assistant, telling the person of something that came in (its parts in
        /// `assistant_tells`).
        Tell = "tell",
        /// What was held for the person, listed by Janus without the model (`assistant_digests`).
        Digest = "digest",
        /// What a team's run the assistant passed on asked or delivered, written by Janus without
        /// the model (`assistant_team_notes`).
        Team = "team",
    }
}

wire_enum! {
    /// Where a message of the conversation was said: the person's message, and the reply that
    /// answers it, which goes back the same way.
    #[derive(Default)]
    pub enum Via {
        /// The app's conversation on this Mac (and every brief).
        #[default]
        App = "app",
        /// The person's WeChat, through the ClawBot they connected (`assistant::weixin`).
        Weixin = "weixin",
    }
}

#[derive(Clone, Debug)]
pub struct Message {
    pub id: String,
    pub kind: MessageKind,
    pub text: String,
    pub at: i64,
    pub via: Via,
    /// The pictures the person sent with it, in `Layout::assistant_images` under its id.
    pub images: Vec<Picture>,
}

/// A picture of a message: its file under the message's folder, its type and size.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Picture {
    pub file: String,
    pub mime_type: String,
    pub size: u64,
}

wire_enum! {
    /// What a log entry records. Its data has what the view writes it with and what undoing it
    /// needs.
    pub enum LogKind {
        /// The assistant kept, rewrote or dropped a memory entry (`before`, `after`).
        Memory = "memory",
        /// The assistant noted a todo (`todo`, `text`).
        Todo = "todo",
        /// The assistant proposed folder changes (`proposal`, `title`, `count`).
        Proposed = "proposed",
        /// The person approved some of a proposal's changes, and they were made (`proposal`,
        /// `title`, `done`: the changes made, in order).
        Applied = "applied",
        /// A source's collection found new items (`source`, `count`).
        Collected = "collected",
        /// The assistant wrote a brief (`brief`); the row stays when the person deletes the brief,
        /// and it is what says today's brief was written.
        Brief = "brief",
        /// A judgment of what came in was kept (`batch`, `told`: the messages, `skipped`: how
        /// many were let be).
        Judged = "judged",
        /// Janus listed what was held (`digest`, `message`, `count`).
        Digest = "digest",
        /// The assistant sent a goal to a team (`delegation`, `run`, `team`, `goal`); undoing it
        /// stops the run, while it is not delivered.
        Delegated = "delegated",
        /// The assistant wrote a goal for a team, to go once the person says so (`delegation`,
        /// `team`, `goal`, `code`).
        Drafted = "drafted",
        /// The assistant passed the person's words on to a team's lead (`run`, `team`, `text`).
        Relayed = "relayed",
        /// The assistant answered a team's question with the person's words (`run`, `team`, `n`,
        /// `answer`).
        Answered = "answered",
        /// The assistant stopped a team's run the person asked it to (`run`, `team`).
        Stopped = "stopped",
    }
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub id: String,
    pub kind: LogKind,
    pub data: Value,
    pub at: i64,
    pub undone_at: Option<i64>,
}

fn item_of(r: &rusqlite::Row) -> rusqlite::Result<Item> {
    Ok(Item { id: r.get(0)?, source: r.get(1)?, key: r.get(2)?, title: r.get(3)?, body: r.get(4)?, at: r.get(5)? })
}

const ITEM: &str = "SELECT id, source, key, title, body, at FROM assistant_items";

fn memory_of(r: &rusqlite::Row) -> rusqlite::Result<MemoryEntry> {
    let basis: String = r.get(3)?;
    Ok(MemoryEntry {
        id: r.get(0)?,
        topic: r.get(1)?,
        text: r.get(2)?,
        basis: serde_json::from_str(&basis).unwrap_or_default(),
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
    })
}

fn proposal_of(r: &rusqlite::Row) -> rusqlite::Result<Proposal> {
    let ops: String = r.get(4)?;
    let status: String = r.get(5)?;
    Ok(Proposal {
        id: r.get(0)?,
        source: r.get(1)?,
        title: r.get(2)?,
        why: r.get(3)?,
        ops: serde_json::from_str(&ops).unwrap_or_default(),
        status: ProposalStatus::parse(&status).unwrap_or(ProposalStatus::Dismissed),
        created_at: r.get(6)?,
        decided_at: r.get(7)?,
    })
}

fn message_of(r: &rusqlite::Row) -> rusqlite::Result<Message> {
    let kind: String = r.get(1)?;
    let via: String = r.get(4)?;
    let images: String = r.get(5)?;
    Ok(Message {
        id: r.get(0)?,
        kind: MessageKind::parse(&kind).unwrap_or(MessageKind::Reply),
        text: r.get(2)?,
        at: r.get(3)?,
        via: Via::parse(&via).unwrap_or_default(),
        images: serde_json::from_str(&images).unwrap_or_default(),
    })
}

fn log_of(r: &rusqlite::Row) -> rusqlite::Result<LogEntry> {
    let kind: String = r.get(1)?;
    let data: String = r.get(2)?;
    Ok(LogEntry {
        id: r.get(0)?,
        kind: LogKind::parse(&kind).unwrap_or(LogKind::Collected),
        data: serde_json::from_str(&data).unwrap_or(Value::Null),
        at: r.get(3)?,
        undone_at: r.get(4)?,
    })
}

/// What the person said in one of Janus's runs: its goal (a chat's first message), where it
/// ran (its workspace's name, else its folder), and their messages in order, without the ones
/// they took back.
#[derive(Clone, Debug, PartialEq)]
pub struct PersonWords {
    pub run: String,
    pub goal: String,
    pub place: String,
    pub created_at: i64,
    /// Each message's text and when it was sent.
    pub said: Vec<(String, i64)>,
}

impl Db {
    /// What the person said in the newest `limit` runs of `kind`, newest run first.
    pub fn person_words(&self, kind: crate::status::RunKind, limit: usize) -> Result<Vec<PersonWords>> {
        use crate::events::EventKind;
        let conn = self.0.lock().unwrap();
        let newest = "SELECT id, goal, cwd, config, created_at FROM runs WHERE kind = ?1 ORDER BY created_at DESC, id DESC LIMIT ?2";
        let taken: std::collections::HashSet<String> = conn
            .prepare(&format!(
                "SELECT json_extract(data, '$.id') FROM events WHERE type = ?3 AND run_id IN (SELECT id FROM ({newest}))"
            ))?
            .query_map(params![kind.as_str(), limit as i64, EventKind::MessageRetracted.as_str()], |r| r.get::<_, Option<String>>(0))?
            .filter_map(|r| r.ok().flatten())
            .collect();
        let mut stmt = conn.prepare(&format!(
            "SELECT r.id, r.goal, COALESCE(json_extract(r.config, '$.workspace.name'), r.cwd), r.created_at,
                    json_extract(e.data, '$.id'), json_extract(e.data, '$.text'), e.ts
             FROM ({newest}) r
             LEFT JOIN events e ON e.run_id = r.id AND e.type = ?3 AND e.actor = 'user'
             ORDER BY r.created_at DESC, r.id DESC, e.seq"
        ))?;
        let rows = stmt.query_map(params![kind.as_str(), limit as i64, EventKind::UserMessage.as_str()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<i64>>(6)?,
            ))
        })?;
        let mut out: Vec<PersonWords> = vec![];
        for row in rows {
            let (run, goal, place, created_at, id, text, ts) = row?;
            if out.last().is_none_or(|w| w.run != run) {
                out.push(PersonWords { run, goal, place, created_at, said: vec![] });
            }
            if let (Some(text), Some(ts)) = (text, ts)
                && !id.is_some_and(|id| taken.contains(&id))
            {
                out.last_mut().expect("pushed above").said.push((text, ts));
            }
        }
        Ok(out)
    }

    /// Keep item `it`, replacing the one its source already has under the same key. Whether it is
    /// new or changed comes back: an unchanged item is left alone.
    /// Keep a source's `items` from one collection, all or nothing, unless the source was removed
    /// meanwhile; how many are new or changed.
    pub fn put_items<'a>(&self, source: &str, items: impl Iterator<Item = &'a Item>) -> Result<usize> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        if !source_kept(&tx, source)? {
            return Ok(0);
        }
        let mut new = 0;
        for it in items {
            new += usize::from(put_item_in(&tx, it)?);
        }
        tx.commit()?;
        Ok(new)
    }

    /// The keys a source's items have, with when each happened.
    pub fn item_keys(&self, source: &str) -> Result<std::collections::HashMap<String, i64>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT key, at FROM assistant_items WHERE source = ?1")?;
        let rows = stmt.query_map(params![source], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Drop a source's items under `keys` (files gone from its folder).
    pub fn drop_items(&self, source: &str, keys: &[String]) -> Result<()> {
        let conn = self.0.lock().unwrap();
        for k in keys {
            conn.execute("DELETE FROM assistant_items WHERE source = ?1 AND key = ?2", params![source, k])?;
        }
        Ok(())
    }

    /// How many items each source has.
    pub fn item_counts(&self) -> Result<std::collections::HashMap<String, i64>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT source, COUNT(*) FROM assistant_items GROUP BY source")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The latest time a source's items happened at, for collecting only what is newer.
    pub fn latest_item_at(&self, source: &str) -> Result<Option<i64>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row("SELECT MAX(at) FROM assistant_items WHERE source = ?1", params![source], |r| r.get(0))?)
    }

    pub fn item(&self, id: &str) -> Result<Option<Item>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{ITEM} WHERE id = ?1"), params![id], item_of).optional()?)
    }

    /// Items whose title or text holds every one of `words` (any case), newest first; with none,
    /// the newest items. `since` keeps only those that happened after it.
    pub fn find_items(&self, words: &[String], since: Option<i64>, limit: usize) -> Result<Vec<Item>> {
        let conn = self.0.lock().unwrap();
        let mut sql = format!("{ITEM} WHERE at >= ?1");
        let mut args: Vec<rusqlite::types::Value> = vec![since.unwrap_or(0).into()];
        for w in words {
            args.push(format!("%{}%", w.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")).into());
            let n = args.len();
            sql.push_str(&format!(" AND (title LIKE ?{n} ESCAPE '\\' OR body LIKE ?{n} ESCAPE '\\')"));
        }
        sql.push_str(&format!(" ORDER BY at DESC LIMIT {limit}"));
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args), item_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn assistant_memory(&self) -> Result<Vec<MemoryEntry>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, topic, text, basis, created_at, updated_at FROM assistant_memory ORDER BY topic, updated_at DESC",
        )?;
        let rows = stmt.query_map([], memory_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn assistant_memory_entry(&self, id: &str) -> Result<Option<MemoryEntry>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT id, topic, text, basis, created_at, updated_at FROM assistant_memory WHERE id = ?1",
                params![id],
                memory_of,
            )
            .optional()?)
    }

    pub fn put_assistant_memory(&self, m: &MemoryEntry) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO assistant_memory (id, topic, text, basis, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET topic = ?2, text = ?3, basis = ?4, updated_at = ?6",
            params![m.id, m.topic, m.text, serde_json::to_string(&m.basis)?, m.created_at, m.updated_at],
        )?;
        Ok(())
    }

    pub fn drop_assistant_memory(&self, id: &str) -> Result<()> {
        self.0.lock().unwrap().execute("DELETE FROM assistant_memory WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn put_proposal(&self, p: &Proposal) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO assistant_proposals (id, source, title, why, ops, status, created_at, decided_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET status = ?6, decided_at = ?8",
            params![
                p.id,
                p.source,
                p.title,
                p.why,
                serde_json::to_string(&p.ops)?,
                p.status.as_str(),
                p.created_at,
                p.decided_at
            ],
        )?;
        Ok(())
    }

    pub fn proposal(&self, id: &str) -> Result<Option<Proposal>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT id, source, title, why, ops, status, created_at, decided_at FROM assistant_proposals WHERE id = ?1",
                params![id],
                proposal_of,
            )
            .optional()?)
    }

    /// Proposals still waiting for the person, oldest first.
    pub fn open_proposals(&self) -> Result<Vec<Proposal>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, source, title, why, ops, status, created_at, decided_at FROM assistant_proposals
             WHERE status = 'open' ORDER BY created_at",
        )?;
        let rows = stmt.query_map([], proposal_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn put_todo(&self, t: &Todo) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO assistant_todos (id, text, due, done_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET text = ?2, due = ?3, done_at = ?4",
            params![t.id, t.text, t.due, t.done_at, t.created_at],
        )?;
        Ok(())
    }

    pub fn drop_todo(&self, id: &str) -> Result<()> {
        self.0.lock().unwrap().execute("DELETE FROM assistant_todos WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Todos not done, and those done in the last day, the open ones first.
    pub fn todos(&self, done_since: i64) -> Result<Vec<Todo>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, text, due, done_at, created_at FROM assistant_todos
             WHERE done_at IS NULL OR done_at >= ?1 ORDER BY done_at IS NOT NULL, COALESCE(due, created_at)",
        )?;
        let rows = stmt.query_map(params![done_since], |r| {
            Ok(Todo { id: r.get(0)?, text: r.get(1)?, due: r.get(2)?, done_at: r.get(3)?, created_at: r.get(4)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn todo(&self, id: &str) -> Result<Option<Todo>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT id, text, due, done_at, created_at FROM assistant_todos WHERE id = ?1",
                params![id],
                |r| {
                    Ok(Todo {
                        id: r.get(0)?,
                        text: r.get(1)?,
                        due: r.get(2)?,
                        done_at: r.get(3)?,
                        created_at: r.get(4)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn add_message(&self, m: &Message) -> Result<()> {
        add_message_in(&self.0.lock().unwrap(), m)
    }

    /// Whether message `id` is still in the conversation.
    pub fn has_message(&self, id: &str) -> Result<bool> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row("SELECT 1 FROM assistant_messages WHERE id = ?1", params![id], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Keep reply `m` to message `said`, unless the conversation was cleared since (`said` is
    /// gone): whether it was kept. A reply to a WeChat message is noted as its answer.
    pub fn add_reply(&self, said: &str, m: &Message) -> Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let n = tx.execute(
            "INSERT INTO assistant_messages (id, kind, text, at, via, images) SELECT ?1, ?2, ?3, ?4, ?5, ?6
             WHERE EXISTS (SELECT 1 FROM assistant_messages WHERE id = ?7)",
            params![m.id, m.kind.as_str(), m.text, m.at, m.via.as_str(), pictures(&m.images), said],
        )?;
        tx.execute("UPDATE assistant_weixin_replies SET reply = ?1 WHERE said = ?2", params![m.id, said])?;
        tx.commit()?;
        Ok(n > 0)
    }

    /// The conversation's messages since `since`, oldest first.
    pub fn messages(&self, since: i64) -> Result<Vec<Message>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT id, kind, text, at, via, images FROM assistant_messages WHERE at >= ?1 ORDER BY at, id")?;
        let rows = stmt.query_map(params![since], message_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Message `id`, if it is still there.
    pub fn message(&self, id: &str) -> Result<Option<Message>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT id, kind, text, at, via, images FROM assistant_messages WHERE id = ?1",
                params![id],
                message_of,
            )
            .optional()?)
    }

    /// Keep the pictures of message `id` (its words followed by `note` when one is given), and
    /// it as it now is; none when it is gone (the conversation was cleared meanwhile).
    pub fn set_message_pictures(&self, id: &str, images: &[Picture], note: Option<&str>) -> Result<Option<Message>> {
        let conn = self.0.lock().unwrap();
        conn.execute(
            "UPDATE assistant_messages SET images = ?2,
                 text = CASE WHEN ?3 IS NULL THEN text WHEN text = '' THEN ?3 ELSE text || char(10) || ?3 END
             WHERE id = ?1",
            params![id, pictures(images), note],
        )?;
        drop(conn);
        self.message(id)
    }

    /// When the person last wrote or was last answered.
    pub fn last_talk_at(&self) -> Result<Option<i64>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row("SELECT MAX(at) FROM assistant_messages WHERE kind IN ('user', 'reply')", [], |r| r.get(0))?)
    }

    /// The latest brief, if any.
    pub fn latest_brief(&self) -> Result<Option<Message>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT id, text, at FROM assistant_messages WHERE kind = 'brief' ORDER BY at DESC LIMIT 1",
                [],
                |r| {
                    Ok(Message {
                        id: r.get(0)?,
                        kind: MessageKind::Brief,
                        text: r.get(1)?,
                        at: r.get(2)?,
                        via: Via::App,
                        images: vec![],
                    })
                },
            )
            .optional()?)
    }

    /// Delete one brief; whether there was one.
    pub fn drop_brief(&self, id: &str) -> Result<bool> {
        let n = self
            .0
            .lock()
            .unwrap()
            .execute("DELETE FROM assistant_messages WHERE id = ?1 AND kind = 'brief'", params![id])?;
        self.0.lock().unwrap().execute("DELETE FROM assistant_weixin_briefs WHERE brief = ?1", params![id])?;
        Ok(n > 0)
    }

    /// Delete the conversation, not the briefs: the person's messages, the replies (with what
    /// became of the WeChat ones), what the assistant told and the digests. Which WeChat messages
    /// were seen stays (a replay stays out); so do the events and decisions (without the
    /// messages), so nothing is judged or listed again.
    pub fn clear_conversation(&self) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM assistant_messages WHERE kind IN ('user', 'reply', 'tell', 'digest', 'team')", [])?;
        tx.execute("DELETE FROM assistant_weixin_replies", [])?;
        tx.execute("DELETE FROM assistant_team_notes", [])?;
        tx.execute("DELETE FROM assistant_tells", [])?;
        tx.execute("UPDATE assistant_decisions SET message = NULL WHERE message IS NOT NULL", [])?;
        tx.execute("UPDATE assistant_digests SET message = NULL WHERE message IS NOT NULL", [])?;
        tx.commit()?;
        Ok(())
    }

    /// Every brief, newest first, until the person deletes it.
    pub fn briefs(&self) -> Result<Vec<Message>> {
        let conn = self.0.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT id, text, at FROM assistant_messages WHERE kind = 'brief' ORDER BY at DESC, id DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(Message {
                id: r.get(0)?,
                kind: MessageKind::Brief,
                text: r.get(1)?,
                at: r.get(2)?,
                via: Via::App,
                images: vec![],
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_log(&self, e: &LogEntry) -> Result<()> {
        add_log_in(&self.0.lock().unwrap(), e)
    }

    /// Log what a collection of `source` brought in, unless the source was removed meanwhile.
    pub fn add_source_log(&self, source: &str, e: &LogEntry) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        if source_kept(&tx, source)? {
            add_log_in(&tx, e)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn log_entry(&self, id: &str) -> Result<Option<LogEntry>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row("SELECT id, kind, data, at, undone_at FROM assistant_log WHERE id = ?1", params![id], log_of)
            .optional()?)
    }

    pub fn set_log_undone(&self, id: &str, at: i64) -> Result<()> {
        self.0.lock().unwrap().execute("UPDATE assistant_log SET undone_at = ?2 WHERE id = ?1", params![id, at])?;
        Ok(())
    }

    /// The newest log entries, newest first, without the collections: notifications are
    /// collected every minute, and those rows would push out what the assistant and the person did.
    pub fn log(&self, limit: usize) -> Result<Vec<LogEntry>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT id, kind, data, at, undone_at FROM assistant_log WHERE kind != 'collected' ORDER BY at DESC, id DESC LIMIT {limit}"
        ))?;
        let rows = stmt.query_map([], log_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The log entries from `from` until before `to`, oldest first.
    pub fn log_between(&self, from: i64, to: i64) -> Result<Vec<LogEntry>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, kind, data, at, undone_at FROM assistant_log WHERE at >= ?1 AND at < ?2 ORDER BY at, id",
        )?;
        let rows = stmt.query_map(params![from, to], log_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Remove everything the assistant keeps in the database's own tables, but the grant: it goes
    /// on rising, so nothing claimed before is taken for allowed after.
    pub fn forget_assistant(&self) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM configs WHERE kind IN (?1, ?2)",
            params![super::ConfigKind::Assistant.as_str(), super::ConfigKind::AssistantSource.as_str()],
        )?;
        tx.execute_batch(
            "DELETE FROM assistant_items; DELETE FROM assistant_memory; DELETE FROM assistant_proposals;
             DELETE FROM assistant_todos; DELETE FROM assistant_messages; DELETE FROM assistant_log;
             DELETE FROM assistant_evidence; DELETE FROM assistant_notice_cursors; DELETE FROM assistant_gaps;
             DELETE FROM assistant_weixin; DELETE FROM assistant_weixin_seen; DELETE FROM assistant_weixin_replies;
             DELETE FROM assistant_weixin_briefs;
             DELETE FROM assistant_events; DELETE FROM assistant_batches; DELETE FROM assistant_batch_members;
             DELETE FROM assistant_attempts; DELETE FROM assistant_decisions; DELETE FROM assistant_digests;
             DELETE FROM assistant_digest_members; DELETE FROM assistant_tells;
             DELETE FROM assistant_delegations; DELETE FROM assistant_team_notes;",
        )?;
        super::judge::bump_grant(&tx, crate::util::now_ms())?;
        tx.commit()?;
        Ok(())
    }
}

/// Whether `source` is still a source: what a collection read is kept only then, in the same
/// transaction, so a source removed (or all the assistant's data) while it was read gets nothing.
pub(super) fn source_kept(conn: &rusqlite::Connection, source: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM configs WHERE kind = ?1 AND id = ?2",
            params![super::ConfigKind::AssistantSource.as_str(), source],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// One item kept on a connection or transaction already held: notifications keep their items in
/// the same transaction as their evidence.
pub(super) fn put_item_in(conn: &rusqlite::Connection, it: &Item) -> Result<bool> {
    let had: Option<(String, i64, String)> = conn
        .query_row(
            "SELECT body, at, title FROM assistant_items WHERE source = ?1 AND key = ?2",
            params![it.source, it.key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    if had.as_ref().is_some_and(|(body, at, title)| *body == it.body && *at == it.at && *title == it.title) {
        return Ok(false);
    }
    conn.execute(
        "INSERT INTO assistant_items (id, source, key, title, body, at, seen_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(source, key) DO UPDATE SET title = ?4, body = ?5, at = ?6, seen_at = ?7",
        params![it.id, it.source, it.key, it.title, it.body, it.at, crate::util::now_ms()],
    )?;
    Ok(true)
}

/// A message's pictures as stored.
fn pictures(p: &[Picture]) -> String {
    serde_json::to_string(p).unwrap_or_else(|_| "[]".into())
}

pub(super) fn add_message_in(conn: &rusqlite::Connection, m: &Message) -> Result<()> {
    conn.execute(
        "INSERT INTO assistant_messages (id, kind, text, at, via, images) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![m.id, m.kind.as_str(), m.text, m.at, m.via.as_str(), pictures(&m.images)],
    )?;
    Ok(())
}

pub(super) fn add_log_in(conn: &rusqlite::Connection, e: &LogEntry) -> Result<()> {
    conn.execute(
        "INSERT INTO assistant_log (id, kind, data, at, undone_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![e.id, e.kind.as_str(), e.data.to_string(), e.at, e.undone_at],
    )?;
    Ok(())
}
