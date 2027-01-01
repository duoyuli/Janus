//! Every question, approval and form of a record as its card (`janus_model::shown::Asked`): who asked
//! whom, what became of it, who settled it and with what. The conversation of whoever asked, the lead's
//! and the chat that dispatched the record all read it here, so a request says the same everywhere. What
//! the person answers with is the request's own card (`cards`), while it waits for them.

use super::words::Words;
use super::{RunState, data, text, texts, truthy};
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::text::joined_zh;
use janus_base::tr;
use janus_model::pending::Approval;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::session::first_asked::{FirstAsked, Returned};
use janus_model::session::permission::{self, PermissionKind};
use janus_model::session::withdrawal::Withdrawal;
use janus_model::shown::{Asked, AskedKind};
use janus_session::action::By;
use serde_json::Value;

/// One request, as the log has it.
#[derive(Clone, Debug)]
struct Fact {
    seq: i64,
    /// Where a collaborator's question was passed on.
    passed: Option<i64>,
    key: String,
    kind: AskedKind,
    by: String,
    subtask: Option<String>,
    d: Value,
    /// Whoever hears it before the person; the lead hears a collaborator's question (`leads`).
    first: Option<FirstAsked>,
    leads: bool,
    /// Why the lead passed it on.
    reason: String,
    /// `question.returned`'s data: it came to the person.
    returned: Option<Value>,
    end: Option<End>,
}

#[derive(Clone, Debug)]
enum End {
    /// Answered, granted, denied or filled in, by the data of that event.
    Settled {
        kind: EventKind,
        d: Value,
        lead: bool,
    },
    Withdrawn(Option<Withdrawal>),
}

/// Whom a request is with.
enum With {
    Lead,
    First(FirstAsked),
    Person,
    /// Settled, or gone with whoever asked.
    Nobody,
}

#[derive(Clone, Debug, Default)]
pub(super) struct AskedFold {
    all: Vec<Fact>,
}

/// A question in two: its first line, and why it is asked. `ask` takes both in one text, what is asked first;
/// `why` is what a question from before that gave apart, and then its text is whole.
pub(super) fn asks_and_why<'a>(question: &'a str, why: &'a str) -> (&'a str, &'a str) {
    match question.split_once('\n') {
        Some((asks, below)) if why.is_empty() => (asks.trim_end(), below.trim()),
        _ => (question, why),
    }
}

impl AskedFold {
    pub(super) fn apply(&mut self, e: &Event) {
        use EventKind as K;
        let d = data(e);
        let key = text(&d["key"]);
        let fact = |kind: AskedKind, leads: bool| Fact {
            seq: e.seq,
            passed: None,
            key: key.clone(),
            kind,
            by: e.actor.clone(),
            subtask: e.subtask.clone(),
            d: d.clone(),
            first: FirstAsked::of(d),
            leads,
            reason: String::new(),
            returned: None,
            end: None,
        };
        match e.kind() {
            K::QuestionAsked => self.all.push(fact(AskedKind::Question, true)),
            K::QuestionEscalated => {
                match self.open(&key).filter(|f| f.leads) {
                    Some(f) => {
                        f.leads = false;
                        f.passed = Some(e.seq);
                        f.first = FirstAsked::of(d);
                        f.reason = text(&d["reason"]);
                        f.d["recommend"] = d["recommend"].clone();
                    }
                    None => self.all.push(fact(AskedKind::Question, false)),
                };
            }
            K::ApprovalRequested => self.all.push(fact(AskedKind::Approval, false)),
            K::InputRequested => self.all.push(fact(AskedKind::Form, false)),
            K::QuestionReturned => {
                if let Some(f) = self.open(&key) {
                    f.returned = Some(d.clone());
                }
            }
            kind @ (K::QuestionAnswered | K::ApprovalGranted | K::ApprovalDenied | K::InputAnswered) => {
                let lead = e.actor() == Actor::Lead;
                if let Some(f) = self.open(&key) {
                    f.end = Some(End::Settled { kind, d: d.clone(), lead });
                }
            }
            K::DecisionWithdrawn => {
                if let Some(f) = self.open(&key) {
                    f.end = Some(End::Withdrawn(d["reason"].as_str().and_then(Withdrawal::parse)));
                }
            }
            _ => {}
        }
    }

    fn open(&mut self, key: &str) -> Option<&mut Fact> {
        self.all.iter_mut().rfind(|f| f.key == key && f.end.is_none())
    }

