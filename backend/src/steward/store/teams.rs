//! What the steward handed off for the person: each goal it drafted or dispatched for a message of
//! the person's, and each chat a follow-up the person passed on became (`steward_dispatches`), to a
//! team or to a chat it starts, and what those runs and chats then asked, answered or delivered, as
//! messages of its conversation (`steward_team_messages`).

use super::wechat::WechatDelivery;
use crate::steward::store::{Message, Via, add_message_in, wire_or_none};
use anyhow::Result;
use janus_base::wire_enum;
use janus_store::Db;
use janus_store::wire;
use rusqlite::{OptionalExtension, params};

wire_enum! {
    /// Where a goal the steward wrote for a team is: waiting for the person to say go, going
    /// (its run or chat, under the id `run_id` chosen beforehand, being started), sent to the
    /// team's queue or the chat, or not wanted. That a draft lapsed (too old, the team no longer
    /// allowed) is read from the time and the settings, not kept.
    pub enum DispatchState {
        Draft = "draft",
        /// Claimed to go: `run_id` names the run or chat being started. Settled under the
        /// dispatching lock: dispatched once it is there, a draft again when it never came.
        Sending = "sending",
        Dispatched = "dispatched",
        Declined = "declined",
    }
}

wire_enum! {
    /// Who a dispatch goes to: one of the person's teams, as a goal run, or a chat the steward
    /// starts with one Agent.
    pub enum DispatchTarget {
        Team = "team",
        Chat = "chat",
    }
}

/// Who a chat the steward starts is with: a digital employee, or an Agent itself (with the
/// settings the person last chatted with it in).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatWho {
    Employee(String),
    Agent(String),
}

/// Where a dispatch goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DispatchTo {
    /// A team, by id: its goal runs.
    Team(String),
    /// A chat: in the person's project folder (empty for a directory of its own), with whom.
    Chat { project: String, with: ChatWho },
}

impl DispatchTo {
    pub fn target(&self) -> DispatchTarget {
        match self {
            DispatchTo::Team(_) => DispatchTarget::Team,
            DispatchTo::Chat { .. } => DispatchTarget::Chat,
        }
    }

    /// The team it goes to; none for a chat.
    pub fn team(&self) -> Option<&str> {
        match self {
            DispatchTo::Team(team) => Some(team),
            DispatchTo::Chat { .. } => None,
        }
    }
}

wire_enum! {
    /// What a team's run or a chat did that the person hears of in the steward's conversation.
    pub enum TeamMessageKind {
        /// A question or decision passed on to the person (`question.escalated`).
        Question = "question",
        /// An agent asks to be allowed something (`approval.requested`).
        Approval = "approval",
        /// An agent asks the person to fill in a form (`input.requested`).
        Input = "input",
        Delivered = "delivered",
        Failed = "failed",
        /// The run was stopped (`run.cancelled`).
        Stopped = "stopped",
        /// A chat's turn ended: what its agent said last (`member.status`, `turn_over`).
        Replied = "replied",
        /// The lead showed no sign of work for a while, or kept making the same calls
        /// (`lead.stalled`).
        Quiet = "quiet",
        /// The run has waited long on the queue (`run.queue_waited`).
        Queued = "queued",
        /// One of its sessions has waited long for an agent seat (`member.seat_waited`).
        SeatWait = "seat_wait",
        /// Janus paused the run: a session it reopened broke off again with nothing done
        /// (`run.paused` by Janus).
        Paused = "paused",
    }
}

wire_enum! {
    /// What a dispatch is for, as stored (`source`).
    pub enum DispatchSource {
        Message = "message",
        FollowUp = "follow_up",
    }
}

/// What a dispatch is for: a message of the person's the steward wrote a goal for, or a follow-up
/// the person passed on to a chat from the follow-ups page.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Message(Said),
    /// The follow-up, by id: its goal, which the person read and maybe edited, is the whole goal.
    FollowUp(String),
}

