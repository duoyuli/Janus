//! What a chat's digital employee dispatches, when it may (`RecordRow::dispatches`): it stays with the
//! person in one chat and others do the work, an Agent in a chat of its own (`work`), a team as a goal
//! run; no digital employee does. What comes of each (`ends`) comes back to the chat by itself (`watch`, `told`) as a
//! message that says it is not the person's. A Loop hands work out the same way (`open_for_work`,
//! `pass_to_chat`) and hears of it in its wakes.

mod ends;
mod guide;
mod told;
mod tools;
mod watch;
mod work;

pub use tools::WorkTool;

use crate::Solos;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_kernel::told::Happened;
use janus_model::chat::NewChat;
use janus_model::record::goal_title;
use janus_model::record::quota::open;
use janus_model::seats::Asker;
use janus_session::messages::FromLoop;
use janus_session::{RecordSnapshot, SendTo, Steer};

/// The work dispatched by chats, as it goes on.
#[derive(Default)]
pub struct Dispatching {
    /// One piece of work handed out at a time: of two in a folder that takes one, the second finds the
    /// first there.
    handing: tokio::sync::Mutex<()>,
    /// One end of a piece of work told at a time, so each is told once.
    telling: tokio::sync::Mutex<()>,
}

/// Who a chat works for: whose word its messages are, when they are not the person's.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum WorksFor<'a> {
    /// The Loop, by name.
    Loop(&'a str),
    /// The chat's digital employee, by name.
    Chat(&'a str),
}

/// What became of words for a chat that works for another one or for a Loop (`pass_to_chat`).
#[derive(PartialEq)]
pub(crate) enum Passed {
    Sent,
    /// The chat waits for quota: they are there for when it goes on.
    Left,
}

impl Solos {
    /// Open chat `start` for work `origin` hands out, titled by `goal`, what it is about: its first
    /// message says who it is from first. The chat's id.
    pub(crate) fn open_for_work(&self, start: NewChat, origin: RecordOrigin, goal: &str) -> Result<String> {
        let solos = self.me.upgrade().context("Janus is stopping")?;
        let id = solos.start_chat(start, origin)?;
        // The chat is there by now, whatever it is called.
        janus_base::config::logged(self.k.db.set_solo_title(&id, &goal_title(goal)), "titling a dispatched chat");
        self.k.tell(Happened::Relisted(&id));
        Ok(id)
    }

    /// Send chat `id` the `words`, in its language, of whoever it works for, opening its session again when it is
    /// closed: a schedule waits for a seat behind the person. A closed one that waits for quota stays closed, since it would only fail again: the words are left
    /// there for when it goes on.
    pub(crate) async fn pass_to_chat(
        &self,
        id: &str,
        from: WorksFor<'_>,
        words: &(dyn Fn(Lang) -> String + Sync),
    ) -> Result<Passed> {
        let solos = self.me.upgrade().context("Janus is stopping")?;
        {
            // Nothing settles the wait or opens the chat while the words are left.
            let _turn = self.registry.revival(id).await;
            if self.solo(id).is_none() && self.waits_for_quota_of(id)? {
                let row = self.k.db.record(id)?.context("没有这个对话")?;
                let words = words(RecordSnapshot::of(&row.snapshot)?.language);
                match from {
                    WorksFor::Chat(name) => self.sessions.record_from_chat(id, name, &words)?,
                    WorksFor::Loop(title) => {
                        self.sessions.record_from_loop(id, FromLoop { title, hears: true }, &words)?;
                    }
                }
                return Ok(Passed::Left);
            }
        }
        let solo = solos.resume_solo_by(id, Asker::Schedule).await?;
        let words = words(solo.hub.lang);
        let m = match from {
            WorksFor::Chat(name) => self.sessions.post_from_chat(&*solo, name, &words),
            WorksFor::Loop(title) => self.sessions.post_from_loop(&*solo, FromLoop { title, hears: true }, &words),
        };
        self.sessions.send_steer(&*solo, SendTo::LEAD, Steer::Message(m))?;
        Ok(Passed::Sent)
    }

    /// Whether chat `id` waits for the person to say how it goes on without quota.
    pub(crate) fn waits_for_quota_of(&self, id: &str) -> Result<bool> {
        Ok(!open(&self.k.db.events(id, 0)?).is_empty())
    }
}
