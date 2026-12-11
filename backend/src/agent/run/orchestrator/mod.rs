//! The control plane. The lead agent decides *what* to do (the plan), the orchestrator decides
//! *when* and *by whom*, coding agents decide *how*. Only the orchestrator changes subtask state,
//! and every change is written to SQLite as an event before anything else happens.
//!
//! This file holds the goal run's side of `App` (events, waiters, status; `App` itself is
//! `crate::app`, sessions are `crate::agent::session`); `run_state` holds what it keeps of each
//! run. Each other child module adds one part of `App`: `lifecycle` drives runs, `conversation`
//! is the lead's conversation after delivery, `parking` says when a lead's session may close,
//! `edits` keeps the files a turn changed, `prompts` writes what sessions are told and reads their
//! results, `changes` keeps what the work changed, `merge` brings a worktree's result back,
//! `actions` applies what the person does to a run, and `recovery` resumes runs and recovers them
//! after a restart. What a goal does lives in `team::goal`. Chats, Loops and consolidations are
//! Solos, beside runs and not named here; where the two meet is `agent::holding`.

use crate::agent::acp::client::AcpConn;
use crate::agent::acp::seats::Asker;
use crate::agent::record::events::EventKind;
use crate::agent::record::ops;
use crate::agent::record::ops::{OpFacts, RecordOp};
use crate::agent::record::status::RecordStatus;
use crate::agent::run::model::event_data::{OutputKind, ReopenReason};
use crate::agent::run::model::status::{AttemptStatus, SubtaskStatus};
use crate::agent::session::status::StatusNote;
use crate::app::App;
#[cfg(test)]
use crate::app::{test_app, test_app_with};
use crate::base::text::{clip, short_sha};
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
pub(crate) mod changes;
pub(crate) mod conversation;
mod edits;
#[cfg(test)]
mod flow_tests;
mod lifecycle;
pub(crate) mod merge;
pub(crate) mod recovery;
pub(crate) mod run_state;
use merge::DeliveryMerge;
pub(crate) mod parking;
pub(crate) mod prompts;
#[cfg(test)]
mod tests;

use crate::agent::action::{RecordAction, Refused, SessionAction};
#[cfg(test)]
use crate::agent::holding::janus::{Tools, Toolset};
#[cfg(test)]
use crate::agent::record::LogOwner;
#[cfg(test)]
use crate::agent::session::mcp::session_token;
use crate::team::goal::board_entries::*;
use crate::team::goal::lead::*;
#[cfg(test)]
pub(crate) use crate::team::goal::report::delivery_text;
use crate::team::goal::report::*;
#[cfg(test)]
use changes::*;
use prompts::*;

pub use crate::agent::session::requests::cancelled_reply;
pub use run_state::*;

pub(crate) use crate::agent::record::log::{Ev, ev};
pub(crate) use crate::agent::session::converse::*;
pub(crate) use crate::agent::session::mcp::random_token;
pub(crate) use crate::agent::session::{
    Ask, Control, Ctx, Hold, Holder, Hub, HubState, LOOP_REPEAT, Member, Note, OpenSession, Own, Owner, Parked,
    PromptSession, status_ev,
};
pub use crate::agent::session::{Cancelled, Msg, STEER_TIMEOUT, Sender, SessionKey, Steer};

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
    /// The status of a run that is not live changes: stored, and told to the global stream.
    pub(crate) fn set_stored_status(&self, run_id: &str, status: RecordStatus) -> Result<()> {
        self.db.set_run_status(run_id, status)?;
        self.record_changed(run_id, status);
        self.dispatch_ended(run_id, status);
        self.run_delivered(run_id, status);
        self.pump();
        Ok(())
    }

    /// The only place a run's lifecycle state changes. `RecordStatus` states the legal moves;
    /// cancelling also records the flag the schedulers check.
    pub(crate) fn set_status(&self, run: &Run, status: RecordStatus) {
        let moved = self.move_status(run, &mut run.hub.st.lock().unwrap(), status);
        self.status_moved(run, status, moved);
    }

    /// Change the status in `st`, the run's state its caller holds, and store it: whether it
    /// changed, or `None` when the move was dropped (the run was cancelled). `status_moved` does
    /// the rest once the state is let go.
    fn move_status(&self, run: &Run, st: &mut RunState, status: RecordStatus) -> Option<bool> {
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
    fn status_moved(&self, run: &Run, status: RecordStatus, moved: Option<bool>) {
        let Some(changed) = moved else { return };
        // A stopped run's library servers stop with it, mid-call too: nothing it started keeps
        // acting after the person stopped it. A delivered run keeps them for the conversation.
        // @project-doc docs/domains/20261116-resource_library.md#mcp_router
        if matches!(status, RecordStatus::Cancelled | RecordStatus::Failed | RecordStatus::Interrupted) {
            run.hub.router.close();
        }
        if changed {
            self.record_changed(&run.hub.id, status);
            // A run a Loop dispatched that ended wakes the Loop.
            self.dispatch_ended(&run.hub.id, status);
            // Enough delivered runs consolidate their team memory.
            self.run_delivered(&run.hub.id, status);
            // A run that stops working frees its slot for the next queued one.
            self.pump();
        }
    }
}

impl App {
    /// The run's usage ledger, from its events (rules live in `usage`). Read-only: a failure to
    /// read the log gives an empty ledger, never an error, so nothing a person or the lead does
    /// depends on usage being available.
    pub(crate) fn usage(&self, run: &Run) -> crate::usage::Ledger {
        match self.usage_ledger(&run.hub.id, None) {
            Ok(Some(ledger)) => ledger,
            Ok(None) => crate::usage::ledger(&[]),
            Err(err) => {
                crate::base::config::log(format!("usage of {} unavailable: {err:#}", run.hub.id));
                crate::usage::ledger(&[])
            }
        }
    }

    /// Agent ids to display names, for the usage text. Empty when the run is gone (history).
    pub(crate) fn usage_names(run: &Run) -> crate::usage::Names {
        run.hub.members.iter().map(|m| (m.id.clone(), m.name.clone())).collect()
    }
}