/// The person's message a goal was written for: its id, where and when they said it, and their
/// words, copied as they were: they go in the goal, and stay when the conversation is cleared.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub id: String,
    /// Where the person said it: what the team's run asks and delivers goes back there.
    pub via: Via,
    pub at: i64,
    pub words: String,
}

impl Asked {
    /// Where what its run or chat does is told: where the person said it; a follow-up's in the app.
    pub fn via(&self) -> Via {
        match self {
            Asked::Message(m) => m.via,
            Asked::FollowUp(_) => Via::App,
        }
    }

    /// The person's message; none for a follow-up.
    pub fn said(&self) -> Option<&Said> {
        match self {
            Asked::Message(m) => Some(m),
            Asked::FollowUp(_) => None,
        }
    }
}

/// A goal the steward wrote for a team or a chat, for a message of the person's; or the chat a
/// follow-up the person passed on became.
// @project-doc docs/domains/20261206-steward_teams.md#teams
#[derive(Clone, Debug)]
pub struct Dispatch {
    pub id: String,
    pub asked: Asked,
    pub to: DispatchTo,
    /// What the steward wrote: the goal, and the background it added.
    pub goal: String,
    pub context: String,
    pub state: DispatchState,
    /// The draft's number, what the person says to send it (「派3」), kept once it is decided;
    /// none for those decided before the numbers were kept, and those sent without a draft.
    pub code: Option<i64>,
    /// The run or chat it became.
    pub run: Option<String>,
    pub created_at: i64,
    pub decided_at: Option<i64>,
    /// How many messages the steward put into the chat it became: the first, and those it passed
    /// on since. The person's own messages there are the rest; once there is one, they took the
    /// chat over and its turns are no longer written into the conversation. Zero for a team.
    pub chat_sends: i64,
}

/// One thing a team's run did, told in a message of the steward's conversation: its own, or one
/// telling of several caught up at once.
#[derive(Clone, Debug, PartialEq)]
pub struct TeamMessage {
    pub message: String,
    pub run: String,
    /// The event it is about: a run's event is noted once.
    pub seq: i64,
    pub kind: TeamMessageKind,
    /// Its number in the conversation (「提问 #2」), for the person to answer by.
    pub n: i64,
    /// The request a question answers (its `data.key`).
    pub key: Option<String>,
    /// What became of it in WeChat; none when it was not to go there.
    pub wechat: Option<WechatDelivery>,
}

const DISPATCH: &str = "SELECT id, said, via, said_at, words, team, goal, context, state, code, run_id,
    created_at, decided_at, target, project, employee, agent, chat_sends, source, follow_up FROM steward_dispatches";

fn dispatch_of(r: &rusqlite::Row) -> rusqlite::Result<Dispatch> {
    let to = match wire(r, 13, DispatchTarget::parse)? {
        DispatchTarget::Chat => {
            let (employee, agent): (String, String) = (r.get(15)?, r.get(16)?);
            let with = if employee.is_empty() { ChatWho::Agent(agent) } else { ChatWho::Employee(employee) };
            DispatchTo::Chat { project: r.get(14)?, with }
        }
        DispatchTarget::Team => DispatchTo::Team(r.get(5)?),
    };
    let asked = match wire(r, 18, DispatchSource::parse)? {
        DispatchSource::Message => {
            Asked::Message(Said { id: r.get(1)?, via: wire(r, 2, Via::parse)?, at: r.get(3)?, words: r.get(4)? })
        }
        DispatchSource::FollowUp => Asked::FollowUp(r.get(19)?),
    };
    Ok(Dispatch {
        id: r.get(0)?,
        asked,
        to,
        goal: r.get(6)?,
        context: r.get(7)?,
        state: wire(r, 8, DispatchState::parse)?,
        code: r.get(9)?,
        run: r.get(10)?,
        created_at: r.get(11)?,
        decided_at: r.get(12)?,
        chat_sends: r.get(17)?,
    })
}

const TEAM_MESSAGE: &str =
    "SELECT t.message, t.run_id, t.seq, t.kind, t.n, t.key, o.outcome FROM steward_team_messages t
    LEFT JOIN steward_wechat_outbox o ON o.message = t.message";

