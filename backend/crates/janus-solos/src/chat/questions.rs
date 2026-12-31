//! The questions and approvals a chat or a Loop hears before the person: those of the work it handed
//! out. Each is put to its agent as a message, which answers it with `send` or leaves it; and
//! whatever keeps it from answering sends the request on to the person with why, so none is left with
//! nobody (`Sessions::return_first`).

use crate::Solos;
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::text::one_line;
use janus_base::tr;
use janus_kernel::records::numbers::NumbersDb;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_library::loops::{LoopDef, LoopState};
use janus_model::dispatch::{HandedBack, HandedTo, HandedWhy};
use janus_model::quote::{quoted, quoted_note};
use janus_model::record::events::EventKind;
use janus_model::record::status::RecordStatus;
use janus_model::record::{Actor, LogOwner, RecordKind, SoloKind};
use janus_model::session::first_asked::{FirstAsked, Returned};
use janus_model::session::number;
use janus_model::solo::ops::resumes_after;
use janus_session::action::{By, RecordAction};
use janus_session::first_asked::{HeardFirst, Stands};
use janus_session::history::reached_at;
use janus_session::{RecordSnapshot, Sender, row_title};
use serde::Deserialize;
use std::future::Future;
use std::pin::Pin;

impl janus_ports::HearsFirst for Solos {
    fn first_asked(&self, record: &str) -> Option<FirstAsked> {
        janus_base::config::logged(self.hears_first(record), "reading who hears a record's requests first").flatten()
    }

    fn ask(&self, record: &str, key: &str) {
        let Some(solos) = self.me.upgrade() else { return };
        let (record, key) = (record.to_string(), key.to_string());
        tokio::spawn(async move {
            let why = match solos.put_question(&record, &key).await {
                Ok(None) => return,
                Ok(Some(HandedTo::Told)) => {
                    // A turn that takes long, or a queue for a seat, must not leave the work waiting on nobody.
                    tokio::time::sleep(solos.sessions.cfg.stall_after).await;
                    Returned::TookLong
                }
                Ok(Some(HandedTo::Left | HandedTo::Stopped | HandedTo::Gone)) => solos.cannot_answer(&record, &key),
                Err(err) => {
                    janus_base::config::log(format!("request {key} of {record} not put to who handed it out: {err:#}"));
                    solos.cannot_answer(&record, &key)
                }
            };
            solos.give_back(&record, &key, why);
        });
    }

    fn answered(&self, record: &str, key: &str) {
        janus_base::config::logged(self.say_answered(record, key), "telling a chat its request was answered");
    }
}

impl Solos {
    /// Who handed record `record` out, when they can answer it: their session can be opened, their Agent
    /// has quota, and the person has not taken the record over.
    fn hears_first(&self, record: &str) -> Result<Option<FirstAsked>> {
        let Some(row) = self.k.db.record(record)? else { return Ok(None) };
        let first = match row.origin.loop_id() {
            Some(id) => self.loop_hears(&row, id)?,
            None => match self.k.db.heard_by(&row)? {
                Some(chat) => Some(FirstAsked { name: lead_name(&chat)?, chat: Some(chat.id), of_loop: None }),
                None => None,
            },
        };
        let Some(chat) = first.as_ref().and_then(|f| f.chat.as_deref()) else { return Ok(None) };
        Ok(if self.waits_for_quota_of(chat)? { None } else { first })
    }

    /// Loop `id`, which handed `row` out: one the person paused does not wake by itself, nor does any
    /// while the project hub cannot work (`loops_stopped`).
    fn loop_hears(&self, row: &RecordRow, id: &str) -> Result<Option<FirstAsked>> {
        let Some(def) = self.k.db.get::<LoopDef>(id)? else { return Ok(None) };
        let Some(solo) = self.k.db.record(&def.solo)? else { return Ok(None) };
        let hears = def.state != LoopState::Paused
            && self.loops_stopped(self.k.language()).is_none()
            && resumes_after(SoloKind::Loop, solo.status).is_ok()
            && !self.k.db.taken_over(&row.id)?;
        let name = lead_name(&solo)?;
        Ok(hears.then(|| FirstAsked { name, of_loop: Some(def.title()), chat: Some(def.solo) }))
    }

