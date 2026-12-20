//! The records as the steward and a record's pages ask them (`janus_ports::Records`): whether one
//! is in memory and what can be done to it, what it asks of the person, its state, the lists, the
//! inbox, and an action on it, each read where the app reads it for its own pages.

use crate::engine::holding::Holding;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::Pill;
use janus_kernel::records::RecordRow;
use janus_model::inbox::InboxLists;
use janus_model::pending::RecordAsks;
use janus_model::record::facts::OpFacts;
use janus_model::record::glance::RecordGlance;
use janus_ports::{Boxed, Records};
use janus_session::action::{ActionReply, ActionRequest, Refused};

impl Records for Holding {
    fn live(&self, id: &str) -> bool {
        Holding::live(self, id)
    }

    fn facts(&self, row: &RecordRow) -> OpFacts {
        Holding::facts(self, row)
    }

    fn asks(&self, row: &RecordRow, l: Lang) -> Result<RecordAsks> {
        self.views.asks(row, self.live(&row.id), l)
    }

    fn row_label(&self, row: &RecordRow, l: Lang) -> Pill {
        Holding::row_label(self, row, l)
    }

    fn listed(&self, rows: Vec<RecordRow>, l: Lang) -> Result<Vec<RecordGlance>> {
        Ok(Holding::listed(self, rows, l)?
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
        let inbox = Holding::inbox(self, l, now)?;
        Ok(InboxLists { pending: inbox.pending, later: inbox.later })
    }

    fn request_action<'a>(&'a self, id: &'a str, req: &'a ActionRequest) -> Boxed<'a, Result<ActionReply, Refused>> {
        Box::pin(Holding::request_action(self, id, req))
    }
}
