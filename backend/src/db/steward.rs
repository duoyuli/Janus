//! What the steward keeps in Janus's database, besides its settings and sources (`configs`):
//! the items its sources collected, the folder changes it proposed, its conversation and briefs,
//! and the log of everything it did. Its wiki is files (`steward::wiki`); what goes with it is
//! in `wiki`.
// @project-doc docs/domains/20261202-steward.md#storage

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
    /// Where the person reads it in its own place (a connector's page or thread); empty for the
    /// local sources.
    pub link: String,
}

/// One thing a source found and left aside (a connector's rule, or what is never read): its
/// title, who and where, why, and when it happened. Only shown to the person, never to the model;
/// kept a week.
#[derive(Clone, Debug, PartialEq)]
pub struct Skipped {
    pub key: String,
    pub title: String,
    pub who: String,
    pub why: crate::steward::connectors::Why,
    pub at: i64,
}

/// One source the steward looked into while answering, and how many times.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Looked {
    pub source: String,
    pub count: usize,
}

wire_enum! {
    /// Who wrote a message of the steward's conversation.
    pub enum MessageKind {
        /// The person.
        User = "user",
        /// The steward, answering.
        Reply = "reply",
        /// The steward's brief of the day.
        Brief = "brief",
        /// The steward, telling the person of something that came in (its parts in
        /// `steward_tells`).
        Tell = "tell",
        /// What was held for the person, listed by Janus without the model (`steward_digests`).
        Digest = "digest",
        /// What a team's run the steward passed on asked or delivered, written by Janus without
        /// the model (`steward_team_notes`).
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
        /// The person's WeChat, through the ClawBot they connected (`steward::weixin`).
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
    /// The pictures the person sent with it, in `Layout::steward_images` under its id.
    pub images: Vec<Picture>,
    /// The connectors a reply looked into, and how often; empty for the others.
    pub looked: Vec<Looked>,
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
        /// A page of the wiki changed in one commit (`page`, `commit`, `author`: who wrote it,
        /// `line`: what changed, in words); undoing it puts the page back as it was before, while
        /// nothing changed it since.
        Wiki = "wiki",
        /// The steward would change what the person wrote in the wiki, and asks them
        /// (`suggestion`, `page`, `text`).
        Suggested = "suggested",
        /// The steward noted a follow-up (`followUp`, `text`).
        FollowUp = "follow_up",
        /// The steward changed an open follow-up's words or due time because what it learned
        /// changed it (`followUp`, `text`, `due`: as it made them; `was`: `{text, due}` before;
        /// `why`).
        FollowUpChanged = "follow_up_changed",
        /// The steward closed an open follow-up: done, no longer needed or overtaken (`followUp`,
        /// `text`, `why`).
        FollowUpClosed = "follow_up_closed",
        /// A look over what came in woke the agent and went well (`since`, `until`: what it read,
        /// by when items came in, until the look began; `count`: how many were new). The next
        /// look reads from `until`; before the first, it goes a month back.
        Organized = "organized",
        /// The steward inspected the wiki at night or when asked (`changed`: how many of its
        /// commits); the row is what says tonight's inspection was done.
        Inspected = "inspected",
        /// The steward wrote a brief (`brief`); the row stays when the person deletes the brief,
        /// and it is what says today's brief was written.
        Brief = "brief",
        /// A judgment of what came in was kept (`batch`, `count`: how many events it decided,
        /// `told`: the messages, `skipped`: how many were let be).
        Judged = "judged",
        /// Janus listed what was held (`message`, `count`: how many it listed).
        Digest = "digest",
        /// A goal went to a team (`run`, `team`, `goal`, and `delegation` when the steward
        /// wrote it from the person's message, `followUp` when the person passed a follow-up on);
        /// undoing it stops the run, while it is not delivered.
        Delegated = "delegated",
        /// The steward wrote a goal for a team, to go once the person says so (`delegation`,
        /// `team`, `goal`, `code`).
        Drafted = "drafted",
        /// The steward passed the person's words on to a team's lead (`run`, `team`, `text`).
        Relayed = "relayed",
        /// The steward answered a team's question with the person's words (`run`, `team`, `n`,
        /// `answer`).
        Answered = "answered",
        /// The steward stopped a team's run the person asked it to (`run`, `team`).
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
    Ok(Item {
        id: r.get(0)?,
        source: r.get(1)?,
        key: r.get(2)?,
        title: r.get(3)?,
        body: r.get(4)?,
        at: r.get(5)?,
        link: r.get(6)?,
    })
}

const ITEM: &str = "SELECT id, source, key, title, body, at, link FROM steward_items";

pub(super) fn message_of(r: &rusqlite::Row) -> rusqlite::Result<Message> {
    let kind: String = r.get(1)?;
    let via: String = r.get(4)?;
    let images: String = r.get(5)?;
    let looked: String = r.get(6)?;
    Ok(Message {
        id: r.get(0)?,
        kind: MessageKind::parse(&kind).unwrap_or(MessageKind::Reply),
        text: r.get(2)?,
        at: r.get(3)?,
        via: Via::parse(&via).unwrap_or_default(),
        images: serde_json::from_str(&images).unwrap_or_default(),
        looked: serde_json::from_str(&looked).unwrap_or_default(),
    })
}

fn log_of(r: &rusqlite::Row) -> rusqlite::Result<LogEntry> {
    let kind: String = r.get(1)?;
    let data: String = r.get(2)?;
    Ok(LogEntry {
        id: r.get(0)?,
        kind: LogKind::parse(&kind).ok_or_else(|| {
            rusqlite::Error::FromSqlConversionFailure(1, rusqlite::types::Type::Text, format!("log kind {kind}").into())
        })?,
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

    /// Keep a source's `items` from one collection and note what the rules of what is never read
    /// left aside (`skipped`), all or nothing, unless the source was removed meanwhile; how many
    /// items are new or changed. An unchanged item is left alone.
    pub fn keep_items(&self, source: &str, items: &[Item], skipped: &[Skipped]) -> Result<usize> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        if !source_kept(&tx, source)? {
            return Ok(0);
        }
        let mut new = 0;
        for it in items {
            new += usize::from(put_item_in(&tx, it)?);
        }
        put_skipped_in(&tx, source, skipped)?;
        tx.commit()?;
        Ok(new)
    }

    /// What a source left aside since `since` (by when it was noted), newest first, at most
    /// `limit`.
    pub fn skipped(&self, source: &str, since: i64, limit: usize) -> Result<Vec<Skipped>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT key, title, who, why, at FROM steward_skipped WHERE source = ?1 AND seen_at >= ?2
             ORDER BY at DESC, key LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![source, since, limit as i64], |r| {
            Ok(Skipped { key: r.get(0)?, title: r.get(1)?, who: r.get(2)?, why: json_at(r, 3)?, at: r.get(4)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forget what was left aside before `before`, or a key a source has since kept.
    pub fn expire_skipped(&self, before: i64) -> Result<()> {
        let conn = self.0.lock().unwrap();
        conn.execute("DELETE FROM steward_skipped WHERE seen_at < ?1", params![before])?;
        conn.execute(
            "DELETE FROM steward_skipped WHERE EXISTS
               (SELECT 1 FROM steward_items i WHERE i.source = steward_skipped.source AND i.key = steward_skipped.key)",
            [],
        )?;
        Ok(())
    }

    /// A source's newest items, by when they happened.
    pub fn latest_items(&self, source: &str, limit: usize) -> Result<Vec<Item>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{ITEM} WHERE source = ?1 ORDER BY at DESC, id LIMIT ?2"))?;
        let rows = stmt.query_map(params![source, limit as i64], item_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The keys a source's items have, with when each happened.
    pub fn item_keys(&self, source: &str) -> Result<std::collections::HashMap<String, i64>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare("SELECT key, at FROM steward_items WHERE source = ?1")?;
        let rows = stmt.query_map(params![source], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Drop a source's items under `keys` (files gone from its folder).
    pub fn drop_items(&self, source: &str, keys: &[String]) -> Result<()> {
        let conn = self.0.lock().unwrap();
        for k in keys {
            conn.execute("DELETE FROM steward_items WHERE source = ?1 AND key = ?2", params![source, k])?;
        }
        Ok(())
    }

    /// How many items each source has.
    /// How many items each source has that came in (were new or changed) since `seen_since`.
    pub fn item_counts(&self, seen_since: i64) -> Result<std::collections::HashMap<String, i64>> {
        let conn = self.0.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT source, COUNT(*) FROM steward_items WHERE seen_at >= ?1 GROUP BY source")?;
        let rows = stmt.query_map(params![seen_since], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The latest time a source's items happened at, for collecting only what is newer.
    pub fn latest_item_at(&self, source: &str) -> Result<Option<i64>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row("SELECT MAX(at) FROM steward_items WHERE source = ?1", params![source], |r| r.get(0))?)
    }

    pub fn item(&self, id: &str) -> Result<Option<Item>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{ITEM} WHERE id = ?1"), params![id], item_of).optional()?)
    }

    /// The items collected or changed after `since` (by when they came in, not when they
    /// happened: a file copied with its old date, a notification read late), newest first, at
    /// most `limit`; and how many there are. A look's `until` is taken after its collection, so
    /// what that collection kept is not counted again.
    pub fn items_seen_since(&self, since: i64, limit: usize) -> Result<(Vec<Item>, usize)> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{ITEM} WHERE seen_at > ?1 ORDER BY seen_at DESC, id LIMIT ?2"))?;
        let rows = stmt.query_map(params![since, limit as i64], item_of)?;
        let items: Vec<Item> = rows.collect::<rusqlite::Result<_>>()?;
        let n: i64 =
            conn.query_row("SELECT COUNT(*) FROM steward_items WHERE seen_at > ?1", params![since], |r| r.get(0))?;
        Ok((items, n as usize))
    }

    /// How many items of each source came in or changed between `from` and `to`, by source id.
    pub fn items_seen_by_source(&self, from: i64, to: i64) -> Result<Vec<(String, usize)>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT source, COUNT(*) FROM steward_items WHERE seen_at >= ?1 AND seen_at < ?2 GROUP BY source ORDER BY source",
        )?;
        let rows = stmt.query_map(params![from, to], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The latest log row of `kind`.
    pub fn latest_log(&self, kind: LogKind) -> Result<Option<LogEntry>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT id, kind, data, at, undone_at FROM steward_log WHERE kind = ?1 ORDER BY at DESC, id DESC LIMIT 1",
                params![kind.as_str()],
                log_of,
            )
            .optional()?)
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

    pub fn add_message(&self, m: &Message) -> Result<()> {
        add_message_in(&self.0.lock().unwrap(), m)
    }

    /// Whether message `id` is still in the conversation.
    pub fn has_message(&self, id: &str) -> Result<bool> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row("SELECT 1 FROM steward_messages WHERE id = ?1", params![id], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Keep reply `m` to message `said`, unless the conversation was cleared since (`said` is
    /// gone): whether it was kept. A reply to a WeChat message is noted as its answer.
    pub fn add_reply(&self, said: &str, m: &Message) -> Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let n = tx.execute(
            "INSERT INTO steward_messages (id, kind, text, at, via, images, looked) SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?8
             WHERE EXISTS (SELECT 1 FROM steward_messages WHERE id = ?7)",
            params![m.id, m.kind.as_str(), m.text, m.at, m.via.as_str(), pictures(&m.images), said, looked(&m.looked)],
        )?;
        tx.execute(
            "UPDATE steward_weixin_outbox SET reply = ?1 WHERE message = ?2 AND kind = ?3",
            params![m.id, said, super::OutboxKind::Answer.as_str()],
        )?;
        tx.commit()?;
        Ok(n > 0)
    }

    /// The conversation's messages since `since`, oldest first.
    pub fn messages(&self, since: i64) -> Result<Vec<Message>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, kind, text, at, via, images, looked FROM steward_messages WHERE at >= ?1 ORDER BY at, id",
        )?;
        let rows = stmt.query_map(params![since], message_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Message `id`, if it is still there.
    pub fn message(&self, id: &str) -> Result<Option<Message>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT id, kind, text, at, via, images, looked FROM steward_messages WHERE id = ?1",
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
            "UPDATE steward_messages SET images = ?2,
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
        Ok(conn.query_row("SELECT MAX(at) FROM steward_messages WHERE kind IN ('user', 'reply')", [], |r| r.get(0))?)
    }

    /// The latest brief, if any.
    pub fn latest_brief(&self) -> Result<Option<Message>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT id, text, at FROM steward_messages WHERE kind = 'brief' ORDER BY at DESC LIMIT 1",
                [],
                |r| {
                    Ok(Message {
                        id: r.get(0)?,
                        kind: MessageKind::Brief,
                        text: r.get(1)?,
                        at: r.get(2)?,
                        via: Via::App,
                        images: vec![],
                        looked: vec![],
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
            .execute("DELETE FROM steward_messages WHERE id = ?1 AND kind = 'brief'", params![id])?;
        self.0.lock().unwrap().execute("DELETE FROM steward_weixin_outbox WHERE message = ?1", params![id])?;
        Ok(n > 0)
    }

    /// Delete the conversation, not the briefs: the person's messages, the replies (with what
    /// became of the WeChat ones), what the steward told, the digests and the teams' notes. Which
    /// WeChat messages were seen stays (a replay stays out); so do the events and decisions
    /// (without the messages), so nothing is judged or listed again; and the teams' notes' rows,
    /// without their messages and no longer to go to WeChat, so a run's event is not noted again
    /// and their numbers go on.
    pub fn clear_conversation(&self) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM steward_messages WHERE kind IN ('user', 'reply', 'tell', 'digest', 'team')", [])?;
        tx.execute("DELETE FROM steward_weixin_outbox WHERE kind = ?1", params![super::OutboxKind::Answer.as_str()])?;
        tx.execute(
            "UPDATE steward_weixin_outbox SET outcome = ?1 WHERE kind = ?2 AND outcome = ?3",
            params![
                super::WeixinDelivery::Expired.as_str(),
                super::OutboxKind::Team.as_str(),
                super::WeixinDelivery::Pending.as_str()
            ],
        )?;
        tx.execute("DELETE FROM steward_tells", [])?;
        tx.execute("UPDATE steward_decisions SET message = NULL WHERE message IS NOT NULL", [])?;
        tx.execute("UPDATE steward_digests SET message = NULL WHERE message IS NOT NULL", [])?;
        tx.commit()?;
        Ok(())
    }

    /// Every brief, newest first, until the person deletes it.
    pub fn briefs(&self) -> Result<Vec<Message>> {
        let conn = self.0.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT id, text, at FROM steward_messages WHERE kind = 'brief' ORDER BY at DESC, id DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(Message {
                id: r.get(0)?,
                kind: MessageKind::Brief,
                text: r.get(1)?,
                at: r.get(2)?,
                via: Via::App,
                images: vec![],
                looked: vec![],
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_log(&self, e: &LogEntry) -> Result<()> {
        add_log_in(&self.0.lock().unwrap(), e)
    }

    pub fn log_entry(&self, id: &str) -> Result<Option<LogEntry>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row("SELECT id, kind, data, at, undone_at FROM steward_log WHERE id = ?1", params![id], log_of)
            .optional()?)
    }

    pub fn set_log_undone(&self, id: &str, at: i64) -> Result<()> {
        self.0.lock().unwrap().execute("UPDATE steward_log SET undone_at = ?2 WHERE id = ?1", params![id, at])?;
        Ok(())
    }

    /// Every change of the wiki logged for commit `sha` is undone: putting its pages back undid
    /// all of them.
    pub fn set_wiki_commit_undone(&self, sha: &str, at: i64) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE steward_log SET undone_at = ?2
             WHERE kind = 'wiki' AND json_extract(data, '$.commit') = ?1 AND undone_at IS NULL",
            params![sha, at],
        )?;
        Ok(())
    }

    /// The newest log entries, newest first, without the looks over what came in: those come
    /// every interval, and would push out what the steward and the person did.
    pub fn log(&self, limit: usize) -> Result<Vec<LogEntry>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!(
            "SELECT id, kind, data, at, undone_at FROM steward_log WHERE kind != 'organized' ORDER BY at DESC, id DESC LIMIT {limit}"
        ))?;
        let rows = stmt.query_map([], log_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The log entries from `from` until before `to`, oldest first.
    pub fn log_between(&self, from: i64, to: i64) -> Result<Vec<LogEntry>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, kind, data, at, undone_at FROM steward_log WHERE at >= ?1 AND at < ?2 ORDER BY at, id",
        )?;
        let rows = stmt.query_map(params![from, to], log_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Remove everything the steward keeps in the database's own tables, but the grant: it goes
    /// on rising, so nothing claimed before is taken for allowed after.
    pub fn forget_steward(&self) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM configs WHERE kind IN (?1, ?2)",
            params![super::ConfigKind::Steward.as_str(), super::ConfigKind::StewardSource.as_str()],
        )?;
        tx.execute_batch(
            "DELETE FROM steward_items;
             DELETE FROM steward_follow_ups; DELETE FROM steward_citations; DELETE FROM steward_suggestions; DELETE FROM steward_wiki_marks; DELETE FROM steward_messages; DELETE FROM steward_log;
             DELETE FROM steward_evidence; DELETE FROM steward_notice_cursors; DELETE FROM steward_gaps;
             DELETE FROM steward_weixin; DELETE FROM steward_weixin_seen; DELETE FROM steward_weixin_outbox;
             DELETE FROM steward_events; DELETE FROM steward_batches; DELETE FROM steward_batch_members;
             DELETE FROM steward_attempts; DELETE FROM steward_decisions; DELETE FROM steward_digests;
             DELETE FROM steward_digest_members; DELETE FROM steward_tells;
             DELETE FROM steward_delegations; DELETE FROM steward_team_notes; DELETE FROM steward_skipped;",
        )?;
        super::judge::bump_grant(&tx, crate::util::now_ms())?;
        tx.commit()?;
        Ok(())
    }
}

/// Whether `source` is still a source: what a collection read is kept only then, in the same
/// transaction, so a source removed (or all the steward's data) while it was read gets nothing.
pub(super) fn source_kept(conn: &rusqlite::Connection, source: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM configs WHERE kind = ?1 AND id = ?2",
            params![super::ConfigKind::StewardSource.as_str(), source],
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
            "SELECT body, at, title FROM steward_items WHERE source = ?1 AND key = ?2",
            params![it.source, it.key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    if had.as_ref().is_some_and(|(body, at, title)| *body == it.body && *at == it.at && *title == it.title) {
        return Ok(false);
    }
    conn.execute(
        "INSERT INTO steward_items (id, source, key, title, body, at, seen_at, link) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(source, key) DO UPDATE SET title = ?4, body = ?5, at = ?6, seen_at = ?7, link = ?8",
        params![it.id, it.source, it.key, it.title, it.body, it.at, crate::util::now_ms(), it.link],
    )?;
    Ok(true)
}

/// The JSON in column `i`, read as a `T`: what does not read is an error, never taken for none.
pub(super) fn json_at<T: serde::de::DeserializeOwned>(r: &rusqlite::Row<'_>, i: usize) -> rusqlite::Result<T> {
    let text: String = r.get(i)?;
    serde_json::from_str(&text)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e)))
}

