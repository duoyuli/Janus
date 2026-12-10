//! Whose a session is, and the decisions it waits on: an answer to a question, or a reply to
//! an agent's request (an approval or a form).

use super::holder::Cancelled;
use crate::base::wire::wire_enum;
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::sync::oneshot;

/// Whose session something belongs to: the run's main session (its lead, a chat's, a Loop's or a
/// consolidation's agent) or one subtask's. The two never share a namespace, so a subtask may be
/// called anything the board allows, `lead` included. The MCP URLs say which (`…/lead`,
/// `…/subtask/<id>`), so such a subtask still gets a subtask's tools and its own token.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SessionKey {
    Lead,
    Subtask(String),
}

impl SessionKey {
    pub(crate) fn subtask(id: &str) -> SessionKey {
        SessionKey::Subtask(id.to_string())
    }

    /// The session's name inside the run, as events and the board show it: `lead`, or the
    /// subtask's id. Only for showing and recording; code that decides by session matches on the
    /// key, because a subtask may be called `lead`.
    pub(crate) fn who(&self) -> &str {
        match self {
            SessionKey::Lead => "lead",
            SessionKey::Subtask(id) => id,
        }
    }

    /// Its part of an MCP URL, after the token.
    pub(crate) fn path(&self) -> String {
        match self {
            SessionKey::Lead => "lead".into(),
            SessionKey::Subtask(id) => format!("subtask/{id}"),
        }
    }
}

/// The session a pending decision came from, and for a subtask's session its attempt (the lead's is 0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Owner {
    pub(crate) session: SessionKey,
    pub(crate) attempt: i64,
}

/// What a pending decision asks for: an answer to a question, or a reply to an agent's request
/// (an approval or a form).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    Question,
    Request,
}

/// A decision someone waits on. It belongs to the session that asked: when that session ends,
/// its decisions are withdrawn; nothing about it is read from the shape of its key.
pub(crate) struct Pending {
    pub(crate) owner: Owner,
    pub(crate) ask: Ask,
    pub(crate) tx: oneshot::Sender<Decision>,
}

impl Pending {
    /// A question the lead handed the person (`ask_user`, a goal's or a Loop's): nobody waits on
    /// it, so it stays open after the lead's turn and session end and the answer reaches the lead
    /// whenever it comes. Every other decision is its session's.
    // @project-doc docs/domains/20261031-goal_mode.md#question_routing
    pub(crate) fn outlives_session(&self) -> bool {
        self.owner.session == SessionKey::Lead && self.ask == Ask::Question
    }
}

wire_enum! {
    /// How the person answered an agent's form.
    pub enum InputAction {
        Accept = "accept",
        Decline = "decline",
        Cancel = "cancel",
    }
}

/// What the person (or the lead) decided on a pending request, for the session waiting on it.
#[derive(Debug, Clone)]
pub(crate) enum Decision {
    Answer { answer: String, note: String },
    Approval { allow: bool, option: Option<String> },
    Input { action: InputAction, content: Value },
}

/// The decision a session waits on (`App::wait_for`); the holder stopping ends the wait with
/// `Cancelled`.
pub(crate) struct Awaited(pub(crate) oneshot::Receiver<Decision>);

impl Future for Awaited {
    type Output = anyhow::Result<Decision>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(cx).map(|r| r.map_err(|_| anyhow::Error::new(Cancelled)))
    }
}