    /// Whether nothing of call `e` ran: the approval it needs is still waited for, was denied, or went when the
    /// turn was stopped. A request names the call it is for, from the same agent in the same subtask.
    pub(super) fn held_back(&self, e: &Event) -> bool {
        let call = text(&data(e)["callId"]);
        let asked = self.all.iter().rfind(|f| {
            f.kind == AskedKind::Approval
                && f.by == e.actor
                && f.subtask == e.subtask
                && text(&f.d["toolCallId"]) == call
        });
        let granted = |f: &Fact| matches!(f.end, Some(End::Settled { kind: EventKind::ApprovalGranted, .. }));
        !call.is_empty() && asked.is_some_and(|f| !granted(f))
    }

    /// The request event `seq` put to someone, or passed on, where the record that asks shows it.
    pub(super) fn at(&self, seq: i64, st: &RunState, w: &Words) -> Option<Asked> {
        let f = self.all.iter().find(|f| f.seq == seq || f.passed == Some(seq))?;
        let asked = f.asked(st, w);
        Some(if f.note_is_a_message() { Asked { note: String::new(), ..asked } } else { asked })
    }

    /// Whom the newest request of subagent `id` waits for, while one does.
    pub(super) fn of_subagent(&self, id: &str, st: &RunState, w: &Words) -> Option<Pill> {
        let f = self.all.iter().rfind(|f| f.end.is_none() && f.d["subagent"]["id"] == id)?;
        let with = f.with(st);
        (!matches!(with, With::Nobody)).then(|| f.state(&with, w.lang))
    }

    /// Request `key`, the newest of that key.
    pub(super) fn of_key(&self, key: &str, st: &RunState, w: &Words) -> Option<Asked> {
        self.all.iter().rfind(|f| f.key == key).map(|f| f.asked(st, w))
    }

    /// What request `key` was answered with, and the note that went with it.
    pub(super) fn chosen(&self, key: &str, l: Lang) -> Option<(String, String)> {
        let f = self.all.iter().rfind(|f| f.key == key)?;
        let Some(End::Settled { kind, d, .. }) = &f.end else { return None };
        let said = match (f.chosen(l), kind) {
            (said, EventKind::ApprovalGranted) if said.is_empty() => l.pick("批准", "Approved").into(),
            (said, EventKind::ApprovalDenied) if said.is_empty() => l.pick("拒绝", "Denied").into(),
            (said, _) => said,
        };
        Some((said, text(&d["note"])))
    }

    /// Whether `question.asked` at `seq` went on to somebody else, whose card says all of it.
    pub(super) fn escalated(&self, seq: i64) -> bool {
        self.all.iter().any(|f| f.seq == seq && f.passed.is_some())
    }
}

impl Fact {
    /// Whether what was said along with the decision is a message of this record too (`add_to_decision`): the
    /// dispatcher's word to its main session, or what anyone wants changed in a plan. A collaborator has it from Janus, which its conversation leaves out.
    fn note_is_a_message(&self) -> bool {
        self.kind == AskedKind::Approval
            && self.subtask.is_none()
            && matches!(&self.end, Some(End::Settled { d, .. })
                if self.hands_plan() || matches!(d["by"].as_str().and_then(By::parse), Some(By::Chat | By::Loop)))
    }

    /// Whether it is an agent's plan that waits for a word (`PlanReview`).
    fn hands_plan(&self) -> bool {
        !self.d["plan"].is_null()
    }

    fn with(&self, st: &RunState) -> With {
        if self.end.is_some() {
            return With::Nobody;
        }
        if self.leads {
            let asks = st.subtask(self.subtask.as_deref().unwrap_or_default());
            let open = asks.filter(|t| !t.status.is_ended()).and_then(|t| t.question.as_ref());
            return if open.is_some_and(|q| q.key == self.key && q.is_leads()) { With::Lead } else { With::Nobody };
        }
        match st.inbox.iter().find(|r| r.key == self.key) {
            Some(r) => r.first.as_ref().map_or(With::Person, |first| With::First(first.clone())),
            None => With::Nobody,
        }
    }