    /// Put request `key` of record `record` to the chat or the Loop it goes to first; `None` when it is
    /// not theirs to answer any more.
    async fn put_question(&self, record: &str, key: &str) -> Result<Option<HandedTo>> {
        let Some(q) = self.sessions.heard_first(record, key)?.filter(|q| q.stands == Stands::WithFirst) else {
            return Ok(None);
        };
        let Some(place) = q.first.chat.as_deref() else { return Ok(None) };
        let row = self.k.db.record(record)?.context("没有这个任务")?;
        let to = self.k.db.record(place)?.context("没有这个对话")?;
        let lang = RecordSnapshot::of(&to.snapshot)?.language;
        let handed = HandedBack {
            id: row.id.clone(),
            title: row_title(&row, lang),
            who: self.library.who_does(&row, lang)?,
            why: HandedWhy::Asked,
            until: q.seq,
            said: q.asks(lang),
            key: Some(q.key.clone()),
        };
        let n = self.k.db.number_of(place, record, key)?.context("这个提问没有编号")?;
        let of_loop = to.kind == RecordKind::Solo(SoloKind::Loop);
        let words = |l: Lang| question_words(&q, &handed, n, of_loop, l);
        Ok(Some(self.tell_dispatcher(place, &handed, &words).await?))
    }

    /// Why whoever had request `key` of record `record` could not be told of it.
    fn cannot_answer(&self, record: &str, key: &str) -> Returned {
        let place = self.sessions.heard_first(record, key).ok().flatten().and_then(|q| q.first.chat);
        match place.map(|place| self.waits_for_quota_of(&place)) {
            Some(Ok(true)) => Returned::OutOfQuota,
            _ => Returned::Gone,
        }
    }

    fn give_back(&self, record: &str, key: &str, why: Returned) {
        let gave = match self.k.db.record(record) {
            Ok(Some(row)) if row.kind == RecordKind::Goal => self.runs.question_returned(record, key, why),
            Ok(_) => self.sessions.return_first(&self.registry, record, key, why),
            Err(err) => Err(err),
        };
        janus_base::config::logged(gave, "giving a request back to the person");
    }

    /// Give back the requests `place` (a chat, or a Loop's session) has that `left` says it does not
    /// answer.
    fn give_back_those(&self, place: &str, why: Returned, left: impl Fn(&HeardFirst) -> Result<bool>) -> Result<()> {
        for q in self.sessions.first_with(Some(place))? {
            if left(&q)? {
                self.give_back(&q.run, &q.key, why);
            }
        }
        Ok(())
    }

    /// After a restart: no turn that was at a question goes on by itself, so the person is asked. Whoever
    /// had it still reads what was left for them, and may still answer.
    pub fn return_questions(&self) -> Result<()> {
        for q in self.sessions.first_with(None)? {
            self.give_back(&q.run, &q.key, Returned::Restarted);
        }
        Ok(())
    }

    /// What happened to a chat that may have requests to answer: a turn that read one ended without an
    /// answer, or it is not there to answer any more.
    pub(crate) fn questions_heard(&self, what: Happened<'_>) {
        match what {
            Happened::ChatReplied { id, .. } => self.unanswered_turn(id),
            Happened::ChatBrokeOff { id, error } => self.answerer_broke_off(id, error),
            Happened::Status { id, owner: LogOwner::Solo, status: RecordStatus::Cancelled }
            | Happened::BecameGoal(id) => self.give_back_all(id, Returned::Gone),
            Happened::Gone(row) if matches!(row.kind, RecordKind::Solo(SoloKind::Chat | SoloKind::Loop)) => {
                self.give_back_all(&row.id, Returned::Gone)
            }
            _ => {}
        }
    }

    /// A turn of `place` ended: what its agent read and did not answer is the person's.
    pub(crate) fn unanswered_turn(&self, place: &str) {
        let read = |q: &HeardFirst| Ok(self.told_of(place, q)?.is_some_and(|told| told.read));
        let gave = self.give_back_those(place, Returned::Unanswered, read);
        janus_base::config::logged(gave, "giving requests back to the person");
    }

    /// The session of `place` broke off on `error`.
    pub(crate) fn answerer_broke_off(&self, place: &str, error: &str) {
        let quota = janus_base::problem::agent::out_of_quota(error);
        self.give_back_all(place, if quota { Returned::OutOfQuota } else { Returned::Gone });
    }

    /// `place` answers nothing now, and `why`: all it has is the person's.
    pub(crate) fn give_back_all(&self, place: &str, why: Returned) {
        let gave = self.give_back_those(place, why, |_| Ok(true));
        janus_base::config::logged(gave, "giving requests back to the person");
    }

