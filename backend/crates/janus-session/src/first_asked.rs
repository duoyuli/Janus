//! The requests an agent hears before the person: the questions and approvals of the work it handed out
//! (`FirstAsked`), as the logs of the records that ask have them. Where one stands is read from its
//! events: with whoever had it first, come back to the person (`question.returned`), or settled.

use crate::action::{By, Decided, RecordAction, Refused, SessionAction};
use crate::{Holder, Sessions, registry::Registry};
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::json::{text, texts};
use janus_model::pending::Approval;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::session::first_asked::{FirstAsked, Returned};
use janus_model::session::permission;
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;

/// A question or an approval someone heard before the person.
#[derive(Clone, Debug, PartialEq)]
pub struct HeardFirst {
    /// The record that asks, a goal run or a chat.
    pub run: String,
    pub key: String,
    /// The subtask whose collaborator asks; empty for the main session's own.
    pub subtask: String,
    pub first: FirstAsked,
    /// Where the request is in the record's log.
    pub seq: i64,
    pub question: String,
    pub options: Vec<String>,
    pub recommend: String,
    pub reason: String,
    /// The request as the agent put it, when it is an approval (`approval.requested`'s data); then
    /// the question and what goes with it are empty.
    pub approval: Option<Value>,
    pub stands: Stands,
}

/// Where such a request stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Stands {
    /// Whoever heard it first has it.
    WithFirst,
    /// It waits for the person; whoever heard it first may still answer it.
    WithPerson,
    /// Answered: with what, and by whom (`By`, empty for the person).
    Answered {
        answer: String,
        by: String,
    },
    Withdrawn,
}

impl Stands {
    pub fn open(&self) -> bool {
        matches!(self, Stands::WithFirst | Stands::WithPerson)
    }
}

/// How an answer is carried out on the record that asks (`Sessions::answer_first`): as its owner does
/// what the person does to it.
pub type Act<'a> =
    &'a (dyn Fn(RecordAction) -> Pin<Box<dyn Future<Output = std::result::Result<(), Refused>> + Send + 'a>> + Sync);

impl HeardFirst {
    /// What it asks, in one piece: the question, or what is to be approved.
    pub fn asks(&self, l: Lang) -> String {
        self.approval.as_ref().map_or_else(|| self.question.clone(), |d| Approval::of(d).as_read(d, l))
    }

    /// What may be answered, when it offers a choice: a question's options, or an approval's that can be
    /// picked, as Janus words them.
    pub fn choices(&self, l: Lang) -> Vec<String> {
        let Some(d) = &self.approval else { return self.options.clone() };
        let hidden = Approval::of(d).hidden;
        permission::offered(&d["options"], l).into_iter().filter(|o| !o.disabled(hidden)).map(|o| o.label).collect()
    }

    /// `said` by `by`, who had it first, as what is done to the record that asks. An approval takes one
    /// of its options, which `said` begins with; what follows goes along as a message.
    pub fn answered_with(&self, said: &str, by: By, l: Lang) -> Result<RecordAction> {
        let said = said.trim();
        if said.is_empty() {
            bail!(tr!(l, "写上回答", "Say what the answer is"));
        }
        let Some(d) = &self.approval else {
            return Ok(RecordAction::Answer {
                key: self.key.clone(),
                subtask: self.subtask.clone(),
                answer: said.to_string(),
                note: String::new(),
                by,
            });
        };
        let (options, hidden) = (permission::offered(&d["options"], l), Approval::of(d).hidden);
        let Some((option, more)) = permission::picked(&options, said).filter(|(o, _)| !o.disabled(hidden)) else {
            let choices = self.choices(l).join(l.pick("、", ", "));
            bail!(tr!(
                l,
                "没有处理：这是审批，开头要写选哪一项，补充的话用逗号隔开接在后面。可选：{choices}",
                "Not decided: this is an approval, so begin with the option you pick, and put anything more after a comma. Options: {choices}"
            ));
        };
        Ok(RecordAction::Session(SessionAction::Approve {
            key: self.key.clone(),
            subtask: self.subtask.clone(),
            member: text(&d["member"]),
            allow: option.allows(),
            option: Some(option.id.clone()).filter(|id| !id.is_empty()),
            label: Some(option.name.clone()),
            note: String::new(),
            decided: Decided { by, name: self.first.dispatcher().into(), more: more.to_string() },
        }))
    }
}