    fn asked(&self, st: &RunState, w: &Words) -> Asked {
        let l = w.lang;
        let approval = (self.kind == AskedKind::Approval).then(|| Approval::of(&self.d));
        let with = self.with(st);
        let by = w.name(&self.by);
        let by = super::subagents::asks(&by, &self.d["subagent"], l).unwrap_or(by);
        let lead = l.pick("负责人", "the lead");
        // Whom it is put to: the person once whoever had it first gave it back.
        let whom = match &self.first {
            _ if self.leads => lead.to_string(),
            Some(first) if self.returned.is_none() => first.called(l).into(),
            _ => l.pick("你", "you").into(),
        };
        let plan = approval.as_ref().and_then(|a| a.plan.clone());
        let line = match (l, self.kind) {
            (Lang::Zh, _) if plan.is_some() => joined_zh(&[&by, "写好了计划"]),
            (Lang::En, _) if plan.is_some() => format!("{by} wrote a plan"),
            (Lang::Zh, AskedKind::Question) => joined_zh(&[&by, "问", &whom]),
            (Lang::Zh, AskedKind::Approval) => joined_zh(&[&by, "请", &whom, "审批"]),
            (Lang::Zh, AskedKind::Form) => joined_zh(&[&by, "请", &whom, "填写"]),
            (Lang::En, AskedKind::Question) => format!("{by} asks {whom}"),
            (Lang::En, AskedKind::Approval) => format!("{by} asks {whom} for approval"),
            (Lang::En, AskedKind::Form) => format!("{by} asks {whom} to fill in a form"),
        };
        let told = self.returned.as_ref().map(|d| Returned::told(d, l)).unwrap_or_default();
        let passed = match (self.passed, self.reason.as_str()) {
            (None, _) => String::new(),
            (_, "") => l.pick("先问了负责人，它转给了别人定", "The lead was asked first and passed it on").into(),
            (_, why) => tr!(l, "先问了负责人，它转出来：{why}", "The lead was asked first and passed it on: {why}"),
        };
        let came = [passed, told].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(l.item_sep());
        let why = match &approval {
            Some(a) => a.description.clone(),
            None if self.passed.is_some() || self.subtask.is_some() => String::new(),
            None => text(&self.d["reason"]),
        };
        let question = text(&self.d["question"]);
        let (question, why) = asks_and_why(&question, &why);
        // An approval's title that says something else than its command, or is all there is.
        let named = approval.as_ref().filter(|a| !a.titled_by_command());
        Asked {
            kind: self.kind,
            key: self.key.clone(),
            code: w.number(&self.key),
            by: self.by.clone(),
            line,
            from: vec![],
            text: match &approval {
                // Said in its reply already, it is right above.
                Some(Approval { plan: Some(_), .. }) if self.d["plan"]["said"] == true => String::new(),
                Some(Approval { plan: Some(plan), .. }) => plan.clone(),
                Some(_) => named.map(|a| a.title(l)).unwrap_or_default(),
                None if self.kind == AskedKind::Form => text(&self.d["message"]),
                None => question.into(),
            },
            plan: plan.is_some(),
            markdown: approval.is_none() || plan.is_some(),
            command: match &approval {
                Some(_) if plan.is_some() => String::new(),
                Some(a) if a.runs || a.command != a.title => st.run.told(a),
                _ => String::new(),
            },
            // An approval's are on the card the person answers with.
            options: match self.kind {
                AskedKind::Question => texts(&self.d["options"]),
                AskedKind::Approval | AskedKind::Form => vec![],
            },
            recommend: text(&self.d["recommend"]),
            why: why.into(),
            came,
            state: self.state(&with, l),
            answer: self.answer(w),
            note: match &self.end {
                // The steward's tells the agent whose words it passes on: `answer` says so to the person.
                Some(End::Settled { d, .. }) if By::steward_said(d) => String::new(),
                Some(End::Settled { d, .. }) => text(&d["note"]),
                _ => String::new(),
            },
            you: matches!(with, With::Person),
        }
    }

    fn state(&self, with: &With, l: Lang) -> Pill {
        let waits = |who: &str| match l {
            Lang::Zh if self.hands_plan() => joined_zh(&["等", who, "定"]),
            _ => waits_for(who, self.kind, l),
        };
        let (text, tone) = match (with, &self.end) {
            (With::Person, _) => (waits(l.pick("你", "you")), Tone::Amber),
            (With::Lead, _) => (waits(l.pick("负责人", "the lead")), Tone::Gray),
            (With::First(first), _) => (waits(first.called(l)), Tone::Gray),
            (_, Some(End::Settled { kind, d, .. })) if self.hands_plan() => match kind {
                EventKind::ApprovalGranted => (l.pick("已同意", "Approved").into(), Tone::Green),
                _ if truthy(&d["note"]) => (l.pick("要它改", "Changes Requested").into(), Tone::Gray),
                _ => (l.pick("没有做", "Not Done").into(), Tone::Gray),
            },
            (_, Some(End::Settled { kind, d, .. })) => match kind {
                EventKind::ApprovalGranted => (l.pick("已批准", "Approved").into(), Tone::Green),
                EventKind::ApprovalDenied => (l.pick("已拒绝", "Denied").into(), Tone::Gray),
                EventKind::InputAnswered if d["action"] != "accept" => {
                    (l.pick("没有填", "Not filled in").into(), Tone::Gray)
                }
                EventKind::InputAnswered => (l.pick("已填好", "Filled in").into(), Tone::Green),
                _ => (l.pick("已回答", "Answered").into(), Tone::Green),
            },
            (_, Some(End::Withdrawn(_))) => (l.pick("已撤回", "Withdrawn").into(), Tone::Gray),
            (_, None) => (l.pick("没有回答", "Not answered").into(), Tone::Gray),
        };
        Pill { text, tone }
    }

