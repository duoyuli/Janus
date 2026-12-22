//! Goal runs' own HTTP routes (docs/interfaces/20261213-http_api_routes.md#routes): the MCP servers
//! of their sessions (`serve`). Starting one, the lists, a run's pages and the actions on it are
//! served where goal runs and Solos meet, which knows both.

use crate::Runs;
use axum::Router;
use axum::routing::post;
use janus_kernel::Kernel;
use janus_kernel::http::HasKernel;
use janus_session::serve;
use std::sync::Arc;

impl HasKernel for Runs {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// Goal runs' routes; the service merges them with the rest.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn routes() -> Router<Arc<Runs>> {
    Router::new()
        .route("/mcp/run/{id}/{token}/lead", post(serve::janus::<Runs>).get(serve::no_stream))
        .route("/mcp/run/{id}/{token}/subtask/{subtask}", post(serve::janus::<Runs>).get(serve::no_stream))
        .route("/mcp/run/{id}/{token}/lead/tools", post(serve::routed::<Runs>).get(serve::no_stream))
        .route("/mcp/run/{id}/{token}/subtask/{subtask}/tools", post(serve::routed::<Runs>).get(serve::no_stream))
}
