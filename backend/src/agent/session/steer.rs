//! What reaches an open session from outside: the person's and the lead's messages, and the
//! commands that steer it.

use crate::base::wire::wire_enum;
use serde::Serialize;
use serde_json::Value;

/// What a person can do inside a running attempt's ACP session.
pub enum Steer {
    Message(Msg),
    /// From the lead: joins the running turn where the agent supports steering; otherwise the
    /// turn is stopped and the message goes in right away, instead of waiting for a long turn.
    Redirect(Msg),
    Interrupt,
    TakeOver,
    HandBack,
    Finish,
    /// Close the session's agent if it is idle and nothing in its run needs it (`park`); ignored
    /// in a turn, for the reason given. The next message or wake opens it again.
    Park(Parked),
    /// Switch one of the session's controls.
    Control(SessionControl),
    /// The person's new goal for the lead (`/goal …`): it stops the running turn and is the next
    /// prompt, alone, so the agent takes it as its own `/goal` (`Control::goal`).
    Goal(Msg),
    /// The person takes back their message with this id: still queued, it leaves the queue; the
    /// agent already has it, the running turn stops (`App::retract`).
    Retract(String),
}

/// A control the person switches in an open session: its id, the new value, and how the agent
/// takes it.
pub struct SessionControl {
    pub id: String,
    pub value: Value,
    pub via: ControlVia,
}

wire_enum! {
    /// How an agent switches a control: as an ACP session mode (`session/set_mode`) or as a config
    /// option (`session/set_config_option`).
    pub enum ControlVia {
        Mode = "mode",
        Config = "config",
    }
}

/// A message for a session, from the person or the lead. It is recorded the moment it is sent
/// (`user.message`, delivery "pending"); the session then says how it went in (`message.routed`)
/// and, for one that waited, when it got there (`message.delivered` with its id).
#[derive(Clone)]
pub struct Msg {
    pub id: String,
    pub text: String,
    pub from: Sender,
}

wire_enum! {
    /// Who a message to an agent is from: the person, the lead (its `reply`), or Janus (a notice
    /// or a prompt of its own). It is the message's `actor`, and heads the note it becomes.
    pub enum Sender {
        User = "user",
        Lead = "lead",
        Janus = "janus",
    }
}

/// A message kept for an agent's next session. One about a subtask goes into that subtask's session
/// only, not into whatever else the agent works on first (AT-12).
pub(crate) struct Note {
    pub msg: Msg,
    pub subtask: Option<String>,
}

impl Note {
    pub fn new(msg: Msg, subtask: &str) -> Self {
        Note { msg, subtask: (!subtask.is_empty()).then(|| subtask.to_string()) }
    }

    /// Whether this note goes into a session working on `subtask` (`None`: not on a subtask, the lead).
    pub(crate) fn goes_with(&self, subtask: Option<&str>) -> bool {
        self.subtask.is_none() || self.subtask.as_deref() == subtask
    }
}

/// Who decides what an open session does once a turn ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    /// The agent works on its own: Janus sends the next prompt (or takes the result).
    Agent,
    /// The person took over (or interrupted): the session waits for their message, and its
    /// silence is theirs, not the agent's.
    Person,
    /// The person asked to end with the result so far.
    Finish,
}

/// Why a session was parked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Parked {
    /// It waited idle for `idle_after`.
    Idle,
    /// Every seat was taken and it was the idlest.
    Full,
    /// More than `max_open_chats` chats were open and it was used longest ago.
    Chats,
}
