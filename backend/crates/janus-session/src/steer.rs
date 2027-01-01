//! What reaches an open session from outside: the person's and the lead's messages, and the
//! commands that steer it.

use super::Owner;
use super::holder::Holder;
use super::waiting::Waiting;
use janus_base::lang::Lang;
use janus_base::wire_enum;
use janus_model::dispatch::Stopper;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Ev, ev};
use janus_model::session::status::Parked;
use serde_json::{Value, json};
use tokio::sync::mpsc;

/// What a person can do inside a running attempt's ACP session.
pub enum Steer {
    Message(Msg),
    /// From the lead: joins the running turn where the agent supports steering; otherwise the
    /// turn is stopped and the message goes in right away, instead of waiting for a long turn.
    Redirect(Msg),
    /// Stop the running turn: whoever does, when it is not the person there.
    Interrupt(Option<Stopper>),
    TakeOver,
    HandBack,
    Finish,
    /// Close the session's agent if it is idle and nothing in its run needs it (`park`); ignored
    /// in a turn, for the reason given. The next message or wake opens it again.
    Park(Parked),
    /// Stop one of the commands its agent runs in the background, by the id it is on record with.
    StopBackground(String),
    /// Switch one of the session's controls.
    Control(SessionControl),
    /// The person's new goal for the lead (`/goal …`): it stops the running turn and is the next
    /// prompt, alone, so the agent takes it as its own `/goal` (`Control::goal`).
    Goal(Msg),
    /// The person takes back their message with this id: still queued, it leaves the queue; the
    /// agent already has it, the running turn stops (`Sessions::retract`).
    Retract(String),
    /// The person takes a message that waits out of the queue, or sends it now.
    Waiting(Waiting),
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
#[derive(Clone, Debug)]
pub struct Msg {
    pub id: String,
    pub text: String,
    pub from: Sender,
}

wire_enum! {
    /// Who a message to an agent is from: the person, the lead (its `send`), or Janus (a notice
    /// or a prompt of its own, or what came of work the session dispatched). It is the message's `actor`, and heads the note it becomes.
    pub enum Sender {
        User = "user",
        Lead = "lead",
        Janus = "janus",
        /// Work the session dispatched, come back (`HandedBack`): told by Janus once its turn is over.
        Dispatched = "dispatched",
        /// The chat or Loop that dispatched this one (`Sessions::post_from_dispatcher`), told by Janus in its
        /// name.
        Dispatcher = "dispatcher",
    }
}

impl Sender {
    /// The message's `actor`.
    pub fn actor(self) -> janus_model::record::Actor {
        use janus_model::record::Actor;
        match self {
            Sender::User => Actor::User,
            Sender::Lead => Actor::Lead,
            Sender::Janus | Sender::Dispatched | Sender::Dispatcher => Actor::Janus,
        }
    }
}

/// A message kept for an agent's next session. One about a subtask goes into that subtask's session
/// only, not into whatever else the agent works on first (AT-12).
pub struct Note {
    pub msg: Msg,
    pub subtask: Option<String>,
    /// A session starting has read it, to begin with it (`Sessions::peek_notes`).
    pub peeked: bool,
}

impl Note {
    pub fn new(msg: Msg, subtask: &str) -> Self {
        Note { msg, subtask: (!subtask.is_empty()).then(|| subtask.to_string()), peeked: false }
    }

    /// Whether this note goes into a session working on `subtask` (`None`: not on a subtask, the lead).
    pub fn goes_with(&self, subtask: Option<&str>) -> bool {
        self.subtask.is_none() || self.subtask.as_deref() == subtask
    }

    /// Whether this note is about `subtask`.
    pub fn about(&self, subtask: &str) -> bool {
        self.subtask.as_deref() == Some(subtask)
    }
}

/// Which of a holder's sessions something is sent to (`Sessions::send_steer`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendTo<'a> {
    /// The member's newest open session: the lead's or a Solo's main session, or a
    /// collaborator's outside any subtask. A message for it with none open waits for its next.
    Member(&'a str),
    /// The session holding `subtask`. A message for it with none open waits for the next session
    /// of `member`, the agent it was sent to, when one was named.
    Subtask { subtask: &'a str, member: Option<&'a str> },
}

impl SendTo<'_> {
    /// The main session: a goal's lead's, or a Solo's.
    pub const LEAD: SendTo<'static> = SendTo::Member("lead");

    /// The agent a message waiting for its next session is kept for, if any.
    pub fn member(&self) -> Option<&str> {
        match *self {
            SendTo::Member(member) => Some(member),
            SendTo::Subtask { member, .. } => member,
        }
    }

    /// The subtask it is sent within, if any.
    pub fn subtask(&self) -> Option<&str> {
        match *self {
            SendTo::Member(_) => None,
            SendTo::Subtask { subtask, .. } => Some(subtask),
        }
    }
}

/// Who decides what an open session does once a turn ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The agent works on its own: Janus sends the next prompt (or takes the result).
    Agent,
    /// The person took over (or interrupted): the session waits for their message, and its
    /// silence is theirs, not the agent's.
    Person,
    /// The person asked to end with the result so far.
    Finish,
}

