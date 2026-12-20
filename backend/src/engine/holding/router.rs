//! The library's MCP router as a session reaches it (`janus-tools`): a request with its holder's
//! token, served by the router of the run or the Solo it names (`session::router`).

use super::Holding;
use crate::app::App;
use anyhow::Result;
use janus_model::record::LogOwner;
use janus_model::session::SessionKey;
use serde_json::Value;
use std::sync::Arc;

impl App {
    /// One MCP request to the router from a session of a run or a Solo (`seat` as for the board).
    // @project-doc docs/domains/20261116-resource_library.md#mcp_router
    pub async fn mcp_tools(
        self: &Arc<Self>,
        owner: LogOwner,
        run_id: &str,
        token: &str,
        seat: &SessionKey,
        req: Value,
    ) -> Result<Option<Value>> {
        match self.session_holder(owner, run_id, token, seat)? {
            Holding::Run(run) => self.sessions.router_request(&run, seat, req).await,
            Holding::Solo(solo) => self.sessions.router_request(&solo, seat, req).await,
        }
    }
}
