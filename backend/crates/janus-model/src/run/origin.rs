//! A goal for a team to work on (`NewGoal`) and who asked for it (`Origin`): the person, the
//! `dispatch` of a Loop or of a chat, or the steward. All but the person queue one through
//! `janus_ports::GoalRuns`.

use crate::record::Actor;
use crate::record::status::RunOrigin;
use crate::who::Who;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A goal to put on the queue of a project.
#[derive(Clone, Debug, Default)]
pub struct NewGoal {
    pub project: String,
    /// The team that works on it. Whoever starts it says which: a project's default is an Agent, whose
    /// work is a chat.
    pub who: Who,
    pub goal: String,
    /// Images that go with it: `[{data (base64), name}]`, see `attachments`.
    pub images: Vec<Value>,
    /// Optional display-only token reference, over the service's own.
    pub token_reference: Option<i64>,
    /// Start from the person's uncommitted changes too (`worktrees::carry`).
    pub carry: bool,
    /// The Agents used this once in place of ones out of quota, by the id of the one they replace.
    pub swap: BTreeMap<String, String>,
    pub origin: Origin,
}

/// Who asked for a goal run (`runs.origin` and what goes with it).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Origin {
    /// The person, on a project's home.
    #[default]
    User,
    /// A Loop's `dispatch`: which Loop, its key for what the run is about, where that came from.
    Loop { id: String, key: String, source: Option<String> },
    /// The steward, dispatching what the person asked of it: its key names what it dispatched, its draft
    /// or the follow-up, so that is one run.
    Steward { key: String },
    /// A chat's `dispatch`: which chat, whose digital employee hands work out for the person.
    Chat { id: String },
}

impl Origin {
    /// The kind of origin `runs.origin` stores.
    pub fn kind(&self) -> RunOrigin {
        match self {
            Origin::User => RunOrigin::User,
            Origin::Loop { .. } => RunOrigin::Loop,
            Origin::Steward { .. } => RunOrigin::Steward,
            Origin::Chat { .. } => RunOrigin::Chat,
        }
    }

    /// Who the queue entry is from in the log.
    pub fn actor(&self) -> Actor {
        match self {
            Origin::User => Actor::User,
            Origin::Loop { .. } | Origin::Chat { .. } => Actor::Lead,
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
            Origin::Chat { id } => json!({ "kind": RunOrigin::Chat, "chat": id }),
        }
    }
}
