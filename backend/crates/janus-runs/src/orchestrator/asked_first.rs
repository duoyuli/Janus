//! A run's questions for the person when a chat dispatched it: the chat hears them first and answers
//! what it can (`janus_ports::HearsFirst`), and what it does not answer comes to the person with why
//! (`question.returned`). The person can answer throughout; whoever answers first settles it.

use super::*;
use janus_model::session::first_asked::{FirstAsked, Returned};
use janus_session::action::By;
use janus_session::first_asked::Stands;

impl Runs {
    /// Who hears run `run`'s questions before the person; `None` when they go straight to them.
    pub(crate) fn first_asked(&self, run: &str) -> Option<FirstAsked> {
        self.asking.get()?.upgrade()?.first_asked(run)
    }

    /// Question `key` of run `run` is on record as its chat's to answer first: the chat is told.
    pub(crate) fn ask_first(&self, run: &str, key: &str) {
        if let Some(chats) = self.asking.get().and_then(|c| c.upgrade()) {
            chats.ask(run, key);
        }
    }

    /// The person answered question `key` of run `run`: the chat it was put to need not any more.
    pub(crate) fn answered_by_person(&self, run: &str, key: &str) {
        if let Some(chats) = self.asking.get().and_then(|c| c.upgrade()) {
            chats.answered(run, key);
        }
    }

    /// The chat that had question `key` of run `run` first does not answer it: it waits for the person
    /// from now on, and `why` says so. False when it is not with the chat any more.
    pub fn question_returned(&self, run: &str, key: &str, why: Returned) -> Result<bool> {
        let _one = self.returning.lock().unwrap();
        let Some(q) = self.sessions.heard_first(run, key)?.filter(|q| q.stands == Stands::WithChat) else {
            return Ok(false);
        };
        self.sessions.note(&self.registry, run, why.event(key, &q.first).subtask(&q.subtask))?;
        Ok(true)
    }

    /// Chat `chat` answers question `key` of run `run` with its agent's own words. Only a question that
    /// went to it first is its to answer: an approval or a form is the person's alone, and so is a
    /// question that never went to the chat. How it stands then: someone may have answered before.
    pub async fn answer_from_chat(self: &Arc<Self>, chat: &str, run: &str, key: &str, answer: &str) -> Result<Stands> {
        let stands = |of: &str| -> Result<Stands> {
            let q = self.sessions.heard_first(of, key)?.filter(|q| q.first.chat == chat);
            q.map(|q| q.stands).with_context(|| format!("没有等你回答的问题：{key}"))
        };
        let before = stands(run)?;
        if !before.open() {
            return Ok(before);
        }
        let subtask = self.sessions.heard_first(run, key)?.map(|q| q.subtask).unwrap_or_default();
        let action = RecordAction::Answer {
            key: key.to_string(),
            subtask,
            answer: answer.to_string(),
            note: String::new(),
            by: By::Chat,
        };
        if let Err(refused) = self.act_on_run(run, &action).await {
            // Answered at the same moment by the person: theirs stands.
            let now = stands(run)?;
            return match refused {
                _ if !now.open() => Ok(now),
                Refused::NotFound => bail!("没有任务 {run}"),
                Refused::Conflict(err) | Refused::Invalid(err) => Err(err),
            };
        }
        stands(run)
    }
}
