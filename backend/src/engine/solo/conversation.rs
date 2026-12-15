//! A Solo's one session as a conversation, driven by the session layer (`hold_conversation`):
//! opened when the Solo is created or brought back, closed when it is idle, the person stops it
//! or it breaks off. Its status follows the session.
// @project-doc docs/domains/20261120-chats.md#chat_session

use super::{Solo, SoloKind, SoloRecord, SoloState};
use crate::app::App;
use crate::app::told::Happened;
use crate::base::lang::{Lang, tr};
use crate::engine::acp::seats::Asker;
use crate::engine::record::Actor;
use crate::engine::record::LogOwner;
use crate::engine::record::events::EventKind;
use crate::engine::record::log::ev;
use crate::engine::record::status::{RecordFailure, RecordStatus};
use crate::engine::session::converse::{AboutYou, Conversant, Next};
use crate::engine::session::delivery::Delivery;
use crate::engine::session::history::{Speakers, open_lead_questions, recent_exchanges, restore_notes};
use crate::engine::session::status::{MemberStatus, StatusNote};
use crate::engine::session::{Ask, Cancelled, HubState, Member, Msg, Owner, Parked, SessionKey, Steer, status_ev};
use crate::store::db::Event;
use anyhow::{Context, Result};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

impl App {
    /// A new or revived Solo goes live: its session opens, and takes the message left for it or
    /// waits for one.
    pub(crate) fn open_solo(self: &Arc<Self>, solo: Arc<Solo>) {
        self.solos.insert(solo.clone());
        let app = self.clone();
        tokio::spawn(async move {
            let Err(err) = app.hold_conversation(&solo).await else { return };
            if err.downcast_ref::<Cancelled>().is_some()
                || solo.hub.st.lock().unwrap().status == RecordStatus::Cancelled
            {
                return;
            }
            // Nobody else would tell the person why it stopped.
            let error = format!("{err:#}");
            app.solo_kinds.of(solo.kind).broke_off(&app, &solo, &error);
            app.solos.remove(&solo.hub.id);
            app.emit(&*solo, RecordFailure::SessionEnded.event(&error));
            app.set_solo_status(&solo, RecordStatus::Failed);
            crate::base::config::log(format!("conversation {} ended: {error}", solo.hub.id));
        });
    }

    /// Open Solo `id` again for the person (`resume_solo_by`).
    pub(crate) async fn resume_solo(self: &Arc<Self>, id: &str) -> Result<Arc<Solo>> {
        self.resume_solo_by(id, Asker::Person).await
    }

    /// Open Solo `id` again, its agent waiting for a seat as `asker` (a Loop's timer as a
    /// schedule, the person's message first). Whatever ended its session (a restart, the agent
    /// exiting, closing to free its seat), the next message or wake opens it again; the message
    /// that asked for it is left as a note, which its session takes first.
    // @project-doc docs/domains/20261120-chats.md#chat_session
    pub(crate) async fn resume_solo_by(self: &Arc<Self>, id: &str, asker: Asker) -> Result<Arc<Solo>> {
        // A session closing to free its seat (`park`) is not reused: wait for the Solo to leave
        // memory, then open it anew, so nothing sent now goes to the closing session.
        for _ in 0..600 {
            match self.solo(id) {
                Some(solo) if solo.hub.st.lock().unwrap().main.parking() => {
                    tokio::time::sleep(Duration::from_millis(50)).await
                }
                _ => break,
            }
        }
        let _turn = self.solos.revival().await;
        if let Some(solo) = self.solo(id) {
            return Ok(solo);
        }
        let row = self.db.record(id)?.context("run not found")?;
        let kind = row.kind.solo().context("这不是对话、值班或整理")?;
        super::ops::resumes_after(kind, row.status)?;
        let config = &row.snapshot;
        let members: Vec<Member> =
            serde_json::from_value(config["members"].clone()).context("这个子任务的团队记录无法读取")?;
        let member = members.into_iter().find(|m| m.lead).context("no lead")?;
        self.spec_for(&member.agent)?;
        let solo = Arc::new(Solo::new(SoloRecord {
            id: id.to_string(),
            kind,
            workdir: PathBuf::from(row.workdir.as_str()),
            member,
            lang: crate::base::lang::Lang::of_snapshot(config),
            last_seq: self.db.max_seq(id)?,
            status: row.status,
            asker,
        }));
        // Messages that were sent or left for it but never reached it survive the restart, and
        // the questions it asked the person wait again.
        let events = self.db.events(id, 0)?;
        restore_notes(&mut solo.hub.st.lock().unwrap(), &events, solo.hub.lang);
        for (key, _) in open_lead_questions(&events) {
            let _ = self.add_pending(&*solo, &key, Owner { session: SessionKey::Lead, attempt: 0 }, Ask::Question);
        }
        self.open_solo(solo.clone());
        Ok(solo)
    }

