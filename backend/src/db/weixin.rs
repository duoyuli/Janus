//! What the steward keeps of its WeChat connection: the one ClawBot it is bound to, where its
//! receiving stands, which WeChat messages were seen, and the outbox: what is to go to WeChat
//! (the answer to each message the person wrote there, the briefs, the teams' notes) and what
//! became of it. The bot token is not here: it is in `data/secrets/steward/weixin.json`
//! (`Layout::steward_weixin`).
// @project-doc docs/domains/20261206-steward_weixin.md#weixin

use super::Db;
use crate::wire::wire_enum;
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

wire_enum! {
    /// What a row of the WeChat outbox (`steward_weixin_outbox`) goes back for.
    pub enum OutboxKind {
        /// The answer to a message the person wrote in WeChat: the row is their message's, and
        /// names the answer once it is kept (`reply`).
        Answer = "answer",
        /// A brief, when the person wants briefs in WeChat.
        Brief = "brief",
        /// A note of a team's run the person asked for from WeChat (`steward_team_notes`).
        Team = "team",
        /// Janus telling the person a follow-up is due, while WeChat is connected.
        Due = "due",
    }
}

/// Put message `message` in the WeChat outbox as `kind`, its outcome so far `outcome`; one there
/// already takes the new outcome.
pub(super) fn put_outbox_in(
    conn: &Connection,
    message: &str,
    kind: OutboxKind,
    outcome: WeixinDelivery,
    at: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO steward_weixin_outbox (message, kind, outcome, at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(message) DO UPDATE SET outcome = ?3, at = ?4",
        params![message, kind.as_str(), outcome.as_str(), at],
    )
}

wire_enum! {
    /// Why the connection stopped receiving: iLink said its token is no longer good.
    pub enum Lapse {
        /// Paused for an hour after iLink first said so; then it tries once more.
        Paused = "paused",
        /// It said so again after the hour: stopped, until the person connects again.
        Stopped = "stopped",
    }
}

/// The ClawBot the steward is bound to: one row, while it is connected.
#[derive(Clone, Debug, PartialEq)]
pub struct WeixinLink {
    /// This connection, new each time the person connects (the same ClawBot again too): what
    /// receiving for an earlier connection writes no longer lands, and the token's file names it.
    pub id: String,
    /// The bot's account (`ilink_bot_id`).
    pub bot_id: String,
    /// The person who scanned the code (`ilink_user_id`): the only one whose messages are read.
    pub user_id: String,
    /// The API address iLink gave when the binding was confirmed.
    pub base_url: String,
    /// The protocol version Janus spoke when it was bound (`weixin::PROTOCOL`).
    pub protocol: String,
    /// When the person accepted, on the WeChat tab, what goes through WeChat's servers.
    pub consented_at: i64,
    pub connected_at: i64,
    /// Where receiving stands (`get_updates_buf`): saved once a batch is kept, empty at first.
    pub cursor: String,
    /// When the person's latest message was sent: replies are possible for 24 hours after it.
    pub last_in: Option<i64>,
    pub lapse: Option<Lapse>,
    pub lapsed_at: Option<i64>,
}

wire_enum! {
    /// What became of a message the person wrote in WeChat: answered and sent back, or why not.
    pub enum WeixinDelivery {
        /// Waiting: a message the person wrote, for its answer; a brief or a team's note, to go.
        Pending = "pending",
        /// A message the person wrote whose answer is kept (`reply`) and is to go back: on its
        /// way, or, after a restart, to be sent while WeChat still takes a reply.
        Sending = "sending",
        Sent = "sent",
        /// Only the first parts of a long answer went.
        Partial = "partial",
        /// The person's message was more than 24 hours old: WeChat no longer takes a reply.
        Expired = "expired",
        /// iLink said the connection's token is no longer good.
        Lapsed = "lapsed",
        /// WeChat could not be reached, after a few tries.
        Network = "network",
        /// iLink refused it (a non-zero `ret`).
        Refused = "refused",
        /// The person disconnected WeChat before it was answered or sent.
        Disconnected = "disconnected",
        /// Janus stopped before it was answered: what a reply needs was only in memory.
        Interrupted = "interrupted",
        /// The steward could not answer it (the error shows on its page).
        Failed = "failed",
    }
}

