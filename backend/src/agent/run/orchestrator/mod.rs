//! The control plane. The lead agent decides *what* to do (the plan), the orchestrator decides
//! *when* and *by whom*, coding agents decide *how*. Only the orchestrator changes subtask state,
//! and every change is written to SQLite as an event before anything else happens.
//!
//! This file holds the run side of `App` (events, waiters, status; `App` itself is `crate::app`,
//! sessions are `crate::agent::session`); `run_state` holds what it keeps of each run. Each other
//! child module adds one part of `App`: `lifecycle` drives and deletes runs, `conversation` is the
//! lead's conversation after delivery, `parking` closes idle sessions (a run's or a Solo's),
//! `edits` keeps the files a turn changed, `prompts` writes what sessions are told and reads
//! their results, `changes` keeps what the work changed, `merge` brings a worktree's result back,
//! `board` and `mcp_server` serve the `janus` MCP server, `actions` applies what the person does,
//! `retract` takes back an unanswered message, `views` is what clients read, and `recovery`
//! resumes runs and recovers them after a restart. What a goal does lives in `team::goal`; chats,
//! Loops and consolidations are Solos (`crate::agent::solo`).

use crate::agent::acp::client::AcpConn;
use crate::agent::acp::seats::Asker;
use crate::agent::holding::{Holding, on_holding};
use crate::agent::record::LogOwner;
use crate::agent::record::ops;
use crate::agent::record::ops::{OpFacts, RunOp};
use crate::agent::record::status::{CommandState, RunStatus};
use crate::agent::run::model::status::{AttemptStatus, RunOrigin, SubtaskStatus};
use crate::agent::session::events::{Delivery, EventKind, OutputKind, ReopenReason};
use crate::agent::session::status::StatusNote;
use crate::app::{App, Change};
#[cfg(test)]
use crate::app::{test_app, test_app_with};
use crate::base::text::{clip, short_sha, span};
use crate::base::util::now_ms;
use crate::base::wire::wire_enum;
#[cfg(test)]
use crate::store::db::ConfigKind;
use crate::store::db::{AttemptUpdate, Event, OutputRow, RecordRow};
use crate::team::goal::model::evidence::{Check, SubtaskAcceptance, Summary, Verdict, Verification};
use crate::team::goal::model::subtasks::SubtaskDef;
use crate::team::goal::model::traces::Overlap;
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::sync::Notify;

pub(crate) mod actions;
pub(crate) mod board;
pub(crate) mod changes;
pub(crate) mod conversation;
mod edits;
#[cfg(test)]
mod flow_tests;
mod lifecycle;
pub(crate) mod mcp_server;
pub(crate) mod merge;
pub(crate) mod recovery;
mod retract;
pub(crate) mod run_state;
use crate::chat::ChatTool;
use crate::library::artifacts::tool::ArtifactTool;
use crate::team::loops::LoopTool;
use crate::team::memory::{MemoryAccess, MemoryTool};
use merge::DeliveryMerge;
pub(crate) mod parking;
pub(crate) mod prompts;
#[cfg(test)]
mod tests;
mod views;

use crate::team::goal::board_entries::*;
use crate::team::goal::board_tools::*;
use crate::team::goal::lead::*;
#[cfg(test)]
pub(crate) use crate::team::goal::report::delivery_text;
use crate::team::goal::report::*;
pub use actions::{ActionReply, ActionRequest, Refused, RunAction, SessionTarget};
#[cfg(test)]
use board::{Tools, Toolset};
#[cfg(test)]
use changes::*;
use mcp_server::*;
use prompts::*;

pub use crate::agent::session::requests::cancelled_reply;
use crate::agent::session::turn::*;
pub use run_state::*;

pub(crate) use crate::agent::session::converse::*;
pub(crate) use crate::agent::session::mcp::{random_token, session_token};
pub(crate) use crate::agent::session::{
    Ask, Control, Ctx, Decision, Ev, Hold, Holder, Hub, HubState, LOOP_REPEAT, Member, Note, OpenSession, Own, Owner,
    Parked, PromptSession, ev, status_ev,
};
pub use crate::agent::session::{
    Cancelled, ControlVia, InputAction, Msg, STEER_TIMEOUT, Sender, SessionControl, SessionKey, Steer,
};