fn team_message_of(r: &rusqlite::Row) -> rusqlite::Result<TeamMessage> {
    Ok(TeamMessage {
        message: r.get(0)?,
        run: r.get(1)?,
        seq: r.get(2)?,
        kind: wire(r, 3, TeamMessageKind::parse)?,
        n: r.get(4)?,
        key: r.get(5)?,
        wechat: wire_or_none(r, 6, WechatDelivery::parse)?,
    })
}

/// A going draft's run or chat (`run_id`) is not there: neither a goal run nor a Solo.
const NOT_STARTED: &str = "run_id NOT IN (SELECT id FROM runs UNION ALL SELECT id FROM solos)";

/// The queries of the teams the steward looks after.
pub trait StewardTeamsDb {
    fn put_dispatch(&self, d: &Dispatch) -> Result<()>;

    /// Take away dispatch `id`: the chat a follow-up was to become never started.
    fn drop_dispatch(&self, id: &str) -> Result<()>;

    fn dispatch(&self, id: &str) -> Result<Option<Dispatch>>;

    /// The goal that became run `run`, when the steward passed it on.
    fn dispatch_of_run(&self, run: &str) -> Result<Option<Dispatch>>;

    /// What the steward wrote from message `said` for team `team`, or for a chat when `team` is
    /// none, drafted or sent: a message goes to a team once, and to one chat.
    fn dispatch_for(&self, said: &str, team: Option<&str>) -> Result<Option<Dispatch>>;

    /// Every goal written since `since`, oldest first.
    fn dispatches(&self, since: i64) -> Result<Vec<Dispatch>>;

    /// The drafts not yet decided on, oldest first; whether each still may go is the caller's.
    fn drafts(&self) -> Result<Vec<Dispatch>>;

    /// The drafts for team `team` do not go: the person turned the team off. How many. They keep
    /// their numbers, so 「派N」 for one is told what became of it.
    fn decline_drafts_of(&self, team: &str, at: i64) -> Result<usize>;

    /// Draft `d` goes, as it now reads (its goal, folder and who it is with), as run or chat
    /// `run`: claimed under that id before it is started, so it is started once however that
    /// goes. Whether it was still waiting.
    fn claim_draft(&self, d: &Dispatch, run: &str, at: i64) -> Result<bool>;

    /// Draft `id`, claimed, has its run or chat: it is dispatched.
    fn draft_went(&self, id: &str) -> Result<()>;

    /// Draft `id`, claimed, could not be started: it waits again, as it was. Not when its run or
    /// chat is there after all.
    fn reopen_draft(&self, id: &str) -> Result<()>;

    /// Settle every draft left going (Janus stopped while sending it, or could not write down how
    /// it went): dispatched when its run or chat is there, so it is never started twice; waiting
    /// again when it is not. Only while no draft is being sent. How many waited again.
    fn settle_sending_drafts(&self) -> Result<usize>;

    /// Draft `d` does not go: whether it was still waiting.
    fn decline_draft(&self, d: &Dispatch, at: i64) -> Result<bool>;

    /// The steward puts one more message into the chat dispatch `id` became (`-1`: one it meant
    /// to that did not go).
    fn add_chat_send(&self, id: &str, n: i64) -> Result<()>;

    /// Keep message `m` and the team messages `ts` it tells of: one, or several caught up at once
    /// (「期间有 N 件事」). Each is a run's event, so the same event seen twice is noted once; the
    /// message is kept only when one of them is new. Whether one was.
    fn add_team_messages(&self, m: &Message, ts: &[TeamMessage]) -> Result<bool>;

    /// Up to when the runs' events were read for the conversation (`steward_team_watch`): none
    /// before Janus first listened.
    fn team_events_read_to(&self) -> Result<Option<i64>>;

    /// The runs' events were read for the conversation up to `at`.
    fn set_team_events_read_to(&self, at: i64) -> Result<()>;

