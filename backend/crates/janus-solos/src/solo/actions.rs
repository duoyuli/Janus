//! What the person does to a Solo: talk to it, answer it, decide what its agent asks, switch its
//! controls, stop its turn or stop it. The rule each action asks is the Solo's (`super::ops`),
//! with what the service knows of it. After a restart, the Solos left open are interrupted
//! (`Solos::recover`).

use super::{Solo, SoloKind};
use crate::Solos;
use anyhow::{Result, anyhow, bail};
use janus_base::lang::Lang;
use janus_kernel::records::RecordRow;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::told::Happened;
use janus_model::dispatch::{Stopped, Stopper};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::record::ops::{Common, RecordOp, Why};
use janus_model::record::status::{AfterRestart, RecordStatus};
use janus_ports::HearsFirst;
use janus_session::Deleted;
use janus_session::acp::client::AcpConn;
use janus_session::action::{By, RecordAction, Refused, Reply, Said, SessionAction};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::block_in_place;

impl Solos {
    /// An action on a live Solo.
    pub fn solo_action(self: &Arc<Self>, solo: &Arc<Solo>, action: &RecordAction) -> Result<()> {
        // Stopping asks the rule itself, under the lock it changes the status in.
        if let Some(op) = action.op().filter(|op| *op != RecordOp::Cancel) {
            solo.facts(&solo.hub.st.lock().unwrap()).allowed(op)?;
        }
        match action {
            RecordAction::Answer { key, subtask, answer, note, by } => {
                self.sessions.pending_owner(&**solo, key)?;
                self.sessions.answered(&**solo, key, (subtask, "lead"), Reply { answer, note, by: *by }, false)?;
                self.kinds.of(solo.kind).answered(self, solo);
                self.answered_by(solo, key, *by);
                Ok(())
            }
            RecordAction::Message { text, images, to, by, passed, comments } => {
                let said = Said { text, images, by: *by, passed: passed.as_ref(), comments: comments.as_ref() };
                self.sessions.message(&**solo, said, to, &to.member, |text| {
                    self.title_by_first_message(solo, text)?;
                    Ok(false)
                })
            }
            RecordAction::Cancel { by } => self.cancel_solo(solo, by.as_ref()),
            RecordAction::Goal { .. } => bail!("只有目标任务有目标可改"),
            RecordAction::MergeTarget { .. } => bail!("只有目标任务把结果带回分支"),
            // The rule above refuses these for a Solo.
            RecordAction::Pause | RecordAction::Resume | RecordAction::Start | RecordAction::ResumeRun => {
                unreachable!("the rule refuses {} for a live Solo", action.name())
            }
            // Done to the chat's record before a Solo is chosen (`act_on_solo`).
            RecordAction::Open
            | RecordAction::Rename { .. }
            | RecordAction::Project { .. }
            | RecordAction::Crew { .. }
            | RecordAction::Unsend { .. }
            | RecordAction::SendNow { .. }
            | RecordAction::Quota { .. } => {
                unreachable!("{} does not go through a live Solo", action.name())
            }
            RecordAction::Session(a) => {
                self.sessions.session_action(&**solo, a, "")?;
                if let SessionAction::Approve { key, decided, .. } = a {
                    self.answered_by(solo, key, decided.by);
                }
                if matches!(a, SessionAction::Interrupt { .. }) && solo.hub.st.lock().unwrap().stopped_unread {
                    self.k.tell(Happened::ChatStopped(&solo.hub.id));
                }
                Ok(())
            }
        }
    }

    /// Request `key` of `solo` was answered `by` someone: whoever had it before the person hears of the
    /// person's answer.
    fn answered_by(&self, solo: &Solo, key: &str, by: By) {
        if !by.agent() {
            HearsFirst::answered(self, &solo.hub.id, key);
        }
    }

    /// A person's action on Solo `row` (the service's `request_action` has checked the request): on the
    /// live Solo, or on its record.
    pub async fn act_on_solo(self: &Arc<Self>, row: &RecordRow, action: &RecordAction) -> Result<(), Refused> {
        // Opening a chat looks at its record and its session, live or not.
        if let RecordAction::Open = action {
            return self.open_chat(&row.id).await;
        }
        // A title is the record's, whether its session is open or not.
        if let RecordAction::Rename { title } = action {
            return Ok(self.sessions.rename(&self.registry, row, title)?);
        }
        if let RecordAction::Project { project } = action {
            return self.put_in_project(row, project).await;
        }
        if let RecordAction::Crew { team } = action {
            return self.bring_in(row, team).await;
        }
        // Settled on the record, whether its session is open or not.
        if let RecordAction::Quota { key, to, always } = action {
            return Ok(self.answer_quota(&row.id, key, to.as_deref(), *always).await?);
        }
        // A message that waits is its session's to give back, or the log's when there is none.
        if let Some((what, id, to)) = action.on_waiting() {
            return Ok(self.sessions.on_waiting(&self.registry, &row.id, what, id, to).await?);
        }
        // A message to one whose settings changed meets it as it is now, as its next wake would.
        if let (RecordAction::Message { .. }, Some(kind)) = (action, row.kind.solo()) {
            self.close_outdated(&row.id, kind, Duration::ZERO).await?;
        }
        match self.solo(&row.id) {
            Some(solo) => Ok(self.solo_action(&solo, action)?),
            None => {
                // It may have closed, or become a run, since the request read it.
                let row = self.solo_row(&row.id)?;
                self.dispatch_stored_solo(&row, action).await
            }
        }
    }

