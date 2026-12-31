//! `janus-solos`: the Solos, records of a single session with no board. A chat (`chat`) is the
//! person talking with one digital employee or agent; a project Loop (`loops`) is the project hub
//! waking on a schedule; a consolidation (`memory::consolidation`) is
//! the project's keeper tidying the project memory (`memory`), which goal runs and the steward ask through
//! their port. `solo` is what every Solo shares: its record, its conversation, what it does on an
//! action. Beside goal runs on the session layer, and knowing nothing of them.
//!
//! A leaf package: only the service depends on it. The other parts ask the Solos through
//! `janus_ports::SoloStarts` and the project memory through `janus_ports::ProjectMemory`, which `Solos`
//! and `Memories` answer; the Solos ask goal runs and the record views through their ports.

pub mod api;
pub mod chat;
mod dispatch;
#[cfg(test)]
mod flow_tests;
pub mod loops;
pub mod memory;
pub mod ports;
pub mod solo;
pub mod testkit;
pub mod tools;

use crate::chat::Settling;
use crate::loops::LoopClock;
use crate::memory::Memories;
use crate::memory::consolidation::ConsolidationStarts;
use crate::solo::Solo;
use crate::solo::kind::SoloKinds;
use janus_agents::Agents;
use janus_kernel::Kernel;
use janus_kernel::told::{Happened, Listener};
use janus_library::Library;
use janus_model::worktrees::WorktreeWrites;
use janus_ports::{Conversations, GoalRuns, RecordViews};
use janus_session::Sessions;
use janus_session::registry::Registry;
use std::sync::{Arc, Weak};

/// The Solos: the ones in memory, what each kind does, the Loops' clock, the consolidations'
/// turns and the chats' proposals, over the session layer (`Sessions`), the library and the project
/// memory (`Memories`). It asks what it does not know of the parts beside it through their ports:
/// goal runs (`GoalRuns`) and what a record's log comes to (`RecordViews`). The other parts ask it
/// through `janus_ports::SoloStarts`.
pub struct Solos {
    /// What every part shares: the database, where Janus lives, the broadcasts, the listeners.
    pub k: Arc<Kernel>,
    /// The session layer: the Solos' agent sessions.
    pub sessions: Arc<Sessions>,
    /// The resources, the employees and the projects a Solo is made from.
    pub library: Arc<Library>,
    /// The agents a chat is had with when no digital employee is.
    pub agents: Arc<Agents>,
    /// The project memory: the memory tools and what a consolidation works on.
    pub memories: Arc<Memories>,
    /// The Solos in memory, and the turns of bringing one back (`registry`).
    pub registry: Registry<Solo>,
    /// What each kind of Solo does that only its own module knows (`KindHooks`).
    pub kinds: SoloKinds,
    /// When each project Loop wakes next (`loops`).
    pub loops: LoopClock,
    /// One project consolidation started at a time (`consolidation`).
    pub consolidation_starts: ConsolidationStarts,
    /// One chat proposal acted on at a time (`propose`).
    pub settling: Settling,
    /// The work chats and Loops dispatched (`dispatch`).
    pub(crate) dispatching: crate::dispatch::Dispatching,
    /// One write to worktrees and their repositories at a time, shared with goal runs
    /// (`worktrees`).
    pub worktree_writes: Arc<WorktreeWrites>,
    /// The copies of the person's repositories chats work in (`solo::copy`).
    pub copies: crate::solo::copy::Copies,
    /// Goal runs: the runs a Loop dispatched and the ones a consolidation learns from.
    runs: Arc<dyn GoalRuns>,
    /// What a record's log comes to: who has a record paused, what a run used.
    views: Arc<dyn RecordViews>,
    /// What was said in the work handed out (`status`).
    conversations: Arc<dyn Conversations>,
    /// The `Arc` it lives in, for work a status change starts in the background (a Loop's wake,
    /// a consolidation).
    pub me: Weak<Solos>,
}

impl Solos {
    /// The Solos over the session layer, none in memory yet: `runs`, `views` and `conversations` answer for
    /// the parts beside them, `worktree_writes` is shared with goal runs.
    pub fn new(
        memories: Arc<Memories>,
        agents: Arc<Agents>,
        runs: Arc<dyn GoalRuns>,
        views: Arc<dyn RecordViews>,
        conversations: Arc<dyn Conversations>,
        worktree_writes: Arc<WorktreeWrites>,
    ) -> Arc<Solos> {
        Arc::new_cyclic(|me| Solos {
            k: memories.k.clone(),
            sessions: memories.sessions.clone(),
            library: memories.library.clone(),
            agents,
            memories,
            registry: Default::default(),
            kinds: SoloKinds {
                chats: &crate::chat::ChatHooks,
                loops: &crate::loops::LoopHooks,
                consolidation: &crate::memory::consolidation::ConsolidationHooks,
            },
            loops: Default::default(),
            consolidation_starts: Default::default(),
            settling: Default::default(),
            dispatching: Default::default(),
            worktree_writes,
            copies: Default::default(),
            runs,
            views,
            conversations,
            me: me.clone(),
        })
    }

    /// Every Solo in memory.
    pub fn all(&self) -> Vec<Arc<Solo>> {
        self.registry.all()
    }
}

/// What the Solos do on what happened: the Loops first, then the project memory and its
/// consolidation; a library item changed or was deleted, so every Solo in memory stops its server,
/// and the next use starts it as it is now (or not at all).
impl Listener for Solos {
    fn heard(&self, what: Happened<'_>) {
        if let Some(me) = self.me.upgrade() {
            me.loops_heard(what);
        }
        self.questions_heard(what);
        self.consolidation_heard(what);
        self.work_heard(what);
        if let Happened::ItemChanged(id) = what {
            for solo in self.all() {
                solo.hub.router.stop_item(id);
            }
        }
    }
}
