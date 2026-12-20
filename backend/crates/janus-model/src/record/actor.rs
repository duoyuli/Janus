//! Who did something in a record's log, and whom it was for (`events.actor`, `events.to`): the
//! person, Janus, the steward, the lead, or a member by its id. Stored as one string; a member's
//! id is never one of the others' words (`Actor::RESERVED`, kept out by `Sessions::members_for`). An event reads them as `Event::actor`
//! and `Event::to`.

// @project-doc docs/interfaces/20261031-events.md#event_shape
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Actor {
    /// The person.
    User,
    /// Janus itself: the orchestrator, a Loop's clock, a restart.
    Janus,
    /// The person's steward (`run.queued` of a run it dispatched).
    Steward,
    /// The lead of a run, or the one member of a Solo.
    Lead,
    /// A collaborator (or, for an artifact or a memory, the session) by its id.
    Member(String),
}

impl Actor {
    /// The words that are not a member's id.
    pub const RESERVED: [&'static str; 4] = ["user", "janus", "steward", "lead"];

    /// What a stored `actor` or `to` names; a member id when it is none of `RESERVED`.
    pub fn of(s: &str) -> Actor {
        match s {
            "user" => Actor::User,
            "janus" => Actor::Janus,
            "steward" => Actor::Steward,
            "lead" => Actor::Lead,
            member => Actor::Member(member.to_string()),
        }
    }

    /// The string it is stored and sent as.
    pub fn as_str(&self) -> &str {
        match self {
            Actor::User => "user",
            Actor::Janus => "janus",
            Actor::Steward => "steward",
            Actor::Lead => "lead",
            Actor::Member(id) => id,
        }
    }

    /// The member of the run it is (the lead's id is `lead`); `None` for the person, Janus and
    /// the steward.
    pub fn member(&self) -> Option<&str> {
        match self {
            Actor::Lead | Actor::Member(_) => Some(self.as_str()),
            Actor::User | Actor::Janus | Actor::Steward => None,
        }
    }
}

/// Who a field of an event's data names (`acceptedBy`, `from`), when it names anyone.
pub fn named(v: &serde_json::Value) -> Option<Actor> {
    v.as_str().map(Actor::of)
}

impl std::fmt::Display for Actor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl serde::Serialize for Actor {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for Actor {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Actor, D::Error> {
        Ok(Actor::of(&String::deserialize(d)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each word reads back as what wrote it; anything else is a member.
    #[test]
    fn an_actor_reads_back_as_written() {
        for a in [Actor::User, Actor::Janus, Actor::Steward, Actor::Lead, Actor::Member("qiu".into())] {
            assert_eq!(Actor::of(a.as_str()), a);
            assert_eq!(serde_json::from_value::<Actor>(serde_json::to_value(&a).unwrap()).unwrap(), a);
        }
        assert!(Actor::RESERVED.iter().all(|w| !matches!(Actor::of(w), Actor::Member(_))));
        assert_eq!(Actor::Lead.member(), Some("lead"));
        assert_eq!(Actor::User.member(), None);
    }
}
