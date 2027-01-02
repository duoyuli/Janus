//! A Solo's one session as a conversation, driven by the session layer (`hold_conversation`):
//! opened when the Solo is created or brought back, closed when it is idle, the person stops it
//! or it breaks off. Its status follows the session.

use super::copy::ChatCopy;
use super::in_project::moved_note;
use super::{CLOSING, Solo, SoloKind, SoloRecord};
use crate::Solos;
use crate::dispatch::Look;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::records::{RecordOrigin, RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::log::ev;
use janus_model::record::ops::Why;
use janus_model::record::status::{RecordFailure, RecordStatus};
use janus_model::seats::Asker;
use janus_model::session::AboutYou;
use janus_model::session::SessionKey;
use janus_model::session::delivery::Delivery;
use janus_model::session::status::Parked;
use janus_model::session::status::{MemberStatus, StatusNote};
use janus_model::solo::ops::SoloWhy;
use janus_session::SendTo;
use janus_session::converse::{Conversant, Next};
use janus_session::history::{Speakers, open_lead_questions, recent_exchanges, restore_notes};
use janus_session::reopen::StillThere;
use janus_session::{Ask, Before, Cancelled, Member, Msg, Owner, Steer, status_ev};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Whether `ok` comes true within `limit`, looked at every 20 ms.
async fn within(limit: Duration, ok: impl Fn() -> bool) -> bool {
    let until = tokio::time::Instant::now() + limit;
    while !ok() {
        if tokio::time::Instant::now() >= until {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    true
}

impl Solos {
    /// A new or revived Solo goes live: its session opens, and takes the message left for it or
    /// waits for one.
    pub fn open_solo(self: &Arc<Self>, solo: Arc<Solo>) {
        self.registry.insert(solo.clone());
        let solos = self.clone();
        tokio::spawn(async move {
            let agent = solo.hub.lead().map(|m| m.agent.clone()).unwrap_or_default();
            let Err(err) = solos.sessions.hold_conversation(&solo).await else { return };
            if err.downcast_ref::<Cancelled>().is_some()
                || solo.hub.st.lock().unwrap().status == RecordStatus::Cancelled
            {
                return;
            }
            // Nobody else would tell the person why it stopped.
            let error = format!("{err:#}");
            // One that did not come to a session has not left yet.
            solos.registry.leave(&solo);
            if solos.goes_on_elsewhere(&solo, &agent, &error).await {
                return;
            }
            janus_base::config::log(format!("conversation {} ended: {error}", solo.hub.id));
            // Out of memory, it may have been opened again since; nobody does from here on until all that
            // follows is on record.
            let _turn = solos.registry.revival(&solo.hub.id).await;
            if !solos.still_closed(&solo.hub.id) {
                return;
            }
            solos.kinds.of(solo.kind).broke_off(&solos, &solo, &error);
            let why = match err.is::<StillThere>() {
                true => RecordFailure::NotReopened,
                false => RecordFailure::SessionEnded,
            };
            solos.sessions.emit(&*solo, why.event(&error));
            janus_base::config::logged(solos.sessions.set_status(&*solo, RecordStatus::Failed), "failing a Solo");
            solos.waits_for_quota(&solo, &agent, &error);
        });
    }

    /// Whether Solo `id` is as the session that broke off left it: nobody opened it again, deleted it or made
    /// it a goal run since. The caller holds the registry's revival turn.
    pub(super) fn still_closed(&self, id: &str) -> bool {
        self.solo(id).is_none() && matches!(self.k.db.record(id), Ok(Some(row)) if row.kind.solo().is_some())
    }

    /// Open Solo `id` again for the person (`resume_solo_by`).
    pub async fn resume_solo(self: &Arc<Self>, id: &str) -> Result<Arc<Solo>> {
        self.resume_solo_by(id, Asker::Person).await
    }

    /// Open Solo `id` again, its agent waiting for a seat as `asker` (a Loop's timer as a
    /// schedule, the person's message first). Whatever ended its session (a restart, the agent
    /// exiting, closing to free its seat), the next message or wake opens it again; the message
    /// that asked for it is left as a note, which its session takes first.
    // @project-doc docs/domains/20261120-chats.md#chat_session
    pub async fn resume_solo_by(self: &Arc<Self>, id: &str, asker: Asker) -> Result<Arc<Solo>> {
        self.registry.parked_gone(id).await?;
        let _turn = self.registry.revival(id).await;
        match self.solo(id) {
            Some(solo) => Ok(solo),
            None => self.reopen(id, asker),
        }
    }

    /// `resume_solo_by` for one not live; the caller holds the registry's revival turn.
    pub(crate) fn reopen(self: &Arc<Self>, id: &str, asker: Asker) -> Result<Arc<Solo>> {
        let mut row = self.k.db.record(id)?.context("run not found")?;
        // Others may have been brought into the chat while this waited.
        let kind = row.kind.solo().ok_or(Why::from(SoloWhy::BecameRun))?;
        janus_model::solo::ops::resumes_after(kind, row.status)?;
        self.kinds.of(kind).reopening(self, &mut row)?;
        self.revive(&row, asker, |_| Ok(()))
    }

    /// Close Solo `id`'s open session when it is no longer as the person set it up
    /// (`KindHooks::outdated`): what comes next opens it again as it is now. One in a turn that does
    /// not end within `turn_ends` stays, and what changed waits for the next time.
    pub async fn close_outdated(&self, id: &str, kind: SoloKind, turn_ends: Duration) -> Result<()> {
        let Some(solo) = self.solo(id) else { return Ok(()) };
        if !self.kinds.of(kind).outdated(self, id)? {
            return Ok(());
        }
        let gone = || self.solo(id).is_none_or(|s| !Arc::ptr_eq(&s, &solo));
        let at_rest = || {
            let st = solo.hub.st.lock().unwrap();
            st.main.idle_since().is_some() || st.main.parking()
        };
        if !within(turn_ends, || at_rest() || gone()).await {
            return Ok(());
        }
        // Ignored by a session closing already, and by one a message got to first: that one is in a
        // turn now. One whose agent does not let go is refused where it opens again.
        let _ = self.sessions.send_steer(&*solo, SendTo::LEAD, Steer::Park(Parked::Settings));
        within(CLOSING, || gone() || solo.hub.st.lock().unwrap().main.in_turn()).await;
        Ok(())
    }

    /// Solo `row`, not live, goes live again as its log left it, `first` done to it before its
    /// session opens. The caller holds the registry's revival turn.
    pub(super) fn revive(
        self: &Arc<Self>,
        row: &RecordRow,
        asker: Asker,
        first: impl FnOnce(&Arc<Solo>) -> Result<()>,
    ) -> Result<Arc<Solo>> {
        let id = row.id.as_str();
        let kind = row.kind.solo().context("这不是对话、值班或整理")?;
        let snapshot = janus_session::RecordSnapshot::of(&row.snapshot)?;
        let member = snapshot.members().iter().find(|m| m.lead).cloned().context("no lead")?;
        self.sessions.spec_for(&member.agent)?;
        let copy = ChatCopy::of(&snapshot).filter(|_| kind == SoloKind::Chat);
        if let Some(copy) = &copy {
            self.ready_copy(id, copy, row.workdir.as_ref())?;
        }
        let solo = Arc::new(Solo::new(SoloRecord {
            id: id.to_string(),
            kind,
            project: snapshot.project_id().map(str::to_owned),
            copy,
            dispatches: row.dispatches(),
            workdir: PathBuf::from(row.workdir.as_str()),
            member,
            lang: snapshot.language,
            last_seq: self.k.db.max_seq(id)?,
            status: row.status,
            asker,
            solos: self.me.clone(),
        }));
        // Messages that were sent or left for it but never reached it survive the restart, and
        // the questions it asked the person wait again.
        let events = self.k.db.events(id, 0)?;
        let named = |key: &str| self.sessions.named(id, key);
        restore_notes(&mut solo.hub.st.lock().unwrap(), &events, &named, solo.hub.lang);
        solo.hub.st.lock().unwrap().quota = janus_model::record::quota::open(&events);
        for (key, _) in open_lead_questions(&events) {
            let _ =
                self.sessions.add_pending(&*solo, &key, Owner { session: SessionKey::Lead, attempt: 0 }, Ask::Question);
        }
        first(&solo)?;
        self.open_solo(solo.clone());
        Ok(solo)
    }

    /// Keep at most `max_open_chats` chats open: beyond that, the ones used longest ago (opened,
    /// messaged or answered) close, but never `used`, the one used just now, nor one at work or
    /// waiting on the person. When every other one is busy it stays over the limit until one ends
    /// its turn and comes here with an idle one among the rest.
    fn trim_chats(&self, used: &Solo) {
        let chats: Vec<Arc<Solo>> = self.registry.all().into_iter().filter(|s| s.kind == SoloKind::Chat).collect();
        let open = chats.iter().filter(|s| s.hub.st.lock().unwrap().main.sid().is_some()).count();
        let over = open.saturating_sub(self.sessions.cfg.max_open_chats);
        let mut idle: Vec<(i64, &Arc<Solo>)> = chats
            .iter()
            .filter(|s| !std::ptr::eq(s.as_ref(), used) && s.parkable())
            .filter_map(|s| Some((s.hub.st.lock().unwrap().main.idle_since()?, s)))
            .collect();
        idle.sort_by_key(|(since, _)| *since);
        for (_, solo) in idle.into_iter().take(over) {
            let _ = self.sessions.send_steer(&**solo, SendTo::LEAD, Steer::Park(Parked::Chats));
        }
    }
}

/// A Solo's one session: what a turn's end means for it is its kind's.
impl Conversant for Solo {
    fn system(&self, events: &[Event]) -> Result<(String, String)> {
        let solos = self.solos().context("Janus is stopping")?;
        Ok((solos.kinds.of(self.kind).collaboration(&solos, self), said_so_far(events, self.hub.lang)))
    }

    fn changed_since(&self, events: &[Event]) -> Option<String> {
        let solos = self.solos()?;
        moved_note(events, &solos.kinds.of(self.kind).collaboration(&solos, self), self.hub.lang)
    }

    fn about_you(&self) -> Option<AboutYou> {
        let solos = self.solos()?;
        solos.kinds.of(self.kind).about_you(&solos, self)
    }

    fn conversation_log(&self) -> &'static str {
        self.kind.conversation_log()
    }

    fn opened_note(&self, loaded: bool, before: bool) -> StatusNote {
        self.kind.opened_note(loaded, before)
    }

    fn session_opened(self: &Arc<Self>) {
        let Some(solos) = self.solos() else { return };
        janus_base::config::logged(solos.sessions.set_status(&**self, RecordStatus::Running), "opening a Solo");
    }

    /// The messages that opened its session each go in as this new turn.
    fn notes_taken(&self, notes: &[Msg]) {
        let Some(solos) = self.solos() else { return };
        for m in notes {
            solos.sessions.route_message(self, "lead", "", 0, &m.id, Delivery::Prompt);
        }
    }

    /// A new Solo, or one reopened without a message waiting: the person writes first.
    fn waits_first(&self) {
        let Some(solos) = self.solos() else { return };
        solos.sessions.emit(self, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::SessionOpen, 0));
    }

    /// Its last event and status went out while it was still in memory, so the clients still read
    /// it as live: they hear of it again once it left, and read it as it is.
    fn leave(self: &Arc<Self>, _opened: bool) {
        let Some(solos) = self.solos() else { return };
        if solos.registry.leave(self) {
            solos.k.tell(Happened::Relisted(&self.hub.id));
        }
    }

    fn speaker(&self, lead: &Member) -> String {
        lead.name.clone()
    }

    fn collaboration_label(&self) -> Option<&'static str> {
        Some(self.kind.collaboration_label())
    }

    fn turn_starting(&self) {}

    fn leads_board(&self) -> bool {
        false
    }

    /// What a chat did in its copy may not be on the person's branch yet, or is now; what git shows of a
    /// turn of the steward's is known before the turn is said to be over.
    fn turn_streamed(&self) -> Before {
        if let Some(solos) = self.solos().filter(|_| self.copy.is_some() && !self.turn_seen()) {
            solos.look_at_copy(&self.hub.id);
        }
        // What it handed out may be on its branch now, by its doing.
        if let Some(solos) = self.solos().filter(|_| self.hands_out()) {
            let place = self.hub.id.clone();
            tokio::task::spawn_blocking(move || solos.look_at_work_of(&place, Look::AfterTurn));
        }
        self.looked_at("looking at what a chat's turn left", |solos, me| solos.turn_left(me))
    }

    /// A `/goal` its agent refused is said on record; a Solo has no goal to fail.
    fn turn_ended(&self, prompt: &str, text: &str) -> Result<Next> {
        let solos = self.solos().context("Janus is stopping")?;
        if solos.kinds.of(self.kind).turn_ended(&solos, self, text)? == Next::Stop {
            return Ok(Next::Stop);
        }
        if let Some(reason) = janus_model::session::goal_settle::goal_refused(prompt, text) {
            solos.sessions.emit(
                self,
                ev(EventKind::SessionPrompt, Actor::Janus, format!("负责人没有把它当作新的目标：{reason}"))
                    .to(Actor::Lead),
            );
        }
        Ok(Next::GoOn)
    }

    fn queued_messages(&self, next: String) -> String {
        next
    }

    fn resume_words(&self) -> Option<String> {
        None
    }

    fn held_between_turns(&self) -> bool {
        false
    }

    fn answers_queued(&self) -> bool {
        false
    }

    fn let_go_between_turns(&self) {}

    /// Its reply is the result: nothing to deliver, it waits for the next message.
    fn settled(&self, _text: &str, _goal_turn: bool) {
        let Some(solos) = self.solos() else { return };
        let mut over = status_ev("lead", MemberStatus::WaitingForInput, StatusNote::TurnOver, 0);
        let git = self.hub.st.lock().unwrap().take_turn_git();
        if let (Some(data), Some(git)) = (&mut over.data, git) {
            data["git"] = json!(git);
        }
        solos.sessions.emit(self, over);
    }

    fn off_turn(&self) {
        self.hub.st.lock().unwrap().main.set_in_turn(false);
    }

    /// A turn that broke off leaves nothing for the next one to answer for.
    fn main_ended(&self) {
        self.hub.st.lock().unwrap().take_turn_git();
    }

    /// A chat that has just opened or answered is the one used last: one beyond the limit closes.
    fn waiting(&self) {
        let Some(solos) = self.solos() else { return };
        if self.kind == SoloKind::Chat {
            solos.trim_chats(self);
        }
    }

    fn closes_when_idle(&self) -> bool {
        self.kind.closes_when_idle()
    }

    /// Between turns with nothing in the background and no subagent at work, which would end with its session, and not stopped.
    fn parkable(&self) -> bool {
        let st = self.hub.st.lock().unwrap();
        st.main.idle_since().is_some()
            && st.status != RecordStatus::Cancelled
            && !st.background.any()
            && !self.subagents_at_work()
    }

    /// A chat the person began. One handed out is over for whoever waits for it once its turn is, like a goal run's
    /// subtask.
    fn keeps_background(&self) -> bool {
        let of_person = |solos: &Arc<Solos>| Some(solos.k.db.record(&self.hub.id).ok()??.origin == RecordOrigin::User);
        self.kind == SoloKind::Chat && self.solos().as_ref().and_then(of_person) == Some(true)
    }

    /// It is interrupted, as after a restart; until it leaves memory it is marked parked, so the
    /// next message waits for it to go and opens it anew (`resume_solo_by`).
    fn park(&self, why: Parked) {
        let Some(solos) = self.solos() else { return };
        self.hub.st.lock().unwrap().main.park();
        solos.sessions.emit(self, solos.sessions.parked_ev(why));
        janus_base::config::logged(solos.sessions.set_status(self, RecordStatus::Interrupted), "parking a Solo");
    }
}

/// What was said so far, for a Solo that goes on in a new session (its old one could not be
/// loaded), so it knows where it left off; nothing for one that starts.
pub fn said_so_far(events: &[Event], lang: Lang) -> String {
    let recent = recent_exchanges(events, Speakers::You, lang);
    if recent.is_empty() {
        return String::new();
    }
    tr!(
        lang,
        "和用户的这段对话在新会话中继续。照下面的记录，从上次停下的地方接着说。\n\n最近的对话：\n{recent}",
        "This conversation with the user continues in a new session. Use the history below to pick up where you left off.\n\nRecent conversation:\n{recent}"
    )
}
