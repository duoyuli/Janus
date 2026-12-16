//! The session layer: one agent's ACP session, for whoever holds it (a goal run's lead or one of
//! its collaborators, a chat, a Loop, a consolidation). It starts the agent, opens or reloads the
//! session, runs its turns and records what happens in its holder's log. It knows nothing of runs
//! or boards: what only a holder knows it is given.

pub(crate) mod ask;
pub(crate) mod calls;
pub(crate) mod converse;
pub(crate) mod ctx;
pub(crate) mod delete;
pub(crate) mod delivery;
pub(crate) mod goal_settle;
pub(crate) mod history;
pub(crate) mod holder;
pub(crate) mod hub;
pub(crate) mod live;
pub(crate) mod log;
pub(crate) mod mcp;
pub(crate) mod member;
pub(crate) mod messages;
pub(crate) mod open;
pub(crate) mod records;
pub(crate) mod registry;
pub(crate) mod requests;
pub(crate) mod router;
pub(crate) mod snapshot;
pub(crate) mod state;
pub(crate) mod status;
pub(crate) mod status_move;
pub(crate) mod steer;
pub(crate) mod steering;
pub(crate) mod turn;
pub(crate) mod watch;

pub(crate) use ask::{Ask, Decision, Owner, Pending};
pub use ask::{InputAction, SessionKey, Withdrawal};
pub(crate) use ctx::{Ctx, PromptSession};
pub use delete::Deleted;
pub use holder::Cancelled;
pub(crate) use holder::{Holder, Own};
pub(crate) use hub::Hub;
pub(crate) use log::{Log, status_ev};
pub use member::Member;
pub use snapshot::RecordSnapshot;
pub(crate) use state::{HubState, OpenSession};
pub(crate) use steer::{Control, Hold, Note, Parked, SendTo};
pub use steer::{ControlVia, Msg, Sender, SessionControl, Steer};
pub use turn::STEER_TIMEOUT;
pub(crate) use watch::{LOOP_REPEAT, Watch};
