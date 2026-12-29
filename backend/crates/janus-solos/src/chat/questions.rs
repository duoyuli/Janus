//! The questions a chat hears before the person: those of the runs it dispatched. Each is put to its
//! agent as a message, which answers it with `dispatch`, or asks the person here; and whatever keeps it
//! from answering sends the question on to the person with why, so no question is left with nobody
//! (`GoalRuns::question_returned`).

use crate::Solos;
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::text::one_line;
use janus_base::tr;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_model::dispatch::{HandedBack, HandedTo, HandedWhy};
use janus_model::record::events::EventKind;
use janus_model::record::status::RecordStatus;
use janus_model::record::{Actor, LogOwner, RecordKind, SoloKind};
use janus_model::session::first_asked::{FirstAsked, Returned};
use janus_session::action::By;
use janus_session::first_asked::{HeardFirst, Stands};
use janus_session::history::reached_at;
use janus_session::{RecordSnapshot, Sender, row_title};
use serde::Deserialize;

impl janus_ports::HearsFirst for Solos {
    fn first_asked(&self, run: &str) -> Option<FirstAsked> {
        janus_base::config::logged(self.hears_first(run), "reading who hears a run's questions first").flatten()
    }

    fn ask(&self, run: &str, key: &str) {
        let Some(solos) = self.me.upgrade() else { return };
        let (run, key) = (run.to_string(), key.to_string());
        tokio::spawn(async move {
            let why = match solos.put_question(&run, &key).await {
                Ok(None) => return,
                Ok(Some(HandedTo::Told)) => {
                    // A turn that takes long, or a queue for a seat, must not leave a team waiting on nobody.
                    tokio::time::sleep(solos.sessions.cfg.stall_after).await;
                    Returned::TookLong
                }
                Ok(Some(HandedTo::Left | HandedTo::Stopped | HandedTo::Gone)) => solos.cannot_answer(&run, &key),
                Err(err) => {
                    janus_base::config::log(format!("question {key} of {run} not put to its chat: {err:#}"));
                    solos.cannot_answer(&run, &key)
                }
            };
            solos.give_back(&run, &key, why);
        });
    }

    fn answered(&self, run: &str, key: &str) {
        janus_base::config::logged(self.say_answered(run, key), "telling a chat its question was answered");
    }
}

impl Solos {
    /// The chat that dispatched run `run`, when it can answer the run's questions: it can be opened, its
    /// Agent has quota, and the person has not taken the run over.
    fn hears_first(&self, run: &str) -> Result<Option<FirstAsked>> {
        let Some(row) = self.k.db.record(run)? else { return Ok(None) };
        let Some(chat) = self.k.db.heard_by(&row)? else { return Ok(None) };
        if self.waits_for_quota_of(&chat.id)? {
            return Ok(None);
        }
        let name = lead_name(&chat)?;
        Ok(Some(FirstAsked { chat: chat.id, name }))
    }

    /// Put question `key` of run `run` to the chat it goes to first; `None` when it is not the chat's
    /// to answer any more.
    async fn put_question(&self, run: &str, key: &str) -> Result<Option<HandedTo>> {
        let Some(q) = self.sessions.heard_first(run, key)?.filter(|q| q.stands == Stands::WithChat) else {
            return Ok(None);
        };
        let row = self.k.db.record(run)?.context("没有这个任务")?;
        let chat = self.k.db.record(&q.first.chat)?.context("没有这个对话")?;
        let lang = RecordSnapshot::of(&chat.snapshot)?.language;
        let handed = HandedBack {
            id: row.id.clone(),
            title: row_title(&row, lang),
            who: self.library.who_does(&row, lang)?,
            why: HandedWhy::Asked,
            until: q.seq,
            said: q.question.clone(),
            key: Some(q.key.clone()),
        };
        let words = |lang: Lang| question_words(&q, &handed, lang);
        Ok(Some(self.tell_dispatcher(&q.first.chat, &handed, &words).await?))
    }

    /// Why chat of question `key` of run `run` could not be told of it.
    fn cannot_answer(&self, run: &str, key: &str) -> Returned {
        let chat = self.sessions.heard_first(run, key).ok().flatten().map(|q| q.first.chat);
        match chat.map(|chat| self.waits_for_quota_of(&chat)) {
            Some(Ok(true)) => Returned::OutOfQuota,
            _ => Returned::Gone,
        }
    }

    fn give_back(&self, run: &str, key: &str, why: Returned) {
        janus_base::config::logged(self.runs.question_returned(run, key, why), "giving a question back to the person");
    }

    /// Give back the questions of chat `chat` that `left` says it does not answer.
    fn give_back_those(&self, chat: &str, why: Returned, left: impl Fn(&HeardFirst) -> Result<bool>) -> Result<()> {
        for q in self.sessions.questions_with(Some(chat))? {
            if left(&q)? {
                self.give_back(&q.run, &q.key, why);
            }
        }
        Ok(())
    }

    /// After a restart: no turn that was at a question goes on by itself, so the person is asked. The
    /// chat still reads what was left for it, and may still answer.
    pub fn return_questions(&self) -> Result<()> {
        for q in self.sessions.questions_with(None)? {
            self.give_back(&q.run, &q.key, Returned::Restarted);
        }
        Ok(())
    }