    /// The only place a Solo's status changes; stored, and told to the global stream.
    pub(crate) fn set_solo_status(&self, solo: &Solo, status: RecordStatus) {
        let moved = self.move_solo_status(solo, &mut solo.hub.st.lock().unwrap(), status);
        self.solo_status_moved(solo, status, moved);
    }

    /// Change the status in `st`, the Solo's state its caller holds, and store it: whether it
    /// changed, or `None` when the move was dropped (nothing leaves `Cancelled`).
    pub(crate) fn move_solo_status(
        &self,
        solo: &Solo,
        st: &mut HubState<SoloState>,
        status: RecordStatus,
    ) -> Option<bool> {
        if st.status == RecordStatus::Cancelled {
            return None;
        }
        let changed = st.status != status;
        if !st.status.can_transition_to(status) {
            crate::base::config::log(format!("solo {}: illegal status {:?} -> {:?}", solo.hub.id, st.status, status));
        }
        st.status = status;
        // Stored while the state is held, so two changes reach the database in the order they
        // were made: a late write cannot undo a cancel.
        crate::base::config::logged(self.db.set_solo_status(&solo.hub.id, status), "storing a Solo's status");
        Some(changed)
    }

    /// What follows a status change (`move_solo_status`) once the Solo's state is let go.
    pub(crate) fn solo_status_moved(&self, solo: &Solo, status: RecordStatus, moved: Option<bool>) {
        let Some(changed) = moved else { return };
        // A stopped Solo's library servers stop with it, mid-call too.
        // @project-doc docs/domains/20261116-resource_library.md#mcp_router
        if matches!(status, RecordStatus::Cancelled | RecordStatus::Failed | RecordStatus::Interrupted) {
            solo.hub.router.close();
        }
        if changed {
            self.tell(Happened::Status { id: &solo.hub.id, owner: LogOwner::Solo, status });
        }
    }

    /// Keep at most `max_open_chats` chats open: beyond that, the ones used longest ago (opened,
    /// messaged or answered) close, but never `used`, the one used just now, nor one at work or
    /// waiting on the person. When every other one is busy it stays over the limit until one of
    /// them ends its turn and comes here.
    // @project-doc docs/domains/20261031-run_lifecycle.md#agent_seats
    fn trim_chats(&self, used: &Solo) {
        let chats: Vec<Arc<Solo>> = self.solos.all().into_iter().filter(|s| s.kind == SoloKind::Chat).collect();
        let open = chats.iter().filter(|s| s.hub.st.lock().unwrap().main.sid().is_some()).count();
        let over = open.saturating_sub(self.cfg.max_open_chats);
        let mut idle: Vec<(i64, &Arc<Solo>)> = chats
            .iter()
            .filter(|s| !std::ptr::eq(s.as_ref(), used) && s.parkable(self))
            .filter_map(|s| Some((s.hub.st.lock().unwrap().main.idle_since()?, s)))
            .collect();
        idle.sort_by_key(|(since, _)| *since);
        for (_, solo) in idle.into_iter().take(over) {
            let _ = self.send_steer(&**solo, "lead", "", Steer::Park(Parked::Chats));
        }
    }
}

