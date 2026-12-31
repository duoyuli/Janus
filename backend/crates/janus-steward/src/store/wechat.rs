//! What the steward keeps of its WeChat connection: the one ClawBot it is bound to, where its
//! receiving stands, which WeChat messages were seen, and the outbox: what is to go to WeChat
//! (the answer to each message the person wrote there, the briefs, the runs' notes) and what
//! became of it. The bot token is not here: it is in `data/secrets/steward/wechat.json`
//! (`Layout::steward_wechat`).

use janus_store::Db;

use crate::store::StewardDb;
use anyhow::Result;
use janus_base::wire_enum;
use janus_store::wire;
use rusqlite::{Connection, OptionalExtension, params};

wire_enum! {
    /// What a row of the WeChat outbox (`steward_wechat_outbox`) goes back for.
    pub enum OutboxKind {
        /// The answer to a message the person wrote in WeChat: the row is their message's, and
        /// names the answer once it is kept (`reply`).
        Answer = "answer",
        /// A brief, when the person wants briefs in WeChat.
        Brief = "brief",
        /// A team message of a run the person asked for from WeChat (`steward_team_messages`).
        Team = "team",
        /// Janus telling the person a follow-up is due, while WeChat is connected.
        Due = "due",
        /// Janus telling the person of trouble with itself, while WeChat is connected.
        Trouble = "trouble",
        /// Janus telling the person what an upgrade changed, while WeChat is connected.
        Upgrade = "upgrade",
        /// The draft of a routine the person asked for from WeChat.
        Routine = "routine",
    }
}

/// Put message `message` in the WeChat outbox as `kind`, its outcome so far `outcome`; one there
/// already takes the new outcome.
pub(crate) fn put_outbox_in(
    conn: &Connection,
    message: &str,
    kind: OutboxKind,
    outcome: WechatDelivery,
    at: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO steward_wechat_outbox (message, kind, outcome, at) VALUES (?1, ?2, ?3, ?4)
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

/// That the connection lapsed: how far, and since when (`lapse`, `lapsed_at`, kept together).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lapsed {
    pub how: Lapse,
    pub at: i64,
}

/// The ClawBot the steward is bound to: one row, while it is connected.
#[derive(Clone, Debug, PartialEq)]
pub struct WechatLink {
    /// This connection, new each time the person connects (the same ClawBot again too): what
    /// receiving for an earlier connection writes no longer lands, and the token's file names it.
    pub id: String,
    /// The bot's account (`ilink_bot_id`).
    pub bot_id: String,
    /// The person who scanned the code (`ilink_user_id`): the only one whose messages are read.
    pub user_id: String,
    /// The API address iLink gave when the binding was confirmed.
    pub base_url: String,
    /// The protocol version Janus spoke when it was bound (`wechat::PROTOCOL`).
    pub protocol: String,
    /// When the person accepted, on the WeChat tab, what goes through WeChat's servers.
    pub consented_at: i64,
    pub connected_at: i64,
    /// Where receiving stands (`get_updates_buf`): saved once a batch is kept, empty at first.
    pub cursor: String,
    /// When the person's latest message was sent: replies are possible for 24 hours after it.
    pub last_in: Option<i64>,
    /// None while its token is good.
    pub lapse: Option<Lapsed>,
}

wire_enum! {
    /// What became of a message the person wrote in WeChat: answered and sent back, or why not.
    pub enum WechatDelivery {
        /// Waiting: a message the person wrote, for its answer; a brief or a run's note, to go.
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
        /// A run's request that was dealt with before it went: it is not sent.
        Settled = "settled",
        /// A run's note that waited while WeChat took nothing, sent in one message with the
        /// others that waited (「期间有 N 件事」).
        Merged = "merged",
    }
}

/// A message from the person's WeChat to keep: `key` names it among those seen (none when it
/// has nothing that names it for sure), `said` is it as the conversation's, when it has words.
pub struct WechatIn<'a> {
    pub key: Option<String>,
    pub said: Option<&'a super::Message>,
}

/// How long it is remembered that a WeChat message was seen: far longer than iLink replays.
const SEEN_FOR: i64 = 7 * 24 * 3600 * 1000;

