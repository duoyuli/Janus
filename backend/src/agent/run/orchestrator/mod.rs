//! The control plane. The lead agent decides *what* to do (the plan), the orchestrator decides
//! *when* and *by whom*, coding agents decide *how*. Only the orchestrator changes subtask state,
//! and every change is written to SQLite as an event before anything else happens.
//!
//! This file holds the run side of `App` (events, waiters, status; `App` itself is `crate::app`);
//! `run_state` holds what it keeps of each run and `registry` the runs in memory. Each other child
//! module adds one part of `App`: `lifecycle` drives and deletes runs, `conversation` is a run's
//! main session as a conversation (a chat, a Loop, a consolidation, the lead after delivery),
//! `session` opens ACP sessions and `parking` closes idle ones, `turn` streams one prompt turn
//! (`steer` is what the person does to it, `agent_requests` what the agent asks, `edits` the files
//! it changed, `calls` the tool calls it left, `records` its tokens, `live` what it is writing
//! now), `prompts` writes what sessions are told and reads their results, `messages` routes
//! messages, `changes` keeps what the work changed, `merge` brings a worktree's result back,
//! `board` and `mcp_server` serve the `janus` MCP server, `actions` applies what the person does,
//! `views` is what clients read, and `recovery` resumes runs and recovers them after a restart.
//! What each kind of run does lives with that kind (`team::goal`, `chat`, `team::loops`,
//! `team::memory`; see `kind`).

use crate::agent::acp::client::{AcpConn, Incoming};
use crate::agent::acp::seats::Asker;
use crate::agent::agent_kind::{AgentKind, InstructionChannel};
use crate::agent::run::model::events::{Delivery, EventKind, OutputKind, PromptChannel, ReopenReason};
use crate::agent::run::model::run_ops::{self, OpFacts, RunOp};
use crate::agent::run::model::status::{
    AttemptStatus, CommandState, MemberStatus, RunKind, RunOrigin, RunStatus, StatusNote, SubtaskStatus,
};
use crate::app::{App, Change};
#[cfg(test)]
use crate::app::{test_app, test_app_with};
use crate::base::text::{clip, short_sha, span};
use crate::base::util::now_ms;
use crate::base::wire::wire_enum;
#[cfg(test)]
use crate::store::db::ConfigKind;
use crate::store::db::{AttemptUpdate, Event, OutputRow, RunRow};
use crate::team::goal::model::evidence::{Check, SubtaskAcceptance, Summary, Verdict, Verification};
use crate::team::goal::model::subtasks::SubtaskDef;
use crate::team::goal::model::traces::Overlap;
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::sync::{Notify, mpsc, oneshot};

pub(crate) mod actions;
pub(crate) mod agent_requests;
pub(crate) mod board;
mod calls;
pub(crate) mod changes;
pub(crate) mod conversation;
mod edits;
#[cfg(test)]
mod flow_tests;
mod lifecycle;
pub(crate) mod live;
pub(crate) mod mcp_server;
pub(crate) mod merge;
mod records;
pub(crate) mod recovery;
pub(crate) mod registry;
pub(crate) mod run_state;
use crate::chat::ChatTool;
use crate::library::artifacts::tool::ArtifactTool;
use crate::team::loops::LoopTool;
use crate::team::memory::{MemoryAccess, MemoryTool};
use merge::DeliveryMerge;
pub(crate) mod messages;
pub(crate) mod parking;
pub(crate) mod prompts;
pub(crate) mod session;
mod steer;
#[cfg(test)]
mod tests;
pub(crate) mod turn;
mod views;

use crate::team::goal::board_entries::*;
use crate::team::goal::board_tools::*;
use crate::team::goal::lead::*;
#[cfg(test)]
pub(crate) use crate::team::goal::report::delivery_text;
use crate::team::goal::report::*;
pub use crate::team::loops::WakeReason;
use actions::Decision;
pub use actions::{ActionReply, ActionRequest, InputAction, Refused, RunAction, SessionTarget};
use agent_requests::*;
#[cfg(test)]
use board::{Tools, Toolset};
#[cfg(test)]
use changes::*;
use mcp_server::*;
use prompts::*;

pub use agent_requests::cancelled_reply;
pub use run_state::*;
use session::*;
use turn::*;

/// Builder for an event before the orchestrator stamps it with seq and time.
pub struct Ev {
    kind: EventKind,
    actor: String,
    text: String,
    to: Option<String>,
    subtask: Option<String>,
    attempt: Option<i64>,
    data: Option<Value>,
}

