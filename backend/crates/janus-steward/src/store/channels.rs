//! What the steward keeps of the chat channels (`crate::channels`): for each, the one bot it is
//! bound to, where its receiving stands and which messages were seen; and the outbox: the answer to
//! each message the person wrote, there or in the app, what is to go to a channel (the briefs, the
//! runs' notes), and what became of it. The bots' tokens are not here: each is in `data/secrets/steward/<channel>.json`
//! (`Layout::steward_channel`).

use janus_store::Db;

use crate::store::{StewardDb, Via};
use anyhow::Result;
use janus_base::wire_enum;
use janus_store::wire;
use rusqlite::{Connection, OptionalExtension, params};

wire_enum! {
    /// A chat app the person can talk to the steward in. What each can do is its own to say
    /// (`ChannelKind::traits`). They are listed in this order everywhere.
    pub enum ChannelKind {
        Wechat = "wechat",
        Feishu = "feishu",
        Telegram = "telegram",
    }
}

wire_enum! {
    /// What a row of the outbox (`steward_outbox`) is for.
    pub enum OutboxKind {
        /// The answer to a message the person wrote, in a channel or in the app: the row is their
        /// message's, and names the answer once it is kept (`reply`). The only kind the app has.
        Answer = "answer",
        /// A brief, when the person wants briefs sent to them.
        Brief = "brief",
        /// A team message of a run the person asked for from a channel, or of one the steward did not
        /// hand out (`steward_team_messages`).
        Team = "team",
        /// Janus telling the person a follow-up is due.
        Due = "due",
        /// Janus telling the person of trouble with itself.
        Trouble = "trouble",
        /// Janus telling the person what an upgrade changed.
        Upgrade = "upgrade",
        /// The draft of a routine the person asked for from a channel.
        Routine = "routine",
    }
}

impl OutboxKind {
    /// What goes without being asked for, to the one channel the person has it sent to
    /// (`Steward::push_to`): everything but the answers, in the order it goes.
    pub const PUSHED: &'static [OutboxKind] = &[
        OutboxKind::Brief,
        OutboxKind::Team,
        OutboxKind::Due,
        OutboxKind::Trouble,
        OutboxKind::Upgrade,
        OutboxKind::Routine,
    ];
}

/// Put message `message` in the outbox as `kind`, to go to `to`, its outcome so far `outcome`;
/// one there already takes the new place and outcome.
pub(crate) fn put_outbox_in(
    conn: &Connection,
    message: &str,
    to: impl Into<Via>,
    kind: OutboxKind,
    outcome: Delivery,
    at: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "INSERT INTO steward_outbox (message, channel, kind, outcome, at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(message) DO UPDATE SET channel = ?2, outcome = ?4, at = ?5",
        params![message, to.into().as_str(), kind.as_str(), outcome.as_str(), at],
    )
}

wire_enum! {
    /// Why a connection stopped receiving: the channel said its token is no longer good.
    pub enum Lapse {
        /// Paused after the channel first said so, where it may come back by itself
        /// (`Traits::lapse_retry`); then it tries once more.
        Paused = "paused",
        /// Stopped, until the person connects again.
        Stopped = "stopped",
    }
}

/// That the connection lapsed: how far, and since when (`lapse`, `lapsed_at`, kept together).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lapsed {
    pub how: Lapse,
    pub at: i64,
}

/// The bot the steward is bound to in a channel: one row for each channel connected.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelLink {
    pub channel: ChannelKind,
    /// This connection, new each time the person connects (the same bot again too): what
    /// receiving for an earlier connection writes no longer lands, and the token's file names it.
    pub id: String,
    /// The bot's account.
    pub bot_id: String,
    /// What it is called there; empty when the channel does not say.
    pub bot_name: String,
    /// The person it is bound to: the only one whose messages are read.
    pub user_id: String,
    /// What they are called there; empty when the channel does not say.
    pub user_name: String,
    /// The address its API is at.
    pub base_url: String,
    /// The protocol version Janus spoke when it was bound.
    pub protocol: String,
    /// When the person accepted, on the channel's page, what goes through its servers.
    pub consented_at: i64,
    pub connected_at: i64,
    /// Where receiving stands, as the channel writes it: saved once a batch is kept, empty at first.
    pub cursor: String,
    /// When the person's latest message was sent.
    pub last_in: Option<i64>,
    /// None while its token is good.
    pub lapse: Option<Lapsed>,
}

