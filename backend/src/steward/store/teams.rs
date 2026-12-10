//! What the steward dispatched to the person's teams: each goal it drafted or dispatched for a
//! message of the person's (`steward_dispatches`), and what the teams' runs then asked or
//! delivered, as messages of its conversation (`steward_team_messages`).
// @project-doc docs/domains/20261206-steward_teams.md#teams

use super::wechat::WechatDelivery;
use crate::base::wire::wire_enum;
use crate::steward::store::{Message, Via, add_message_in};
use crate::store::db::Db;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};

wire_enum! {
    /// Where a goal the steward wrote for a team is: waiting for the person to say go, sent to
    /// the team's queue, or not wanted. That a draft lapsed (too old, the team no longer allowed)
    /// is read from the time and the settings, not kept.
    pub enum DispatchState {
        Draft = "draft",
        Dispatched = "dispatched",
        Declined = "declined",
    }
}

wire_enum! {
    /// What a team's run did that the person hears of in the steward's conversation.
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
    }
}

/// A goal the steward wrote for a team, for message `said` of the person's.
#[derive(Clone, Debug)]
pub struct Dispatch {
    pub id: String,
    pub said: String,
    /// Where the person said it: what the team's run asks and delivers goes back there.
    pub via: Via,
    pub said_at: i64,
    /// The person's words, copied as they were: they go in the goal, and stay when the
    /// conversation is cleared.
    pub words: String,
    pub team: String,
    /// What the steward wrote: the goal, and the background it added.
    pub goal: String,
    pub context: String,
    pub state: DispatchState,
    /// The draft's number, what the person says to send it (「派3」), kept once it is decided;
    /// none for those decided before the numbers were kept, and those sent without a draft.
    pub code: Option<i64>,
    pub run: Option<String>,
    pub created_at: i64,
    pub decided_at: Option<i64>,
}

/// One thing a team's run did, as a message of the steward's conversation.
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
    created_at, decided_at FROM steward_dispatches";

fn dispatch_of(r: &rusqlite::Row) -> rusqlite::Result<Dispatch> {
    let via: String = r.get(2)?;
    let state: String = r.get(8)?;
    Ok(Dispatch {
        id: r.get(0)?,
        said: r.get(1)?,
        via: Via::parse(&via).unwrap_or_default(),
        said_at: r.get(3)?,
        words: r.get(4)?,
        team: r.get(5)?,
        goal: r.get(6)?,
        context: r.get(7)?,
        state: DispatchState::parse(&state).unwrap_or(DispatchState::Declined),
        code: r.get(9)?,
        run: r.get(10)?,
        created_at: r.get(11)?,
        decided_at: r.get(12)?,
    })
}

const TEAM_MESSAGE: &str =
    "SELECT t.message, t.run_id, t.seq, t.kind, t.n, t.key, o.outcome FROM steward_team_messages t
    LEFT JOIN steward_wechat_outbox o ON o.message = t.message";

fn team_message_of(r: &rusqlite::Row) -> rusqlite::Result<TeamMessage> {
    let kind: String = r.get(3)?;
    let wechat: Option<String> = r.get(6)?;
    Ok(TeamMessage {
        message: r.get(0)?,
        run: r.get(1)?,
        seq: r.get(2)?,
        kind: TeamMessageKind::parse(&kind).unwrap_or(TeamMessageKind::Delivered),
        n: r.get(4)?,
        key: r.get(5)?,
        wechat: wechat.as_deref().and_then(WechatDelivery::parse),
    })
}