impl crate::Sessions {
    /// The record of a main session closing for `why`.
    pub fn parked_ev(&self, why: Parked) -> Ev {
        let n = match why {
            Parked::Idle => self.cfg.idle_after.as_secs().div_ceil(60),
            Parked::Full => self.seats.cap() as u64,
            Parked::Chats => self.cfg.max_open_chats as u64,
            Parked::Project | Parked::Crew | Parked::Settings => 0,
        };
        ev(EventKind::SessionParked, Actor::Janus, why.text(Lang::Zh, n))
            .to(Actor::Lead)
            .data(json!({ "reason": why.as_str(), "n": n }))
    }
}

/// The person's side of an open session: their commands, who holds it, and the messages that
/// wait for the turn to end. Changing who holds it also tells the watchdog, so the two never
/// disagree.
pub struct Control {
    pub rx: mpsc::UnboundedReceiver<Steer>,
    /// The agent takes messages into a running turn (`_session/steering`).
    pub steering: bool,
    pub hold: Hold,
    /// Janus cancelled the running turn itself, so the `cancelled` it ends with is expected.
    /// Cleared when the turn returns.
    pub interrupted: bool,
    pub queued: Vec<Msg>,
    /// What the person wrote in a turn they hold (took over, or stopped and took over): their word
    /// for the next turn, which goes in once this one ends (`wait_for_person`), not with the
    /// hand-back as the rest of the queue does.
    pub word: Vec<Msg>,
    /// The words that hand the session back to the agent, waiting for the slash commands queued
    /// ahead of them to run first (`wait_for_person`): they go in with the messages after them.
    pub resume: Option<String>,
    /// A new goal that stopped the running turn: the next prompt, on its own and before the
    /// messages queued (a command joined to other words is not one).
    pub goal: Option<Msg>,
    /// The person took back what the running turn works on: nothing more goes into it, and once it returns
    /// the agent is to forget it (`Sessions::forget_taken_back`).
    pub taken_back: bool,
    /// What the person's next message begins with, as the agent still has the one they took back: one sent
    /// before that was on record does not say it yet (`Control::owed_in`).
    pub(crate) owed: Option<String>,
    /// The waiting message that was given those words, by its id, and the words: they are owed again once it is
    /// taken out of the queue.
    pub(crate) owed_by: Option<(String, String)>,
    /// What a message sent meanwhile says of one the agent forgot since.
    pub(crate) unsaid: Option<crate::rewind::Unsaid>,
    pub owner: Owner,
}

impl Control {
    pub fn new(rx: mpsc::UnboundedReceiver<Steer>, steering: bool, owner: Owner) -> Control {
        Control {
            rx,
            steering,
            hold: Hold::Agent,
            interrupted: false,
            queued: vec![],
            word: vec![],
            resume: None,
            goal: None,
            taken_back: false,
            owed: None,
            owed_by: None,
            unsaid: None,
            owner,
        }
    }

    /// Something waits for the turn to end: a queued message, or the words handing the session back.
    pub fn has_queued(&self) -> bool {
        !self.queued.is_empty() || self.resume.is_some()
    }

    /// `m` with what the person's next message has to say first (`owed`).
    pub(crate) fn owed_in(&mut self, mut m: Msg) -> Msg {
        self.say_owed(&mut m);
        m
    }

    fn say_owed(&mut self, m: &mut Msg) {
        if m.from == Sender::User
            && !janus_base::text::is_command(&m.text)
            && let Some(owed) = self.owed.take()
        {
            if !m.text.starts_with(&owed) {
                m.text.insert_str(0, &owed);
            }
            self.owed_by = Some((m.id.clone(), owed));
        }
    }

    /// The message that said `owed` is out of the queue: the next of the person's that waits says it, else the next
    /// they send.
    pub(crate) fn owe(&mut self, owed: String) {
        self.owed = Some(owed);
        let (mut queued, mut word) = (std::mem::take(&mut self.queued), std::mem::take(&mut self.word));
        queued.iter_mut().chain(&mut word).for_each(|m| self.say_owed(m));
        (self.queued, self.word) = (queued, word);
    }

    /// `m` waits for the turn to end: the person's own message in a turn they hold is their word
    /// for the next turn (`word`), the rest wait in the queue.
    pub(crate) fn wait_for_turn(&mut self, m: Msg) {
        if self.held_by_person() && m.from == Sender::User { self.word.push(m) } else { self.queued.push(m) }
    }

    pub fn held_by_person(&self) -> bool {
        self.hold == Hold::Person
    }

    pub fn finishing(&self) -> bool {
        self.hold == Hold::Finish
    }

    /// Hand the session to `hold`; the watchdog leaves a session the person holds alone.
    pub fn set_hold<H: Holder + ?Sized>(&mut self, h: &H, hold: Hold) {
        self.hold = hold;
        h.hub().set_human(&self.owner.session, self.owner.attempt, hold == Hold::Person);
    }

    /// A finished turn of the main session's conversation: the next one starts with the agent in charge.
    pub(crate) fn next_turn<H: Holder + ?Sized>(&mut self, h: &H) {
        self.interrupted = false;
        self.set_hold(h, Hold::Agent);
    }
}