wire_enum! {
    /// What became of a row of the outbox: gone, still to go, or why not.
    pub enum Delivery {
        /// Waiting: a message the person wrote, for its answer; a brief or a run's note, to go.
        Pending = "pending",
        /// A message the person wrote that waits for its answer a second time: Janus stopped before
        /// it had one and asked it again at the next start. Stopped again, it is not asked a third time.
        Again = "again",
        /// A message the person wrote whose answer is kept (`reply`) and is to go back: on its
        /// way, or, after a restart, to be sent while the channel still takes a reply.
        Sending = "sending",
        Sent = "sent",
        /// Only the first parts of a long answer went.
        Partial = "partial",
        /// Too long ago: the channel no longer takes a reply, or it waited too long to go.
        Expired = "expired",
        /// The channel said the connection's token is no longer good.
        Lapsed = "lapsed",
        /// The channel could not be reached, after a few tries.
        Network = "network",
        /// The channel refused it.
        Refused = "refused",
        /// The person disconnected the channel before it was answered or sent.
        Disconnected = "disconnected",
        /// Janus stopped before it was answered, and it is not asked again (`Steward::ask_again`).
        Interrupted = "interrupted",
        /// The steward could not answer it (the error shows on its page).
        Failed = "failed",
        /// A run's request that was dealt with before it went: it is not sent.
        Settled = "settled",
        /// A run's note that waited while the channel took nothing, sent in one message with the
        /// others that waited (「期间有 N 件事」).
        Merged = "merged",
        /// A file larger than the channel lets a bot send (`Traits::give_max`).
        TooBig = "too_big",
        /// A file, which the person's own bot there is not allowed to send yet.
        NotAllowed = "not_allowed",
    }
}

/// A row of the outbox as it stands: where it goes, what became of it and when that was noted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    pub channel: ChannelKind,
    pub outcome: Delivery,
    pub at: i64,
}

/// A message in a channel whose buttons still do something: the row of the outbox it was sent for, and
/// what the channel calls it.
#[derive(Clone, Debug, PartialEq)]
pub struct Offered {
    pub message: String,
    pub kind: OutboxKind,
    /// The answer it gives (`OutboxKind::Answer`).
    pub reply: Option<String>,
    pub sent_as: String,
}

/// What became of a message the person wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub message: String,
    /// The answer, if one was kept.
    pub reply: Option<String>,
    pub via: Via,
    pub outcome: Delivery,
}

/// A message from the person to keep: `key` names it among those seen (none when it has nothing
/// that names it for sure), `said` is it as the conversation's, when it has words.
pub struct ChannelIn<'a> {
    pub key: Option<String>,
    pub said: Option<&'a super::Message>,
}

/// How long it is remembered that a message was seen: far longer than a channel replays.
const SEEN_FOR: i64 = 7 * 24 * 3600 * 1000;

fn link_of(r: &rusqlite::Row) -> rusqlite::Result<ChannelLink> {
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
    Ok(ChannelLink {
        channel: wire(r, 11, ChannelKind::parse)?,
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
        bot_name: r.get(12)?,
        user_name: r.get(13)?,
    })
}

const LINK: &str =
    "SELECT id, bot_id, user_id, base_url, protocol, consented_at, connected_at, cursor, last_in, lapse, lapsed_at, channel,
            bot_name, user_name
     FROM steward_channels";

/// The queries of the steward's chat channels.
pub trait ChannelsDb {
    /// The bot the steward is bound to in `channel`, if any.
    fn channel_link(&self, channel: ChannelKind) -> Result<Option<ChannelLink>>;

    /// Every channel's, the one connected first first.
    fn channel_links(&self) -> Result<Vec<ChannelLink>>;

    /// Bind the steward to `l`, in place of any earlier connection of its channel, whose buttons no
    /// longer do anything.
    fn put_channel_link(&self, l: &ChannelLink) -> Result<()>;