    /// What happened to a chat that may have questions to answer: a turn that read one ended without an
    /// answer, or the chat is not there to answer any more.
    pub(crate) fn questions_heard(&self, what: Happened<'_>) {
        let gave = match what {
            Happened::ChatReplied { id, .. } => {
                self.give_back_those(id, Returned::Unanswered, |q| Ok(self.told_of(q)?.is_some_and(|told| told.read)))
            }
            Happened::ChatBrokeOff { id, error } => {
                let quota = janus_base::problem::agent::out_of_quota(error);
                self.give_back_those(id, if quota { Returned::OutOfQuota } else { Returned::Gone }, |_| Ok(true))
            }
            Happened::Status { id, owner: LogOwner::Solo, status: RecordStatus::Cancelled }
            | Happened::BecameGoal(id) => self.give_back_those(id, Returned::Gone, |_| Ok(true)),
            Happened::Gone(row) if row.kind == RecordKind::Solo(SoloKind::Chat) => {
                self.give_back_those(&row.id, Returned::Gone, |_| Ok(true))
            }
            _ => Ok(()),
        };
        janus_base::config::logged(gave, "giving a chat's questions back to the person");
    }

    /// Whether question `q` was put to its chat, and its agent read it.
    fn told_of(&self, q: &HeardFirst) -> Result<Option<Told>> {
        let events = self.k.db.events_of_kinds(
            &q.first.chat,
            &[EventKind::UserMessage, EventKind::MessageRouted, EventKind::MessageDelivered],
        )?;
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

    /// The person answered question `key` of run `run` where it was asked: its chat reads that with what
    /// it is told next. No turn starts for it, as there is nothing left to do.
    fn say_answered(&self, run: &str, key: &str) -> Result<()> {
        let Some(q) = self.sessions.heard_first(run, key)? else { return Ok(()) };
        let Stands::Answered { answer, .. } = &q.stands else { return Ok(()) };
        if self.told_of(&q)?.is_none() {
            return Ok(());
        }
        let row = self.k.db.record(run)?.context("没有这个任务")?;
        let Some(chat) = self.k.db.record(&q.first.chat)? else { return Ok(()) };
        let l = RecordSnapshot::of(&chat.snapshot)?.language;
        let words = tr!(
            l,
            "「{}」问的「{}」，用户已经直接回答了：{answer}\n不用再答，也不用再问用户。",
            "The person has answered “{1}”, which “{0}” asked, themselves: {answer}\nNo need to answer it or ask them again.",
            row_title(&row, l),
            one_line(&q.question, 200)
        );
        match self.solo(&chat.id) {
            Some(solo) => {
                let m = self.sessions.post_message(&*solo, Sender::Janus, "lead", "", &words, &[]);
                self.sessions.leave_note(&*solo, "lead", m);
                Ok(())
            }
            None => self.sessions.record_message(&chat.id, Actor::Janus, "lead", &words),
        }
    }

    /// Chat `chat`'s answer to question `key` of run `run` (`dispatch` with `question`), and what its agent reads of it.
    pub(crate) async fn answer_question(
        &self,
        chat: &str,
        run: &str,
        key: &str,
        answer: &str,
        l: Lang,
    ) -> Result<String> {
        if answer.trim().is_empty() {
            bail!(tr!(l, "写上回答", "Say what the answer is"));
        }
        Ok(match self.runs.answer_from_chat(chat, run, key, answer.trim()).await? {
            Stands::Answered { by, .. } if by == By::Chat.as_str() => {
                tr!(l, "已经答给对方。", "Your answer went to whoever asked.")
            }
            Stands::Answered { answer, .. } => {
                tr!(l, "用户先答了，以他的回答为准：{answer}", "The person answered first, and theirs stands: {answer}")
            }
            Stands::Withdrawn => {
                tr!(l, "对方已经撤回这个问题，不用答了。", "The question was withdrawn; it needs no answer.")
            }
            Stands::WithChat | Stands::WithPerson => {
                bail!(tr!(l, "没有答成，再试一次。", "The answer did not go through; try again."))
            }
        })
    }
}

/// A question that was put to its chat.
struct Told {
    /// Its agent read it.
    read: bool,
}

fn lead_name(row: &RecordRow) -> Result<String> {
    let snapshot = RecordSnapshot::of(&row.snapshot)?;
    Ok(snapshot.members().iter().find(|m| m.lead).map(|m| m.name.clone()).unwrap_or_default())
}

/// Question `q` as the chat's agent reads it, and how to answer it.
fn question_words(q: &HeardFirst, of: &HandedBack, l: Lang) -> String {
    let mut words = tr!(
        l,
        "你派出的「{}」（{}，{}）要问用户，先问你：\n{}",
        "“{}” ({}, {}), which you dispatched, has a question for the person and asks you first:\n{}",
        of.title,
        of.id,
        of.who,
        q.question
    );
    if !q.options.is_empty() {
        let options: Vec<String> = q.options.iter().map(|o| format!("- {o}")).collect();
        words.push_str(&tr!(l, "\n选项：\n{}", "\nOptions:\n{}", options.join("\n")));
    }
    if !q.recommend.is_empty() {
        words.push_str(&tr!(l, "\n对方的建议：{}", "\nThey suggest: {}", q.recommend));
    }
    if !q.reason.is_empty() {
        words.push_str(&tr!(l, "\n为什么问：{}", "\nWhy they ask: {}", q.reason));
    }
    words.push_str(&tr!(
        l,
        "\n\n照用户说过的话定得下来，就用 dispatch 回答：id 写 {}，question 写 {}，goal 写回答。定不下来就在这里问用户，不要替他猜；你这一轮没答，问题也会到用户那里。用户直接答了的，以他为准。",
        "\n\nIf what the person told you settles it, answer with dispatch: `id` {}, `question` {}, the answer as `goal`. If not, ask the person here, and do not guess for them; what you leave unanswered this turn goes to them too. If they answer it themselves, theirs stands.",
        of.id,
        q.key
    ));
    words
}
