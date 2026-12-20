//! Where a person's action on a record goes: once the session layer has checked the request
//! (`Sessions::request_action`), the goal run or the Solo does it (`Holds::act`).

use super::Holding;
use janus_session::action::{ActionReply, ActionRequest, Refused};

impl Holding {
    /// A person's action on a record, a goal run or a Solo, as the HTTP API receives it: the
    /// session layer checks the request, then the run or the Solo does it.
    pub async fn request_action(&self, record_id: &str, req: &ActionRequest) -> Result<ActionReply, Refused> {
        self.sessions
            .request_action(record_id, req, |row| async move { self.of(row.kind.owner()).act(&row, &req.action).await })
            .await
    }
}
