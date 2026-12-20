//! Goal runs as the other parts ask them (`janus_ports::GoalRuns`): a Loop and the steward queue a
//! goal, a Loop and the team memory's consolidation read what a run delivered.

use crate::app::App;
use crate::team::run::store::merge_backs::MergeBacksDb;
use anyhow::{Context, Result};
use janus_kernel::records::RecordsDb;
use janus_model::record::events::EventKind;
use janus_model::run::merge::{MergeBack, delivery_text};
use janus_model::run::origin::Origin;
use janus_ports::{Boxed, GoalRuns};
use serde_json::Value;
use std::sync::{Arc, Weak};

/// The goal runs of the app it is wired into.
pub(crate) struct GoalRunsOf(pub(crate) Weak<App>);

impl GoalRunsOf {
    fn app(&self) -> Result<Arc<App>> {
        self.0.upgrade().context("Janus is stopping")
    }
}

impl GoalRuns for GoalRunsOf {
    fn enqueue<'a>(&'a self, team: &'a str, goal: &'a str, origin: Origin) -> Boxed<'a, Result<String>> {
        Box::pin(async move { self.app()?.enqueue(team, goal, &[], None, false, origin).await })
    }

    fn enqueue_now(&self, id: &str, team: &str, goal: &str, images: &[Value], origin: Origin) -> Result<()> {
        self.app()?.enqueue_now(id, team, goal, images, origin)
    }

    /// Accepted since, the acceptance says where the result is, not the delivery's merge note (one
    /// held off the branch is on it now).
    fn last_delivery_text(&self, run_id: &str) -> Option<String> {
        let app = self.0.upgrade()?;
        let latest = |kind| {
            janus_base::config::logged(app.k.db.latest_event(run_id, kind), "reading the last delivery").flatten()
        };
        let delivery = latest(EventKind::RunDelivered)?;
        let mut d = delivery.data?;
        if let Some(accepted) = latest(EventKind::RunAccepted).filter(|a| a.seq > delivery.seq) {
            d["merge"]["note"] = serde_json::json!(accepted.text);
        }
        Some(delivery_text(&d))
    }

    fn paused(&self, run_id: &str) -> bool {
        self.0.upgrade().is_some_and(|app| app.paused(run_id))
    }

    fn merge_backs_since(&self, since: i64) -> Result<Vec<MergeBack>> {
        self.app()?.k.db.merge_backs_since(since)
    }
}
