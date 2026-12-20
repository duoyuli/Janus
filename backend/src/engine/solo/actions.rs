//! What the person does to a Solo: talk to it, answer it, decide what its agent asks, switch its
//! controls, stop its turn or stop it. The rule each action asks is the Solo's (`super::ops`),
//! with what the service knows of it.

use super::ops::SoloFacts;
use super::{Solo, SoloKind};
use crate::app::App;
use anyhow::{Result, anyhow, bail};
use janus_kernel::records::RecordRow;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::told::Happened;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::record::ops::{Common, RecordOp, Why};
use janus_model::record::status::RecordStatus;
use janus_session::acp::client::AcpConn;
use janus_session::action::{RecordAction, Refused, Said, SessionAction};
use std::sync::Arc;

impl App {
    /// An action on a live Solo.
    pub(crate) fn solo_action(self: &Arc<Self>, solo: &Arc<Solo>, action: &RecordAction) -> Result<()> {
        // Stopping asks the rule itself, under the lock it changes the status in.
        if let Some(op) = action.op().filter(|op| *op != RecordOp::Cancel) {
            solo.facts(&solo.hub.st.lock().unwrap()).allowed(op)?;
        }
        match action {
            RecordAction::Answer { key, subtask, answer, note } => {
                self.sessions.pending_owner(&**solo, key)?;
                self.sessions.answered(&**solo, key, (subtask, "lead"), answer, note, false)?;
                self.solo_kinds.of(solo.kind).answered(self, solo);
                Ok(())
            }
            RecordAction::Message { text, images, to, by } => {
                let said = Said { text, images, by: *by };
                self.sessions.message(&**solo, said, to, &to.member, |text| {
                    self.title_by_first_message(solo, text)?;
                    Ok(false)
                })
            }
            RecordAction::Cancel => self.cancel_solo(solo),
            RecordAction::Goal { .. } => bail!("只有目标任务有目标可改"),
            RecordAction::MergeTarget { .. } => bail!("只有目标任务把结果带回分支"),
            // The rule above refuses these for a Solo.
            RecordAction::Pause
            | RecordAction::Resume
            | RecordAction::Accept
            | RecordAction::Start
            | RecordAction::ResumeRun => {
                unreachable!("the rule refuses {} for a live Solo", action.name())
            }
            // Answered from the chat's record before a Solo is chosen (`open_chat`).
            RecordAction::Open => unreachable!("opening a chat does not go through a live Solo"),
            RecordAction::Session(a) => self.sessions.session_action(&**solo, a, ""),
        }
    }

    /// A person's action on Solo `row` (`App::request_action` has checked the request): on the
    /// live Solo, or on its record.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_action_types
    pub(crate) async fn act_on_solo(self: &Arc<Self>, row: &RecordRow, action: &RecordAction) -> Result<(), Refused> {
        // Opening a chat looks at its record and its session, live or not.
        if let RecordAction::Open = action {
            return self.open_chat(&row.id).await;
        }
        match self.solo(&row.id) {
            Some(solo) => Ok(self.solo_action(&solo, action)?),
            None => self.dispatch_stored_solo(row, action).await,
        }
    }

    /// An action on a Solo that is not live: continuing it, or a message or an answer, which
    /// bring it back first; taking a message back needs nothing running.
    async fn dispatch_stored_solo(self: &Arc<Self>, row: &RecordRow, action: &RecordAction) -> Result<(), Refused> {
        let kind = row.kind.solo().ok_or_else(|| anyhow!("这不是对话、值班或整理"))?;
        if let Some(op) = action.op() {
            SoloFacts { kind, status: row.status, live: false }.allowed(op)?;
        }
        let solo = match action {
            RecordAction::ResumeRun => return Ok(self.resume_solo(&row.id).await.map(drop)?),
            RecordAction::Session(SessionAction::Retract { id, to }) => {
                return Ok(self.sessions.retract_stored(&self.solos, &row.id, id, to).await?);
            }
            RecordAction::Message { .. } | RecordAction::Answer { .. } => self.resume_solo(&row.id).await?,
            _ => return Err(Why::from(Common::not_going(row.status)).into()),
        };
        Ok(self.solo_action(&solo, action)?)
    }

    /// Delete Solo `id` (`App::delete_record`, or a Loop's session with its Loop): a chat goes
    /// while it talks, its session stopped first.
    pub(crate) async fn delete_solo(self: &Arc<Self>, id: &str) -> Result<(), Refused> {
        let _solos = self.solos.revival().await;
        let Some(row) = self.k.db.record(id)? else { return Err(Refused::NotFound) };
        self.views.forget(id);
        self.sessions.stop_for_delete(&self.solos, id).await;
        Ok(self.sessions.remove_record(&row)?)
    }

    /// The person stops a live Solo the rule lets stop: its session ends and nothing opens it
    /// again.
    fn cancel_solo(&self, solo: &Solo) -> Result<()> {
        let (conns, moved) = {
            // Asked and changed under one lock: a move of its own (failed, interrupted) comes
            // wholly before, and the rule sees it, or after, and is dropped.
            // Stored first: a stop that could not be stored stops nothing.
            let mut st = solo.hub.st.lock().unwrap();
            solo.facts(&st).allowed(RecordOp::Cancel)?;
            let moved = self.sessions.move_status(solo, &mut st, RecordStatus::Cancelled)?;
            st.pending.clear();
            let conns: Vec<Arc<AcpConn>> = st.sessions.drain().map(|(_, s)| s.conn).collect();
            self.sessions.emit(solo, ev(EventKind::RunCancelled, Actor::User, "停止"));
            (conns, moved)
        };
        for c in conns {
            tokio::spawn(async move { c.kill().await });
        }
        self.sessions.status_moved(solo, RecordStatus::Cancelled, moved);
        Ok(())
    }

    /// The person opened chat `id` in the app. A closed session opens again (`resume_solo`), as a
    /// message would open it, so its controls are there before anything is sent; an open one
    /// counts as used just now, last in line to close when too many chats are open (`trim_chats`).
    /// A stopped chat stays as it is. Only a chat opens this way.
    // @project-doc docs/domains/20261120-chats.md#chat_session
    async fn open_chat(self: &Arc<Self>, id: &str) -> Result<(), Refused> {
        let Some(row) = self.k.db.record(id)? else { return Err(Refused::NotFound) };
        if row.kind.solo() != Some(SoloKind::Chat) {
            return Err(Refused::Invalid(anyhow!("只有对话在打开时连上会话")));
        }
        if let Some(solo) = self.solo(id) {
            let mut st = solo.hub.st.lock().unwrap();
            // One closing to free its place opens anew once it has gone (`resume_solo`).
            if !st.main.parking() {
                st.main.used_now();
                return Ok(());
            }
        }
        if row.status == RecordStatus::Cancelled {
            return Ok(());
        }
        self.resume_solo(id).await?;
        Ok(())
    }

    /// A Solo its kind lists by its first message (a chat): the first one the person sends titles
    /// it.
    pub(crate) fn title_by_first_message(&self, solo: &Solo, text: &str) -> Result<()> {
        if !solo.kind.titled_by_first_message() || self.k.db.record(&solo.hub.id)?.is_some_and(|r| !r.goal.is_empty()) {
            return Ok(());
        }
        let title = match text.trim() {
            "" => "看看这些图片",
            t => t,
        };
        self.k.db.set_solo_title(&solo.hub.id, title)?;
        self.k.tell(Happened::Relisted(&solo.hub.id));
        Ok(())
    }
}
