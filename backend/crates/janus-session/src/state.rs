//! What a hub's sessions keep under its one lock, beside the holder's own state (`X`): the
//! decisions they wait on, the open sessions, messages waiting for a session, the MCP token and
//! the main session. The holder's state shares the lock, so a goal run changes its subtasks and
//! its sessions in one step, as before the session layer was split out.

use super::{Note, Pending, SendTo, Steer};

use crate::acp::client::AcpConn;
use janus_base::util::now_ms;
use janus_model::record::quota::RanOut;
use janus_model::session::SessionKey;
use janus_model::session::now::{ContextRead, InCall};
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use tokio::sync::mpsc;

pub struct HubState<X> {
    /// Decisions a session waits on, by the key the app and the lead answer them with.
    pub pending: HashMap<String, Pending>,
    /// The open sessions (`open_session` to `close_session`).
    pub sessions: HashMap<SessionKey, OpenSession>,
    /// Messages for an agent that had no open session, by agent; delivered with its next session
    /// (one about a subtask, with that subtask's).
    pub notes: HashMap<String, Vec<Note>>,
    /// The Agents out of quota its members wait for, as its log has them open (`quota`).
    pub quota: Vec<RanOut>,
    /// Secret in the holder's MCP URL, so only its own sessions reach its tools.
    pub mcp_token: String,
    /// The main session: the lead's, a chat's, a Loop's or a consolidation's.
    pub main: MainSession,
    /// What the main session's agent has in the background.
    pub background: crate::background::Background,
    /// It was stopped before it read what waits for it among the notes (`Sessions::stop_unread`): they
    /// start no turn, and go in with the next message to it.
    pub stopped_unread: bool,
    holder: X,
}

impl<X> HubState<X> {
    pub fn new(holder: X) -> HubState<X> {
        HubState {
            pending: HashMap::new(),
            sessions: HashMap::new(),
            notes: HashMap::new(),
            quota: vec![],
            mcp_token: String::new(),
            main: MainSession::default(),
            background: Default::default(),
            stopped_unread: false,
            holder,
        }
    }

    /// Whether the main session begins a turn with what waits for it.
    pub fn about_to_begin(&self) -> bool {
        !self.stopped_unread && self.notes.get("lead").is_some_and(|n| !n.is_empty())
    }

    /// The control channel of the session something sent `to` goes to now.
    pub(crate) fn session_for(&self, to: SendTo<'_>) -> Option<mpsc::UnboundedSender<Steer>> {
        let key = match to {
            // The member's newest session, when it has more than one (a collaborator's clones).
            SendTo::Member(member) => self
                .sessions
                .iter()
                .filter(|(_, s)| s.member == member)
                .max_by_key(|(_, s)| s.opened)
                .map(|(k, _)| k.clone()),
            SendTo::Subtask { subtask, .. } => Some(SessionKey::subtask(subtask)),
        };
        key.and_then(|k| self.sessions.get(&k).map(|s| s.steer.clone()))
    }
}

/// The holder's own state reads through the guard: one lock covers both.
impl<X> Deref for HubState<X> {
    type Target = X;
    fn deref(&self) -> &X {
        &self.holder
    }
}

impl<X> DerefMut for HubState<X> {
    fn deref_mut(&mut self) -> &mut X {
        &mut self.holder
    }
}

/// The main session's life; changed only through its methods.
#[derive(Default)]
pub struct MainSession(Main);

#[derive(Default)]
enum Main {
    /// Not open yet: what it is told waits among the notes.
    #[default]
    Unopened,
    /// It ended.
    Closed,
    /// Open: `in_turn` while it works on a prompt (a follow-up goal included), else it waits for
    /// the next message; `used` is when it was last used (ms), and the longest unused closes first
    /// when every seat is taken or too many chats are open. `goal` while its agent reports its
    /// `/goal` active: it keeps working between prompts until the goal settles (Codex), so the
    /// session is followed after a prompt returns; it goes with the session.
    Open { sid: String, in_turn: bool, used: i64, goal: bool },
    /// Closing to free its seat (`park`), and closed: the holder leaves memory soon, and the
    /// next message opens it anew.
    Parking,
}

