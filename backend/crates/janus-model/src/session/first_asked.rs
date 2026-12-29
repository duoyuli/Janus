//! Who hears a question of a run's lead before the person: the chat that dispatched the run
//! (`FirstAsked`, `question.escalated`'s `data.firstAsked`), and why such a question went to the
//! person after all (`Returned`, `question.returned`).

use crate::record::Actor;
use crate::record::events::EventKind;
use crate::record::log::{Ev, ev};
use janus_base::lang::Lang;
use janus_base::{tr, wire_enum};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The chat that dispatched a run, which hears its questions first, and who the person talks to there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstAsked {
    pub chat: String,
    pub name: String,
}

impl FirstAsked {
    /// Whom `question.escalated` (`d`) says heard it first; `None` for one that went straight to the
    /// person.
    pub fn of(d: &Value) -> Option<FirstAsked> {
        FirstAsked::deserialize(&d["firstAsked"]).ok()
    }
}

wire_enum! {
    /// Why a question that went first to the chat that dispatched the run waits for the person now:
    /// `question.returned`'s `data.why`.
    pub enum Returned {
        /// Its turn that read the question ended without an answer: it asks the person in its own
        /// conversation, or let it be.
        Unanswered = "unanswered",
        /// It did not get to the question for a long time.
        TookLong = "took_long",
        /// Its Agent is out of quota.
        OutOfQuota = "out_of_quota",
        /// The person stopped it, or its session could not be opened or broke off.
        Gone = "gone",
        /// Janus restarted before it answered.
        Restarted = "restarted",
    }
}

impl Returned {
    /// What the person reads, in `l`, of a question `name` did not answer; in Chinese it is also the
    /// event's text.
    pub fn text(self, name: &str, l: Lang) -> String {
        match self {
            Returned::Unanswered => tr!(l, "{name} 看过了，留给你回答", "{name} read it and leaves it to you"),
            Returned::TookLong => tr!(l, "{name} 一直没有回答", "{name} has not answered for a while"),
            Returned::OutOfQuota => {
                tr!(l, "{name} 的 Agent 额度用完了，答不了", "{name}'s Agent is out of quota and cannot answer")
            }
            Returned::Gone => tr!(l, "{name} 的对话停了，答不了", "{name}'s chat has stopped and cannot answer"),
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

    /// `question.returned` for question `key`, which `first` did not answer.
    pub fn event(self, key: &str, first: &FirstAsked) -> Ev {
        let said = self.text(&first.name, Lang::Zh);
        ev(EventKind::QuestionReturned, Actor::Janus, format!("问题转给你：{said}"))
            .to(Actor::User)
            .data(json!({ "key": key, "why": self.as_str(), "name": first.name }))
    }
}
