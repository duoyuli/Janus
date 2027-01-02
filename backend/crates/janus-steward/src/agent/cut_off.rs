//! A turn of the conversation's agent that ended before its answer: it failed, or Janus stopped (quit,
//! or ended by something else). What it had done by then is put into the conversation, for the
//! person to see and for the agent not to do again; and as Janus starts, the person's messages that
//! had no answer yet are asked again, those from the app and those from a chat channel by the same rules
//! (`Steward::ask_again`).

use crate::Steward;
use crate::channels::WAITS_FOR;
use crate::store::activity::{Activity, ActivityData};
use crate::store::channels::{ChannelsDb, Delivery};
use crate::store::{Message, MessageKind, StewardDb, Via};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::now_ms;
use std::sync::Arc;

/// Message `by`: a turn did something and ended without an answer, `why` in words.
pub(super) fn cut_off(by: String, why: String, at: i64) -> Message {
    Message {
        id: by,
        kind: MessageKind::CutOff,
        text: why,
        at,
        via: Via::App,
        images: vec![],
        files: vec![],
        passed_on: None,
        note: String::new(),
        looked: vec![],
        pages: vec![],
        calls: vec![],
    }
}

/// `e` as the agent reads what it did: a command whole, for it to know which.
fn done_line(e: &Activity, l: Lang) -> String {
    let line = match &e.data {
        ActivityData::Ran(r) => crate::view::ran_whole(r, l),
        _ => crate::view::activity_line(e, l),
    };
    if e.undone_at.is_some() { tr!(l, "{line}（已撤销）", "{line} (undone since)") } else { line }
}

impl Steward {
    /// When the service starts: what was waiting when it stopped goes on, in the channels and in the
    /// app. First what a turn cut off had done is written down, so that whoever is asked again is told.
    pub fn conversation_resume(self: &Arc<Self>) -> Result<()> {
        // A draft being sent as Janus stopped was sent or was not: known before anything is asked again.
        self.settle_sending_drafts()?;
        self.note_cut_off()?;
        self.drop_half_fetched();
        janus_base::config::logged(self.drop_copies_left(), "copies of files left over");
        let channels = self.channels_resume();
        let ready = self.steward_set_up().is_ok();
        for (said, again) in self.k.db.unanswered()?.into_iter().filter(|(m, _)| m.via == Via::App) {
            if !ready {
                self.k.db.set_outbox(&said.id, Via::App, Delivery::Interrupted, now_ms())?;
            } else if self.ask_again(&said, again, said.at)? {
                self.answer_in_app(said);
            }
        }
        channels
    }

    /// Whether message `said`, without an answer as Janus starts, is asked again, and that noted: once
    /// (`again`: it was already), so a message that brings Janus down does not do it at every start;
    /// and only a while after `at`, from when the person waits for it.
    pub(crate) fn ask_again(&self, said: &Message, again: bool, at: i64) -> Result<bool> {
        let empty = !said.has_words() && said.images.is_empty() && said.files.is_empty();
        let ask = !again && !empty && now_ms() - at <= WAITS_FOR;
        let noted = if ask { Delivery::Again } else { Delivery::Interrupted };
        self.k.db.set_outbox(&said.id, said.via, noted, now_ms())?;
        Ok(ask)
    }

    /// Put what the turn Janus stopped in the middle of had done into the conversation, while a message
    /// waits for its answer; nothing when it had done nothing.
    fn note_cut_off(&self) -> Result<()> {
        let Some((first, _)) = self.k.db.unanswered()?.into_iter().next() else { return Ok(()) };
        let l = self.k.language();
        for (by, at) in self.k.db.done_unanswered(first.at)? {
            let why = tr!(
                l,
                "Janus 中途停了，这一轮没有答完。停之前已经做了：",
                "Janus stopped before I finished. This was done before that:"
            );
            self.k.db.add_message(&cut_off(by, why, at))?;
        }
        Ok(())
    }

    /// What the turn of message `m` (`MessageKind::CutOff`) did, as the agent reads it before it goes on.
    pub(super) fn cut_off_notice(&self, m: &Message, l: Lang) -> Result<String> {
        let done: Vec<String> =
            self.k.db.activity_by(&m.id)?.iter().map(|e| format!("- {}", done_line(e, l))).collect();
        Ok(super::prompts::cut_off_notice(l, &done.join("\n")))
    }
}