pub fn ev(kind: EventKind, actor: &str, text: impl Into<String>) -> Ev {
    Ev { kind, actor: actor.into(), text: text.into(), to: None, subtask: None, attempt: None, data: None }
}

/// A `member.status` event: `member` is in `status` because of `note` (`seats` fills `SeatsFull`'s
/// number); the event's text is the log's, each reader words the note in their own language.
pub(crate) fn status_ev(member: &str, status: MemberStatus, note: StatusNote, seats: u64) -> Ev {
    ev(EventKind::MemberStatus, member, note.text(crate::base::lang::Lang::Zh, seats))
        .data(json!({ "status": status, "note": note }))
}

/// A run failing for `reason` with `error`: the reason is kept apart, so each reader words it in
/// their own language (`RunFailure::text`); the event's text is the log's.
pub(crate) fn failed_event(reason: crate::agent::run::model::status::RunFailure, error: &str) -> Ev {
    ev(EventKind::RunFailed, "janus", reason.text(crate::base::lang::Lang::Zh, error))
        .data(json!({ "error": error, "reason": reason }))
}

impl Ev {
    pub(crate) fn to(mut self, to: &str) -> Ev {
        self.to = Some(to.into());
        self
    }
    pub(crate) fn subtask(mut self, subtask: &str) -> Ev {
        self.subtask = (!subtask.is_empty()).then(|| subtask.into());
        self
    }
    pub(crate) fn attempt(mut self, n: i64) -> Ev {
        self.attempt = (n > 0).then_some(n);
        self
    }
    pub(crate) fn data(mut self, data: Value) -> Ev {
        self.data = Some(data);
        self
    }
    /// Add the fields of `more` (an object) to the event's data.
    pub(crate) fn also(mut self, more: Value) -> Ev {
        let data = self.data.get_or_insert_with(|| json!({}));
        if let (Some(data), Value::Object(more)) = (data.as_object_mut(), more) {
            data.extend(more);
        }
        self
    }
    /// The event for `run_id`'s log, stamped now; the database gives it its seq when it is stored.
    pub(crate) fn into_event(self, run_id: &str) -> Event {
        Event {
            run_id: run_id.into(),
            seq: 0,
            ts: now_ms(),
            kind: self.kind.as_str().into(),
            actor: self.actor,
            to: self.to,
            subtask: self.subtask,
            attempt: self.attempt,
            text: self.text,
            data: self.data,
        }
    }
    /// The event happens in the session `ctx` speaks in: its subtask and attempt, if it has them.
    pub(crate) fn scope(mut self, ctx: &Ctx<'_>) -> Ev {
        self.subtask = ctx.subtask.filter(|t| !t.is_empty()).map(str::to_owned);
        self.attempt = ctx.attempt.filter(|n| *n > 0);
        self
    }
}

pub(crate) struct Ctx<'a> {
    pub(crate) member: &'a str,
    pub(crate) subtask: Option<&'a str>,
    pub(crate) attempt: Option<i64>,
    /// The lead's goal session: a prompt that returns while the agent's goal is still active
    /// does not end the turn; the session is followed until the goal settles.
    pub(crate) goal: bool,
}

impl Ctx<'_> {
    /// The session this context speaks in: its subtask's, or the lead's.
    pub(crate) fn session(&self) -> SessionKey {
        self.subtask.map_or(SessionKey::Lead, SessionKey::subtask)
    }

    /// Who the session's pending decisions belong to.
    pub(crate) fn owner(&self) -> Owner {
        Owner { session: self.session(), attempt: self.attempt.unwrap_or(0) }
    }
}

/// The open ACP session a prompt turn runs in: its connection, its incoming messages and its id.
pub(crate) struct PromptSession<'a> {
    pub(crate) conn: &'a Arc<AcpConn>,
    pub(crate) rx: &'a mut mpsc::UnboundedReceiver<Incoming>,
    pub(crate) sid: &'a str,
}

/// A file an attempt produced, saved under the run's outputs (`save_output`).
pub(crate) struct NewOutput<'a> {
    /// The subtask it belongs to; `None` for one of the whole run (`run_changes`).
    pub(crate) subtask: Option<&'a str>,
    pub(crate) attempt: i64,
    /// Who writes it: the member whose attempt it is, or `janus`.
    pub(crate) actor: &'a str,
    pub(crate) name: &'a str,
    pub(crate) kind: OutputKind,
    pub(crate) bytes: &'a [u8],
    pub(crate) desc: &'a str,
}

