//! Who asked for a goal run: the person, a Loop's `dispatch` or the steward. Loops and the steward
//! give it when they queue a goal (`janus_ports::GoalRuns`).

use crate::record::Actor;
use crate::record::status::RunOrigin;
use serde_json::{Value, json};

/// Who asked for a goal run (`runs.origin` and what goes with it).
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// The person, on a team's home.
    User,
    /// A Loop's `dispatch`: which Loop, its key for what the run is about, where that came from.
    Loop { id: String, key: String, source: Option<String> },
    /// The steward, dispatching what the person asked of it: its key names the person's message,
    /// so one message is one run a team.
    Steward { key: String },
}

impl Origin {
    /// The kind of origin `runs.origin` stores.
    pub fn kind(&self) -> RunOrigin {
        match self {
            Origin::User => RunOrigin::User,
            Origin::Loop { .. } => RunOrigin::Loop,
            Origin::Steward { .. } => RunOrigin::Steward,
        }
    }

    /// Who the queue entry is from in the log.
    pub fn actor(&self) -> Actor {
        match self {
            Origin::User => Actor::User,
            Origin::Loop { .. } => Actor::Lead,
            Origin::Steward { .. } => Actor::Steward,
        }
    }

    /// The origin as `run.queued` records it.
    pub fn view(&self) -> Value {
        match self {
            Origin::User => json!({ "kind": RunOrigin::User }),
            Origin::Loop { id, key, source } => {
                json!({ "kind": RunOrigin::Loop, "loop": id, "key": key, "sourceUrl": source })
            }
            Origin::Steward { key } => json!({ "kind": RunOrigin::Steward, "key": key }),
        }
    }
}