    /// A batch received, kept at once with where receiving stands: the person's messages in it
    /// that were not seen before (their words kept in the conversation, each waiting for its
    /// answer), the cursor after it (an empty one keeps the last) and when the person's latest
    /// message was sent (`last_in`). Whether each was new, in order; none, and nothing kept,
    /// when connection `link` is no longer the one (disconnected or replaced meanwhile). A
    /// message without a key is always new.
    fn channel_received(
        &self,
        link: &ChannelLink,
        batch: &[ChannelIn],
        cursor: &str,
        last_in: Option<i64>,
        now: i64,
    ) -> Result<Option<Vec<bool>>>;

    /// Connection `link` lapsed (`Some`), or receives again (`None`); nothing when it is no
    /// longer the one.
    fn set_channel_lapse(&self, link: &str, lapse: Option<Lapsed>) -> Result<()>;

    /// Forget the bot of `channel`: the conversation and what went to the channel stay, its buttons no
    /// longer do anything.
    fn drop_channel_link(&self, channel: ChannelKind) -> Result<()>;

    /// Put message `message` in the outbox as `kind`, to go to `channel`, its outcome so far
    /// `outcome` (a brief when it is written; again, its outcome since).
    fn put_outbox(
        &self,
        message: &str,
        channel: ChannelKind,
        kind: OutboxKind,
        outcome: Delivery,
        at: i64,
    ) -> Result<()>;

    /// What became of message `message` in the outbox, from now on `outcome`; nothing when it is
    /// no longer there (the conversation was cleared, the brief deleted or no longer to go), or goes
    /// elsewhere than `to` now.
    fn set_outbox(&self, message: &str, to: impl Into<Via>, outcome: Delivery, at: i64) -> Result<()>;

    /// Message `message` in the outbox; none when it was never to go to a channel.
    fn outbox(&self, message: &str) -> Result<Option<Sent>>;

    /// Keep `said`, what the person wrote in the app, waiting for its answer.
    fn said_in_app(&self, said: &super::Message) -> Result<()>;

    /// The person's messages still waiting for their answer, oldest first, each with whether it
    /// waits a second time (`Delivery::Again`).
    fn unanswered(&self) -> Result<Vec<(super::Message, bool)>>;

    /// Everything of `kinds` still waiting to go to `channel` (or for its answer) will not go, for
    /// `outcome`.
    fn outbox_not_sent(&self, channel: ChannelKind, kinds: &[OutboxKind], outcome: Delivery, at: i64) -> Result<()>;

    /// What goes unasked and waits to go to another channel than `to` goes to `to` from now on, but
    /// for the messages `but` (on their way).
    fn outbox_to(&self, to: ChannelKind, but: &[String]) -> Result<()>;

    /// The person's messages in `channel` whose answers are kept and still to go back, oldest first.
    fn channel_answers_to_go(&self, channel: ChannelKind) -> Result<Vec<String>>;

    /// What the outbox row of message `message` sends to `channel` while it still waits to go, and its
    /// kind: a brief or a run's note waiting (`Pending`) sends itself, a message whose answer is kept
    /// (`Sending`) sends that answer. None when nothing of it is to go there (sent or settled already,
    /// not answered yet, gone, or another channel's).
    fn outbox_to_go(&self, message: &str, channel: ChannelKind) -> Result<Option<(OutboxKind, super::Message)>>;

    /// What became of each message the person wrote since `since`; none for one from the app kept
    /// before that was noted.
    fn answer_outcomes(&self, since: i64) -> Result<Vec<Outcome>>;

    /// What of `kind` is still to go to `channel`, oldest first: what was written at `since` or
    /// later, only the latest of it when `latest_only`. Every other one of `kind` waiting will
    /// not go any more: too old (`Expired`).
    fn outbox_waiting(
        &self,
        channel: ChannelKind,
        kind: OutboxKind,
        since: i64,
        now: i64,
        latest_only: bool,
    ) -> Result<Vec<String>>;

