//! An event before it is written to a record's log: its kind, who did it and what it says. The
//! session layer stamps it with the record's id, the time and the next seq (`App::write`).

use crate::engine::record::Actor;
use crate::engine::record::events::EventKind;
use serde_json::{Value, json};

/// Builder for an event before it is stamped with its seq and time.
// @project-doc docs/interfaces/20261031-events.md#event_shape
pub struct Ev {
    pub(crate) kind: EventKind,
    pub(crate) actor: Actor,
    pub(crate) text: String,
    pub(crate) to: Option<Actor>,
    pub(crate) subtask: Option<String>,
    pub(crate) attempt: Option<i64>,
    pub(crate) data: Option<Value>,
}

pub fn ev(kind: EventKind, actor: Actor, text: impl Into<String>) -> Ev {
    Ev { kind, actor, text: text.into(), to: None, subtask: None, attempt: None, data: None }
}

impl Ev {
    pub(crate) fn to(mut self, to: Actor) -> Ev {
        self.to = Some(to);
        self
    }
    pub(crate) fn subtask(mut self, subtask: &str) -> Ev {
        self.subtask = (!subtask.is_empty()).then(|| subtask.into());
        self
    }
    pub(crate) fn attempt(mut self, n: i64) -> Ev {
        self.attempt = (n > 0).then_some(n);
        self
    }
    pub(crate) fn data(mut self, data: Value) -> Ev {
        self.data = Some(data);
        self
    }
    /// Add the fields of `more` (an object) to the event's data.
    pub(crate) fn also(mut self, more: Value) -> Ev {
        let data = self.data.get_or_insert_with(|| json!({}));
        if let (Some(data), Value::Object(more)) = (data.as_object_mut(), more) {
            data.extend(more);
        }
        self
    }
}
