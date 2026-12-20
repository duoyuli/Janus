//! Goal runs: a team's lead pursuing a goal with its collaborators, on a board, to a delivery. Beside
//! Solos (`engine::solo`) on the session layer, and knowing nothing of them. `model` holds a run's
//! types and rules, `orchestrator` drives runs, `queue` dispatches them, `lead` is the lead's
//! session, `board` the board's tools and what it shows, `attempts` a subtask's attempts; what its
//! log comes to for the person is the record view (`engine::view`), which a Solo's log comes to as
//! well.

pub(crate) mod attempts;
pub(crate) mod board;
pub(crate) mod config;
pub(crate) mod lead;
pub(crate) mod orchestrator;
pub(crate) mod ports;
pub(crate) mod queue;
pub(crate) mod store;

pub use config::RunsConfig;

use crate::app::App;
use crate::team::run::orchestrator::Run;
use anyhow::Result;
use janus_model::record::log::Event;
use janus_model::session::SessionKey;
use janus_model::tools::MemoryAccess;
use janus_model::tools::{Tools, Toolset};

/// How a goal's lead works with Janus: the collaboration part of its system layer, given `events`,
/// the run's log so far (after delivery, in a new session, where the goal stands).
pub(crate) fn collaboration(app: &App, run: &Run, events: &[Event]) -> Result<String> {
    Ok(format!(
        "{}{}{}",
        lead::goal_collaboration(run, &app.run_merge_target(run)?),
        lead::conversation_collaboration(run, events),
        app.memory_section(run, MemoryAccess::Write)
    ))
}

/// The `janus` tools of the session in `seat`: the board, the lead's or a collaborator's, with
/// the team memory and the artifacts.
pub(crate) fn tools(seat: &SessionKey) -> Tools {
    let own = match seat {
        SessionKey::Lead => Toolset::Lead,
        SessionKey::Subtask(_) => Toolset::Member,
    };
    Tools { own: Some(own), memory: Some(MemoryAccess::Write), artifacts: true }
}