impl Sessions {
    /// Request `key` of record `run`, when someone heard it before the person.
    pub fn heard_first(&self, run: &str, key: &str) -> Result<Option<HeardFirst>> {
        use EventKind as K;
        let kinds = [
            K::QuestionAsked,
            K::QuestionEscalated,
            K::QuestionReturned,
            K::QuestionAnswered,
            K::ApprovalRequested,
            K::ApprovalGranted,
            K::ApprovalDenied,
            K::DecisionWithdrawn,
        ];
        Ok(heard_first(&self.k.db.events_of_kinds(run, &kinds)?, key, self.k.language()))
    }

    /// The requests `chat` (a chat, or a Loop's session) has now, of any work it dispatched; everyone's
    /// without one.
    pub fn first_with(&self, chat: Option<&str>) -> Result<Vec<HeardFirst>> {
        let mut out = vec![];
        for asked in self.k.db.open_requests()? {
            let Some(d) = &asked.data else { continue };
            if FirstAsked::of(d).is_none_or(|first| chat.is_some_and(|c| !first.is(c))) {
                continue;
            }
            let heard = self.heard_first(&asked.record_id, &text(&d["key"]))?;
            out.extend(heard.filter(|q| q.stands == Stands::WithFirst));
        }
        Ok(out)
    }

    /// Whoever had request `key` of record `run`, one of `held`, first does not answer it: it waits for
    /// the person from now on, and `why` says so. False when they do not have it any more.
    pub fn return_first<H: Holder>(&self, held: &Registry<H>, run: &str, key: &str, why: Returned) -> Result<bool> {
        let _one = self.returning.lock().unwrap();
        let Some(q) = self.heard_first(run, key)?.filter(|q| q.stands == Stands::WithFirst) else {
            return Ok(false);
        };
        self.note(held, run, why.event(key, q.approval.is_some(), &q.first).subtask(&q.subtask))?;
        Ok(true)
    }

    /// `chat` (a chat, or a Loop's session) answers request `key` of record `run` with `said`, carried
    /// out by `act`. Only what went to it first is its to answer: a form is the person's alone, and so
    /// is whatever never went to it. How it stands then: someone may have answered before.
    pub async fn answer_first(&self, chat: &str, run: &str, key: &str, said: &str, act: Act<'_>) -> Result<Stands> {
        let l = self.k.language();
        let now = || -> Result<HeardFirst> {
            let q = self.heard_first(run, key)?.filter(|q| q.first.is(chat));
            q.with_context(|| tr!(l, "没有等你回答的提问或审批", "No question or approval waits for your answer there"))
        };
        let q = now()?;
        if !q.stands.open() {
            return Ok(q.stands);
        }
        let by = match self.k.db.record(chat)?.map(|r| r.kind) {
            Some(RecordKind::Solo(SoloKind::Loop)) => By::Loop,
            _ => By::Chat,
        };
        if let Err(refused) = act(q.answered_with(said, by, l)?).await {
            // Answered at the same moment by the person: theirs stands.
            let stands = now()?.stands;
            return match refused {
                _ if !stands.open() => Ok(stands),
                Refused::NotFound => bail!("没有记录 {run}"),
                Refused::Conflict(err) | Refused::Invalid(err) => Err(err),
            };
        }
        Ok(now()?.stands)
    }
}

