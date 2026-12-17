//! Whose a session is, and the decisions it waits on: an answer to a question, or a reply to
//! an agent's request (an approval or a form).

use super::holder::Cancelled;
use super::{Holder, Own};
use crate::app::App;
use crate::base::lang::Lang;
use crate::base::wire::wire_enum;
use crate::engine::record::Actor;
use crate::engine::record::events::EventKind;
use crate::engine::record::log::{Ev, ev};
use anyhow::{Result, anyhow, bail};
use serde_json::Value;
use serde_json::json;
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

wire_enum! {
    /// Why a question the lead handed the person (`Pending::outlives_session`) was withdrawn
    /// while the run goes on: `decision.withdrawn`'s `data.reason`. Other withdrawals say why in
    /// their text only.
    pub enum Withdrawal {
        /// The person accepted the delivery the question was left with.
        Accepted = "accepted",
        /// The person answered it in the lead's conversation instead of on the card, and the lead
        /// withdrew it (`settle_questions`).
        Replied = "replied",
    }
}

impl Withdrawal {
    /// What it says to the person in `l`; in Chinese it is also the event's text.
    pub fn text(self, l: Lang) -> &'static str {
        match self {
            Withdrawal::Accepted => l.pick(
                "你验收了这次交付，负责人的这个问题不再等回答",
                "You accepted the delivery, so this question of the lead's no longer waits for an answer",
            ),
            Withdrawal::Replied => l.pick(
                "你在对话里回复了负责人，这个问题不再等你回答",
                "You replied to the lead in the conversation, so this question no longer waits for you",
            ),
        }
    }

    /// What the question's post says in `l` once it was withdrawn so.
    pub fn settled(self, l: Lang) -> &'static str {
        match self {
            Withdrawal::Accepted => l.pick("已撤回：你验收了交付", "Withdrawn: you accepted the delivery"),
            Withdrawal::Replied => {
                l.pick("已撤回：你在对话里回复了负责人", "Withdrawn: you replied to the lead in the conversation")
            }
        }
    }

    /// `decision.withdrawn` for the lead's question `key`, by whoever withdrew it: Janus on
    /// acceptance, the lead on a reply.
    pub(crate) fn event(self, key: &str) -> Ev {
        let by = match self {
            Withdrawal::Accepted => Actor::Janus,
            Withdrawal::Replied => Actor::Lead,
        };
        ev(EventKind::DecisionWithdrawn, by, self.text(Lang::Zh)).data(json!({ "key": key, "reason": self.as_str() }))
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

impl App {
    /// Register the decision `key`, which `owner` asks for, and what waits for it. Called before
    /// the event that asks is written: whoever reads that event can answer at once.
    pub(crate) fn wait_for<H: Holder + ?Sized>(&self, h: &H, key: &str, owner: Owner, ask: Ask) -> Result<Awaited> {
        Ok(Awaited(self.add_pending(h, key, owner, ask)?))
    }

    /// Register a pending decision; its answer arrives on the returned receiver.
    pub(crate) fn add_pending<H: Holder + ?Sized>(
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
    pub(crate) fn pending_owner<H: Holder + ?Sized>(&self, h: &H, key: &str) -> Result<Owner> {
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
    pub(crate) fn resolve<H: Holder + ?Sized>(&self, h: &H, key: &str, said: Ev, decision: Decision) -> Result<()> {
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
