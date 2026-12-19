//! Who a session speaks for, and the open session a prompt turn runs in.

use crate::engine::acp::client::{AcpConn, Incoming};
use crate::engine::session::Owner;
use janus_model::session::SessionKey;
use std::sync::Arc;
use tokio::sync::mpsc;

pub(crate) struct Ctx<'a> {
    pub(crate) member: &'a str,
    pub(crate) subtask: Option<&'a str>,
    pub(crate) attempt: Option<i64>,
    /// The lead's goal session, with how its kind's `/goal` behaves: a prompt that returns while
    /// the agent's goal is still active does not end the turn; the session is followed until the
    /// goal settles.
    pub(crate) goal: Option<&'static crate::agents::kinds::Goal>,
}

impl Ctx<'_> {
    /// The session this context speaks in: its subtask's, or the lead's.
    pub(crate) fn session(&self) -> SessionKey {
        self.subtask.map_or(SessionKey::Lead, SessionKey::subtask)
    }

    /// Who the session's pending decisions belong to.
    pub(crate) fn owner(&self) -> Owner {
        Owner { session: self.session(), attempt: self.attempt.unwrap_or(0) }
    }
}

/// The open ACP session a prompt turn runs in: its connection, its incoming messages and its id.
pub(crate) struct PromptSession<'a> {
    pub(crate) conn: &'a Arc<AcpConn>,
    pub(crate) rx: &'a mut mpsc::UnboundedReceiver<Incoming>,
    pub(crate) sid: &'a str,
}
