//! What the project hub hands out, in a chat with the person or as a Loop that wakes on its schedule: others
//! do the work, an Agent in a chat of its own (`work`), a team as a goal run; no digital employee does.
//! What comes of each (`ends`) comes back by itself (`watch`): to a chat as a message that says it is not
//! the person's (`told`), to a Loop as a wake (`crate::loops`). What of it got to its branch is in its log
//! (`merged`).

mod guide;
mod merged;
mod project_hub;
mod status;
mod told;
pub mod tools;
mod watch;
mod work;

pub(crate) use guide::{approvals, merging, one_at_a_time, repository};
pub(crate) use merged::Look;
pub(crate) use watch::came_back;

use crate::Solos;
use crate::solo::Solo;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::records::{RecordOrigin, RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_model::chat::NewChat;
use janus_model::record::goal_title;
use janus_model::record::quota::open;
use janus_model::run::origin::Origin;
use janus_model::seats::Asker;
use janus_session::messages::HandedBy;
use janus_session::{SendTo, Steer};

/// The work handed out, as it goes on.
#[derive(Default)]
pub struct Dispatching {
    /// One piece of work handed out at a time: of two in a folder that takes one, the second finds the
    /// first there.
    handing: tokio::sync::Mutex<()>,
    /// One end of a piece of work told at a time, so each is told once.
    telling: tokio::sync::Mutex<()>,
}

/// Who hands work out in a session: the project hub of a chat, or a Loop.
pub(crate) struct Hands {
    /// The session's record.
    pub place: String,
    /// The Loop, by id; none in a chat.
    pub of_loop: Option<String>,
    /// What those who do the work call it: the project hub, or the Loop, by name.
    pub name: String,
    /// The project, by id: work goes nowhere else.
    pub project: String,
    pub lang: Lang,
}

impl Hands {
    pub(crate) fn as_who(&self) -> HandedBy<'_> {
        match self.of_loop {
            Some(_) => HandedBy::Loop(&self.name),
            None => HandedBy::Chat(&self.name),
        }
    }

    /// Where a chat it opens comes from.
    fn origin(&self) -> RecordOrigin {
        match &self.of_loop {
            Some(id) => RecordOrigin::Loop { loop_id: id.clone(), dispatch_key: None, source_url: None },
            None => RecordOrigin::Chat { chat_id: self.place.clone() },
        }
    }

    /// Where a goal run it starts comes from.
    fn goal_origin(&self) -> Origin {
        match &self.of_loop {
            Some(id) => Origin::Loop { id: id.clone(), name: self.name.clone() },
            None => Origin::Chat { id: self.place.clone() },
        }
    }

    /// Whether it handed `row` out.
    fn handed_out(&self, row: &RecordRow) -> bool {
        match &self.of_loop {
            Some(id) => row.origin.loop_id() == Some(id),
            None => row.origin.chat_id() == Some(&self.place),
        }
    }
}

/// What became of words for a chat that was handed its work (`pass_to_chat`).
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

    /// Who hands work out in `solo`, a chat that dispatches or a Loop's session.
    pub(crate) fn hands(&self, solo: &Solo) -> Result<Hands> {
        let (place, lang) = (solo.hub.id.clone(), solo.hub.lang);
        Ok(match self.loop_of(&place) {
            Some(def) => Hands { name: def.title(), of_loop: Some(def.id), project: def.project, place, lang },
            None => {
                let project = solo.project.clone().unwrap_or_default();
                Hands { name: solo.hub.lead()?.name.clone(), of_loop: None, project, place, lang }
            }
        })
    }

    /// Send chat `id` the `words` of who handed it its work, opening its session again when it is closed: a
    /// schedule waits for a seat behind the person. A closed one that waits for quota stays closed, since it
    /// would only fail again: the words are left there for when it goes on.
    pub(crate) async fn pass_to_chat(&self, id: &str, from: HandedBy<'_>, words: &str) -> Result<Passed> {
        let solos = self.me.upgrade().context("Janus is stopping")?;
        {
            // Nothing settles the wait or opens the chat while the words are left.
            let _turn = self.registry.revival(id).await;
            if self.solo(id).is_none() && self.waits_for_quota_of(id)? {
                self.sessions.record_from_dispatcher(id, from, words)?;
                return Ok(Passed::Left);
            }
        }
        let solo = solos.resume_solo_by(id, Asker::Schedule).await?;
        let m = self.sessions.post_from_dispatcher(&*solo, from, words);
        self.sessions.send_steer(&*solo, SendTo::LEAD, Steer::Message(m))?;
        Ok(Passed::Sent)
    }

    /// Whether chat `id` waits for the person to say how it goes on without quota.
    pub(crate) fn waits_for_quota_of(&self, id: &str) -> Result<bool> {
        Ok(!open(&self.k.db.events(id, 0)?).is_empty())
    }
}