/// A run failing for `reason` with `error`: the reason is kept apart, so each reader words it in
/// their own language (`RunFailure::text`); the event's text is the log's.
pub(crate) fn failed_event(reason: crate::agent::record::status::RunFailure, error: &str) -> Ev {
    ev(EventKind::RunFailed, "janus", reason.text(crate::base::lang::Lang::Zh, error))
        .data(json!({ "error": error, "reason": reason }))
}

impl Ev {
    /// The event happens in the session `ctx` speaks in: its subtask and attempt, if it has them.
    pub(crate) fn scope(mut self, ctx: &Ctx<'_>) -> Ev {
        self.subtask = ctx.subtask.filter(|t| !t.is_empty()).map(str::to_owned);
        self.attempt = ctx.attempt.filter(|n| *n > 0);
        self
    }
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
                let st = r.hub.st.lock().unwrap();
                st.main.in_turn()
                    || st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running)
                    || matches!(st.status, RunStatus::Starting | RunStatus::Running)
            })
            .map(|r| r.hub.id.clone())
            .collect();
        ids.extend(
            self.solos.all().iter().filter(|s| s.hub.st.lock().unwrap().main.in_turn()).map(|s| s.hub.id.clone()),
        );
        ids.sort();
        ids
    }

    /// Write an event to run `run_id`, live or not.
    pub(crate) fn note(&self, run_id: &str, e: Ev) -> Result<i64> {
        match self.holding(run_id) {
            Some(h) => on_holding!(h, h => self.emit_kept(&*h, e).context("事件没有写入")),
            None => self.record(run_id, e),
        }
    }

    /// Write an event to a run or Solo that is not live (queued, interrupted, delivered before a
    /// restart, a chat whose session closed).
    pub(crate) fn record(&self, run_id: &str, e: Ev) -> Result<i64> {
        let owner = self.db.record(run_id)?.with_context(|| format!("没有任务 {run_id}"))?.kind.owner();
        self.store(e.into_event(run_id, owner)).map(|e| e.seq).with_context(|| format!("任务 {run_id} 的事件没有写入"))
    }

    /// Tell the global stream a run's status changed, with the Loop that dispatched it; a run the
    /// steward dispatched changes the steward's view too (its teams page lists how it stands).
    pub(crate) fn run_changed(&self, run_id: &str, status: RunStatus) {
        if let Some(row) = self.db.record(run_id).ok().flatten() {
            self.status_told(&row, status);
        }
    }

    /// Tell the global stream record `row` is now `status` (or gone, after its deletion).
    pub(crate) fn status_told(&self, row: &RecordRow, status: RunStatus) {
        let (run, owner, loop_id) = (row.id.to_string(), row.kind.owner(), row.loop_id.clone());
        let _ = self.changes.send(Change::Run { run, owner, status, loop_id });
        if row.origin == RunOrigin::Steward {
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
        let moved = self.move_status(run, &mut run.hub.st.lock().unwrap(), status);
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
                crate::base::config::log(format!("run {}: illegal status {:?} -> {:?}", run.hub.id, st.status, status));
            }
            debug_assert!(st.status.can_transition_to(status), "run {}: {:?} -> {:?}", run.hub.id, st.status, status);
            st.status = status;
            st.paused &= status.holds_pause();
            // Stored while the state is held, so two changes reach the database in the order they
            // were made: a late write cannot undo a cancel (and leave its slot taken).
            crate::base::config::logged(self.db.set_run_status(&run.hub.id, status), "storing a run's status");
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
            run.hub.router.close();
        }
        if changed {
            self.run_changed(&run.hub.id, status);
            // A run a Loop dispatched that ended wakes the Loop.
            self.dispatch_ended(&run.hub.id, status);
            // Enough delivered runs consolidate their team memory.
            self.run_delivered(&run.hub.id, status);
            // A run that stops working frees its slot for the next queued one.
            self.pump();
        }
    }
}
