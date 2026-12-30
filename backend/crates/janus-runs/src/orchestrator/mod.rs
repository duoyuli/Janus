//! The control plane. The lead agent decides *what* to do (the plan), the orchestrator decides
//! *when* and *by whom*, coding agents decide *how*. Only the orchestrator changes subtask state,
//! and every change is written to SQLite as an event before anything else happens.
//!
//! This file holds the core of `Runs` (events, waiters, status; `Runs` itself is in the package's
//! root, sessions are `janus_session`); `run_state` holds what it keeps of each run. Each other
//! child module adds one part of `Runs`: `lifecycle` drives runs, `conversation`
//! is the lead's conversation after delivery, `parking` says when a lead's session may close,
//! `edits` keeps the files a turn changed, `prompts` writes what sessions are told and reads their
//! results, `changes` keeps what the work changed, `critique` has it looked at before it is delivered,
//! `in_folder` is a run in the person's folder itself, `merge` brings a worktree's result back, `merged_with_git` finds one the lead or the person brought there,
//! `actions` applies what the person does to a run, `asked_first` lets the chat that dispatched it answer first, `crew` changes its team, and `recovery` resumes runs and recovers them
//! after a restart. The lead's session, the board and the attempts are `lead`, `board` and
//! `attempts` beside it. Chats, Loops and consolidations are Solos, beside runs and not named here; where the two meet is the package `janus-holding`.

use crate::Runs;
use crate::store::{AttemptUpdate, OutputRow};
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
use janus_model::run::event_data::{OutputKind, ReopenReason};
use janus_model::run::ops::GoalFacts;
use janus_model::run::status::SubtaskStatus;
use janus_model::run::subtasks::SubtaskDef;
use janus_model::run::traces::Overlap;
use janus_model::run::tree::{Place, Tree, TreePath};
use janus_model::seats::Asker;
use janus_model::session::status::Parked;
use janus_model::session::status::StatusNote;
use janus_session::acp::client::AcpConn;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::sync::Notify;

pub mod actions;
mod asked_first;
pub mod changes;
pub(crate) mod committed_later;
pub mod conversation;
mod crew;
mod critique;
mod edits;
mod in_folder;
mod issues_page;
mod lifecycle;
pub mod merge;
pub mod merged_with_git;
pub mod recovery;
pub mod run_state;
use merge::DeliveryMerge;
pub mod parking;
pub mod prompts;
mod quota;
#[cfg(test)]
mod tests;

use crate::board::entries::*;
use crate::lead::report::*;
#[cfg(test)]
pub use janus_model::run::merge::delivery_text;

#[cfg(test)]
#[cfg(test)]
use janus_model::tools::Toolset;
use janus_session::action::{RecordAction, Refused, SessionAction};
#[cfg(test)]
use janus_session::mcp::session_token;
use prompts::*;

pub use in_folder::{Direct, Found};
pub use run_state::*;

use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::log::ev;
use janus_model::session::SessionKey;
use janus_session::RecordSnapshot;
use janus_session::converse::*;
use janus_session::{Cancelled, Msg, Sender, Steer};
use janus_session::{Ctx, Holder, Hub, HubState, Member, Own};

/// A file an attempt produced, saved under the run's outputs (`save_output`).
pub struct NewOutput<'a> {
    /// The subtask it belongs to; `None` for one of the whole run (`run_changes`).
    pub subtask: Option<&'a str>,
    pub attempt: i64,
    /// Who writes it: the member whose attempt it is, or `janus`.
    pub actor: Actor,
    pub name: &'a str,
    pub kind: OutputKind,
    pub bytes: &'a [u8],
    pub desc: &'a str,
}

impl Runs {
    /// The status of a run that is not live changes: stored, and told to the global stream.
    pub fn set_stored_status(&self, run_id: &str, status: RecordStatus) -> Result<()> {
        self.k.db.set_run_status(run_id, status)?;
        self.k.tell(Happened::Status { id: run_id, owner: LogOwner::Run, status });
        self.pump();
        Ok(())
    }
}

impl Runs {
    /// The run's usage ledger, from its events (rules live in `usage`). Read-only: a failure to
    /// read the log gives an empty ledger, never an error, so nothing a person or the lead does
    /// depends on usage being available.
    pub fn usage(&self, run: &Run) -> janus_agents::usage::Ledger {
        match self.views.usage_ledger(&run.hub.id, None) {
            Ok(Some(ledger)) => ledger,
            Ok(None) => janus_agents::usage::ledger(&[]),
            Err(err) => {
                janus_base::config::log(format!("usage of {} unavailable: {err:#}", run.hub.id));
                janus_agents::usage::ledger(&[])
            }
        }
    }

    /// Agent ids to display names, for the usage text. Empty when the run is gone (history).
    pub fn usage_names(run: &Run) -> janus_agents::usage::Names {
        run.hub.everyone().iter().map(|m| (m.id.clone(), m.name.clone())).collect()
    }
}
