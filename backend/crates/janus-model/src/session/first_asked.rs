//! Who hears a question or an approval before the person: whoever handed out the work that asks
//! (`FirstAsked`, `data.firstAsked` of `question.escalated` and `approval.requested`), and why such a
//! request went to the person after all (`Returned`, `question.returned`).

use crate::record::Actor;
use crate::record::events::EventKind;
use crate::record::log::{Ev, ev};
use janus_base::lang::Lang;
use janus_base::text::{capitalized, joined_zh};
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
    /// Who that is, as the person knows them: the digital employee, a Loop's too.
    pub name: String,
    /// The Loop, by name.
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub of_loop: Option<String>,
}

impl FirstAsked {
    /// Whom the event that asks (`d`) says heard it first; `None` for a request that went straight to
    /// the person.
    pub fn of(d: &Value) -> Option<FirstAsked> {
        FirstAsked::deserialize(&d["firstAsked"]).ok()
    }

    /// What the record that asks calls whoever dispatched it: a Loop goes by its own name there.
    pub fn dispatcher(&self) -> &str {
        self.of_loop.as_deref().unwrap_or(&self.name)
    }

    /// What the person reads for whoever has it, within a sentence: the run's own lead by what it is there, as
    /// wherever its collaborators ask it something, anyone else by name.
    pub fn called(&self, l: Lang) -> &str {
        match self.chat {
            Some(_) => &self.name,
            None => the_lead(l),
        }
    }

    /// `called`, where a sentence begins.
    pub fn called_first(&self, l: Lang) -> String {
        match self.chat {
            Some(_) => self.name.clone(),
            None => capitalized(the_lead(l)),
        }
    }

    /// Whether it is `chat` (a chat, or a Loop's session) that heard it.
    pub fn is(&self, chat: &str) -> bool {
        self.chat.as_deref() == Some(chat)
    }
}

fn the_lead(l: Lang) -> &'static str {
    l.pick("负责人", "the lead")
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

/// Whether it was the lead that `question.returned` (`d`) came back from.
fn by_lead(d: &Value) -> bool {
    d["lead"] == true
}

impl Returned {
    /// What the person reads, in `l`, of a question or an `approval` `name` did not answer; in Chinese it
    /// is also the event's text.
    pub fn text(self, name: &str, approval: bool, l: Lang) -> String {
        let zh = |question: &str, decision: &str| joined_zh(&[name, if approval { decision } else { question }]);
        let en = |question: &str, decision: &str| if approval { decision } else { question }.to_string();
        let (zh, en) = match self {
            Returned::Unanswered => {
                (zh("看过了，留给你回答", "看过了，留给你决定"), format!("{name} read it and leaves it to you"))
            }
            Returned::TookLong => {
                let en = en("has not answered for a while", "has not decided for a while");
                (zh("一直没有回答", "一直没有审批"), format!("{name} {en}"))
            }
            Returned::OutOfQuota => {
                let en = en("answer", "decide");
                let zh = zh("的 Agent 额度用完了，答不了", "的 Agent 额度用完了，批不了");
                (zh, format!("{name}'s Agent is out of quota and cannot {en}"))
            }
            Returned::Gone => {
                let en = en("answer", "decide");
                let zh = zh("的对话停了，答不了", "的对话停了，批不了");
                (zh, format!("{name}'s chat has stopped and cannot {en}"))
            }
            Returned::Paused => {
                let en = en("answer", "decide");
                (zh("暂停了，答不了", "暂停了，批不了"), format!("{name} is paused and cannot {en}"))
            }
            Returned::Restarted => {
                let en = en("answered", "decided");
                let zh = zh("还没回答，Janus 就重启了", "还没审批，Janus 就重启了");
                (zh, format!("Janus restarted before {name} {en}"))
            }
        };
        l.pick(&zh, &en).to_string()
    }

    /// The same, as `question.returned` (`d`) has it; empty for no such event.
    pub fn told(d: &Value, l: Lang) -> String {
        let said = Returned::within(d, l);
        if by_lead(d) { capitalized(&said) } else { said }
    }

    /// `told`, within a sentence.
    fn within(d: &Value, l: Lang) -> String {
        let name = if by_lead(d) { the_lead(l) } else { d["name"].as_str().unwrap_or_default() };
        let why = d["why"].as_str().and_then(Returned::parse);
        why.map(|w| w.text(name, Returned::of_approval(d), l)).unwrap_or_default()
    }

    /// `question.returned`'s data (`d`) for a request `first` had: one from before it said whether that was the
    /// lead says so too.
    pub fn from(first: Option<&FirstAsked>, d: &Value) -> Value {
        let mut d = d.clone();
        if first.is_some_and(|f| f.chat.is_none()) {
            d["lead"] = json!(true);
        }
        d
    }

    /// `question.returned` for request `key`, a question or an `approval`, which `first` did not answer.
    pub fn event(self, key: &str, approval: bool, first: &FirstAsked) -> Ev {
        let mut data = json!({ "key": key, "why": self.as_str(), "name": first.name });
        if approval {
            data["approval"] = json!(true);
        }
        let data = Returned::from(Some(first), &data);
        let said = Returned::said(&data, Lang::Zh).unwrap_or_default();
        ev(EventKind::QuestionReturned, Actor::Janus, said).to(Actor::User).data(data)
    }

    /// Whether `question.returned` (`d`) is of an approval, not of a question.
    pub fn of_approval(d: &Value) -> bool {
        d["approval"] == true
    }

    /// The whole line of `question.returned` (`d`); none when it says no why.
    pub fn said(d: &Value, l: Lang) -> Option<String> {
        let why = Some(Returned::within(d, l)).filter(|w| !w.is_empty())?;
        Some(match Returned::of_approval(d) {
            true => tr!(l, "审批转给你：{why}", "The approval is yours now: {why}"),
            false => tr!(l, "问题转给你：{why}", "The question is yours now: {why}"),
        })
    }
}