    /// Whether event `seq` of run `run` was noted already: a team message is written once.
    fn team_message_noted(&self, run: &str, seq: i64) -> Result<bool>;

    /// The number of the next team message: one past the highest in the conversation.
    fn next_team_message(&self) -> Result<i64>;

    /// The team messages of messages `ids`, by message, in one read.
    fn team_messages_of(&self, ids: &[&str]) -> Result<Vec<TeamMessage>>;

    /// What the steward wrote for each of runs or chats `runs` that it started, in one read.
    fn dispatches_of_runs(&self, runs: &[&str]) -> Result<Vec<Dispatch>>;

    /// The team message of message `message`, the first when it tells of several (the
    /// conversation's view reads them all at once).
    #[cfg(test)]
    fn team_message(&self, message: &str) -> Result<Option<TeamMessage>>;

    /// The number of the newest team message still in the conversation about request `key` (its
    /// decision) of run `run`.
    fn team_message_about(&self, run: &str, key: &str) -> Result<Option<i64>>;

    /// The team message numbered `n` still in the conversation, with when its message was written and
    /// when what became of it in WeChat was last noted.
    fn team_message_numbered(&self, n: i64) -> Result<Option<(TeamMessage, i64, Option<i64>)>>;
}

impl StewardTeamsDb for Db {
    fn put_dispatch(&self, d: &Dispatch) -> Result<()> {
        let (team, project, employee, agent) = match &d.to {
            DispatchTo::Team(team) => (team.as_str(), "", "", ""),
            DispatchTo::Chat { project, with: ChatWho::Employee(e) } => ("", project.as_str(), e.as_str(), ""),
            DispatchTo::Chat { project, with: ChatWho::Agent(a) } => ("", project.as_str(), "", a.as_str()),
        };
        // A follow-up's has no message: its columns hold nothing, and only `source` is read.
        let (source, said, follow_up) = match &d.asked {
            Asked::Message(m) => (DispatchSource::Message, m.clone(), ""),
            Asked::FollowUp(id) => (
                DispatchSource::FollowUp,
                Said { id: String::new(), via: Via::App, at: d.created_at, words: String::new() },
                id.as_str(),
            ),
        };
        self.conn().execute(
            "INSERT INTO steward_dispatches (id, said, via, said_at, words, team, goal, context, state,
                 code, run_id, created_at, decided_at, target, project, employee, agent, chat_sends, source, follow_up)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
            params![
                d.id,
                said.id,
                said.via.as_str(),
                said.at,
                said.words,
                team,
                d.goal,
                d.context,
                d.state.as_str(),
                d.code,
                d.run,
                d.created_at,
                d.decided_at,
                d.to.target().as_str(),
                project,
                employee,
                agent,
                d.chat_sends,
                source.as_str(),
                follow_up
            ],
        )?;
        Ok(())
    }

    fn drop_dispatch(&self, id: &str) -> Result<()> {
        self.conn().execute("DELETE FROM steward_dispatches WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn dispatch(&self, id: &str) -> Result<Option<Dispatch>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{DISPATCH} WHERE id = ?1"), params![id], dispatch_of).optional()?)
    }

    fn dispatch_of_run(&self, run: &str) -> Result<Option<Dispatch>> {
        let conn = self.conn();
        Ok(conn.query_row(&format!("{DISPATCH} WHERE run_id = ?1"), params![run], dispatch_of).optional()?)
    }

    fn dispatch_for(&self, said: &str, team: Option<&str>) -> Result<Option<Dispatch>> {
        let conn = self.conn();
        let (target, team) = match team {
            Some(team) => (DispatchTarget::Team, team),
            None => (DispatchTarget::Chat, ""),
        };
        Ok(conn
            .query_row(
                &format!("{DISPATCH} WHERE said = ?1 AND target = ?2 AND team = ?3 AND state != ?4 AND source = ?5"),
                params![
                    said,
                    target.as_str(),
                    team,
                    DispatchState::Declined.as_str(),
                    DispatchSource::Message.as_str()
                ],
                dispatch_of,
            )
            .optional()?)
    }

    fn dispatches(&self, since: i64) -> Result<Vec<Dispatch>> {
        self.rows(&format!("{DISPATCH} WHERE created_at >= ?1 ORDER BY created_at, id"), params![since], dispatch_of)
    }

    fn drafts(&self) -> Result<Vec<Dispatch>> {
        self.rows(
            &format!("{DISPATCH} WHERE state = ?1 ORDER BY created_at, id"),
            params![DispatchState::Draft.as_str()],
            dispatch_of,
        )
    }

    fn decline_drafts_of(&self, team: &str, at: i64) -> Result<usize> {
        Ok(self.conn().execute(
            "UPDATE steward_dispatches SET state = ?3, decided_at = ?2
             WHERE target = ?4 AND team = ?1 AND state = ?5",
            params![
                team,
                at,
                DispatchState::Declined.as_str(),
                DispatchTarget::Team.as_str(),
                DispatchState::Draft.as_str()
            ],
        )?)
    }

    fn claim_draft(&self, d: &Dispatch, run: &str, at: i64) -> Result<bool> {
        let (project, employee, agent) = match &d.to {
            DispatchTo::Team(_) => ("", "", ""),
            DispatchTo::Chat { project, with: ChatWho::Employee(e) } => (project.as_str(), e.as_str(), ""),
            DispatchTo::Chat { project, with: ChatWho::Agent(a) } => (project.as_str(), "", a.as_str()),
        };
        let sends = i64::from(d.to.target() == DispatchTarget::Chat);
        let n = self.conn().execute(
            "UPDATE steward_dispatches SET state = ?8, run_id = ?10, goal = ?2, decided_at = ?3,
                 project = ?4, employee = ?5, agent = ?6, chat_sends = ?7
             WHERE id = ?1 AND state = ?9",
            params![
                d.id,
                d.goal,
                at,
                project,
                employee,
                agent,
                sends,
                DispatchState::Sending.as_str(),
                DispatchState::Draft.as_str(),
                run
            ],
        )?;
        Ok(n > 0)
    }

    fn draft_went(&self, id: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_dispatches SET state = ?2 WHERE id = ?1 AND state = ?3",
            params![id, DispatchState::Dispatched.as_str(), DispatchState::Sending.as_str()],
        )?;
        Ok(())
    }

    fn reopen_draft(&self, id: &str) -> Result<()> {
        self.conn().execute(
            &format!(
                "UPDATE steward_dispatches SET state = ?2, run_id = NULL, decided_at = NULL, chat_sends = 0
                 WHERE id = ?1 AND state = ?3 AND {NOT_STARTED}"
            ),
            params![id, DispatchState::Draft.as_str(), DispatchState::Sending.as_str()],
        )?;
        Ok(())
    }

    fn settle_sending_drafts(&self) -> Result<usize> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            &format!("UPDATE steward_dispatches SET state = ?1 WHERE state = ?2 AND NOT ({NOT_STARTED})"),
            params![DispatchState::Dispatched.as_str(), DispatchState::Sending.as_str()],
        )?;
        let reopened = tx.execute(
            "UPDATE steward_dispatches SET state = ?1, run_id = NULL, decided_at = NULL, chat_sends = 0
             WHERE state = ?2",
            params![DispatchState::Draft.as_str(), DispatchState::Sending.as_str()],
        )?;
        tx.commit()?;
        Ok(reopened)
    }

    fn decline_draft(&self, d: &Dispatch, at: i64) -> Result<bool> {
        let n = self.conn().execute(
            "UPDATE steward_dispatches SET state = ?3, decided_at = ?2 WHERE id = ?1 AND state = ?4",
            params![d.id, at, DispatchState::Declined.as_str(), DispatchState::Draft.as_str()],
        )?;
        Ok(n > 0)
    }

    fn add_chat_send(&self, id: &str, n: i64) -> Result<()> {
        self.conn().execute(
            "UPDATE steward_dispatches SET chat_sends = MAX(chat_sends + ?2, 0) WHERE id = ?1",
            params![id, n],
        )?;
        Ok(())
    }

    fn add_team_messages(&self, m: &Message, ts: &[TeamMessage]) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let mut n = 0;
        for t in ts {
            n += tx.execute(
                "INSERT OR IGNORE INTO steward_team_messages (message, run_id, seq, kind, n, key) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![m.id, t.run, t.seq, t.kind.as_str(), t.n, t.key],
            )?;
        }
        if n > 0 {
            add_message_in(&tx, m)?;
            if let Some(w) = ts.iter().find_map(|t| t.wechat) {
                super::wechat::put_outbox_in(&tx, &m.id, crate::steward::store::wechat::OutboxKind::Team, w, m.at)?;
            }
        }
        tx.commit()?;
        Ok(n > 0)
    }

    fn team_events_read_to(&self) -> Result<Option<i64>> {
        let conn = self.conn();
        Ok(conn.query_row("SELECT read_to FROM steward_team_watch WHERE id = 1", [], |r| r.get(0)).optional()?)
    }

    fn set_team_events_read_to(&self, at: i64) -> Result<()> {
        self.conn().execute(
            "INSERT INTO steward_team_watch (id, read_to) VALUES (1, ?1)
             ON CONFLICT (id) DO UPDATE SET read_to = excluded.read_to",
            params![at],
        )?;
        Ok(())
    }

    fn team_message_noted(&self, run: &str, seq: i64) -> Result<bool> {
        let conn = self.conn();
        Ok(conn
            .query_row("SELECT 1 FROM steward_team_messages WHERE run_id = ?1 AND seq = ?2", params![run, seq], |_| {
                Ok(())
            })
            .optional()?
            .is_some())
    }

    fn next_team_message(&self) -> Result<i64> {
        let conn = self.conn();
        let top: Option<i64> = conn.query_row("SELECT MAX(n) FROM steward_team_messages", [], |r| r.get(0))?;
        Ok(top.unwrap_or(0) + 1)
    }

    fn team_messages_of(&self, ids: &[&str]) -> Result<Vec<TeamMessage>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let ids = serde_json::to_string(ids)?;
        self.rows(
            &format!("{TEAM_MESSAGE} WHERE t.message IN (SELECT value FROM json_each(?1)) ORDER BY t.n"),
            params![ids],
            team_message_of,
        )
    }

    fn dispatches_of_runs(&self, runs: &[&str]) -> Result<Vec<Dispatch>> {
        if runs.is_empty() {
            return Ok(vec![]);
        }
        let runs = serde_json::to_string(runs)?;
        self.rows(&format!("{DISPATCH} WHERE run_id IN (SELECT value FROM json_each(?1))"), params![runs], dispatch_of)
    }

    #[cfg(test)]
    fn team_message(&self, message: &str) -> Result<Option<TeamMessage>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                &format!("{TEAM_MESSAGE} WHERE t.message = ?1 ORDER BY t.n LIMIT 1"),
                params![message],
                team_message_of,
            )
            .optional()?)
    }

    fn team_message_about(&self, run: &str, key: &str) -> Result<Option<i64>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT t.n FROM steward_team_messages t JOIN steward_messages m ON m.id = t.message
                 WHERE t.run_id = ?1 AND t.key = ?2 ORDER BY t.n DESC LIMIT 1",
                params![run, key],
                |r| r.get(0),
            )
            .optional()?)
    }

    fn team_message_numbered(&self, n: i64) -> Result<Option<(TeamMessage, i64, Option<i64>)>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT t.message, t.run_id, t.seq, t.kind, t.n, t.key, o.outcome, m.at, o.at
                 FROM steward_team_messages t JOIN steward_messages m ON m.id = t.message
                 LEFT JOIN steward_wechat_outbox o ON o.message = t.message WHERE t.n = ?1",
                params![n],
                |r| Ok((team_message_of(r)?, r.get(7)?, r.get(8)?)),
            )
            .optional()?)
    }
}
