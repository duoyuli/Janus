//! Who hears a question or an approval before the person: whoever handed out the work that asks
//! (`FirstAsked`, `data.firstAsked` of `question.escalated` and `approval.requested`), and why such a
//! request went to the person after all (`Returned`, `question.returned`).

use crate::record::Actor;
use crate::record::events::EventKind;
use crate::record::log::{Ev, ev};
use janus_base::lang::Lang;
use janus_base::{tr, wire_enum};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Who hears a request first: the chat or the Loop that dispatched the record that asks, or the lead of
/// the run whose collaborator does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstAsked {
    /// The chat, or the Loop's session; none for the run's own lead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// Who that is, as the person knows them.
    pub name: String,
}

impl FirstAsked {
    /// Whom the event that asks (`d`) says heard it first; `None` for a request that went straight to
    /// the person.
    pub fn of(d: &Value) -> Option<FirstAsked> {
        FirstAsked::deserialize(&d["firstAsked"]).ok()
    }

    /// Whether it is `chat` (a chat, or a Loop's session) that heard it.
    pub fn is(&self, chat: &str) -> bool {
        self.chat.as_deref() == Some(chat)
    }
}

wire_enum! {
    /// Why a request that went first to whoever handed out the work waits for the person now:
    /// `question.returned`'s `data.why`.
    pub enum Returned {
        /// Its turn that read the request ended without an answer: it asks the person in its own
        /// conversation, or let it be.
        Unanswered = "unanswered",
        /// It did not get to it for a long time.
        TookLong = "took_long",
        /// Its Agent is out of quota.
        OutOfQuota = "out_of_quota",
        /// The person stopped it, or its session could not be opened or broke off.
        Gone = "gone",
        /// The person paused the Loop that has it: it does not wake by itself.
        Paused = "paused",
        /// Janus restarted before it answered.
        Restarted = "restarted",
    }
}

impl Returned {
    /// What the person reads, in `l`, of a request `name` did not answer; in Chinese it is also the
    /// event's text.
    pub fn text(self, name: &str, l: Lang) -> String {
        match self {
            Returned::Unanswered => tr!(l, "{name} 看过了，留给你回答", "{name} read it and leaves it to you"),
            Returned::TookLong => tr!(l, "{name} 一直没有回答", "{name} has not answered for a while"),
            Returned::OutOfQuota => {
                tr!(l, "{name} 的 Agent 额度用完了，答不了", "{name}'s Agent is out of quota and cannot answer")
            }
            Returned::Gone => tr!(l, "{name} 的对话停了，答不了", "{name}'s chat has stopped and cannot answer"),
            Returned::Paused => tr!(l, "{name} 暂停了，答不了", "{name} is paused and cannot answer"),
            Returned::Restarted => {
                tr!(l, "{name} 还没回答，Janus 就重启了", "Janus restarted before {name} answered")
            }
        }
    }

    /// The same, as `question.returned` (`d`) has it; empty for no such event.
    pub fn told(d: &Value, l: Lang) -> String {
        let why = d["why"].as_str().and_then(Returned::parse);
        why.map(|w| w.text(d["name"].as_str().unwrap_or_default(), l)).unwrap_or_default()
    }

    /// `question.returned` for request `key`, a question or an `approval`, which `first` did not answer.
    pub fn event(self, key: &str, approval: bool, first: &FirstAsked) -> Ev {
        let mut data = json!({ "key": key, "why": self.as_str(), "name": first.name });
        if approval {
            data["approval"] = json!(true);
        }
        let said = Returned::said(&data, Lang::Zh).unwrap_or_default();
        ev(EventKind::QuestionReturned, Actor::Janus, said).to(Actor::User).data(data)
    }

    /// Whether `question.returned` (`d`) is of an approval, not of a question.
    pub fn of_approval(d: &Value) -> bool {
        d["approval"] == true
    }

    /// The whole line of `question.returned` (`d`); none when it says no why.
    pub fn said(d: &Value, l: Lang) -> Option<String> {
        let why = Some(Returned::told(d, l)).filter(|w| !w.is_empty())?;
        Some(match Returned::of_approval(d) {
            true => tr!(l, "审批转给你：{why}", "The approval is yours now: {why}"),
            false => tr!(l, "问题转给你：{why}", "The question is yours now: {why}"),
        })
    }
}
