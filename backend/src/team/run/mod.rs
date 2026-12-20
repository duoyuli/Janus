//! Goal runs: a team's lead pursuing a goal with its collaborators, on a board, to a delivery. Beside
//! Solos (`engine::solo`) on the session layer, and knowing nothing of them. `model` holds a run's
//! types and rules, `orchestrator` drives runs, `queue` dispatches them, `lead` is the lead's
//! session, `board` the board's tools and what it shows, `attempts` a subtask's attempts; what its
//! log comes to for the person is the record view (`janus_view`), which a Solo's log comes to as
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

use crate::team::run::orchestrator::Run;
use crate::team::run::queue::DispatchQueue;
use anyhow::Result;
use janus_kernel::Kernel;
use janus_library::Library;
use janus_model::record::log::Event;
use janus_model::session::SessionKey;
use janus_model::tools::MemoryAccess;
use janus_model::tools::{Tools, Toolset};
use janus_model::worktrees::WorktreeWrites;
use janus_ports::{RecordViews, TeamMemory};
use janus_session::Sessions;
use janus_session::registry::Registry;
use std::sync::{Arc, Weak};

/// Goal runs: the runs in memory and their turns at the slots, over the session layer
/// (`Sessions`) and the library. It holds its own state, and asks what it does not know of the
/// parts beside it through their ports (docs/decisions/20261219-ports_between_packages.md): what a
/// run's log comes to (`RecordViews`) and the team memory (`TeamMemory`). The other parts ask it
/// through `janus_ports::GoalRuns`.
pub struct Runs {
    /// What every part shares: the database, where Janus lives, the broadcasts, the listeners.
    pub k: Arc<Kernel>,
    /// The session layer: the runs' agent sessions.
    pub sessions: Arc<Sessions>,
    /// The resources, the employees and the teams a run is made from.
    pub library: Arc<Library>,
    /// Goal runs' waits and limits.
    pub cfg: RunsConfig,
    /// The goal runs in memory, and the turns of bringing one back (`registry`).
    pub(crate) registry: Registry<Run>,
    /// Goal runs' turns at the slots (`queue`).
    pub(crate) queue: DispatchQueue,
    /// One write to worktrees and their repositories at a time, shared with the Loops
    /// (`worktrees`).
    pub(crate) worktree_writes: Arc<WorktreeWrites>,
    /// What a run's log comes to: who has it paused, what it used.
    views: Arc<dyn RecordViews>,
    /// What a working session is told of its team's memory.
    memory: Arc<dyn TeamMemory>,
    /// The `Arc` it lives in, for work a status change starts in the background (the next queued
    /// run, a run's driver).
    pub(crate) me: Weak<Runs>,
}

impl Runs {
    /// Goal runs over the session layer, none in memory yet: `views` and `memory` answer for the
    /// parts beside them, `worktree_writes` is shared with the Loops.
    pub fn new(
        sessions: Arc<Sessions>,
        library: Arc<Library>,
        cfg: RunsConfig,
        views: Arc<dyn RecordViews>,
        memory: Arc<dyn TeamMemory>,
        worktree_writes: Arc<WorktreeWrites>,
    ) -> Arc<Runs> {
        Arc::new_cyclic(|me| Runs {
            k: sessions.k.clone(),
            sessions,
            library,
            cfg,
            registry: Default::default(),
            queue: Default::default(),
            worktree_writes,
            views,
            memory,
            me: me.clone(),
        })
    }

    /// Goal run `id`, while it is in memory.
    pub fn run(&self, id: &str) -> Option<Arc<Run>> {
        self.registry.get(id)
    }

    /// Every goal run in memory.
    pub fn all(&self) -> Vec<Arc<Run>> {
        self.registry.all()
    }

    /// How a goal's lead works with Janus: the collaboration part of its system layer, given
    /// `events`, the run's log so far (after delivery, in a new session, where the goal stands).
    pub(crate) fn collaboration(&self, run: &Run, events: &[Event]) -> Result<String> {
        Ok(format!(
            "{}{}{}",
            lead::goal_collaboration(run, &self.run_merge_target(run)?),
            lead::conversation_collaboration(run, events),
            self.memory_note(run)
        ))
    }

    /// What a working session of `run` is told of its team's memory; nothing outside a team.
    pub(crate) fn memory_note(&self, run: &Run) -> String {
        self.sessions.run_team(&run.hub.id).map(|team| self.memory.note(&team, run.hub.lang)).unwrap_or_default()
    }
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
