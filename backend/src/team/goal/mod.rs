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

use crate::agent::run::kind::RunSpec;
use crate::agent::run::orchestrator::board::{Tools, Toolset};
use crate::agent::run::orchestrator::{Member, Run};
use crate::agent::session::SessionKey;
use crate::app::App;
use crate::store::db::Event;
use crate::team::memory::MemoryAccess;
use anyhow::Result;

/// A goal in the run machinery: the lead's collaboration text (and, after delivery in a new
/// session, where the goal stands) and the board's tools for the lead and its collaborators.
pub(crate) struct GoalRun;

impl RunSpec for GoalRun {
    fn collaboration(&self, app: &App, run: &Run, events: &[Event]) -> Result<String> {
        Ok(format!(
            "{}{}{}",
            lead::goal_collaboration(run, &app.run_merge_target(run)?),
            lead::conversation_collaboration(run, events),
            app.memory_section(run, MemoryAccess::Write)
        ))
    }

    /// The board, the lead's or a collaborator's, with the team memory and the artifacts.
    fn tools(&self, seat: &SessionKey, _members: &[Member]) -> Tools {
        let own = match seat {
            SessionKey::Lead => Toolset::Lead,
            SessionKey::Subtask(_) => Toolset::Member,
        };
        Tools { own: Some(own), memory: Some(MemoryAccess::Write), artifacts: true }
    }
}
