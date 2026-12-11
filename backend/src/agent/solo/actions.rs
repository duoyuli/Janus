//! What the person does to a Solo: talk to it, answer it, decide what its agent asks, switch its
//! controls, stop its turn or stop it. The rule each action asks is the runs' (`run_ops`), with
//! what the service knows of the Solo.
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_actions

use super::{Solo, SoloKind};
use crate::agent::acp::client::AcpConn;
use crate::agent::action::{RecordAction, Refused, SessionAction};
use crate::agent::record::RecordKind;
use crate::agent::record::events::EventKind;
use crate::agent::record::log::ev;
use crate::agent::record::ops;
use crate::agent::record::ops::{OpFacts, RecordOp};
use crate::agent::record::status::RecordStatus;
use crate::app::App;
use crate::store::db::RecordRow;
use anyhow::{Result, anyhow, bail};
use std::sync::Arc;

impl App {
    /// An action on a live Solo.
    pub(crate) fn solo_action(self: &Arc<Self>, solo: &Arc<Solo>, action: &RecordAction) -> Result<()> {
        // Stopping asks the rule itself, under the lock it changes the status in.
        if let Some(op) = action.op().filter(|op| *op != RecordOp::Cancel) {
            ops::allowed(&self.solo_facts(solo, &solo.hub.st.lock().unwrap()), op)?;
        }
        match action {
            RecordAction::Answer { key, subtask, answer, note } => {
                self.pending_owner(&**solo, key)?;
                self.answered(&**solo, key, (subtask, "lead"), answer, note, false)?;
                self.solo_kinds.of(solo.kind).answered(self, solo);
                Ok(())
            }
            RecordAction::Message { text, images, to } => self.message(&**solo, text, images, to, &to.member, |text| {
                self.title_by_first_message(solo, text)?;
                Ok(false)
            }),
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
            RecordAction::Session(a) => self.session_action(&**solo, a, ""),
        }
    }

    /// A person's action on Solo `row` (`App::request_action` has checked the request): on the
    /// live Solo, or on its record.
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
        let facts = self.stored_facts(row);
        if let Some(op) = action.op() {
            ops::allowed(&facts, op)?;
        }
        let solo = match action {
            RecordAction::ResumeRun => return Ok(self.resume_solo(&row.id).await.map(drop)?),
            RecordAction::Session(SessionAction::Retract { id, to }) => {
                ops::gate(&facts)?;
                return Ok(self.retract_stored(&self.solos, &row.id, id, to).await?);
            }
            RecordAction::Message { .. } | RecordAction::Answer { .. } => {
                ops::gate(&facts)?;
                self.resume_solo(&row.id).await?
            }
            _ => {
                ops::gate(&facts)?;
                return Err(ops::not_going(&facts).into());
            }
        };
        Ok(self.solo_action(&solo, action)?)
    }

    /// The person stops a live Solo the rule lets stop: its session ends and nothing opens it
    /// again.
    fn cancel_solo(&self, solo: &Solo) -> Result<()> {
        let (conns, moved) = {
            // Asked and changed under one lock: a move of its own (failed, interrupted) comes
            // wholly before, and the rule sees it, or after, and is dropped.
            let mut st = solo.hub.st.lock().unwrap();
            ops::allowed(&self.solo_facts(solo, &st), RecordOp::Cancel)?;
            st.pending.clear();
            let conns: Vec<Arc<AcpConn>> = st.sessions.drain().map(|(_, s)| s.conn).collect();
            self.emit(solo, ev(EventKind::RunCancelled, "user", "停止"));
            (conns, self.move_solo_status(solo, &mut st, RecordStatus::Cancelled))
        };
        for c in conns {
            tokio::spawn(async move { c.kill().await });
        }
        self.solo_status_moved(solo, RecordStatus::Cancelled, moved);
        Ok(())
    }

    /// What the run-action rule reads about a live Solo, from its state `st`, held by the caller.
    pub(crate) fn solo_facts(&self, solo: &Solo, st: &crate::agent::session::HubState<super::SoloState>) -> OpFacts {
        OpFacts {
            status: st.status,
            kind: RecordKind::Solo(solo.kind),
            live: true,
            delivered: false,
            never_started: false,
            lead_busy: st.main.in_turn(),
            asking: st.pending.values().any(|p| !p.outlives_session()),
            paused: false,
        }
    }

    /// The person opened chat `id` in the app. A closed session opens again (`resume_solo`), as a
    /// message would open it, so its controls are there before anything is sent; an open one
    /// counts as used just now, last in line to close when too many chats are open (`trim_chats`).
    /// A stopped chat stays as it is. Only a chat opens this way.
    // @project-doc docs/domains/20261120-chats.md#chat_session
    async fn open_chat(self: &Arc<Self>, id: &str) -> Result<(), Refused> {
        let Some(row) = self.db.record(id)? else { return Err(Refused::NotFound) };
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
        if !solo.kind.titled_by_first_message() || self.db.record(&solo.hub.id)?.is_some_and(|r| !r.goal.is_empty()) {
            return Ok(());
        }
        let title = match text.trim() {
            "" => "看看这些图片",
            t => t,
        };
        self.db.set_solo_title(&solo.hub.id, title)
    }
}