    /// Who settled it and with what.
    fn answer(&self, w: &Words) -> String {
        let l = w.lang;
        let (kind, d, lead) = match &self.end {
            Some(End::Settled { kind, d, lead }) => (*kind, d, *lead),
            Some(End::Withdrawn(Some(why))) => return why.text(l).into(),
            Some(End::Withdrawn(None)) | None => return String::new(),
        };
        let by = d["by"].as_str().and_then(By::parse).unwrap_or(if lead { By::Lead } else { By::Person });
        let who = match by {
            By::Lead => l.pick("负责人", "The lead").to_string(),
            By::Chat | By::Loop => self.first.as_ref().map(|f| f.name.clone()).unwrap_or_default(),
            By::Person | By::Steward | By::Page => l.pick("你", "You").into(),
        };
        // How the person's answer came, when not on the card.
        let through = match by {
            By::Steward => l.pick("让管家转达，", " (through the steward)"),
            By::Page => l.pick("在页面上", " (on the page)"),
            _ if d["via"] == "session" => l.pick("在对话里", " (in the conversation)"),
            _ => "",
        };
        let said = |zh: &str, en: &str, what: &str| {
            let what = if what.is_empty() { String::new() } else { tr!(l, "：{what}", ": {what}") };
            match l {
                Lang::Zh => joined_zh(&[&who, &format!("{through}{zh}{what}")]),
                Lang::En => format!("{who} {en}{through}{what}"),
            }
        };
        let chosen = self.chosen(l);
        match kind {
            // Its option says in full what was approved: 「同意，改文件前问我」.
            EventKind::ApprovalGranted if self.hands_plan() => said("选了", "chose", &chosen),
            _ if self.hands_plan() && truthy(&d["note"]) => said("要它改计划", "asked for changes to it", ""),
            _ if self.hands_plan() => said("没有同意", "did not approve it", ""),
            EventKind::ApprovalGranted => said("批准了", "approved it", &chosen),
            // The plain refusal is said already; one for good, or in the agent's own words, says more.
            EventKind::ApprovalDenied if chosen == PermissionKind::RejectOnce.word(l) => {
                said("拒绝了", "denied it", "")
            }
            EventKind::ApprovalDenied => said("拒绝了", "denied it", &chosen),
            EventKind::InputAnswered if d["action"] == "accept" => said("填好了", "filled it in", ""),
            EventKind::InputAnswered => said("没有填", "did not fill it in", ""),
            _ => said("回答", "answered", &chosen),
        }
    }

    /// What was answered: the words, or the option of an approval by its label.
    fn chosen(&self, l: Lang) -> String {
        let Some(End::Settled { kind, d, .. }) = &self.end else { return String::new() };
        match kind {
            EventKind::ApprovalGranted | EventKind::ApprovalDenied => permission::decided_on(&self.d["options"], d, l),
            _ => d["answer"].as_str().map_or_else(|| d["answer"].to_string(), str::to_owned),
        }
    }
}

/// That a request of `kind` waits for `who`, wherever it is written.
pub(super) fn waits_for(who: &str, kind: AskedKind, l: Lang) -> String {
    match (l, kind) {
        (Lang::Zh, AskedKind::Question) => joined_zh(&["等", who, "回答"]),
        (Lang::Zh, AskedKind::Approval) => joined_zh(&["等", who, "审批"]),
        (Lang::Zh, AskedKind::Form) => joined_zh(&["等", who, "填写"]),
        (Lang::En, _) => format!("Waiting for {who}"),
    }
}

#[cfg(test)]
mod tests {
    use super::asks_and_why;

    #[test]
    fn a_question_is_its_first_line_and_why() {
        assert_eq!(asks_and_why("要不要折算？\n\n财务可能要对账。", ""), ("要不要折算？", "财务可能要对账。"));
        assert_eq!(asks_and_why("要不要折算？", ""), ("要不要折算？", ""));
        assert_eq!(asks_and_why("两种写法：\nA 或 B", "只有你知道。"), ("两种写法：\nA 或 B", "只有你知道。"));
    }
}
