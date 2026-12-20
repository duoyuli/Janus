//! A record's view as the steward reads it (`janus_ports::RecordViews`): where a goal run is, as
//! its page shows it, and what an event says.

use crate::app::App;
use crate::engine::view::{Layout, member_key};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_model::record::log::Event;
use janus_model::run::glance::{GoalGlance, SubtaskGlance};
use janus_ports::RecordViews;
use std::sync::Weak;

/// The record views of the app it is wired into.
pub(crate) struct RecordViewsOf(pub(crate) Weak<App>);

impl RecordViews for RecordViewsOf {
    /// Read as its page is with the lead's session shown, so the lead's last reply is the one the
    /// person sees; nothing while Janus stops.
    fn goal_glance(&self, id: &str, l: Lang) -> Result<Option<GoalGlance>> {
        let Some(app) = self.0.upgrade() else { return Ok(None) };
        let layout = Layout { session: Some(member_key("lead")), ..Default::default() };
        let Some(view) = app.record_view(id, None, l, layout)? else { return Ok(None) };
        let state = view.state;
        let subtasks = state
            .subtasks
            .into_iter()
            .map(|t| SubtaskGlance { state: t.pill.map(|p| p.text).unwrap_or_default(), title: t.title })
            .collect();
        Ok(Some(GoalGlance {
            goal: state.run.goal_now.unwrap_or(state.run.goal),
            subtasks,
            lead_said: state.lead_reply.map(|r| r.text),
        }))
    }

    fn said(&self, e: &Event, l: Lang) -> String {
        crate::engine::view::said(e, l)
    }
}
