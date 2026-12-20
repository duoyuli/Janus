//! The records as the steward asks them (`janus_ports::Records`): what one asks of the person, its
//! state, the lists, the inbox, and an action on it, each read where the app reads it for its own pages.

use crate::app::App;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_kernel::records::RecordRow;
use janus_model::inbox::InboxLists;
use janus_model::pending::RecordAsks;
use janus_model::record::glance::RecordGlance;
use janus_ports::{Boxed, Records};
use janus_session::action::{ActionReply, ActionRequest, Refused};
use std::sync::{Arc, Weak};

/// The records of the app it is wired into.
pub(crate) struct RecordsOf(pub(crate) Weak<App>);

impl RecordsOf {
    fn app(&self) -> Result<Arc<App>> {
        self.0.upgrade().context("Janus is stopping")
    }
}

impl Records for RecordsOf {
    fn asks(&self, row: &RecordRow, l: Lang) -> Result<RecordAsks> {
        let asks = self.app()?.run_asks(row, l)?;
        Ok(RecordAsks { pending: asks.pending, delivered: asks.result.map(|r| r.d) })
    }

    /// While Janus stops, a row says nothing of its state.
    fn row_label(&self, row: &RecordRow, l: Lang) -> Pill {
        match self.0.upgrade() {
            Some(app) => app.row_label(row, l),
            None => Pill { text: String::new(), tone: Tone::Gray },
        }
    }

    fn listed(&self, rows: Vec<RecordRow>, l: Lang) -> Result<Vec<RecordGlance>> {
        let listed = self.app()?.listed(rows, l)?;
        Ok(listed
            .into_iter()
            .map(|r| RecordGlance {
                id: r.row.id,
                title: r.title,
                label: r.label,
                team: r.team,
                team_name: r.team_name,
            })
            .collect())
    }

    fn inbox(&self, l: Lang, now: i64) -> Result<InboxLists> {
        let inbox = self.app()?.inbox(l, now)?;
        Ok(InboxLists { pending: inbox.pending, later: inbox.later })
    }

    fn request_action<'a>(&'a self, id: &'a str, req: &'a ActionRequest) -> Boxed<'a, Result<ActionReply, Refused>> {
        Box::pin(async move {
            let app = self.app()?;
            app.request_action(id, req).await
        })
    }
}