/// Note what a source left aside, each once by its key (the latest reason), on a transaction
/// already held.
pub(super) fn put_skipped_in(conn: &rusqlite::Connection, source: &str, rows: &[Skipped]) -> Result<()> {
    let now = crate::util::now_ms();
    for s in rows {
        conn.execute(
            "INSERT INTO steward_skipped (source, key, title, who, why, at, seen_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(source, key) DO UPDATE SET title = ?3, who = ?4, why = ?5, at = ?6,
               seen_at = CASE WHEN steward_skipped.why = ?5 AND steward_skipped.at = ?6 THEN steward_skipped.seen_at ELSE ?7 END",
            params![source, s.key, s.title, s.who, serde_json::to_string(&s.why)?, s.at, now],
        )?;
    }
    Ok(())
}

/// What a reply looked into, as stored.
fn looked(l: &[Looked]) -> String {
    serde_json::to_string(l).unwrap_or_else(|_| "[]".into())
}

/// A message's pictures as stored.
fn pictures(p: &[Picture]) -> String {
    serde_json::to_string(p).unwrap_or_else(|_| "[]".into())
}

pub(super) fn add_message_in(conn: &rusqlite::Connection, m: &Message) -> Result<()> {
    conn.execute(
        "INSERT INTO steward_messages (id, kind, text, at, via, images, looked) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![m.id, m.kind.as_str(), m.text, m.at, m.via.as_str(), pictures(&m.images), looked(&m.looked)],
    )?;
    Ok(())
}

pub(super) fn add_log_in(conn: &rusqlite::Connection, e: &LogEntry) -> Result<()> {
    conn.execute(
        "INSERT INTO steward_log (id, kind, data, at, undone_at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![e.id, e.kind.as_str(), e.data.to_string(), e.at, e.undone_at],
    )?;
    Ok(())
}