    /// An action on a Solo that is not live: continuing it, or a message or an answer, which
    /// bring it back first; taking a message back needs nothing running.
    async fn dispatch_stored_solo(self: &Arc<Self>, row: &RecordRow, action: &RecordAction) -> Result<(), Refused> {
        if let Some(op) = action.op() {
            self.stored_facts(row).allowed(op)?;
        }
        let solo = match action {
            RecordAction::ResumeRun => return Ok(self.resume_solo(&row.id).await.map(drop)?),
            RecordAction::Session(SessionAction::Retract { id, to }) => {
                return Ok(self.sessions.retract_stored(&self.registry, &row.id, id, to).await?);
            }
            RecordAction::Message { .. } | RecordAction::Answer { .. } => self.resume_solo(&row.id).await?,
            _ => return Err(Why::from(Common::not_going(row.status)).into()),
        };
        Ok(self.solo_action(&solo, action)?)
    }

    /// Delete Solo `id` (the service's `delete_record`, or a Loop's session with its Loop): a chat goes
    /// while it talks, its session stopped first, and its copy with it, what the person's branch does not
    /// have of it kept as a patch.
    pub async fn delete_solo(self: &Arc<Self>, id: &str) -> Result<Deleted, Refused> {
        let _solos = self.registry.revival(id).await;
        let Some(row) = self.k.db.record(id)? else { return Err(Refused::NotFound) };
        self.sessions.take_out(&self.registry, id).await;
        let patch = block_in_place(|| self.put_away_copy(&row)).map_err(Refused::Invalid)?;
        self.sessions.remove_record(&row)?;
        Ok(Deleted { patch })
    }

    /// The person, or `by`, stops a live Solo the rule lets stop: its session ends and nothing opens it
    /// again.
    pub(crate) fn cancel_solo(&self, solo: &Solo, by: Option<&Stopper>) -> Result<()> {
        let (conns, moved) = {
            // Asked and changed under one lock: a move of its own (failed, interrupted) comes
            // wholly before, and the rule sees it, or after, and is dropped.
            // Stored first: a stop that could not be stored stops nothing.
            let mut st = solo.hub.st.lock().unwrap();
            solo.facts(&st).allowed(RecordOp::Cancel)?;
            let moved = self.sessions.move_status(solo, &mut st, RecordStatus::Cancelled)?;
            st.pending.clear();
            let conns: Vec<Arc<AcpConn>> = st.sessions.drain().map(|(_, s)| s.conn).collect();
            self.sessions.emit(solo, Stopper::event(by, Stopped::Run));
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
                drop(st);
                self.look_at_copy(id);
                return Ok(());
            }
        }
        if row.status != RecordStatus::Cancelled {
            self.resume_solo(id).await?;
        }
        self.look_at_copy(id);
        Ok(())
    }

    /// A Solo its kind lists by its first message (a chat): the first one the person sends titles
    /// it, unless it has a title already (theirs, given before it).
    pub fn title_by_first_message(&self, solo: &Solo, text: &str) -> Result<()> {
        if !solo.kind.titled_by_first_message() {
            return Ok(());
        }
        let title = match text.trim() {
            "" => "看看这些图片",
            t => t,
        };
        if self.k.db.set_solo_title_if_none(&solo.hub.id, title)? {
            self.k.tell(Happened::Relisted(&solo.hub.id));
        }
        Ok(())
    }
}

impl Solos {
    /// After a restart: every Solo left open (a chat, a Loop's session, a consolidation) ended with
    /// the process that held its session, and is put on record as interrupted, one at a time. It
    /// waits for the person, or its Loop's next wake; one that fails is logged and left as it was
    /// (the next start tries it again). Only the database failing to list them stops the service.
    /// A chat whose files were moving into a project first is there, or back where it was.
    pub fn recover(&self) -> anyhow::Result<()> {
        self.recover_moves();
        janus_base::config::logged(self.recover_copies(), "recovering the chats' copies");
        for id in self.k.db.unfinished_solos()? {
            janus_base::config::logged(self.sessions.background_lost(&id), &format!("the background of {id}"));
            let recovered = self
                .sessions
                .record(
                    &id,
                    ev(EventKind::RunInterrupted, Actor::Janus, AfterRestart::Person.text(Lang::Zh, ""))
                        .data(json!({ "after": AfterRestart::Person })),
                )
                .and_then(|_| self.k.db.set_solo_status(&id, RecordStatus::Interrupted));
            janus_base::config::logged(recovered, &format!("recovering {id}"));
        }
        Ok(())
    }
}
