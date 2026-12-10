//! What each kind of run puts into its sessions. The machinery (`orchestrator`) opens sessions,
//! runs turns and records events the same way for every kind; what a goal, a chat, a Loop or a
//! consolidation tells its sessions and which `janus` tools they have comes from the run's
//! `RunSpec`, which each kind implements in its own module (`team::goal`, `chat`, `team::loops`,
//! `team::memory::consolidation`). `RunKind::spec` in `app/kinds.rs` says which one a run has.
//!
//! The rest of what differs is not here. A kind starts its runs itself, with the members, working
//! directory and first prompt it chooses. The facts read without a run at hand (its folder, whether
//! it delivers, whether it has one session, whether it can be continued) are rules of `RunKind`.
//! What only one kind does at a point of the machinery (a goal's lead watched for stalls, open
//! chats trimmed, a Loop's wake failing with its session) is called there by name, and the goal's
//! board (its subtasks, the lead's view of the board and what wakes it) is still the machinery's.

use crate::agent::run::orchestrator::board::Tools;
use crate::agent::run::orchestrator::{Member, Run};
use crate::agent::session::SessionKey;
use crate::app::App;
use crate::base::lang::Lang;
use crate::store::db::Event;
use anyhow::Result;

/// What a kind of run puts into its sessions.
pub(crate) trait RunSpec: Sync {
    /// How the run's main session works with Janus: the collaboration part of its system layer,
    /// given `events`, the run's event log so far. Empty when the kind tells it nothing.
    fn collaboration(&self, app: &App, run: &Run, events: &[Event]) -> Result<String>;

    /// What was said so far, for a main session that opens anew without the old one: the history
    /// part of its system layer. Nothing by default.
    fn history(&self, _events: &[Event], _lang: Lang) -> String {
        String::new()
    }

    /// The `janus` tools of the session at `seat`, in a run with `members`.
    fn tools(&self, seat: &SessionKey, members: &[Member]) -> Tools;
}
