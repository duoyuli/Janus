//! Goals: a team's lead orchestrating collaborators on a shared board. The lead's session and tools,
//! the board's tools and messages, subtasks' attempts and hand-ins, the lead's report and the
//! dispatch queue goal runs wait in.

pub(crate) mod attempt_session;
pub(crate) mod attempts;
pub(crate) mod board_entries;
pub(crate) mod board_tools;
pub(crate) mod board_views;
pub(crate) mod hand_in;
pub(crate) mod lead;
pub(crate) mod lead_tools;
pub(crate) mod model;
pub(crate) mod queue;
pub(crate) mod report;
pub(crate) mod resume;

use crate::agent::run::orchestrator::Run;
use crate::agent::run::orchestrator::board::{Tools, Toolset};
use crate::agent::session::SessionKey;
use crate::app::App;
use crate::store::db::Event;
use crate::team::memory::MemoryAccess;
use anyhow::Result;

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
