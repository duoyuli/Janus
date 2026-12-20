//! Goal runs as the other parts ask them (`janus_ports::GoalRuns`): a Loop and the steward queue a
//! goal, a Loop and the team memory's consolidation read what a run delivered, a Loop passes news
//! to the lead of a run it dispatched.

use crate::Runs;
use crate::store::merge_backs::MergeBacksDb;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_model::record::events::EventKind;
use janus_model::run::merge::{MergeBack, delivery_text};
use janus_model::run::origin::Origin;
use janus_ports::{Boxed, GoalRuns};
use janus_session::{SendTo, Sender, Steer};
use serde_json::Value;

impl GoalRuns for Runs {
    fn enqueue<'a>(&'a self, team: &'a str, goal: &'a str, origin: Origin) -> Boxed<'a, Result<String>> {
        Box::pin(async move {
            let me = self.me.upgrade().context("Janus is stopping")?;
            me.enqueue(team, goal, &[], None, false, origin).await
        })
    }

    fn enqueue_now(&self, id: &str, team: &str, goal: &str, images: &[Value], origin: Origin) -> Result<()> {
        Runs::enqueue_now(self, id, team, goal, images, origin)
    }

    /// Accepted since, the acceptance says where the result is, not the delivery's merge note (one
    /// held off the branch is on it now).
    fn last_delivery_text(&self, run_id: &str) -> Option<String> {
        let latest = |kind| {
            janus_base::config::logged(self.k.db.latest_event(run_id, kind), "reading the last delivery").flatten()
        };
        let delivery = latest(EventKind::RunDelivered)?;
        let mut d = delivery.data?;
        if let Some(accepted) = latest(EventKind::RunAccepted).filter(|a| a.seq > delivery.seq) {
            d["merge"]["note"] = serde_json::json!(accepted.text);
        }
        Some(delivery_text(&d))
    }

    fn paused(&self, run_id: &str) -> bool {
        Runs::paused(self, run_id)
    }

    fn merge_backs_since(&self, since: i64) -> Result<Vec<MergeBack>> {
        self.k.db.merge_backs_since(since)
    }

    fn message_lead(&self, run_id: &str, text: &dyn Fn(Lang) -> String) -> Result<bool> {
        let Some(run) = self.run(run_id) else { return Ok(false) };
        let m = self.sessions.post_message(&run, Sender::Janus, "lead", "", &text(run.hub.lang), &[]);
        self.sessions.send_steer(&run, SendTo::LEAD, Steer::Message(m))?;
        Ok(true)
    }
}
