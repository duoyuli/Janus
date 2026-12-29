//! The questions a chat hears before the person: those of the runs it dispatched (`FirstAsked`), as the
//! runs' logs have them. Where one stands is read from its events: with the chat, come back to the
//! person (`question.returned`), or settled.

use crate::Sessions;
use anyhow::Result;
use janus_kernel::records::RecordsDb;
use janus_model::json::{text, texts};
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::session::first_asked::FirstAsked;
use serde_json::Value;

/// A question a chat heard first.
#[derive(Clone, Debug, PartialEq)]
pub struct HeardFirst {
    pub run: String,
    pub key: String,
    /// The subtask whose collaborator asks; empty for the lead's own.
    pub subtask: String,
    pub first: FirstAsked,
    /// Where the question is in the run's log.
    pub seq: i64,
    pub question: String,
    pub options: Vec<String>,
    pub recommend: String,
    pub reason: String,
    pub stands: Stands,
}

/// Where such a question stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Stands {
    /// The chat has it.
    WithChat,
    /// It waits for the person; the chat may still answer it.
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
        matches!(self, Stands::WithChat | Stands::WithPerson)
    }
}

impl Sessions {
    /// Question `key` of run `run`, when a chat heard it first.
    pub fn heard_first(&self, run: &str, key: &str) -> Result<Option<HeardFirst>> {
        use EventKind as K;
        let kinds =
            [K::QuestionAsked, K::QuestionEscalated, K::QuestionReturned, K::QuestionAnswered, K::DecisionWithdrawn];
        Ok(heard_first(&self.k.db.events_of_kinds(run, &kinds)?, key))
    }

    /// The questions chat `chat` has now, of any run it dispatched; every chat's without one.
    pub fn questions_with(&self, chat: Option<&str>) -> Result<Vec<HeardFirst>> {
        let mut out = vec![];
        for asked in self.k.db.open_requests()? {
            let Some(d) = &asked.data else { continue };
            if FirstAsked::of(d).is_none_or(|first| chat.is_some_and(|c| c != first.chat)) {
                continue;
            }
            let heard = self.heard_first(&asked.record_id, &text(&d["key"]))?;
            out.extend(heard.filter(|q| q.stands == Stands::WithChat));
        }
        Ok(out)
    }
}

fn heard_first(events: &[Event], key: &str) -> Option<HeardFirst> {
    let mine = |e: &&Event| e.data.as_ref().is_some_and(|d| d["key"] == key);
    let asked = events.iter().filter(mine).rfind(|e| e.kind() == EventKind::QuestionEscalated)?;
    let d = asked.data.as_ref()?;
    let first = FirstAsked::of(d)?;
    // A collaborator's own words are where it asked its lead.
    let own = events.iter().filter(mine).find(|e| e.kind() == EventKind::QuestionAsked);
    let words = own.and_then(|e| e.data.as_ref()).filter(|_| d["question"].is_null()).unwrap_or(d);
    let stands = events.iter().filter(mine).filter(|e| e.seq > asked.seq).fold(Stands::WithChat, |stands, e| {
        let d = e.data.as_ref().unwrap_or(&Value::Null);
        match e.kind() {
            _ if !stands.open() => stands,
            EventKind::QuestionReturned => Stands::WithPerson,
            EventKind::QuestionAnswered => Stands::Answered { answer: text(&d["answer"]), by: text(&d["by"]) },
            EventKind::DecisionWithdrawn => Stands::Withdrawn,
            _ => stands,
        }
    });
    Some(HeardFirst {
        run: asked.record_id.clone(),
        key: key.to_string(),
        subtask: asked.subtask.clone().unwrap_or_default(),
        first,
        seq: asked.seq,
        question: text(&words["question"]),
        options: texts(&words["options"]),
        recommend: text(&d["recommend"]),
        reason: text(&d["reason"]),
        stands,
    })
}
