//! What the steward passed on to the person's teams: each goal it drafted or dispatched for a
//! message of the person's (`steward_delegations`), and what the teams' runs then asked or
//! delivered, as messages of its conversation (`steward_team_notes`).
// @project-doc docs/domains/20261202-steward.md#teams

use super::Db;
use super::steward::{Message, Via, add_message_in};
use super::weixin::WeixinDelivery;
use crate::wire::wire_enum;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};

wire_enum! {
    /// Where a goal the steward wrote for a team is: waiting for the person to say go, sent to
    /// the team's queue, or not wanted. That a draft lapsed (too old, the team no longer allowed)
    /// is read from the time and the settings, not kept.
    pub enum DelegationState {
        Draft = "draft",
        Dispatched = "dispatched",
        Declined = "declined",
    }
}

wire_enum! {
    /// Why a goal waits for the person instead of going at once.
    pub enum DraftWhy {
        /// The team is set to ask first.
        Ask = "ask",
        /// The wake had read words from outside (a notification, a file in a folder): only the
        /// person's own go sends a goal written after that.
        Outside = "outside",
    }
}

wire_enum! {
    /// What a team's run did that the person hears of in the steward's conversation.
    pub enum TeamNoteKind {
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
pub struct Delegation {
    pub id: String,
    pub said: String,
    /// Where the person said it: what the team's run asks and delivers goes back there.
    pub via: Via,
    pub said_at: i64,
    /// The person's words, copied as they were: they go in the goal, and stay when the
    /// conversation is cleared.
    pub words: String,
    pub workspace: String,
    /// What the steward wrote: the goal, and the background it added.
    pub goal: String,
    pub context: String,
    pub state: DelegationState,
    /// Why it is a draft; none for one dispatched at once.
    pub why: Option<DraftWhy>,
    /// What the person says to send a draft (「派3」); none once it is not a draft.
    pub code: Option<i64>,
    pub run: Option<String>,
    pub created_at: i64,
    pub decided_at: Option<i64>,
}

/// One thing a team's run did, as a message of the steward's conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct TeamNote {
    pub message: String,
    pub run: String,
    /// The event it is about: a run's event is noted once.
    pub seq: i64,
    pub kind: TeamNoteKind,
    /// Its number in the conversation (「提问 #2」), for the person to answer by.
    pub n: i64,
    /// The request a question answers (its `data.key`).
    pub key: Option<String>,
    /// What became of it in WeChat; none when it was not to go there.
    pub weixin: Option<WeixinDelivery>,
}

const DELEGATION: &str = "SELECT id, said, via, said_at, words, workspace, goal, context, state, why, code, run,
    created_at, decided_at FROM steward_delegations";

fn delegation_of(r: &rusqlite::Row) -> rusqlite::Result<Delegation> {
    let via: String = r.get(2)?;
    let state: String = r.get(8)?;
    let why: Option<String> = r.get(9)?;
    Ok(Delegation {
        id: r.get(0)?,
        said: r.get(1)?,
        via: Via::parse(&via).unwrap_or_default(),
        said_at: r.get(3)?,
        words: r.get(4)?,
        workspace: r.get(5)?,
        goal: r.get(6)?,
        context: r.get(7)?,
        state: DelegationState::parse(&state).unwrap_or(DelegationState::Declined),
        why: why.as_deref().and_then(DraftWhy::parse),
        code: r.get(10)?,
        run: r.get(11)?,
        created_at: r.get(12)?,
        decided_at: r.get(13)?,
    })
}

const NOTE: &str = "SELECT message, run, seq, kind, n, key, weixin FROM steward_team_notes";

fn note_of(r: &rusqlite::Row) -> rusqlite::Result<TeamNote> {
    let kind: String = r.get(3)?;
    let weixin: Option<String> = r.get(6)?;
    Ok(TeamNote {
        message: r.get(0)?,
        run: r.get(1)?,
        seq: r.get(2)?,
        kind: TeamNoteKind::parse(&kind).unwrap_or(TeamNoteKind::Delivered),
        n: r.get(4)?,
        key: r.get(5)?,
        weixin: weixin.as_deref().and_then(WeixinDelivery::parse),
    })
}

impl Db {
    pub fn put_delegation(&self, d: &Delegation) -> Result<()> {
        self.0.lock().unwrap().execute(
            "INSERT INTO steward_delegations (id, said, via, said_at, words, workspace, goal, context, state, why,
                 code, run, created_at, decided_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                d.id,
                d.said,
                d.via.as_str(),
                d.said_at,
                d.words,
                d.workspace,
                d.goal,
                d.context,
                d.state.as_str(),
                d.why.map(|w| w.as_str()),
                d.code,
                d.run,
                d.created_at,
                d.decided_at
            ],
        )?;
        Ok(())
    }

    pub fn delegation(&self, id: &str) -> Result<Option<Delegation>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{DELEGATION} WHERE id = ?1"), params![id], delegation_of).optional()?)
    }

    /// The goal that became run `run`, when the steward passed it on.
    pub fn delegation_of_run(&self, run: &str) -> Result<Option<Delegation>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{DELEGATION} WHERE run = ?1"), params![run], delegation_of).optional()?)
    }

    /// What the steward wrote for `workspace` from message `said`, drafted or sent.
    pub fn delegation_for(&self, said: &str, workspace: &str) -> Result<Option<Delegation>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                &format!("{DELEGATION} WHERE said = ?1 AND workspace = ?2 AND state != 'declined'"),
                params![said, workspace],
                delegation_of,
            )
            .optional()?)
    }

    /// Every goal written since `since`, oldest first.
    pub fn delegations(&self, since: i64) -> Result<Vec<Delegation>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{DELEGATION} WHERE created_at >= ?1 ORDER BY created_at, id"))?;
        let rows = stmt.query_map(params![since], delegation_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The drafts not yet decided on, oldest first; whether each still may go is the caller's.
    pub fn drafts(&self) -> Result<Vec<Delegation>> {
        let conn = self.0.lock().unwrap();
        let mut stmt = conn.prepare(&format!("{DELEGATION} WHERE state = 'draft' ORDER BY created_at, id"))?;
        let rows = stmt.query_map([], delegation_of)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The drafts for workspace `workspace` do not go: the person turned its team off. How many.
    pub fn decline_drafts_of(&self, workspace: &str, at: i64) -> Result<usize> {
        Ok(self.0.lock().unwrap().execute(
            "UPDATE steward_delegations SET state = 'declined', code = NULL, decided_at = ?2
             WHERE workspace = ?1 AND state = 'draft'",
            params![workspace, at],
        )?)
    }

    /// Draft `id` is decided on: sent as run `run` (with the goal as the person last edited it),
    /// or not wanted. Whether it was still a draft: a draft is decided once.
    pub fn decide_draft(&self, id: &str, run: Option<&str>, goal: &str, at: i64) -> Result<bool> {
        let state = if run.is_some() { DelegationState::Dispatched } else { DelegationState::Declined };
        let n = self.0.lock().unwrap().execute(
            "UPDATE steward_delegations SET state = ?2, run = ?3, goal = ?4, code = NULL, decided_at = ?5
             WHERE id = ?1 AND state = 'draft'",
            params![id, state.as_str(), run, goal, at],
        )?;
        Ok(n > 0)
    }

    /// Keep message `m` and the note `note` of a team's run it is: once a run's event, so the
    /// same event seen twice is noted once. Whether it was new.
    pub fn add_team_note(&self, m: &Message, note: &TeamNote) -> Result<bool> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        let n = tx.execute(
            "INSERT OR IGNORE INTO steward_team_notes (message, run, seq, kind, n, key, weixin, weixin_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                m.id,
                note.run,
                note.seq,
                note.kind.as_str(),
                note.n,
                note.key,
                note.weixin.map(|w| w.as_str()),
                note.weixin.map(|_| m.at)
            ],
        )?;
        if n > 0 {
            add_message_in(&tx, m)?;
        }
        tx.commit()?;
        Ok(n > 0)
    }

    /// The number of the next note: one past the highest in the conversation.
    pub fn next_team_note(&self) -> Result<i64> {
        let conn = self.0.lock().unwrap();
        let top: Option<i64> = conn.query_row("SELECT MAX(n) FROM steward_team_notes", [], |r| r.get(0))?;
        Ok(top.unwrap_or(0) + 1)
    }

    pub fn team_note(&self, message: &str) -> Result<Option<TeamNote>> {
        let conn = self.0.lock().unwrap();
        Ok(conn.query_row(&format!("{NOTE} WHERE message = ?1"), params![message], note_of).optional()?)
    }

    /// The note numbered `n` still in the conversation, with when its message was written and
    /// when what became of it in WeChat was last noted.
    pub fn team_note_numbered(&self, n: i64) -> Result<Option<(TeamNote, i64, Option<i64>)>> {
        let conn = self.0.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT t.message, t.run, t.seq, t.kind, t.n, t.key, t.weixin, m.at, t.weixin_at
                 FROM steward_team_notes t JOIN steward_messages m ON m.id = t.message WHERE t.n = ?1",
                params![n],
                |r| Ok((note_of(r)?, r.get(7)?, r.get(8)?)),
            )
            .optional()?)
    }

    /// What became of note `message` in WeChat, from now on `outcome`.
    pub fn set_team_note_weixin(&self, message: &str, outcome: WeixinDelivery, at: i64) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE steward_team_notes SET weixin = ?2, weixin_at = ?3 WHERE message = ?1 AND weixin IS NOT NULL",
            params![message, outcome.as_str(), at],
        )?;
        Ok(())
    }

    /// The notes still to go to WeChat, oldest first: those written at `since` or after. Older
    /// ones waiting no longer go (`expired`).
    pub fn unsent_team_notes(&self, since: i64, now: i64) -> Result<Vec<String>> {
        let mut conn = self.0.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE steward_team_notes SET weixin = 'expired', weixin_at = ?2
             WHERE weixin = 'pending' AND message IN (SELECT id FROM steward_messages WHERE at < ?1)",
            params![since, now],
        )?;
        let ids = {
            let mut stmt = tx.prepare(
                "SELECT t.message FROM steward_team_notes t JOIN steward_messages m ON m.id = t.message
                 WHERE t.weixin = 'pending' ORDER BY m.at, t.n",
            )?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<Vec<String>>>()?
        };
        tx.commit()?;
        Ok(ids)
    }

    /// Every note waiting to go to WeChat will not, for `outcome` (WeChat was disconnected).
    pub fn team_notes_unsent(&self, outcome: WeixinDelivery, at: i64) -> Result<()> {
        self.0.lock().unwrap().execute(
            "UPDATE steward_team_notes SET weixin = ?1, weixin_at = ?2 WHERE weixin = 'pending'",
            params![outcome.as_str(), at],
        )?;
        Ok(())
    }
}
