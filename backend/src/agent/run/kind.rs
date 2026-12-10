//! What each kind of run gives the run machinery. The machinery (`orchestrator`) opens sessions,
//! runs turns and records events the same way for every kind; where a goal, a chat, a Loop or a
//! consolidation differs it asks the run's `RunSpec`, which the kind implements in its own module
//! (`team::goal`, `chat`, `team::loops`, `team::memory::consolidation`). `RunKind::spec` in
//! `app/kinds.rs` says which one a run of each kind has.
//!
//! A kind starts its runs itself, with the members, working directory and first prompt it chooses;
//! the facts every part of Janus reads about a kind without a run at hand (its folder, whether it
//! delivers, whether it has one session, whether it can be continued) are rules of `RunKind`.

use crate::agent::run::orchestrator::board::Caller;
use crate::agent::run::orchestrator::{Member, Run, SessionKey};
use crate::app::App;
use crate::base::lang::Lang;
use crate::store::db::Event;
use anyhow::Result;

/// What a kind of run puts into the parts of a run that are the same for every kind.
pub(crate) trait RunSpec: Sync {
    /// How the run's main session works with Janus: the collaboration part of its system layer,
    /// given `events`, the run's event log so far. Empty when the kind tells it nothing.
    fn collaboration(&self, app: &App, run: &Run, events: &[Event]) -> Result<String>;

    /// What was said so far, for a main session that opens anew without the old one: the history
    /// part of its system layer. Nothing by default.
    fn history(&self, _events: &[Event], _lang: Lang) -> String {
        String::new()
    }

    /// Which `janus` tools the session at `seat` has, for a run with `members`.
    fn caller(&self, seat: &SessionKey, members: &[Member]) -> Caller;

    /// A turn of the main session starts.
    fn main_turn_started(&self, _app: &App, _run: &Run) {}

    /// The main session waits for the person's next message.
    fn waits_for_message(&self, _app: &App, _run: &Run) {}

    /// The main session ended on `error` (it could not open, or its agent exited).
    fn session_failed(&self, _app: &App, _run: &Run, _error: &str) {}
}