fn link_of(r: &rusqlite::Row) -> rusqlite::Result<WechatLink> {
    let lapse = match super::wire_or_none(r, 9, Lapse::parse)? {
        Some(how) => {
            let at: Option<i64> = r.get(10)?;
            let at = at.ok_or_else(|| {
                rusqlite::Error::FromSqlConversionFailure(10, rusqlite::types::Type::Null, "失效了却没有时间".into())
            })?;
            Some(Lapsed { how, at })
        }
        None => None,
    };
    Ok(WechatLink {
        id: r.get(0)?,
        bot_id: r.get(1)?,
        user_id: r.get(2)?,
        base_url: r.get(3)?,
        protocol: r.get(4)?,
        consented_at: r.get(5)?,
        connected_at: r.get(6)?,
        cursor: r.get(7)?,
        last_in: r.get(8)?,
        lapse,
    })
}

/// The queries of the steward's WeChat.
pub trait WechatDb {
    /// The ClawBot the steward is bound to, if any.
    fn wechat_link(&self) -> Result<Option<WechatLink>>;

    /// Bind the steward to `l`, in place of any earlier connection.
    fn put_wechat_link(&self, l: &WechatLink) -> Result<()>;

    /// A batch received, kept at once with where receiving stands: the person's messages in it
    /// that were not seen before (their words kept in the conversation, each waiting for its
    /// answer), the cursor after it (an empty one keeps the last) and when the person's latest
    /// message was sent (`last_in`). Whether each was new, in order; none, and nothing kept,
    /// when connection `link` is no longer the one (disconnected or replaced meanwhile). A
    /// message without a key is always new.
    fn wechat_received(
        &self,
        link: &str,
        batch: &[WechatIn],
        cursor: &str,
        last_in: Option<i64>,
        now: i64,
    ) -> Result<Option<Vec<bool>>>;

    /// Connection `link` lapsed (`Some`), or receives again (`None`); nothing when it is no
    /// longer the one.
    fn set_wechat_lapse(&self, link: &str, lapse: Option<Lapsed>) -> Result<()>;

    /// Forget the ClawBot: the conversation and what went back to WeChat stay.
    fn drop_wechat_link(&self) -> Result<()>;

    /// Put message `message` in the outbox as `kind`, its outcome so far `outcome` (a brief when
    /// it is written; again, its outcome since).
    fn put_outbox(&self, message: &str, kind: OutboxKind, outcome: WechatDelivery, at: i64) -> Result<()>;

    /// What became of message `message` in the outbox, from now on `outcome`; nothing when it is
    /// no longer there (the conversation was cleared, the brief deleted or no longer to go).
    fn set_outbox(&self, message: &str, outcome: WechatDelivery, at: i64) -> Result<()>;

    /// What became of message `message` in WeChat, and when that was noted; none when it was
    /// never to go there.
    fn outbox(&self, message: &str) -> Result<Option<(WechatDelivery, i64)>>;

    /// The person's WeChat messages still waiting for their answer, oldest first.
    fn wechat_pending(&self) -> Result<Vec<super::Message>>;

    /// Everything of `kinds` still waiting in the outbox (for its answer, or to go) will not go,
    /// for `outcome`.
    fn outbox_not_sent(&self, kinds: &[OutboxKind], outcome: WechatDelivery, at: i64) -> Result<()>;

    /// The person's WeChat messages whose answers are kept and still to go back, oldest first.
    fn wechat_answers_to_go(&self) -> Result<Vec<String>>;

    /// What the outbox row of message `message` sends while it still waits to go, and its kind: a
    /// brief or a run's note waiting (`Pending`) sends itself, a message whose answer is kept
    /// (`Sending`) sends that answer. None when nothing of it is to go (sent or settled already,
    /// not answered yet, gone).
    fn outbox_to_go(&self, message: &str) -> Result<Option<(OutboxKind, super::Message)>>;

    /// What became of each WeChat message written since `since`: by the message's id, its
    /// answer's id (if one was kept) and the outcome.
    fn wechat_outcomes(&self, since: i64) -> Result<Vec<(String, Option<String>, WechatDelivery)>>;

    /// What of `kind` is still to go to WeChat, oldest first: what was written at `since` or
    /// later, only the latest of it when `latest_only`. Every other one of `kind` waiting will
    /// not go any more: too old (`Expired`).
    fn outbox_waiting(&self, kind: OutboxKind, since: i64, now: i64, latest_only: bool) -> Result<Vec<String>>;

