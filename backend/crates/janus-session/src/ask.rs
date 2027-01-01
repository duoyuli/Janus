//! Whose a session is, and the decisions it waits on: an answer to a question, or a reply to
//! an agent's request (an approval or a form).

use super::holder::Cancelled;
use super::{Holder, Msg, Own};
use crate::Sessions;
use anyhow::{Result, anyhow, bail};
use janus_base::wire_enum;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Ev, ev};
use janus_model::session::SessionKey;
use serde_json::Value;
use serde_json::json;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use tokio::sync::oneshot;

/// The session a pending decision came from, and for a subtask's session its attempt (the lead's is 0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    pub session: SessionKey,
    pub attempt: i64,
}

/// What a pending decision asks for: an answer to a question, or a reply to an agent's request
/// (an approval or a form), or a word on the plan it hands over, one of these options of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Question,
    Request,
    Plan(Arc<[Value]>),
}

/// A decision someone waits on. It belongs to the session that asked: when that session ends,
/// its decisions are withdrawn; nothing about it is read from the shape of its key.
pub struct Pending {
    pub owner: Owner,
    pub ask: Ask,
    pub tx: oneshot::Sender<Decision>,
}

impl Pending {
    /// A question the lead handed the person (`ask`, a goal's or a Loop's): nobody waits on
    /// it, so it stays open after the lead's turn and session end and the answer reaches the lead
    /// whenever it comes. Every other decision is its session's.
    pub fn outlives_session(&self) -> bool {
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
pub enum Decision {
    Answer {
        answer: String,
        note: String,
    },
    /// `said`: what goes to the agent with the answer, what to change in its plan.
    Approval {
        allow: bool,
        option: Option<String>,
        said: Option<Msg>,
    },
    Input {
        action: InputAction,
        content: Value,
    },
}

/// The decision a session waits on (`Sessions::wait_for`); the holder stopping ends the wait with
/// `Cancelled`.
pub struct Awaited(pub oneshot::Receiver<Decision>);

impl Future for Awaited {
    type Output = anyhow::Result<Decision>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(cx).map(|r| r.map_err(|_| anyhow::Error::new(Cancelled)))
    }
}

impl Sessions {
    /// Register the decision `key`, which `owner` asks for, and what waits for it. Called before
    /// the event that asks is written: whoever reads that event can answer at once.
    pub fn wait_for<H: Holder + ?Sized>(&self, h: &H, key: &str, owner: Owner, ask: Ask) -> Result<Awaited> {
        Ok(Awaited(self.add_pending(h, key, owner, ask)?))
    }

    /// Register a pending decision; its answer arrives on the returned receiver.
    pub fn add_pending<H: Holder + ?Sized>(
        &self,
        h: &H,
        key: &str,
        owner: Owner,
        ask: Ask,
    ) -> Result<oneshot::Receiver<Decision>> {
        let (tx, rx) = oneshot::channel();
        let mut st = h.hub().st.lock().unwrap();
        // Cancelling clears the pending decisions; one added afterwards would never be resolved.
        if st.stopped() {
            return Err(Cancelled.into());
        }
        st.pending.insert(key.into(), Pending { owner, ask, tx });
        Ok(rx)
    }

    /// Who is waiting on `key`. Checked before a decision is logged, so the audit trail never
    /// records an answer nobody was waiting for.
    pub fn pending_owner<H: Holder + ?Sized>(&self, h: &H, key: &str) -> Result<Owner> {
        match h.hub().st.lock().unwrap().pending.get(key) {
            Some(p) => Ok(p.owner.clone()),
            None => bail!("没有等待中的决定：{key}"),
        }
    }

    /// Settle decision `key` with `decision`, on record as `said`. It leaves the open decisions
    /// and `said` is written in one hold of the holder's state, so whoever reads the holder on that
    /// event no longer finds it asking, and a second answer finds it on record
    /// (`request_action` tells that one it was answered); the session waiting on it gets
    /// `decision` once it is on record.
    pub fn resolve<H: Holder + ?Sized>(&self, h: &H, key: &str, said: Ev, decision: Decision) -> Result<()> {
        let pending = {
            let mut st = h.hub().st.lock().unwrap();
            let pending = st.pending.remove(key).ok_or_else(|| anyhow!("没有等待中的决定：{key}"))?;
            self.emit(h, said);
            pending
        };
        let _ = pending.tx.send(decision);
        Ok(())
    }

    /// Withdraw every decision `owner` was waiting on: its session ended, so nobody can act on
    /// them any more, and the app removes their cards.
    pub(crate) fn withdraw_owned<H: Holder + ?Sized>(&self, h: &H, owner: &Owner, text: &str) {
        // The lead's questions to the person are not about its session (`Pending::outlives_session`).
        let keys: Vec<String> = {
            let mut st = h.hub().st.lock().unwrap();
            let keys: Vec<String> = st
                .pending
                .iter()
                .filter(|(_, p)| &p.owner == owner && !p.outlives_session())
                .map(|(k, _)| k.clone())
                .collect();
            for k in &keys {
                st.pending.remove(k);
            }
            keys
        };
        let subtask = match &owner.session {
            SessionKey::Subtask(t) => t.as_str(),
            SessionKey::Lead => "",
        };
        for key in keys {
            self.emit(
                h,
                ev(EventKind::DecisionWithdrawn, Actor::Janus, text)
                    .subtask(subtask)
                    .attempt(owner.attempt)
                    .data(json!({ "key": key })),
            );
        }
    }
}
