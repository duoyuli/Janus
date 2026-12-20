//! The control plane. The lead agent decides *what* to do (the plan), the orchestrator decides
//! *when* and *by whom*, coding agents decide *how*. Only the orchestrator changes subtask state,
//! and every change is written to SQLite as an event before anything else happens.
//!
//! This file holds the goal run's side of `App` (events, waiters, status; `App` itself is
//! `crate::app`, sessions are `crate::engine::session`); `run_state` holds what it keeps of each
//! run. Each other child module adds one part of `App`: `lifecycle` drives runs, `conversation`
//! is the lead's conversation after delivery, `parking` says when a lead's session may close,
//! `edits` keeps the files a turn changed, `prompts` writes what sessions are told and reads their
//! results, `changes` keeps what the work changed, `merge` brings a worktree's result back,
//! `actions` applies what the person does to a run, and `recovery` resumes runs and recovers them
//! after a restart. The lead's session, the board and the attempts are `lead`, `board` and
//! `attempts` beside it. Chats, Loops and consolidations are Solos, beside runs and not named here; where the two meet is `engine::holding`.

use crate::app::App;
#[cfg(test)]
use crate::app::{test_app, test_app_with};
use crate::engine::acp::client::AcpConn;
use crate::team::run::store::{AttemptUpdate, OutputRow};
use anyhow::{Context, Result, anyhow, bail};
use janus_base::text::{clip, short_sha};
use janus_base::util::now_ms;
use janus_base::wire_enum;
use janus_kernel::records::RecordRow;
use janus_kernel::told::Happened;
use janus_model::record::LogOwner;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::ops::{Common, RecordOp, Why};
use janus_model::record::status::AttemptStatus;
use janus_model::record::status::RecordStatus;
use janus_model::run::event_data::{MergeAt, OutputKind, ReopenReason};
use janus_model::run::evidence::{Check, SaidVerdict, SubtaskAcceptance, Summary, Verdict, Verification};
use janus_model::run::ops::GoalFacts;
use janus_model::run::status::SubtaskStatus;
use janus_model::run::subtasks::SubtaskDef;
use janus_model::run::traces::Overlap;
use janus_model::seats::Asker;
use janus_model::session::status::StatusNote;
#[cfg(test)]
use janus_store::ConfigKind;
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
mod unresolved;
use merge::DeliveryMerge;
pub(crate) mod parking;
pub(crate) mod prompts;
#[cfg(test)]
mod tests;

use crate::engine::action::{RecordAction, Refused, SessionAction};
#[cfg(test)]
use crate::engine::session::mcp::session_token;
use crate::team::run::board::entries::*;
#[cfg(test)]
pub(crate) use crate::team::run::lead::report::delivery_text;
use crate::team::run::lead::report::*;
use crate::team::run::lead::*;
#[cfg(test)]
use changes::*;
#[cfg(test)]
use janus_model::tools::{Tools, Toolset};
use prompts::*;

pub use run_state::*;

use crate::engine::session::RecordSnapshot;
use crate::engine::session::converse::*;
use crate::engine::session::{Ask, Ctx, Holder, Hub, HubState, Member, Own, Owner, Parked};
use crate::engine::session::{Cancelled, Msg, Sender, Steer};
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::log::ev;
use janus_model::session::SessionKey;

/// A file an attempt produced, saved under the run's outputs (`save_output`).
pub(crate) struct NewOutput<'a> {
    /// The subtask it belongs to; `None` for one of the whole run (`run_changes`).
    pub(crate) subtask: Option<&'a str>,
    pub(crate) attempt: i64,
    /// Who writes it: the member whose attempt it is, or `janus`.
    pub(crate) actor: Actor,
    pub(crate) name: &'a str,
    pub(crate) kind: OutputKind,
    pub(crate) bytes: &'a [u8],
    pub(crate) desc: &'a str,
}

impl App {
    /// The status of a run that is not live changes: stored, and told to the global stream.
    pub(crate) fn set_stored_status(&self, run_id: &str, status: RecordStatus) -> Result<()> {
        self.k.db.set_run_status(run_id, status)?;
        self.k.tell(Happened::Status { id: run_id, owner: LogOwner::Run, status });
        self.pump();
        Ok(())
    }
}

impl App {
    /// The run's usage ledger, from its events (rules live in `usage`). Read-only: a failure to
    /// read the log gives an empty ledger, never an error, so nothing a person or the lead does
    /// depends on usage being available.
    pub(crate) fn usage(&self, run: &Run) -> janus_agents::usage::Ledger {
        match self.usage_ledger(&run.hub.id, None) {
            Ok(Some(ledger)) => ledger,
            Ok(None) => janus_agents::usage::ledger(&[]),
            Err(err) => {
                janus_base::config::log(format!("usage of {} unavailable: {err:#}", run.hub.id));
                janus_agents::usage::ledger(&[])
            }
        }
    }

    /// Agent ids to display names, for the usage text. Empty when the run is gone (history).
    pub(crate) fn usage_names(run: &Run) -> janus_agents::usage::Names {
        run.hub.members.iter().map(|m| (m.id.clone(), m.name.clone())).collect()
    }
}