    /// Whether request `q` was put to `place`, and its agent read it.
    fn told_of(&self, place: &str, q: &HeardFirst) -> Result<Option<Told>> {
        let events = self
            .k
            .db
            .events_of_kinds(place, &[EventKind::UserMessage, EventKind::MessageRouted, EventKind::MessageDelivered])?;
        let put = events.iter().position(|e| {
            let handed = e.data.as_ref().and_then(|d| HandedBack::deserialize(&d["handed"]).ok());
            e.kind() == EventKind::UserMessage
                && handed.is_some_and(|h| h.id == q.run && h.key.as_ref() == Some(&q.key))
        });
        Ok(put.map(|i| {
            let msg = events[i].data.as_ref().and_then(|d| d["id"].as_str()).unwrap_or_default();
            Told { read: reached_at(msg, &events[i + 1..]).is_some() }
        }))
    }

    /// The person answered request `key` of record `record` where it was asked: whoever had it first reads
    /// that with what they are told next. No turn starts for it, as there is nothing left to do.
    fn say_answered(&self, record: &str, key: &str) -> Result<()> {
        let Some(q) = self.sessions.heard_first(record, key)? else { return Ok(()) };
        let Stands::Answered { answer, .. } = &q.stands else { return Ok(()) };
        let Some(place) = q.first.chat.as_deref() else { return Ok(()) };
        if self.told_of(place, &q)?.is_none() {
            return Ok(());
        }
        let row = self.k.db.record(record)?.context("没有这个任务")?;
        let Some(to) = self.k.db.record(place)? else { return Ok(()) };
        let l = RecordSnapshot::of(&to.snapshot)?.language;
        let named = self.k.db.number_of(place, record, key)?.map(number::named).unwrap_or_default();
        let (title, asks) = (row_title(&row, l), quoted(&one_line(&q.asks(l), 200)));
        let words = match q.approval.is_some() {
            true => tr!(
                l,
                "「{title}」要批准的 {named}，用户已经直接决定了：{answer}\n不用再答，也不用再问用户。它要批准的是：\n{asks}",
                "The user decided {named}, the approval “{title}” asked for, themselves: {answer}\nNo need to answer it or ask them again. What it asked for:\n{asks}"
            ),
            false => tr!(
                l,
                "「{title}」问的 {named}，用户已经直接回答了：{answer}\n不用再答，也不用再问用户。它问的是：\n{asks}",
                "The user has answered {named}, which “{title}” asked, themselves: {answer}\nNo need to answer it or ask them again. What it asked:\n{asks}"
            ),
        };
        match self.solo(place) {
            Some(solo) => {
                let m = self.sessions.post_message(&*solo, Sender::Janus, "lead", "", &words, &[]);
                self.sessions.leave_note(&*solo, "lead", m);
                Ok(())
            }
            None => self.sessions.record_message(place, Actor::Janus, "lead", &words),
        }
    }

    /// The answer of `place` (a chat, or a Loop's session) to request `n` of those put to it, and what its
    /// agent reads of it. Only what was put to it has a number there; a question of its own is not its to
    /// answer.
    pub(crate) async fn answer_numbered(&self, place: &str, n: i64, answer: &str, l: Lang) -> Result<String> {
        let named = number::named(n);
        let Some(asked) = self.k.db.numbered(place, n)? else {
            bail!(tr!(
                l,
                "没有 {named}：照抄消息里给出的编号",
                "There is no {named}: copy the number as a message gave it"
            ));
        };
        if asked.record_id == place {
            bail!(tr!(
                l,
                "{named} 是你自己问用户的，不是问你的",
                "{named} is your own to the person, not one put to you"
            ));
        }
        self.answer_question(place, &asked.record_id, &asked.key, answer, l).await
    }