    /// The person no longer wants briefs in WeChat: those waiting to go are as if never meant to.
    fn forget_unsent_wechat_briefs(&self) -> Result<()>;
}

impl WechatDb for Db {
    fn wechat_link(&self) -> Result<Option<WechatLink>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT id, bot_id, user_id, base_url, protocol, consented_at, connected_at, cursor, last_in, lapse, lapsed_at
                 FROM steward_wechat LIMIT 1",
                [],
                link_of,
            )
            .optional()?)
    }

    fn put_wechat_link(&self, l: &WechatLink) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM steward_wechat", [])?;
        tx.execute(
            "INSERT INTO steward_wechat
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
                l.lapse.map(|x| x.how.as_str()),
                l.lapse.map(|x| x.at)
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn wechat_received(
        &self,
        link: &str,
        batch: &[WechatIn],
        cursor: &str,
        last_in: Option<i64>,
        now: i64,
    ) -> Result<Option<Vec<bool>>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if tx.query_row("SELECT 1 FROM steward_wechat WHERE id = ?1", params![link], |_| Ok(())).optional()?.is_none() {
            return Ok(None);
        }
        tx.execute("DELETE FROM steward_wechat_seen WHERE at < ?1", params![now - SEEN_FOR])?;
        let mut new = vec![];
        for m in batch {
            let fresh = match &m.key {
                Some(key) => {
                    tx.execute("INSERT OR IGNORE INTO steward_wechat_seen (id, at) VALUES (?1, ?2)", params![key, now])?
                        > 0
                }
                None => true,
            };
            if fresh && let Some(said) = m.said {
                crate::store::add_message_in(&tx, said)?;
                put_outbox_in(&tx, &said.id, OutboxKind::Answer, WechatDelivery::Pending, now)?;
            }
            new.push(fresh);
        }
        tx.execute(
            "UPDATE steward_wechat SET cursor = CASE WHEN ?1 = '' THEN cursor ELSE ?1 END,
                 last_in = CASE WHEN ?2 IS NULL THEN last_in ELSE MAX(COALESCE(last_in, 0), ?2) END
             WHERE id = ?3",
            params![cursor, last_in, link],
        )?;
        tx.commit()?;
        Ok(Some(new))
    }

    fn set_wechat_lapse(&self, link: &str, lapse: Option<Lapsed>) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_wechat SET lapse = ?1, lapsed_at = ?2 WHERE id = ?3",
            params![lapse.map(|x| x.how.as_str()), lapse.map(|x| x.at), link],
        )?;
        Ok(())
    }

    fn drop_wechat_link(&self) -> Result<()> {
        self.conn().execute("DELETE FROM steward_wechat", [])?;
        Ok(())
    }

    fn put_outbox(&self, message: &str, kind: OutboxKind, outcome: WechatDelivery, at: i64) -> Result<()> {
        put_outbox_in(&self.conn(), message, kind, outcome, at)?;
        Ok(())
    }

    fn set_outbox(&self, message: &str, outcome: WechatDelivery, at: i64) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_wechat_outbox SET outcome = ?2, at = ?3 WHERE message = ?1",
            params![message, outcome.as_str(), at],
        )?;
        Ok(())
    }

    fn outbox(&self, message: &str) -> Result<Option<(WechatDelivery, i64)>> {
        let conn = self.conn();
        Ok(conn
            .query_row("SELECT outcome, at FROM steward_wechat_outbox WHERE message = ?1", params![message], |r| {
                Ok((wire(r, 0, WechatDelivery::parse)?, r.get(1)?))
            })
            .optional()?)
    }

    fn wechat_pending(&self) -> Result<Vec<super::Message>> {
        self.rows(
            "SELECT m.id, m.kind, m.text, m.at, m.via, m.images, m.looked, m.pages, m.calls FROM steward_wechat_outbox o
             JOIN steward_messages m ON m.id = o.message
             WHERE o.kind = ?1 AND o.outcome = ?2 ORDER BY m.at, m.id",
            params![OutboxKind::Answer.as_str(), WechatDelivery::Pending.as_str()],
            crate::store::message_of,
        )
    }

    fn outbox_not_sent(&self, kinds: &[OutboxKind], outcome: WechatDelivery, at: i64) -> Result<()> {
        let conn = self.conn();
        for kind in kinds {
            conn.execute(
                "UPDATE steward_wechat_outbox SET outcome = ?1, at = ?2 WHERE kind = ?3 AND outcome IN (?4, ?5)",
                params![
                    outcome.as_str(),
                    at,
                    kind.as_str(),
                    WechatDelivery::Pending.as_str(),
                    WechatDelivery::Sending.as_str()
                ],
            )?;
        }
        Ok(())
    }

    fn wechat_answers_to_go(&self) -> Result<Vec<String>> {
        self.rows(
            "SELECT o.message FROM steward_wechat_outbox o JOIN steward_messages m ON m.id = o.message
             WHERE o.kind = ?1 AND o.outcome = ?2 ORDER BY m.at, m.id",
            params![OutboxKind::Answer.as_str(), WechatDelivery::Sending.as_str()],
            |r| r.get(0),
        )
    }

    fn outbox_to_go(&self, message: &str) -> Result<Option<(OutboxKind, super::Message)>> {
        let conn = self.conn();
        let row: Option<(OutboxKind, WechatDelivery, Option<String>)> = conn
            .query_row(
                "SELECT kind, outcome, reply FROM steward_wechat_outbox WHERE message = ?1",
                params![message],
                |r| Ok((wire(r, 0, OutboxKind::parse)?, wire(r, 1, WechatDelivery::parse)?, r.get(2)?)),
            )
            .optional()?;
        let Some((kind, outcome, reply)) = row else { return Ok(None) };
        let goes = match (kind, outcome) {
            (
                k @ (OutboxKind::Brief
                | OutboxKind::Team
                | OutboxKind::Due
                | OutboxKind::Trouble
                | OutboxKind::Upgrade
                | OutboxKind::Routine),
                WechatDelivery::Pending,
            ) => Some((k, message.to_string())),
            (OutboxKind::Answer, WechatDelivery::Sending) => reply.map(|r| (OutboxKind::Answer, r)),
            _ => None,
        };
        drop(conn);
        let Some((kind, id)) = goes else { return Ok(None) };
        Ok(self.message(&id)?.map(|m| (kind, m)))
    }

    fn wechat_outcomes(&self, since: i64) -> Result<Vec<(String, Option<String>, WechatDelivery)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT o.message, o.reply, o.outcome FROM steward_wechat_outbox o
             JOIN steward_messages m ON m.id = o.message WHERE o.kind = ?1 AND m.at >= ?2",
        )?;
        let rows = stmt.query_map(params![OutboxKind::Answer.as_str(), since], |r| {
            Ok((r.get(0)?, r.get(1)?, wire(r, 2, WechatDelivery::parse)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn outbox_waiting(&self, kind: OutboxKind, since: i64, now: i64, latest_only: bool) -> Result<Vec<String>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT o.message FROM steward_wechat_outbox o JOIN steward_messages m ON m.id = o.message
                 WHERE o.kind = ?1 AND o.outcome = ?2 AND m.at >= ?3 ORDER BY m.at, m.id",
            )?;
            let rows = stmt.query_map(params![kind.as_str(), WechatDelivery::Pending.as_str(), since], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        if latest_only && ids.len() > 1 {
            ids.drain(..ids.len() - 1);
        }
        let expired = WechatDelivery::Expired.as_str();
        let pending = WechatDelivery::Pending.as_str();
        let kept = serde_json::to_string(&ids)?;
        tx.execute(
            "UPDATE steward_wechat_outbox SET outcome = ?1, at = ?2
             WHERE kind = ?3 AND outcome = ?4 AND message NOT IN (SELECT value FROM json_each(?5))",
            params![expired, now, kind.as_str(), pending, kept],
        )?;
        tx.commit()?;
        Ok(ids)
    }

    fn forget_unsent_wechat_briefs(&self) -> Result<()> {
        self.conn().execute(
            "DELETE FROM steward_wechat_outbox WHERE kind = ?1 AND outcome = ?2",
            params![OutboxKind::Brief.as_str(), WechatDelivery::Pending.as_str()],
        )?;
        Ok(())
    }
}
