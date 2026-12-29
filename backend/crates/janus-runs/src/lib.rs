//! `janus-runs`: goal runs, a team's lead pursuing a goal with its collaborators, on a board, to a
//! delivery. Beside the Solos on the session layer, and knowing nothing of them. A run's types and
//! rules are `janus_model::run`; `orchestrator` drives runs, `queue` dispatches them, `crew` takes a chat on as one, `lead` is the
//! lead's session, `board` the board's tools and what it shows, `attempts` a subtask's attempts;
//! what its log comes to for the person is the record view (`janus_view`), which a Solo's log
//! comes to as well.
//!
//! A leaf package: only the service depends on it. The other parts ask goal runs through
//! `janus_ports::GoalRuns`, which `Runs` answers; goal runs ask the view and the project memory
//! through their ports.

pub mod api;
pub mod attempts;
pub mod board;
pub mod config;
pub mod crew;
#[cfg(test)]
mod flow_tests;
pub mod lead;
pub mod orchestrator;
pub mod ports;
pub mod queue;
pub mod serve;
pub mod store;
pub mod testkit;

pub use config::RunsConfig;

use crate::orchestrator::Run;
use crate::queue::DispatchQueue;
use anyhow::Result;
use janus_kernel::Kernel;
use janus_kernel::told::{Happened, Listener};
use janus_library::Library;
use janus_model::record::log::Event;
use janus_model::session::SessionKey;
use janus_model::tools::MemoryAccess;
use janus_model::tools::{Tools, Toolset};
use janus_model::worktrees::WorktreeWrites;
use janus_ports::{FolderWork, HearsFirst, ProjectMemory, RecordViews};
use janus_session::Sessions;
use janus_session::registry::Registry;
use std::sync::{Arc, OnceLock, Weak};

/// Goal runs: the runs in memory and their turns at the slots, over the session layer
/// (`Sessions`) and the library. It holds its own state, and asks what it does not know of the
/// parts beside it through their ports: what a
/// run's log comes to (`RecordViews`) and the project memory (`ProjectMemory`). The other parts ask it
/// through `janus_ports::GoalRuns`.
pub struct Runs {
    /// What every part shares: the database, where Janus lives, the broadcasts, the listeners.
    pub k: Arc<Kernel>,
    /// The session layer: the runs' agent sessions.
    pub sessions: Arc<Sessions>,
    /// The resources, the employees and the projects a run is made from.
    pub library: Arc<Library>,
    /// Goal runs' waits and limits.
    pub cfg: RunsConfig,
    /// The goal runs in memory, and the turns of bringing one back (`registry`).
    pub registry: Registry<Run>,
    /// Goal runs' turns at the slots (`queue`).
    pub queue: DispatchQueue,
    /// One write to worktrees and their repositories at a time, shared with the Loops
    /// (`worktrees`).
    pub worktree_writes: Arc<WorktreeWrites>,
    /// What a run's log comes to: who has it paused, what it used.
    views: Arc<dyn RecordViews>,
    /// What a working session is told of its project's memory.
    memory: Arc<dyn ProjectMemory>,
    /// The chats at work in the person's folders. The Solos are made after goal runs, which they ask
    /// too, so they are given once both are there (`meet_chats`).
    chats: OnceLock<Weak<dyn FolderWork>>,
    /// The chats that dispatched runs and hear their questions first, given like `chats` (`meet_askers`).
    asking: OnceLock<Weak<dyn HearsFirst>>,
    /// One question comes back to the person at a time, and once (`question_returned`).
    returning: std::sync::Mutex<()>,
    /// One pass over the results that wait to be merged at a time (`merge_waiting`), with what the last
    /// one found of those left uncommitted.
    merging: tokio::sync::Mutex<std::collections::HashMap<String, orchestrator::committed_later::Looked>>,
    /// The `Arc` it lives in, for work a status change starts in the background (the next queued
    /// run, a run's driver).
    pub me: Weak<Runs>,
}

impl Runs {
    /// Goal runs over the session layer, none in memory yet: `views` and `memory` answer for the
    /// parts beside them, `worktree_writes` is shared with the Loops.
    pub fn new(
        sessions: Arc<Sessions>,
        library: Arc<Library>,
        cfg: RunsConfig,
        views: Arc<dyn RecordViews>,
        memory: Arc<dyn ProjectMemory>,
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
            chats: OnceLock::new(),
            asking: OnceLock::new(),
            returning: Default::default(),
            merging: Default::default(),
            me: me.clone(),
        })
    }

    /// The chats that may be at work in the person's folders, once they are there.
    pub fn meet_chats(&self, chats: Weak<dyn FolderWork>) {
        let _ = self.chats.set(chats);
    }

    /// The chats that hear the questions of the runs they dispatched, once they are there.
    pub fn meet_askers(&self, asking: Weak<dyn HearsFirst>) {
        let _ = self.asking.set(asking);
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
    pub fn collaboration(&self, run: &Run, events: &[Event]) -> Result<String> {
        Ok(format!(
            "{}{}{}",
            lead::goal_collaboration(run, &self.run_merge_target(run)?),
            lead::conversation_collaboration(run, events),
            self.memory_note(run)
        ))
    }

    /// What a working session of `run` is told of its project's memory; nothing outside a project.
    pub fn memory_note(&self, run: &Run) -> String {
        self.sessions
            .run_project(&run.hub.id)
            .map(|project| self.memory.note(&project, run.hub.lang))
            .unwrap_or_default()
    }
}

/// What goal runs do on what happened: a library item changed or was deleted, so every run in
/// memory stops its server, and the next use starts it as it is now (or not at all).
impl Listener for Runs {
    fn heard(&self, what: Happened<'_>) {
        if let Happened::ItemChanged(id) = what {
            for run in self.all() {
                run.hub.router.stop_item(id);
            }
        }
    }
}

/// The `janus` tools of the session in `seat` of `run`: the board, the lead's or a collaborator's,
/// with the project memory. Only the lead publishes artifacts: what the person says of a page comes
/// back to the one who answers for the goal. Whoever critiques the work only hands in what it found,
/// also when it is the lead's Agent.
// @project-doc docs/domains/20261209-artifacts.md#who_publishes
pub fn tools(run: &Run, seat: &SessionKey) -> Tools {
    let (own, artifacts) = match seat {
        SessionKey::Lead => (Toolset::Lead, true),
        SessionKey::Subtask(id) if run.is_critique(id) => {
            return Tools { own: Some(Toolset::Critic), memory: None, artifacts: false };
        }
        SessionKey::Subtask(_) => (Toolset::Member, false),
    };
    Tools { own: Some(own), memory: Some(MemoryAccess::Write), artifacts }
}