    /// The answer of `place` to request `key` of record `record`, and what its agent reads of it.
    pub(crate) async fn answer_question(
        &self,
        place: &str,
        record: &str,
        key: &str,
        answer: &str,
        l: Lang,
    ) -> Result<String> {
        let row = self.k.db.record(record)?.with_context(|| tr!(l, "没有「{record}」", "There is no “{record}”"))?;
        let stands = match row.kind {
            RecordKind::Goal => self.runs.answer_from_chat(place, record, key, answer).await?,
            RecordKind::Solo(_) => {
                let solos = self.me.upgrade().context("Janus is stopping")?;
                let (solos, row) = (&solos, &row);
                let act = |action: RecordAction| {
                    let act: Pin<Box<dyn Future<Output = _> + Send>> =
                        Box::pin(async move { solos.act_on_solo(row, &action).await });
                    act
                };
                self.sessions.answer_first(place, record, key, answer, &act).await?
            }
        };
        Ok(match stands {
            Stands::Answered { by, .. } if By::parse(&by).is_some_and(By::agent) => {
                tr!(l, "已经答给对方。", "Your answer went to whoever asked.")
            }
            Stands::Answered { answer, .. } => {
                tr!(
                    l,
                    "用户先答了，以用户的回答为准：{answer}",
                    "The person answered first, and theirs stands: {answer}"
                )
            }
            Stands::Withdrawn => {
                tr!(l, "对方已经撤回，不用答了。", "It was withdrawn; it needs no answer.")
            }
            Stands::WithFirst | Stands::WithPerson => {
                bail!(tr!(l, "没有答成，再试一次。", "The answer did not go through; try again."))
            }
        })
    }
}

/// A request that was put to a chat or a Loop.
struct Told {
    /// Its agent read it.
    read: bool,
}

fn lead_name(row: &RecordRow) -> Result<String> {
    let snapshot = RecordSnapshot::of(&row.snapshot)?;
    Ok(snapshot.members().iter().find(|m| m.lead).map(|m| m.name.clone()).unwrap_or_default())
}

/// Request `q` as the agent of a chat or a Loop (`of_loop`) reads it, number `n` there, and how to answer
/// it.
fn question_words(q: &HeardFirst, of: &HandedBack, n: i64, of_loop: bool, l: Lang) -> String {
    let named = number::named(n);
    let (title, id, who, note) = (&of.title, &of.id, &of.who, quoted_note(l));
    let mut words = match q.approval.is_some() {
        true => tr!(
            l,
            "你派出的「{title}」（{id}，{who}）要批准才能往下做，先问你（{named}）。{note}",
            "“{title}” ({id}, {who}), which you dispatched, needs an approval to go on and asks you first ({named}). {note}"
        ),
        false => tr!(
            l,
            "你派出的「{title}」（{id}，{who}）有问题，先问你（{named}）。{note}",
            "“{title}” ({id}, {who}), which you dispatched, has a question and asks you first ({named}). {note}"
        ),
    };
    let mut asks = of.said.clone();
    let options = q.choices(l);
    if !options.is_empty() {
        let options: Vec<String> = options.iter().map(|o| format!("- {o}")).collect();
        asks.push_str(&tr!(l, "\n选项：\n{}", "\nOptions:\n{}", options.join("\n")));
    }
    if !q.recommend.is_empty() {
        asks.push_str(&tr!(l, "\n对方的建议：{}", "\nThey suggest: {}", q.recommend));
    }
    if !q.reason.is_empty() {
        asks.push_str(&tr!(l, "\n为什么问：{}", "\nWhy they ask: {}", q.reason));
    }
    words.push_str(&format!("\n\n{}\n\n", quoted(&asks)));
    words.push_str(&how_to_answer(&named, q.approval.is_some(), of_loop, l));
    words
}

/// How a chat or a Loop answers the request called `named`: the one place that names the tool.
fn how_to_answer(named: &str, approval: bool, of_loop: bool, l: Lang) -> String {
    let text = match approval {
        true => l.pick(
            "text 开头写选哪一项，要补充的用逗号隔开接着写",
            "`text` begins with the option you pick, with anything more after a comma",
        ),
        false => l.pick("text 写回答", "the answer as `text`"),
    };
    let how = tr!(
        l,
        "你定得下来，就用 send 回答：to 写 {named}，{text}。",
        "If you can settle it, answer with send: `to` {named}, {text}."
    );
    let rest = match of_loop {
        true => l.pick(
            "定不下来就不答，它会转给用户，不用再用 ask 问一遍。用户直接答了的，以用户的为准。",
            " If not, leave it: it goes to the user, so do not ask them again with ask. If they answer it themselves, theirs stands.",
        ),
        false => l.pick(
            "定不下来就在这里问用户，不要替他猜；你这一轮没答，它也会到用户那里。用户直接答了的，以用户的为准。",
            " If not, ask the user here, and do not guess for them; what you leave unanswered this turn goes to them too. If they answer it themselves, theirs stands.",
        ),
    };
    format!("{how}{rest}")
}