impl MainSession {
    /// Session `sid` opened, waiting for its first prompt.
    pub fn opened(&mut self, sid: &str) {
        self.0 = Main::Open { sid: sid.to_string(), in_turn: false, used: now_ms(), goal: false };
    }

    /// Its agent reports its `/goal` active (`true`), or no longer (settled, cleared, paused).
    pub fn set_goal_active(&mut self, active: bool) {
        if let Main::Open { goal, .. } = &mut self.0 {
            *goal = active;
        }
    }

    /// Whether it is open with its `/goal` active.
    pub fn goal_active(&self) -> bool {
        matches!(self.0, Main::Open { goal: true, .. })
    }

    /// A prompt went in (`true`), or the turn it started ended (`false`).
    pub fn set_in_turn(&mut self, on: bool) {
        if let Main::Open { in_turn, .. } = &mut self.0 {
            *in_turn = on;
        }
    }

    /// The session is used now: it waits for the next message, or the person opened its chat.
    pub fn used_now(&mut self) {
        if let Main::Open { used, .. } = &mut self.0 {
            *used = now_ms();
        }
    }

    /// The session closes to free its seat.
    pub fn park(&mut self) {
        self.0 = Main::Parking;
    }

    /// The session ended; one parked stays so until the holder leaves memory.
    pub fn closed(&mut self) {
        if !self.parking() {
            self.0 = Main::Closed;
        }
    }

    pub(crate) fn unopened(&self) -> bool {
        matches!(self.0, Main::Unopened)
    }

    pub fn in_turn(&self) -> bool {
        matches!(self.0, Main::Open { in_turn: true, .. })
    }

    pub fn parking(&self) -> bool {
        matches!(self.0, Main::Parking)
    }

    /// The open session's id.
    pub fn sid(&self) -> Option<&str> {
        match &self.0 {
            Main::Open { sid, .. } => Some(sid),
            Main::Unopened | Main::Closed | Main::Parking => None,
        }
    }

    /// Open and between turns, since when it was last used.
    pub fn idle_since(&self) -> Option<i64> {
        match self.0 {
            Main::Open { in_turn: false, used, .. } => Some(used),
            Main::Open { in_turn: true, .. } | Main::Unopened | Main::Closed | Main::Parking => None,
        }
    }
}

/// An open session: its agent's connection, where the person's commands reach it, whose it is,
/// and the command list and mode it last recorded.
pub struct OpenSession {
    pub conn: Arc<AcpConn>,
    pub steer: mpsc::UnboundedSender<Steer>,
    pub member: String,
    /// When it opened (ms): a message for its member that names no subtask goes to the newest.
    pub opened: i64,
    /// What it last recorded as `session.commands`, so an unchanged list is not recorded again.
    pub commands: Option<String>,
    /// The mode it runs in as recorded, so the agent's report of the same mode is not recorded.
    pub mode: janus_agents::session_options::ModeTrack,
    /// How full its context is, as its agent last said (`now`).
    pub context: Option<ContextRead>,
    /// The call it is in, for the page (`now`): none of Janus's own, which Janus records itself.
    pub call: Option<InCall>,
}

impl OpenSession {
    /// Its agent takes a message into the running turn. Only such sessions get board pushes and
    /// conflict notices: queued until the turn ends, a notice would arrive after the fact.
    pub fn steerable(&self) -> bool {
        self.conn.steering
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A goal goes with the session that reported it: closing it, or opening another, leaves none.
    #[test]
    fn a_goal_goes_with_its_session() {
        let mut main = MainSession::default();
        main.set_goal_active(true);
        assert!(!main.goal_active(), "no session, no goal");
        main.opened("s1");
        main.set_goal_active(true);
        assert!(main.goal_active());
        main.closed();
        assert!(!main.goal_active());
        main.opened("s1");
        main.set_goal_active(true);
        main.opened("s2");
        assert!(!main.goal_active(), "a new session starts without one");
    }
}
