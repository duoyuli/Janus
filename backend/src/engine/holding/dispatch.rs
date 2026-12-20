//! Where a person's action on a record goes: once the session layer has checked the request
//! (`Sessions::request_action`), the goal run (`Runs::act_on_run`) or the Solo
//! (`Solos::act_on_solo`) does it.

use crate::app::App;
use janus_model::record::LogOwner;
use janus_session::action::{ActionReply, ActionRequest, Refused};
use std::sync::Arc;

impl App {
    /// A person's action on a record, a goal run or a Solo, as the HTTP API receives it: the
    /// session layer checks the request, then the run or the Solo does it.
    pub async fn request_action(
        self: &Arc<Self>,
        record_id: &str,
        req: &ActionRequest,
    ) -> Result<ActionReply, Refused> {
        self.sessions
            .request_action(record_id, req, |row| async move {
                match row.kind.owner() {
                    LogOwner::Run => self.runs.act_on_run(&row.id, &req.action).await,
                    LogOwner::Solo => self.solos.act_on_solo(&row, &req.action).await,
                }
            })
            .await
    }
}