    /// What row `message` of the outbox sent to `channel` is called there, while its buttons do something;
    /// none once they no longer do.
    fn set_sent_as(&self, message: &str, channel: ChannelKind, sent_as: Option<&str>) -> Result<()>;

    /// The messages sent to `channel` whose buttons still do something.
    fn offered(&self, channel: ChannelKind) -> Result<Vec<Offered>>;

    /// The person's messages one answer went back for: `message` and those answered with it.
    fn answered_with(&self, message: &str) -> Result<Vec<String>>;

    /// The channel the latest row of the outbox is of.
    fn last_channel(&self) -> Result<Option<ChannelKind>>;

    /// The person no longer wants briefs sent to them: those waiting to go are as if never meant to.
    fn forget_unsent_briefs(&self) -> Result<()>;
}

/// The messages sent to `channel` have no buttons that do anything from now on: another bot may call
/// a message of its own the same.
fn forget_buttons_in(conn: &Connection, channel: ChannelKind) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE steward_outbox SET sent_as = NULL WHERE channel = ?1 AND sent_as IS NOT NULL",
        params![channel.as_str()],
    )
}

impl ChannelsDb for Db {
    fn channel_link(&self, channel: ChannelKind) -> Result<Option<ChannelLink>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{LINK} WHERE channel = ?1"), params![channel.as_str()], link_of).optional()?)
    }

    fn channel_links(&self) -> Result<Vec<ChannelLink>> {
        self.rows(&format!("{LINK} ORDER BY connected_at, channel"), [], link_of)
    }

    fn put_channel_link(&self, l: &ChannelLink) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        forget_buttons_in(&tx, l.channel)?;
        tx.execute(
            "INSERT OR REPLACE INTO steward_channels
                 (id, bot_id, user_id, base_url, protocol, consented_at, connected_at, cursor, last_in, lapse, lapsed_at, channel,
                  bot_name, user_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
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
                l.lapse.map(|x| x.at),
                l.channel.as_str(),
                l.bot_name,
                l.user_name
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn channel_received(
        &self,
        link: &ChannelLink,
        batch: &[ChannelIn],
        cursor: &str,
        last_in: Option<i64>,
        now: i64,
    ) -> Result<Option<Vec<bool>>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let there = tx.query_row("SELECT 1 FROM steward_channels WHERE id = ?1", params![link.id], |_| Ok(()));
        if there.optional()?.is_none() {
            return Ok(None);
        }
        let channel = link.channel;
        tx.execute("DELETE FROM steward_channel_seen WHERE at < ?1", params![now - SEEN_FOR])?;
        let mut new = vec![];
        for m in batch {
            let fresh = match &m.key {
                Some(key) => {
                    tx.execute(
                        "INSERT OR IGNORE INTO steward_channel_seen (channel, id, at) VALUES (?1, ?2, ?3)",
                        params![channel.as_str(), key, now],
                    )? > 0
                }
                None => true,
            };
            if fresh && let Some(said) = m.said {
                crate::store::add_message_in(&tx, said)?;
                put_outbox_in(&tx, &said.id, channel, OutboxKind::Answer, Delivery::Pending, now)?;
            }
            new.push(fresh);
        }
        tx.execute(
            "UPDATE steward_channels SET cursor = CASE WHEN ?1 = '' THEN cursor ELSE ?1 END,
                 last_in = CASE WHEN ?2 IS NULL THEN last_in ELSE MAX(COALESCE(last_in, 0), ?2) END
             WHERE id = ?3",
            params![cursor, last_in, link.id],
        )?;
        tx.commit()?;
        Ok(Some(new))
    }

    fn set_channel_lapse(&self, link: &str, lapse: Option<Lapsed>) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_channels SET lapse = ?1, lapsed_at = ?2 WHERE id = ?3",
            params![lapse.map(|x| x.how.as_str()), lapse.map(|x| x.at), link],
        )?;
        Ok(())
    }

    fn drop_channel_link(&self, channel: ChannelKind) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        forget_buttons_in(&tx, channel)?;
        tx.execute("DELETE FROM steward_channels WHERE channel = ?1", params![channel.as_str()])?;
        tx.commit()?;
        Ok(())
    }

    fn put_outbox(
        &self,
        message: &str,
        channel: ChannelKind,
        kind: OutboxKind,
        outcome: Delivery,
        at: i64,
    ) -> Result<()> {
        put_outbox_in(&self.conn(), message, channel, kind, outcome, at)?;
        Ok(())
    }

    fn set_outbox(&self, message: &str, to: impl Into<Via>, outcome: Delivery, at: i64) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_outbox SET outcome = ?3, at = ?4 WHERE message = ?1 AND channel = ?2",
            params![message, to.into().as_str(), outcome.as_str(), at],
        )?;
        Ok(())
    }

    fn outbox(&self, message: &str) -> Result<Option<Sent>> {
        let conn = self.conn();
        Ok(conn
            .query_row("SELECT channel, outcome, at FROM steward_outbox WHERE message = ?1", params![message], |r| {
                Ok(Sent {
                    channel: wire(r, 0, ChannelKind::parse)?,
                    outcome: wire(r, 1, Delivery::parse)?,
                    at: r.get(2)?,
                })
            })
            .optional()?)
    }

    fn said_in_app(&self, said: &super::Message) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        crate::store::add_message_in(&tx, said)?;
        put_outbox_in(&tx, &said.id, Via::App, OutboxKind::Answer, Delivery::Pending, said.at)?;
        tx.commit()?;
        Ok(())
    }

    fn unanswered(&self) -> Result<Vec<(super::Message, bool)>> {
        self.rows(
            "SELECT m.id, m.kind, m.text, m.at, m.via, m.images, m.looked, m.pages, m.calls, m.files, m.forwarded, m.note, o.outcome = ?3
             FROM steward_outbox o JOIN steward_messages m ON m.id = o.message
             WHERE o.kind = ?1 AND o.outcome IN (?2, ?3) ORDER BY m.at, m.id",
            params![OutboxKind::Answer.as_str(), Delivery::Pending.as_str(), Delivery::Again.as_str()],
            |r| Ok((crate::store::message_of(r)?, r.get(12)?)),
        )
    }

    fn outbox_not_sent(&self, channel: ChannelKind, kinds: &[OutboxKind], outcome: Delivery, at: i64) -> Result<()> {
        let conn = self.conn();
        for kind in kinds {
            conn.execute(
                "UPDATE steward_outbox SET outcome = ?1, at = ?2
                 WHERE channel = ?3 AND kind = ?4 AND outcome IN (?5, ?6, ?7)",
                params![
                    outcome.as_str(),
                    at,
                    channel.as_str(),
                    kind.as_str(),
                    Delivery::Pending.as_str(),
                    Delivery::Again.as_str(),
                    Delivery::Sending.as_str()
                ],
            )?;
        }
        Ok(())
    }

    fn outbox_to(&self, to: ChannelKind, but: &[String]) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_outbox SET channel = ?1 WHERE kind <> ?2 AND outcome = ?3
                 AND message NOT IN (SELECT value FROM json_each(?4))",
            params![to.as_str(), OutboxKind::Answer.as_str(), Delivery::Pending.as_str(), serde_json::to_string(but)?],
        )?;
        Ok(())
    }

    fn channel_answers_to_go(&self, channel: ChannelKind) -> Result<Vec<String>> {
        self.rows(
            "SELECT o.message FROM steward_outbox o JOIN steward_messages m ON m.id = o.message
             WHERE o.channel = ?1 AND o.kind = ?2 AND o.outcome = ?3 ORDER BY m.at, m.id",
            params![channel.as_str(), OutboxKind::Answer.as_str(), Delivery::Sending.as_str()],
            |r| r.get(0),
        )
    }

    fn outbox_to_go(&self, message: &str, channel: ChannelKind) -> Result<Option<(OutboxKind, super::Message)>> {
        let conn = self.conn();
        let row: Option<(OutboxKind, Delivery, Option<String>)> = conn
            .query_row(
                "SELECT kind, outcome, reply FROM steward_outbox WHERE message = ?1 AND channel = ?2",
                params![message, channel.as_str()],
                |r| Ok((wire(r, 0, OutboxKind::parse)?, wire(r, 1, Delivery::parse)?, r.get(2)?)),
            )
            .optional()?;
        let Some((kind, outcome, reply)) = row else { return Ok(None) };
        let goes = match (kind, outcome) {
            (OutboxKind::Answer, Delivery::Sending) => reply,
            (k, Delivery::Pending) if OutboxKind::PUSHED.contains(&k) => Some(message.to_string()),
            _ => None,
        };
        drop(conn);
        let Some(id) = goes else { return Ok(None) };
        Ok(self.message(&id)?.map(|m| (kind, m)))
    }

    fn answer_outcomes(&self, since: i64) -> Result<Vec<Outcome>> {
        self.rows(
            "SELECT o.message, o.reply, o.channel, o.outcome FROM steward_outbox o
             JOIN steward_messages m ON m.id = o.message WHERE o.kind = ?1 AND m.at >= ?2",
            params![OutboxKind::Answer.as_str(), since],
            |r| {
                Ok(Outcome {
                    message: r.get(0)?,
                    reply: r.get(1)?,
                    via: wire(r, 2, Via::parse)?,
                    outcome: wire(r, 3, Delivery::parse)?,
                })
            },
        )
    }

    fn outbox_waiting(
        &self,
        channel: ChannelKind,
        kind: OutboxKind,
        since: i64,
        now: i64,
        latest_only: bool,
    ) -> Result<Vec<String>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let pending = Delivery::Pending.as_str();
        let mut ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT o.message FROM steward_outbox o JOIN steward_messages m ON m.id = o.message
                 WHERE o.channel = ?1 AND o.kind = ?2 AND o.outcome = ?3 AND m.at >= ?4 ORDER BY m.at, m.id",
            )?;
            let rows = stmt.query_map(params![channel.as_str(), kind.as_str(), pending, since], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        if latest_only && ids.len() > 1 {
            ids.drain(..ids.len() - 1);
        }
        let expired = Delivery::Expired.as_str();
        let kept = serde_json::to_string(&ids)?;
        tx.execute(
            "UPDATE steward_outbox SET outcome = ?1, at = ?2
             WHERE channel = ?3 AND kind = ?4 AND outcome = ?5 AND message NOT IN (SELECT value FROM json_each(?6))",
            params![expired, now, channel.as_str(), kind.as_str(), pending, kept],
        )?;
        tx.commit()?;
        Ok(ids)
    }

    fn set_sent_as(&self, message: &str, channel: ChannelKind, sent_as: Option<&str>) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_outbox SET sent_as = ?3 WHERE message = ?1 AND channel = ?2",
            params![message, channel.as_str(), sent_as],
        )?;
        Ok(())
    }

    fn offered(&self, channel: ChannelKind) -> Result<Vec<Offered>> {
        self.rows(
            "SELECT message, kind, reply, sent_as FROM steward_outbox
             WHERE channel = ?1 AND sent_as IS NOT NULL ORDER BY at, message",
            params![channel.as_str()],
            |r| {
                Ok(Offered {
                    message: r.get(0)?,
                    kind: wire(r, 1, OutboxKind::parse)?,
                    reply: r.get(2)?,
                    sent_as: r.get(3)?,
                })
            },
        )
    }

    fn answered_with(&self, message: &str) -> Result<Vec<String>> {
        self.rows(
            "SELECT b.message FROM steward_outbox a JOIN steward_outbox b ON b.reply = a.reply
             WHERE a.message = ?1",
            params![message],
            |r| r.get(0),
        )
    }

    fn last_channel(&self) -> Result<Option<ChannelKind>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT channel FROM steward_outbox WHERE channel <> ?1 ORDER BY at DESC LIMIT 1",
                params![Via::App.as_str()],
                |r| wire(r, 0, ChannelKind::parse),
            )
            .optional()?)
    }

    fn forget_unsent_briefs(&self) -> Result<()> {
        self.conn().execute(
            "DELETE FROM steward_outbox WHERE kind = ?1 AND outcome = ?2",
            params![OutboxKind::Brief.as_str(), Delivery::Pending.as_str()],
        )?;
        Ok(())
    }
}