/// A Solo's one session: what a turn's end means for it is its kind's.
impl Conversant for Solo {
    fn system(&self, app: &App, events: &[Event]) -> Result<(String, String)> {
        Ok((app.solo_kinds.of(self.kind).collaboration(app, self), said_so_far(events, self.hub.lang)))
    }

    fn about_you(&self, app: &App) -> Option<AboutYou> {
        app.solo_kinds.of(self.kind).about_you(app, self)
    }

    fn conversation_log(&self) -> &'static str {
        self.kind.conversation_log()
    }

    fn opened_note(&self, loaded: bool, before: bool) -> StatusNote {
        self.kind.opened_note(loaded, before)
    }

    fn session_opened(self: &Arc<Self>, app: &Arc<App>) {
        app.set_solo_status(self, RecordStatus::Running);
    }

    /// The messages that opened its session each go in as this new turn.
    fn notes_taken(&self, app: &App, notes: &[Msg]) {
        for m in notes {
            app.route_message(self, "lead", "", 0, &m.id, Delivery::Prompt);
        }
    }

    /// A new Solo, or one reopened without a message waiting: the person writes first.
    fn waits_first(&self, app: &App) {
        app.emit(self, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::SessionOpen, 0));
    }

    fn leave(self: &Arc<Self>, app: &Arc<App>, _opened: bool) {
        app.solos.remove(&self.hub.id);
    }

    fn speaker(&self, lead: &Member) -> String {
        lead.name.clone()
    }

    fn collaboration_label(&self) -> Option<&'static str> {
        self.kind.collaboration_label()
    }

    fn turn_starting(&self, _app: &App) {}

    fn turn_streamed(&self, _app: &App) {}

    /// A `/goal` its agent refused is said on record; a Solo has no goal to fail.
    fn turn_ended(&self, app: &App, prompt: &str, text: &str) -> Result<Next> {
        if app.solo_kinds.of(self.kind).turn_ended(app, self, text)? == Next::Stop {
            return Ok(Next::Stop);
        }
        if let Some(reason) = crate::engine::session::goal_settle::goal_refused(prompt, text) {
            app.emit(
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

    /// Its reply is the result: nothing to deliver, it waits for the next message.
    fn settled(&self, app: &App, _text: &str, _goal_turn: bool) {
        app.emit(self, status_ev("lead", MemberStatus::WaitingForInput, StatusNote::TurnOver, 0));
    }

    fn off_turn(&self, _app: &App) {
        self.hub.st.lock().unwrap().main.set_in_turn(false);
    }

    fn main_ended(&self) {}

    /// A chat that has just opened or answered is the one used last: one beyond the limit closes.
    fn waiting(&self, app: &App) {
        if self.kind == SoloKind::Chat {
            app.trim_chats(self);
        }
    }

    fn closes_when_idle(&self) -> bool {
        self.kind.closes_when_idle()
    }

    /// Between turns, and not stopped.
    fn parkable(&self, _app: &App) -> bool {
        let st = self.hub.st.lock().unwrap();
        st.main.idle_since().is_some() && st.status != RecordStatus::Cancelled
    }

    /// It is interrupted, as after a restart; until it leaves memory it is marked parked, so the
    /// next message waits for it to go and opens it anew (`resume_solo_by`).
    fn park(&self, app: &App, why: Parked) {
        self.hub.st.lock().unwrap().main.park();
        app.emit(
            self,
            ev(EventKind::SessionParked, Actor::Janus, app.parked_text(why))
                .to(Actor::Lead)
                .data(json!({ "reason": why })),
        );
        app.set_solo_status(self, RecordStatus::Interrupted);
    }
}

/// What was said so far, for a Solo that goes on in a new session (its old one could not be
/// loaded), so it knows where it left off; nothing for one that starts.
// @project-doc docs/domains/20261120-chats.md#chat_session
pub(crate) fn said_so_far(events: &[Event], lang: Lang) -> String {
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
