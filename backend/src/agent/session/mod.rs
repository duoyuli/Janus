//! The session layer: one agent's ACP session, for whoever holds it (a goal run's lead or one of
//! its collaborators, a chat, a Loop, a consolidation). It starts the agent, opens or reloads the
//! session, runs its turns and records what happens in its holder's log. It knows nothing of runs
//! or boards: what only a holder knows it is given.

pub(crate) mod ask;
pub(crate) mod events;
pub(crate) mod holder;
pub(crate) mod hub;
pub(crate) mod log;
pub(crate) mod state;
pub(crate) mod status;
pub(crate) mod steer;

pub(crate) use ask::{Ask, Awaited, Decision, Owner, Pending};
pub use ask::{InputAction, SessionKey};
pub use holder::Cancelled;
pub(crate) use holder::{Holder, Own};
pub(crate) use hub::Hub;
pub(crate) use log::{Ev, Log, ev};
pub(crate) use state::{HubState, OpenSession};
pub use steer::{ControlVia, Msg, Sender, SessionControl, Steer};
pub(crate) use steer::{Hold, Note, Parked};