impl Db {
    pub fn put_dispatch(&self, d: &Dispatch) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO steward_dispatches (id, said, via, said_at, words, team, goal, context, state,
                 code, run_id, created_at, decided_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                d.id,
                d.said,
                d.via.as_str(),
                d.said_at,
                d.words,
                d.team,
                d.goal,
                d.context,
                d.state.as_str(),
                d.code,
                d.run,
                d.created_at,
                d.decided_at
            ],
        )?;
        Ok(())
    }

    pub fn dispatch(&self, id: &str) -> Result<Option<Dispatch>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{DISPATCH} WHERE id = ?1"), params![id], dispatch_of).optional()?)
    }

    /// The goal that became run `run`, when the steward passed it on.
    pub fn dispatch_of_run(&self, run: &str) -> Result<Option<Dispatch>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{DISPATCH} WHERE run_id = ?1"), params![run], dispatch_of).optional()?)
    }

    /// What the steward wrote for `team` from message `said`, drafted or sent.
    pub fn dispatch_for(&self, said: &str, team: &str) -> Result<Option<Dispatch>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                &format!("{DISPATCH} WHERE said = ?1 AND team = ?2 AND state != 'declined'"),
                params![said, team],
                dispatch_of,
            )
            .optional()?)
    }

    /// Every goal written since `since`, oldest first.
    pub fn dispatches(&self, since: i64) -> Result<Vec<Dispatch>> {
        self.rows(&format!("{DISPATCH} WHERE created_at >= ?1 ORDER BY created_at, id"), params![since], dispatch_of)
    }

    /// The drafts not yet decided on, oldest first; whether each still may go is the caller's.
    pub fn drafts(&self) -> Result<Vec<Dispatch>> {
        self.rows(&format!("{DISPATCH} WHERE state = 'draft' ORDER BY created_at, id"), [], dispatch_of)
    }

    /// The drafts for team `team` do not go: the person turned the team off. How many. They keep
    /// their numbers, so 「派N」 for one is told what became of it.
    pub fn decline_drafts_of(&self, team: &str, at: i64) -> Result<usize> {
        Ok(self.0.lock().unwrap().execute(
            "UPDATE steward_dispatches SET state = 'declined', decided_at = ?2
             WHERE team = ?1 AND state = 'draft'",
            params![team, at],
        )?)
    }

    /// Draft `id` is decided on: sent as run `run` (with the goal as the person last edited it),
    /// or not wanted; it keeps its number. Whether it was still a draft: a draft is decided once.
    pub fn decide_draft(&self, id: &str, run: Option<&str>, goal: &str, at: i64) -> Result<bool> {
        let state = if run.is_some() { DispatchState::Dispatched } else { DispatchState::Declined };
        let n = self.0.lock().unwrap().execute(
            "UPDATE steward_dispatches SET state = ?2, run_id = ?3, goal = ?4, decided_at = ?5
             WHERE id = ?1 AND state = 'draft'",
            params![id, state.as_str(), run, goal, at],
        )?;
        Ok(n > 0)
    }

    /// Keep message `m` and the team message `t` of a run it is: once a run's event, so the
    /// same event seen twice is noted once. Whether it was new.
    pub fn add_team_message(&self, m: &Message, t: &TeamMessage) -> Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let n = tx.execute(
            "INSERT OR IGNORE INTO steward_team_messages (message, run_id, seq, kind, n, key) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![m.id, t.run, t.seq, t.kind.as_str(), t.n, t.key],
        )?;
        if n > 0 {
            add_message_in(&tx, m)?;
            if let Some(w) = t.wechat {
                super::wechat::put_outbox_in(&tx, &m.id, crate::steward::store::wechat::OutboxKind::Team, w, m.at)?;
            }
        }
        tx.commit()?;
        Ok(n > 0)
    }

    /// The number of the next team message: one past the highest in the conversation.
    pub fn next_team_message(&self) -> Result<i64> {
        let conn = self.0.lock().unwrap();
        let top: Option<i64> = conn.query_row("SELECT MAX(n) FROM steward_team_messages", [], |r| r.get(0))?;
        Ok(top.unwrap_or(0) + 1)
    }

    pub fn team_message(&self, message: &str) -> Result<Option<TeamMessage>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(&format!("{TEAM_MESSAGE} WHERE t.message = ?1"), params![message], team_message_of)
            .optional()?)
    }

    /// The team message numbered `n` still in the conversation, with when its message was written and
    /// when what became of it in WeChat was last noted.
    pub fn team_message_numbered(&self, n: i64) -> Result<Option<(TeamMessage, i64, Option<i64>)>> {
        let conn = self.0.lock().unwrap();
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
