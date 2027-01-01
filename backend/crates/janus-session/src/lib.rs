//! The session layer: one agent's ACP session, for whoever holds it (a goal run's lead or one of
//! its collaborators, a chat, a Loop, a consolidation). It starts the agent, opens or reloads the
//! session, runs its turns and records what happens in its holder's log. It knows nothing of runs
//! or boards: what only a holder knows it is given (`Holder`, `converse::Conversant`), and what a
//! part above knows it asks through `above` (「关于你」, what the person said last).
//!
//! The package also holds what the session layer stands on and what stands only on it: the Agent
//! Client Protocol (`acp`) and how an agent process starts (`launch`), an Agent's checks (`checks`)
//! and sign-in (`login`), and what the person does to a record's sessions (`action`). The service
//! holds one `Sessions`, which keeps this part's state.

mod about_you;
mod above;
pub mod acp;
pub mod action;
pub mod api;
pub mod artifact_tool;
mod ask;
mod ask_user;
pub mod background;
pub mod calls;
mod checks;
pub mod compaction;
mod computer_use;
pub mod config;
pub mod converse;
pub mod crew;
mod ctx;
pub mod delete;
mod edits;
pub mod ends;
pub mod first_asked;
pub mod history;
mod holder;
pub mod hub;
pub mod label;
mod launch;
pub mod live;
mod log;
mod login;
pub mod mcp;
mod member;
pub mod messages;
mod now;
pub mod open;
mod plan_mode;
pub mod quota;
mod recover;
pub mod registry;
pub mod reopen;
pub mod requests;
mod rewind;
pub mod router;
pub mod serve;
mod snapshot;
pub mod state;
mod status_move;
mod steer;
mod steering;
pub mod subagents;
pub mod testkit;
mod tokens;
pub mod turn;
mod waiting;
pub mod watch;

pub use above::{AboutYouSource, SaidSource};
pub use ask::InputAction;
pub use ask::{Ask, Awaited, Decision, Owner, Pending};
pub use config::SessionsConfig;
pub use ctx::{Ctx, PromptSession};
pub use delete::Deleted;
pub use holder::Cancelled;
pub use holder::{Before, Holder, Own};
pub use hub::Hub;
pub use log::{Log, status_ev};
pub use member::Member;
pub use snapshot::{DirectSnap, LeadPicks, ProjectOf, RecordSnapshot, TeamOf, WorktreeSnap, project_of, row_title};
pub use state::{HubState, OpenSession};
pub use steer::{Control, Hold, Note, SendTo};
pub use steer::{ControlVia, Msg, Sender, SessionControl, Steer};
pub use turn::STEER_TIMEOUT;
pub use waiting::{OnWaiting, Waiting};
pub use watch::{LOOP_REPEAT, Watch};

use janus_agents::Agents;
use janus_kernel::Kernel;
use janus_library::Library;
use janus_library::artifacts::comments::Desk;
use std::sync::Arc;

/// The session layer as the service holds it: the kernel, the agents and the library it stands
/// on, its waits and limits, the places for agent processes, and the ports it asks the parts above
/// through.
pub struct Sessions {
    pub k: Arc<Kernel>,
    pub agents: Arc<Agents>,
    pub library: Arc<Library>,
    /// The waits and limits of agent sessions.
    pub cfg: SessionsConfig,
    /// The places for agent processes (`seats`): every ACP session holds one while it is open.
    pub seats: Arc<janus_model::seats::Seats>,
    /// The working directories' files the composer's `@` menu searched lately.
    pub files: acp::mentions::FileIndex,
    /// Configuration checks running now, see `start_check`.
    pub checks: checks::CheckState,
    /// What the person and the agents say on the pages of the artifacts.
    pub comments: Arc<Desk>,
    /// The agents its sessions' agents hand work to by themselves.
    pub subagents: subagents::Subagents,
    /// 「关于你」, from the steward's wiki.
    about_you: Arc<dyn AboutYouSource>,
    /// Held while a record's members change (`changing_members`).
    changing_members: std::sync::Mutex<()>,
    /// One request goes back to the person at a time, and once (`return_first`).
    returning: std::sync::Mutex<()>,
    /// What the person said last in a conversation, from the record view.
    said: Arc<dyn SaidSource>,
}

impl Sessions {
    /// The session layer over `k`, `agents` and `library`, asking `about_you` and `said`; no
    /// session open.
    pub fn new(
        k: Arc<Kernel>,
        agents: Arc<Agents>,
        library: Arc<Library>,
        cfg: SessionsConfig,
        about_you: Arc<dyn AboutYouSource>,
        said: Arc<dyn SaidSource>,
    ) -> Arc<Sessions> {
        let seats = janus_model::seats::Seats::new(cfg.max_agent_sessions);
        Arc::new(Sessions {
            k,
            agents,
            library,
            cfg,
            seats,
            files: Default::default(),
            checks: Default::default(),
            changing_members: Default::default(),
            returning: Default::default(),
            comments: Default::default(),
            subagents: Default::default(),
            about_you,
            said,
        })
    }
}
