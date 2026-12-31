//! Who reads the comments on an artifact's page: the main session of the record it was published in, a goal run's
//! lead or a Solo's one agent. What `janus_library::artifacts` needs of it, and no more (`Reader`): what it is
//! called, how what was sent is coming along, and giving it a message.

use super::Holding;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_kernel::records::RecordRow;
use janus_library::artifacts::comments::{Part, Reader, Sent, Stage};
use janus_session::RecordSnapshot;
use janus_session::action::Refused;
use std::collections::HashMap;

/// The main session of record `row`, as a reader of its pages.
// @project-doc docs/domains/20261209-artifacts.md#comments
pub struct PageReader<'a> {
    pub holding: &'a Holding,
    pub row: &'a RecordRow,
}

impl Reader for PageReader<'_> {
    fn name(&self) -> String {
        let snapshot = RecordSnapshot::of(&self.row.snapshot).unwrap_or_default();
        let lead = snapshot.members().iter().find(|m| m.lead && !m.name.is_empty());
        lead.map_or_else(|| "Agent".into(), |m| m.name.clone())
    }

    fn heard(&self, artifact: &str) -> Result<HashMap<Sent, Stage>> {
        self.holding.sessions.comments_heard(&self.row.id, artifact)
    }

    async fn send(&self, artifact: &str, version: u32, parts: &[Part]) -> Result<(), String> {
        let lang = Lang::of_snapshot(&self.row.snapshot);
        let refused = |why: Refused| match why {
            Refused::NotFound => lang.pick("这条记录已经不在了", "Its record is gone").to_string(),
            Refused::Conflict(why) | Refused::Invalid(why) => format!("{why:#}"),
        };
        let message =
            self.holding.sessions.artifact_message(&self.row.id, artifact, version, parts).map_err(refused)?;
        self.holding.request_action(&self.row.id, &message).await.map(drop).map_err(refused)
    }
}
