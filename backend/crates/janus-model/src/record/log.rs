//! A record's event log: an event as it is stored (`Event`), and before it is written (`Ev`): its
//! kind, who did it and what it says. The session layer stamps it with the record's id, the time
//! and the next seq (`Sessions::write`).

use crate::record::events::EventKind;
use crate::record::{Actor, LogOwner};
use janus_base::util::now_ms;
use serde::Serialize;
use serde_json::{Value, json};

/// An event of a record's log, as it is stored (`events`) and sent.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    /// The id of the run or Solo whose log it is in; `owner` says which.
    pub record_id: String,
    pub owner: LogOwner,
    pub seq: i64,
    pub ts: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub actor: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtask: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt: Option<i64>,
    /// One line for a person to read. Code decides by `kind` and `data`, never by this.
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl Event {
    /// What happened; `Unknown` for a kind an earlier Janus wrote and this one no longer does.
    pub fn kind(&self) -> EventKind {
        EventKind::parse(&self.kind).unwrap_or(EventKind::Unknown)
    }

    /// Who did it (`actor`).
    pub fn actor(&self) -> Actor {
        Actor::of(&self.actor)
    }

    /// Whom it was for (`to`), if anyone.
    pub fn to(&self) -> Option<Actor> {
        self.to.as_deref().map(Actor::of)
    }

    /// An agent published an Artifact: part of the work. The page Janus publishes of what a delivery
    /// leaves unresolved is not, so it is neither critiqued nor listed as a result.
    // @project-doc docs/domains/20261209-artifacts.md#issues_page
    pub fn published_work(&self) -> bool {
        self.kind() == EventKind::ArtifactPublished && self.actor() != Actor::Janus
    }

    /// Part of the lead's own session: the lead's step, or what reached it, outside any subtask.
    pub fn in_lead_session(&self) -> bool {
        self.subtask.is_none() && (self.actor() == Actor::Lead || self.to() == Some(Actor::Lead))
    }
}

/// Builder for an event before it is stamped with its seq and time.
// @project-doc docs/interfaces/20261031-events.md#event_shape
pub struct Ev {
    pub kind: EventKind,
    pub actor: Actor,
    pub text: String,
    pub to: Option<Actor>,
    pub subtask: Option<String>,
    pub attempt: Option<i64>,
    pub data: Option<Value>,
}

pub fn ev(kind: EventKind, actor: Actor, text: impl Into<String>) -> Ev {
    Ev { kind, actor, text: text.into(), to: None, subtask: None, attempt: None, data: None }
}

impl Ev {
    pub fn to(mut self, to: Actor) -> Ev {
        self.to = Some(to);
        self
    }
    pub fn subtask(mut self, subtask: &str) -> Ev {
        self.subtask = (!subtask.is_empty()).then(|| subtask.into());
        self
    }
    pub fn attempt(mut self, n: i64) -> Ev {
        self.attempt = (n > 0).then_some(n);
        self
    }
    pub fn data(mut self, data: Value) -> Ev {
        self.data = Some(data);
        self
    }
    /// Add the fields of `more` (an object) to the event's data.
    pub fn also(mut self, more: Value) -> Ev {
        let data = self.data.get_or_insert_with(|| json!({}));
        if let (Some(data), Value::Object(more)) = (data.as_object_mut(), more) {
            data.extend(more);
        }
        self
    }
}

impl Ev {
    /// The event for the log of `id`, whose `owner` it is, stamped now; the database gives it its
    /// seq when it is stored.
    pub fn into_event(self, id: &str, owner: LogOwner) -> Event {
        Event {
            record_id: id.into(),
            owner,
            seq: 0,
            ts: now_ms(),
            kind: self.kind.as_str().into(),
            actor: self.actor.to_string(),
            to: self.to.map(|to| to.to_string()),
            subtask: self.subtask,
            attempt: self.attempt,
            text: self.text,
            data: self.data,
        }
    }

    /// The event happens in a session of `subtask` (none for the lead's) and its `attempt`, if it
    /// has them.
    pub fn scope(mut self, subtask: Option<&str>, attempt: Option<i64>) -> Ev {
        self.subtask = subtask.filter(|t| !t.is_empty()).map(str::to_owned);
        self.attempt = attempt.filter(|n| *n > 0);
        self
    }

    /// The event happens in the session in `seat`: a collaborator's is its subtask's, the lead's
    /// belongs to no subtask.
    pub fn in_session(self, seat: &crate::session::SessionKey) -> Ev {
        match seat {
            crate::session::SessionKey::Lead => self,
            crate::session::SessionKey::Subtask(id) => self.subtask(id),
        }
    }
}