impl App {
    /// The runs whose agents are at work now, which restarting the server (an app update) would
    /// cut off: a goal not delivered yet (starting, or running, paused too), a subtask running,
    /// or a session in a turn (the lead after delivery, a chat, a Loop, a consolidation). A
    /// session open but waiting for the person is not at work.
    // @project-doc docs/architecture/20261031-frontend.md#auto_update
    pub fn at_work(&self) -> Vec<String> {
        let runs = self.runs.all();
        let mut ids: Vec<String> = runs
            .iter()
            .filter(|r| {
                let st = r.st.lock().unwrap();
                st.lead.in_turn()
                    || st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running)
                    || (!r.kind.single_session() && matches!(st.status, RunStatus::Starting | RunStatus::Running))
            })
            .map(|r| r.id.clone())
            .collect();
        ids.sort();
        ids
    }

    // @project-doc docs/interfaces/20261031-events.md#event_shape
    pub(crate) fn emit(&self, run: &Run, e: Ev) -> i64 {
        self.emit_kept(run, e).unwrap_or(0)
    }

    /// `emit` for an event that what follows depends on: `None` when it could not be stored (nor
    /// broadcast), so the caller does not act as if it were on record.
    pub(crate) fn emit_kept(&self, run: &Run, e: Ev) -> Option<i64> {
        let deleted = run.emitting.lock().unwrap_or_else(|p| p.into_inner());
        if *deleted {
            return None;
        }
        let event = e.into_event(&run.id);
        let nudge = needs_lead(&event);
        let wakes_board = wakes_board_wait(&event);
        let seq = self.store(event)?;
        run.last_seq.store(seq, Ordering::SeqCst);
        drop(deleted);
        if wakes_board {
            run.board_wake.notify_waiters();
        }
        if nudge {
            run.lead_nudge.notify_one();
        }
        Some(seq)
    }

    /// Write an event as the next in its run's log, then broadcast it with the seq it was given.
    /// The log is the source of truth: an event that could not be written is not broadcast either,
    /// so the app never shows what a reload would not find.
    fn store(&self, event: Event) -> Option<i64> {
        match self.db.insert_event(&event) {
            Ok(seq) => {
                let _ = self.tx.send(Event { seq, ..event });
                Some(seq)
            }
            Err(err) => {
                crate::base::config::log(format!(
                    "failed to persist {} event of {}: {err:#}",
                    event.kind, event.run_id
                ));
                None
            }
        }
    }

    /// Write an event to run `run_id`, live or not.
    pub(crate) fn note(&self, run_id: &str, e: Ev) -> Result<i64> {
        match self.run(run_id) {
            Some(run) => self.emit_kept(&run, e).context("事件没有写入"),
            None => self.record(run_id, e),
        }
    }

    /// Write an event to a run that is not live (queued, interrupted, delivered before a restart).
    pub(crate) fn record(&self, run_id: &str, e: Ev) -> Result<i64> {
        self.store(e.into_event(run_id)).with_context(|| format!("任务 {run_id} 的事件没有写入"))
    }

    /// Tell the global stream a run's status changed, with the Loop that dispatched it; a run the
    /// steward dispatched changes the steward's view too (its teams page lists how it stands).
    pub(crate) fn run_changed(&self, run_id: &str, status: RunStatus) {
        let row = self.db.run(run_id).ok().flatten();
        let from_steward = row.as_ref().is_some_and(|r| r.origin == RunOrigin::Steward);
        let loop_id = row.and_then(|r| r.loop_id);
        let _ = self.changes.send(Change::Run { run: run_id.into(), status, loop_id });
        if from_steward {
            self.steward_changed();
        }
    }

    /// The status of a run that is not live changes: stored, and told to the global stream.
    pub(crate) fn set_stored_status(&self, run_id: &str, status: RunStatus) -> Result<()> {
        self.db.set_run_status(run_id, status)?;
        self.run_changed(run_id, status);
        self.dispatch_ended(run_id, status);
        self.run_delivered(run_id, status);
        self.pump();
        Ok(())
    }

    /// The only place a run's lifecycle state changes. `RunStatus` states the legal moves;
    /// cancelling also records the flag the schedulers check.
    pub(crate) fn set_status(&self, run: &Run, status: RunStatus) {
        let moved = self.move_status(run, &mut run.st.lock().unwrap(), status);
        self.status_moved(run, status, moved);
    }

    /// Change the status in `st`, the run's state its caller holds, and store it: whether it
    /// changed, or `None` when the move was dropped (the run was cancelled). `status_moved` does
    /// the rest once the state is let go.
    fn move_status(&self, run: &Run, st: &mut RunState, status: RunStatus) -> Option<bool> {
        {
            // Nothing leaves `Cancelled`. A driver decides its next status (running again, delivered,
            // failed) from the state it read before letting go of the lock; when the person cancelled
            // in between, the driver lost that race and its move is dropped, so the cancel stands.
            if st.cancelled() {
                return None;
            }
            let changed = st.status != status;
            if !st.status.can_transition_to(status) {
                crate::base::config::log(format!("run {}: illegal status {:?} -> {:?}", run.id, st.status, status));
            }
            debug_assert!(st.status.can_transition_to(status), "run {}: {:?} -> {:?}", run.id, st.status, status);
            st.status = status;
            st.paused &= status.holds_pause();
            // Stored while the state is held, so two changes reach the database in the order they
            // were made: a late write cannot undo a cancel (and leave its slot taken).
            crate::base::config::logged(self.db.set_run_status(&run.id, status), "storing a run's status");
            Some(changed)
        }
    }

    /// What follows a status change (`move_status`) once the run's state is let go.
    fn status_moved(&self, run: &Run, status: RunStatus, moved: Option<bool>) {
        let Some(changed) = moved else { return };
        // A stopped run's library servers stop with it, mid-call too: nothing it started keeps
        // acting after the person stopped it. A delivered run keeps them for the conversation.
        // @project-doc docs/domains/20261116-resource_library.md#mcp_router
        if matches!(status, RunStatus::Cancelled | RunStatus::Failed | RunStatus::Interrupted) {
            run.router.close();
        }
        if changed {
            self.run_changed(&run.id, status);
            // A run a Loop dispatched that ended wakes the Loop.
            self.dispatch_ended(&run.id, status);
            // Enough delivered runs consolidate their team memory.
            self.run_delivered(&run.id, status);
            // A run that stops working frees its slot for the next queued one.
            self.pump();
        }
    }

    /// Register the decision `key`, which `owner` asks for, and what waits for it. Called before
    /// the event that asks is written: whoever reads that event can answer at once.
    pub(crate) fn wait_for(
        &self,
        run: &Run,
        key: &str,
        owner: Owner,
        ask: Ask,
    ) -> Result<impl Future<Output = Result<Decision>> + use<>> {
        let rx = self.add_pending(run, key, owner, ask)?;
        Ok(async move { rx.await.map_err(|_| anyhow::Error::new(Cancelled)) })
    }

    /// Register a pending decision; its answer arrives on the returned receiver.
    pub(crate) fn add_pending(
        &self,
        run: &Run,
        key: &str,
        owner: Owner,
        ask: Ask,
    ) -> Result<oneshot::Receiver<Decision>> {
        let (tx, rx) = oneshot::channel();
        let mut st = run.st.lock().unwrap();
        // Cancelling clears the pending decisions; one added afterwards would never be resolved.
        if st.cancelled() {
            return Err(Cancelled.into());
        }
        st.pending.insert(key.into(), Pending { owner, ask, tx });
        Ok(rx)
    }

    /// Who is waiting on `key`. Checked before a decision is logged, so the audit trail never
    /// records an answer nobody was waiting for.
    fn pending_owner(&self, run: &Run, key: &str) -> Result<Owner> {
        match run.st.lock().unwrap().pending.get(key) {
            Some(p) => Ok(p.owner.clone()),
            None => bail!("没有等待中的决定：{key}"),
        }
    }

    pub(crate) fn resolve(&self, run: &Run, key: &str, decision: Decision) -> Result<()> {
        let pending = run.st.lock().unwrap().pending.remove(key).ok_or_else(|| anyhow!("没有等待中的决定：{key}"))?;
        let _ = pending.tx.send(decision);
        Ok(())
    }

    /// Withdraw every decision `owner` was waiting on: its session ended, so nobody can act on
    /// them any more, and the app removes their cards.
    fn withdraw_owned(&self, run: &Run, owner: &Owner, text: &str) {
        // The lead's questions to the person are not about its session (`Pending::outlives_session`).
        let keys: Vec<String> = {
            let mut st = run.st.lock().unwrap();
            let keys: Vec<String> = st
                .pending
                .iter()
                .filter(|(_, p)| &p.owner == owner && !p.outlives_session())
                .map(|(k, _)| k.clone())
                .collect();
            for k in &keys {
                st.pending.remove(k);
            }
            keys
        };
        let subtask = match &owner.session {
            SessionKey::Subtask(t) => t.as_str(),
            SessionKey::Lead => "",
        };
        for key in keys {
            self.emit(
                run,
                ev(EventKind::DecisionWithdrawn, "janus", text)
                    .subtask(subtask)
                    .attempt(owner.attempt)
                    .data(json!({ "key": key })),
            );
        }
    }
}