fn heard_first(events: &[Event], key: &str, l: Lang) -> Option<HeardFirst> {
    use EventKind as K;
    let mine = |e: &&Event| e.data.as_ref().is_some_and(|d| d["key"] == key);
    let asks = |e: &&Event| matches!(e.kind(), K::QuestionEscalated | K::ApprovalRequested);
    let asked = events.iter().filter(mine).rfind(asks)?;
    let d = asked.data.as_ref()?;
    let first = FirstAsked::of(d)?;
    // A collaborator's own words are where it asked its lead.
    let own = events.iter().filter(mine).find(|e| e.kind() == K::QuestionAsked);
    let words = own.and_then(|e| e.data.as_ref()).filter(|_| d["question"].is_null()).unwrap_or(d);
    let stands = events.iter().filter(mine).filter(|e| e.seq > asked.seq).fold(Stands::WithFirst, |stands, e| {
        let options = &d["options"];
        let d = e.data.as_ref().unwrap_or(&Value::Null);
        match e.kind() {
            _ if !stands.open() => stands,
            K::QuestionReturned => Stands::WithPerson,
            K::QuestionAnswered => Stands::Answered { answer: text(&d["answer"]), by: text(&d["by"]) },
            K::ApprovalGranted | K::ApprovalDenied => {
                let picked = Some(permission::decided_on(options, d, l)).filter(|label| !label.is_empty());
                Stands::Answered { answer: picked.unwrap_or_else(|| e.text.clone()), by: text(&d["by"]) }
            }
            K::DecisionWithdrawn => Stands::Withdrawn,
            _ => stands,
        }
    });
    let approval = (asked.kind() == K::ApprovalRequested).then(|| d.clone());
    Some(HeardFirst {
        run: asked.record_id.clone(),
        key: key.to_string(),
        subtask: asked.subtask.clone().unwrap_or_default(),
        first,
        seq: asked.seq,
        question: text(&words["question"]),
        // An approval's options are the agent's own, not words to answer with.
        options: if approval.is_some() { vec![] } else { texts(&words["options"]) },
        recommend: text(&d["recommend"]),
        reason: text(&d["reason"]),
        approval,
        stands,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_model::testkit::{Log, ev};
    use serde_json::json;

    /// Two options of a kind are told apart in what may be answered; words that fit both decide nothing,
    /// and what is said back lists them.
    #[test]
    fn an_answer_that_fits_two_options_picks_neither() {
        let first = FirstAsked { chat: Some("c1".into()), name: "项目主控".into(), of_loop: None };
        let always = |id: &str, name: &str| json!({ "optionId": id, "name": name, "kind": "allow_always" });
        let options = json!([always("auto", "use auto mode"), always("edits", "auto-accept edits")]);
        let mut log = Log::default();
        log.add(ev("approval.requested").data(json!({ "key": "a1", "options": options, "firstAsked": first })));
        let q = heard_first(&log.events, "a1", Lang::Zh).unwrap();
        let both = ["始终允许（use auto mode）", "始终允许（auto-accept edits）"];
        assert_eq!(q.choices(Lang::Zh), both);
        let refused = q.answered_with("始终允许，去做吧", By::Chat, Lang::Zh).unwrap_err().to_string();
        assert!(both.iter().all(|o| refused.contains(o)), "{refused}");
        for said in [both[1], "auto-accept edits，去做吧"] {
            let picked = q.answered_with(said, By::Chat, Lang::Zh).unwrap();
            let RecordAction::Session(SessionAction::Approve { option, .. }) = picked else { panic!("{picked:?}") };
            assert_eq!(option.as_deref(), Some("edits"), "{said}");
        }
    }

    /// What an approval was answered with is the option as its card has it, whatever the agent named it.
    #[test]
    fn an_answered_approval_is_read_as_its_card_has_it() {
        let first = FirstAsked { chat: Some("c1".into()), name: "项目主控".into(), of_loop: None };
        let options = json!([{ "optionId": "once", "name": "Allow once", "kind": "allow_once" }]);
        let answered = |decided: serde_json::Value, l: Lang| {
            let mut log = Log::default();
            log.add(ev("approval.requested").data(json!({ "key": "a1", "options": options, "firstAsked": first })));
            log.add(ev("approval.granted").text("批准执行这一次").data(decided));
            match heard_first(&log.events, "a1", l).unwrap().stands {
                Stands::Answered { answer, .. } => answer,
                other => panic!("{other:?}"),
            }
        };
        let picked = json!({ "key": "a1", "option": "once", "label": "Allow once" });
        assert_eq!(answered(picked.clone(), Lang::Zh), "允许一次");
        assert_eq!(answered(picked, Lang::En), "Allow Once");
        assert_eq!(answered(json!({ "key": "a1" }), Lang::Zh), "批准执行这一次", "no option named");
    }
}