/// A message from the person's WeChat to keep: `key` names it among those seen (none when it
/// has nothing that names it for sure), `said` is it as the conversation's, when it has words.
pub struct WeixinIn<'a> {
    pub key: Option<String>,
    pub said: Option<&'a super::Message>,
}

/// How long it is remembered that a WeChat message was seen: far longer than iLink replays.
const SEEN_FOR: i64 = 7 * 24 * 3600 * 1000;

fn link_of(r: &rusqlite::Row) -> rusqlite::Result<WeixinLink> {
    let lapse: Option<String> = r.get(9)?;
    Ok(WeixinLink {
        id: r.get(0)?,
        bot_id: r.get(1)?,
        user_id: r.get(2)?,
        base_url: r.get(3)?,
        protocol: r.get(4)?,
        consented_at: r.get(5)?,
        connected_at: r.get(6)?,
        cursor: r.get(7)?,
        last_in: r.get(8)?,
        lapse: lapse.as_deref().and_then(Lapse::parse),
        lapsed_at: r.get(10)?,
    })
}

impl Db {
    /// The ClawBot the steward is bound to, if any.
    pub fn weixin_link(&self) -> Result<Option<WeixinLink>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT id, bot_id, user_id, base_url, protocol, consented_at, connected_at, cursor, last_in, lapse, lapsed_at
                 FROM steward_weixin LIMIT 1",
                [],
                link_of,
            )
            .optional()?)
    }

    /// Bind the steward to `l`, in place of any earlier connection.
    pub fn put_weixin_link(&self, l: &WeixinLink) -> Result<()> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM steward_weixin", [])?;
        tx.execute(
            "INSERT INTO steward_weixin
                 (id, bot_id, user_id, base_url, protocol, consented_at, connected_at, cursor, last_in, lapse, lapsed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                l.id,
                l.bot_id,
                l.user_id,
                l.base_url,
                l.protocol,
                l.consented_at,
                l.connected_at,
                l.cursor,
                l.last_in,
                l.lapse.map(Lapse::as_str),
                l.lapsed_at
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// A batch received, kept at once with where receiving stands: the person's messages in it
    /// that were not seen before (their words kept in the conversation, each waiting for its
    /// answer), the cursor after it (an empty one keeps the last) and when the person's latest
    /// message was sent (`last_in`). Whether each was new, in order; none, and nothing kept,
    /// when connection `link` is no longer the one (disconnected or replaced meanwhile). A
    /// message without a key is always new.
    pub fn weixin_received(
        &self,
        link: &str,
        batch: &[WeixinIn],
        cursor: &str,
        last_in: Option<i64>,
        now: i64,
    ) -> Result<Option<Vec<bool>>> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        if tx.query_row("SELECT 1 FROM steward_weixin WHERE id = ?1", params![link], |_| Ok(())).optional()?.is_none() {
            return Ok(None);
        }
        tx.execute("DELETE FROM steward_weixin_seen WHERE at < ?1", params![now - SEEN_FOR])?;
        let mut new = vec![];
        for m in batch {
            let fresh = match &m.key {
                Some(key) => {
                    tx.execute("INSERT OR IGNORE INTO steward_weixin_seen (id, at) VALUES (?1, ?2)", params![key, now])?
                        > 0
                }
                None => true,
            };
            if fresh && let Some(said) = m.said {
                super::steward::add_message_in(&tx, said)?;
                put_outbox_in(&tx, &said.id, OutboxKind::Answer, WeixinDelivery::Pending, now)?;
            }
            new.push(fresh);
        }
        tx.execute(
            "UPDATE steward_weixin SET cursor = CASE WHEN ?1 = '' THEN cursor ELSE ?1 END,
                 last_in = CASE WHEN ?2 IS NULL THEN last_in ELSE MAX(COALESCE(last_in, 0), ?2) END
             WHERE id = ?3",
            params![cursor, last_in, link],
        )?;
        tx.commit()?;
        Ok(Some(new))
    }

    /// Connection `link` lapsed (`Some`), or receives again (`None`); nothing when it is no
    /// longer the one.
    pub fn set_weixin_lapse(&self, link: &str, lapse: Option<Lapse>, at: i64) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE steward_weixin SET lapse = ?1, lapsed_at = CASE WHEN ?1 IS NULL THEN NULL ELSE ?2 END WHERE id = ?3",
            params![lapse.map(Lapse::as_str), at, link],
        )?;
        Ok(())
    }

    /// Forget the ClawBot: the conversation and what went back to WeChat stay.
    pub fn drop_weixin_link(&self) -> Result<()> {
        self.0.lock().unwrap().execute("DELETE FROM steward_weixin", [])?;
        Ok(())
    }

    /// Put message `message` in the outbox as `kind`, its outcome so far `outcome` (a brief when
    /// it is written; again, its outcome since).
    pub fn put_outbox(&self, message: &str, kind: OutboxKind, outcome: WeixinDelivery, at: i64) -> Result<()> {
        put_outbox_in(&self.0.lock().unwrap(), message, kind, outcome, at)?;
        Ok(())
    }

    /// What became of message `message` in the outbox, from now on `outcome`; nothing when it is
    /// no longer there (the conversation was cleared, the brief deleted or no longer to go).
    pub fn set_outbox(&self, message: &str, outcome: WeixinDelivery, at: i64) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE steward_weixin_outbox SET outcome = ?2, at = ?3 WHERE message = ?1",
            params![message, outcome.as_str(), at],
        )?;
        Ok(())
    }

    /// What became of message `message` in WeChat, and when that was noted; none when it was
    /// never to go there.
    pub fn outbox(&self, message: &str) -> Result<Option<(WeixinDelivery, i64)>> {
        let conn = self.0.lock().unwrap();
        let row: Option<(String, i64)> = conn
            .query_row("SELECT outcome, at FROM steward_weixin_outbox WHERE message = ?1", params![message], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        Ok(row.and_then(|(o, at)| WeixinDelivery::parse(&o).map(|d| (d, at))))
    }

    /// The person's WeChat messages still waiting for their answer, oldest first.
    pub fn weixin_pending(&self) -> Result<Vec<super::Message>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT m.id, m.kind, m.text, m.at, m.via, m.images, m.looked FROM steward_weixin_outbox o
             JOIN steward_messages m ON m.id = o.message
             WHERE o.kind = ?1 AND o.outcome = ?2 ORDER BY m.at, m.id",
        )?;
        let rows = stmt.query_map(
            params![OutboxKind::Answer.as_str(), WeixinDelivery::Pending.as_str()],
            super::steward::message_of,
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Everything of `kinds` still waiting in the outbox (for its answer, or to go) will not go,
    /// for `outcome`.
    pub fn outbox_not_sent(&self, kinds: &[OutboxKind], outcome: WeixinDelivery, at: i64) -> Result<()> {
        let conn = self.0.lock().unwrap();
        for kind in kinds {
            conn.execute(
                "UPDATE steward_weixin_outbox SET outcome = ?1, at = ?2 WHERE kind = ?3 AND outcome IN (?4, ?5)",
                params![
                    outcome.as_str(),
                    at,
                    kind.as_str(),
                    WeixinDelivery::Pending.as_str(),
                    WeixinDelivery::Sending.as_str()
                ],
            )?;
        }
        Ok(())
    }

    /// The person's WeChat messages whose answers are kept and still to go back, oldest first.
    pub fn weixin_answers_to_go(&self) -> Result<Vec<String>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT o.message FROM steward_weixin_outbox o JOIN steward_messages m ON m.id = o.message
             WHERE o.kind = ?1 AND o.outcome = ?2 ORDER BY m.at, m.id",
        )?;
        let rows =
            stmt.query_map(params![OutboxKind::Answer.as_str(), WeixinDelivery::Sending.as_str()], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What the outbox row of message `message` sends while it still waits to go, and its kind: a
    /// brief or a team's note waiting (`Pending`) sends itself, a message whose answer is kept
    /// (`Sending`) sends that answer. None when nothing of it is to go (sent or settled already,
    /// not answered yet, gone).
    pub fn outbox_to_go(&self, message: &str) -> Result<Option<(OutboxKind, super::Message)>> {
        let conn = self.0.lock().unwrap();
        let row: Option<(String, String, Option<String>)> = conn
            .query_row(
                "SELECT kind, outcome, reply FROM steward_weixin_outbox WHERE message = ?1",
                params![message],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((kind, outcome, reply)) = row else { return Ok(None) };
        let goes = match (OutboxKind::parse(&kind), WeixinDelivery::parse(&outcome)) {
            (Some(k @ (OutboxKind::Brief | OutboxKind::Team | OutboxKind::Due)), Some(WeixinDelivery::Pending)) => {
                Some((k, message.to_string()))
            }
            (Some(OutboxKind::Answer), Some(WeixinDelivery::Sending)) => reply.map(|r| (OutboxKind::Answer, r)),
            _ => None,
        };
        drop(conn);
        let Some((kind, id)) = goes else { return Ok(None) };
        Ok(self.message(&id)?.map(|m| (kind, m)))
    }

    /// What became of each WeChat message written since `since`: by the message's id, its
    /// answer's id (if one was kept) and the outcome.
    pub fn weixin_outcomes(&self, since: i64) -> Result<Vec<(String, Option<String>, WeixinDelivery)>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT o.message, o.reply, o.outcome FROM steward_weixin_outbox o
             JOIN steward_messages m ON m.id = o.message WHERE o.kind = ?1 AND m.at >= ?2",
        )?;
        let rows = stmt.query_map(params![OutboxKind::Answer.as_str(), since], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, String>(2)?))
        })?;
        let mut out = vec![];
        for row in rows {
            let (said, reply, outcome) = row?;
            if let Some(d) = WeixinDelivery::parse(&outcome) {
                out.push((said, reply, d));
            }
        }
        Ok(out)
    }

    /// What of `kind` is still to go to WeChat, oldest first: what was written at `since` or
    /// later, only the latest of it when `latest_only`. Every other one of `kind` waiting will
    /// not go any more: too old (`Expired`).
    pub fn outbox_waiting(&self, kind: OutboxKind, since: i64, now: i64, latest_only: bool) -> Result<Vec<String>> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let mut ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT o.message FROM steward_weixin_outbox o JOIN steward_messages m ON m.id = o.message
                 WHERE o.kind = ?1 AND o.outcome = ?2 AND m.at >= ?3 ORDER BY m.at, m.id",
            )?;
            let rows = stmt.query_map(params![kind.as_str(), WeixinDelivery::Pending.as_str(), since], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        if latest_only && ids.len() > 1 {
            ids.drain(..ids.len() - 1);
        }
        let expired = WeixinDelivery::Expired.as_str();
        let pending = WeixinDelivery::Pending.as_str();
        let kept = serde_json::to_string(&ids)?;
        tx.execute(
            "UPDATE steward_weixin_outbox SET outcome = ?1, at = ?2
             WHERE kind = ?3 AND outcome = ?4 AND message NOT IN (SELECT value FROM json_each(?5))",
            params![expired, now, kind.as_str(), pending, kept],
        )?;
        tx.commit()?;
        Ok(ids)
    }

    /// The person no longer wants briefs in WeChat: those waiting to go are as if never meant to.
    pub fn forget_unsent_weixin_briefs(&self) -> Result<()> {
        self.0.lock().unwrap().execute(
            "DELETE FROM steward_weixin_outbox WHERE kind = ?1 AND outcome = ?2",
            params![OutboxKind::Brief.as_str(), WeixinDelivery::Pending.as_str()],
        )?;
        Ok(())
    }
}
