//! Goal runs as the other parts ask them (`janus_ports::GoalRuns`): a Loop and the steward queue a
//! goal, a Loop and the project memory's consolidation read what a run delivered, a Loop passes news
//! to the lead of a run it dispatched; and as holding asks them (`janus_ports::Holds`).

use crate::Runs;
use crate::orchestrator::actions::never_started;
use crate::store::merge_backs::MergeBacksDb;
use anyhow::{Context, Result};
use janus_kernel::records::RecordRow;
use janus_kernel::records::RecordsDb;
use janus_model::record::facts::OpFacts;
use janus_model::record::status::RecordStatus;
use janus_model::run::merge::{MergeBack, delivery_text};
use janus_model::run::origin::NewGoal;
use janus_model::run::status::SubtaskStatus;
use janus_model::seats::Asker;
use janus_model::session::first_asked::Returned;
use janus_model::session::status::Parked;
use janus_model::who::Team;
use janus_ports::{Boxed, GoalRuns, Holds};
use janus_session::Deleted;
use janus_session::action::{RecordAction, Refused};
use janus_session::first_asked::Stands;
use janus_session::messages::FromLoop;
use janus_session::{SendTo, Steer};
use std::path::Path;

impl GoalRuns for Runs {
    fn enqueue(&self, goal: NewGoal) -> Boxed<'_, Result<String>> {
        Box::pin(async move { self.me.upgrade().context("Janus is stopping")?.enqueue(goal).await })
    }

    fn enqueue_now(&self, id: &str, goal: NewGoal) -> Result<()> {
        Runs::enqueue_now(self, id, goal)
    }

    fn take_chat(&self, chat: &RecordRow, team: &Team) -> Result<()> {
        Runs::take_chat(self, chat, team)
    }

    fn last_delivery_text(&self, run_id: &str) -> Option<String> {
        let delivery =
            janus_base::config::logged(self.k.db.last_delivery(run_id), "reading the last delivery").flatten()?;
        Some(delivery_text(&delivery.data?))
    }

    fn paused(&self, run_id: &str) -> bool {
        Runs::paused(self, run_id)
    }

    fn merge_backs_since(&self, since: i64) -> Result<Vec<MergeBack>> {
        self.k.db.merge_backs_since(since)
    }

    fn tell_from_loop(&self, run_id: &str, title: &str, words: &str) -> Result<bool> {
        let Some(run) = self.run(run_id) else { return Ok(false) };
        let m = self.sessions.post_from_loop(&run, FromLoop { title, hears: false }, words);
        self.sessions.send_steer(&run, SendTo::LEAD, Steer::Message(m))?;
        Ok(true)
    }

    fn question_returned(&self, run_id: &str, key: &str, why: Returned) -> Result<bool> {
        Runs::question_returned(self, run_id, key, why)
    }

    fn answer_from_chat<'a>(
        &'a self,
        chat: &'a str,
        run_id: &'a str,
        key: &'a str,
        answer: &'a str,
    ) -> Boxed<'a, Result<Stands>> {
        Box::pin(async move {
            let runs = self.me.upgrade().context("Janus is stopping")?;
            runs.answer_from_chat(chat, run_id, key, answer).await
        })
    }

    fn tell_from_chat<'a>(&'a self, run_id: &'a str, name: &'a str, words: &'a str) -> Boxed<'a, Result<()>> {
        Box::pin(async move {
            let runs = self.me.upgrade().context("Janus is stopping")?;
            // One that waits for its turn reads this as it starts; one that could not start does so now.
            let row = self.k.db.record(run_id)?.with_context(|| format!("没有任务 {run_id}"))?;
            if never_started(&row) && matches!(row.status, RecordStatus::Queued | RecordStatus::Failed) {
                self.sessions.record_from_chat(run_id, name, words)?;
                return if row.status == RecordStatus::Failed { runs.start_again(run_id) } else { Ok(()) };
            }
            let run = runs.resume_run_by(run_id, Asker::Schedule).await?;
            let m = self.sessions.post_from_chat(&*run, name, words);
            self.sessions.send_steer(&*run, SendTo::LEAD, Steer::Message(m))
        })
    }

    fn stop<'a>(&'a self, run_id: &'a str) -> Boxed<'a, Result<()>> {
        Box::pin(async move {
            let runs = self.me.upgrade().context("Janus is stopping")?;
            runs.stop_for_agent(run_id).await.map_err(|refused| match refused {
                Refused::NotFound => anyhow::anyhow!("没有任务 {run_id}"),
                Refused::Conflict(why) | Refused::Invalid(why) => why,
            })
        })
    }

    fn run_in_folder(&self, top: &Path) -> Option<String> {
        self.direct_run_there(top, "")
    }
}

/// Goal runs as holding asks them.
impl Holds for Runs {
    fn live(&self, id: &str) -> bool {
        self.run(id).is_some()
    }

    fn facts(&self, row: &RecordRow) -> OpFacts {
        OpFacts::Goal(match self.run(&row.id) {
            Some(run) => self.live_facts(&run),
            None => self.stored_goal_facts(row),
        })
    }

    fn act<'a>(&'a self, row: &'a RecordRow, action: &'a RecordAction) -> Boxed<'a, Result<(), Refused>> {
        Box::pin(async move {
            let runs = self.me.upgrade().ok_or_else(|| anyhow::anyhow!("Janus is stopping"))?;
            runs.act_on_run(&row.id, action).await
        })
    }

    fn delete<'a>(&'a self, id: &'a str) -> Boxed<'a, Result<Deleted, Refused>> {
        Box::pin(async move {
            let runs = self.me.upgrade().ok_or_else(|| anyhow::anyhow!("Janus is stopping"))?;
            runs.delete_goal(id).await
        })
    }

    fn discard<'a>(&'a self, id: &'a str) -> Boxed<'a, Result<Deleted, Refused>> {
        Box::pin(async move {
            let runs = self.me.upgrade().ok_or_else(|| anyhow::anyhow!("Janus is stopping"))?;
            runs.discard_goal(id).await
        })
    }

    fn unmerged(&self, row: &RecordRow) -> bool {
        self.left_unmerged(row)
    }

    fn idlest(&self) -> Option<(i64, String)> {
        Runs::idlest(self).map(|(since, run)| (since, run.hub.id.clone()))
    }

    fn park(&self, id: &str) {
        if let Some(run) = self.run(id) {
            let _ = self.sessions.send_steer(&*run, SendTo::LEAD, Steer::Park(Parked::Full));
        }
    }

    /// A goal not delivered yet (starting, or running, paused too), a subtask running or waiting
    /// for its automatic retry, or the lead in a turn after delivery. A session open but waiting
    /// for the person is not at work.
    fn at_work(&self) -> Vec<String> {
        self.all()
            .iter()
            .filter(|r| {
                let st = r.hub.st.lock().unwrap();
                st.main.in_turn()
                    || st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running || t.retry_at.is_some())
                    || matches!(st.status, RecordStatus::Starting | RecordStatus::Running)
            })
            .map(|r| r.hub.id.clone())
            .collect()
    }

    fn holds_agent(&self, agent: &str) -> bool {
        self.all().iter().any(|r| r.hub.members().iter().any(|m| m.agent == agent) && r.holds_agents())
    }
}
