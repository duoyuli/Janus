//! A message the person sent to a session, as its record follows it from being sent to its
//! delivery (`MsgView`), and the newest one they said in a conversation, as taking it back reads it
//! (`LastSaid`, which the record view answers through `janus_session::SaidSource`).

use crate::dispatch::{HandedBack, Passed};
use crate::record::Actor;
use crate::session::delivery::Delivery;
use janus_base::wire_enum;
use serde::{Deserialize, Serialize};

/// A message sent to a session, followed from being sent to its delivery.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MsgView {
    pub id: String,
    pub text: String,
    pub by: Actor,
    /// The member it is for.
    pub to: String,
    pub subtask: Option<String>,
    pub seq: i64,
    /// Stored paths of the images sent with it.
    pub images: Vec<String>,
    /// How it went in, `pending` until a session took it.
    pub delivery: Delivery,
    pub routed_subtask: Option<String>,
    pub routed_seq: Option<i64>,
    pub delivered_seq: Option<i64>,
    /// The person took it back (`message.retracted`), and whether the agent had read it by then.
    pub retracted: Option<Retraction>,
    /// What the agent did since it read it.
    #[serde(skip)]
    pub work: Work,
    /// What came of work this conversation dispatched, when that is what it tells.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handed: Option<HandedBack>,
    /// From the steward (`data.by`), for the person.
    #[serde(skip)]
    pub of_steward: bool,
    /// What the person left on an artifact's page (`data.by`), worded for the agent.
    #[serde(skip)]
    pub of_page: bool,
    /// What it passed on, by whose each part is; `text` is what the agent reads.
    #[serde(skip)]
    pub passed: Option<Passed>,
    /// From the chat that dispatched this record (`data.by`), not the person.
    #[serde(skip)]
    pub of_chat: bool,
    /// The Loop that dispatched this record and says this, by name (`data.byName`).
    #[serde(skip)]
    pub of_loop: Option<String>,
    /// What Janus tells a collaborator of the work its own builds on.
    #[serde(skip)]
    pub upstream: Option<Upstream>,
}

/// What the agent did since it read a message, until it was given something else after that was taken back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Work {
    /// Nothing that changes files.
    #[default]
    None,
    /// It edited files or ran commands.
    Changed,
    /// Taken back, and the agent is at something else: what it does now is not for this one.
    Over,
}

/// What happened to the result a collaborator's subtask builds on, as Janus tells it (`user.message`'s
/// `data.upstream`). A revised conclusion is in the `result.amended` before it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Upstream {
    pub subtask: String,
    pub change: UpstreamChange,
}

wire_enum! {
    pub enum UpstreamChange {
        /// Its subtask is being worked on again.
        Reworked = "reworked",
        /// The lead revised its conclusion.
        Amended = "amended",
    }
}

impl MsgView {
    /// Its words as the person reads them: of what the steward passed on, only what it says to them.
    pub fn shown(&self) -> &str {
        self.passed.as_ref().map_or(&self.text, |p| &p.text)
    }
}

wire_enum! {
    /// When the person took a message back (`message.retracted`, `data.read`).
    pub enum Retraction {
        /// Before it reached the agent: it never will.
        Unread = "unread",
        /// The agent had it: the person's next message tells it to go by that one instead.
        Read = "read",
    }
}

/// A message of the person's that waits to go in.
#[derive(Clone, Debug)]
pub struct WaitingSaid {
    pub msg: MsgView,
    /// It is the first thing they said in the record that they did not take back.
    pub first: bool,
}

/// The person's newest message to a conversation, taken back or not (no other message of theirs
/// came after it), and what taking it back reads about it.
#[derive(Clone, Debug)]
pub struct LastSaid {
    pub msg: MsgView,
    /// They can take it back now: not taken back already, and not a slash command (which runs as
    /// a turn of its own).
    pub retractable: bool,
    /// It is the first thing they said in the record that they did not take back.
    pub first: bool,
}
