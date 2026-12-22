//! A Solo whose Agent is out of quota. On the stand-in the person set it goes on by itself.
//! Without one a chat asks, as a goal run does; a Loop's wake and a consolidation fail with the
//! reason, since nobody is waiting on them.

use super::{Solo, SoloKind};
use crate::Solos;
use anyhow::{Context, Result};
use janus_kernel::records::RecordsDb;
use janus_kernel::told::Happened;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::seats::Asker;
use janus_model::session::SessionKey;
use janus_session::quota::{Answer, go_on_words};
use janus_session::{SendTo, Sender, Steer};
use std::sync::Arc;

impl Solos {
    /// The session of `solo` on Agent `agent` broke off with `error`. Out of quota with a stand-in
    /// set, it goes on there, and nothing failed: says whether it does.
    // @project-doc docs/domains/20261031-run_lifecycle.md#quota
    pub(super) async fn goes_on_elsewhere(self: &Arc<Self>, solo: &Solo, agent: &str, error: &str) -> bool {
        if !janus_base::problem::agent::out_of_quota(error) {
            return false;
        }
        let id = solo.hub.id.as_str();
        let settled = {
            let _turn = self.registry.revival().await;
            if !self.sessions.has_stand_in(solo, agent) {
                return false;
            }
            let wait = self.sessions.stop_record_for_quota(&self.registry, id, agent, error);
            let wait = janus_base::config::logged(wait, "recording that a Solo's Agent is out of quota").flatten();
            self.sessions.out_of_quota(&self.registry, id, agent, wait.as_ref())
        };
        solo.hub.watch.lock().unwrap().remove(&SessionKey::Lead);
        settled
            && janus_base::config::logged(
                self.go_on_after_quota(id, true, Asker::Schedule).await,
                "going on on the stand-in Agent",
            )
            .is_some()
    }

    /// `solo` failed on Agent `agent` with `error`: out of quota, the Agent is known to be, and a chat
    /// waits for the person to say how it goes on.
    pub(super) fn waits_for_quota(&self, solo: &Solo, agent: &str, error: &str) {
        if !janus_base::problem::agent::out_of_quota(error) {
            return;
        }
        let id = solo.hub.id.as_str();
        let wait = match solo.kind {
            SoloKind::Chat => janus_base::config::logged(
                self.sessions.stop_record_for_quota(&self.registry, id, agent, error),
                "recording that a chat's Agent is out of quota",
            )
            .flatten(),
            SoloKind::Loop | SoloKind::Consolidation => None,
        };
        self.sessions.out_of_quota(&self.registry, id, agent, wait.as_ref());
        self.k.tell(Happened::Relisted(id));
    }

    /// The person settles wait `key` of Solo `id`: it goes on on Agent `to`, or on the same one,
    /// which has quota again.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_action_types
    pub(super) async fn answer_quota(
        self: &Arc<Self>,
        id: &str,
        key: &str,
        to: Option<&str>,
        always: bool,
    ) -> Result<()> {
        let settled = {
            // Nothing brings it back halfway through its member changing.
            let _turn = self.registry.revival().await;
            self.sessions.settle_quota(&self.registry, id, Answer { key, to, always, automatic: false })?
        };
        self.go_on_after_quota(id, settled.to.is_some(), Asker::Person).await
    }

    /// Solo `id` goes on with the turn that broke off. `moved` to another Agent, a session still
    /// open on the old one closes first.
    async fn go_on_after_quota(self: &Arc<Self>, id: &str, moved: bool, asker: Asker) -> Result<()> {
        if moved && let Some(solo) = self.solo(id) {
            solo.hub.st.lock().unwrap().main.park();
            let _ = self.sessions.send_steer(&*solo, SendTo::LEAD, Steer::Finish);
        }
        self.registry.parked_gone(id).await?;
        let _turn = self.registry.revival().await;
        let solo = match self.solo(id) {
            Some(solo) => {
                self.tell_to_go_on(&solo)?;
                solo
            }
            None => {
                let row = self.k.db.record(id)?.context("没有这个记录")?;
                self.revive(&row, asker, |solo| self.tell_to_go_on(solo))?
            }
        };
        self.kinds.of(solo.kind).went_on(self, &solo);
        Ok(())
    }

    /// Tell `solo` to go on with what broke off: nothing when a message still waits for it, which
    /// it had not read yet. What a wake or a consolidation is about is in its prompt alone, so that
    /// goes in again; a chat has the person's words in its session or its history.
    fn tell_to_go_on(&self, solo: &Arc<Solo>) -> Result<()> {
        if solo.hub.st.lock().unwrap().notes.get("lead").is_some_and(|n| !n.is_empty()) {
            return Ok(());
        }
        let words = go_on_words(solo.hub.lang);
        let mut text = words.to_string();
        if solo.kind != SoloKind::Chat
            && let Some(prompt) = self
                .k
                .db
                .events_of(&solo.hub.id, EventKind::UserMessage, 0)?
                .into_iter()
                .rfind(|e| e.subtask.is_none() && e.to() == Some(Actor::Lead))
        {
            let said = prompt.data.as_ref().and_then(|d| d["text"].as_str()).unwrap_or(&prompt.text);
            // The last one may be these words already, from another Agent that ran out.
            text = format!("{words}\n\n{}", said.strip_prefix(words).unwrap_or(said).trim_start());
        }
        let m = self.sessions.post_message(&**solo, Sender::Janus, "lead", "", &text, &[]);
        self.sessions.send_steer(&**solo, SendTo::LEAD, Steer::Message(m))
    }
}
