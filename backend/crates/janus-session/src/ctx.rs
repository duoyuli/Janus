//! Who a session speaks for, and the open session a prompt turn runs in.

use crate::Owner;
use crate::acp::client::{AcpConn, Incoming};
use janus_model::session::SessionKey;
use std::sync::Arc;
use tokio::sync::mpsc;

pub struct Ctx<'a> {
    pub member: &'a str,
    pub subtask: Option<&'a str>,
    pub attempt: Option<i64>,
    /// The lead's goal session, with how its kind's `/goal` behaves: a prompt that returns while
    /// the agent's goal is still active does not end the turn; the session is followed until the
    /// goal settles.
    pub goal: Option<&'static janus_agents::kinds::Goal>,
}

impl Ctx<'_> {
    /// The session this context speaks in: its subtask's, or the lead's.
    pub fn session(&self) -> SessionKey {
        self.subtask.map_or(SessionKey::Lead, SessionKey::subtask)
    }

    /// Who the session's pending decisions belong to.
    pub fn owner(&self) -> Owner {
        Owner { session: self.session(), attempt: self.attempt.unwrap_or(0) }
    }
}

/// The open ACP session a prompt turn runs in: its connection, its incoming messages and its id.
pub struct PromptSession<'a> {
    pub conn: &'a Arc<AcpConn>,
    pub rx: &'a mut mpsc::UnboundedReceiver<Incoming>,
    pub sid: &'a str,
}
