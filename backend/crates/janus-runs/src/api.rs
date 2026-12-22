//! Goal runs' own HTTP routes (docs/interfaces/20261213-http_api_routes.md#routes): making one,
//! what to remind the person of before it starts, and the MCP servers of their sessions
//! (`serve`). The lists, a run's pages and the actions on
//! it are served where goal runs and Solos meet, which knows both.

use crate::Runs;
use crate::orchestrator::NewRun;
use axum::Router;
use axum::extract::State;
use axum::routing::{get, post};
use janus_kernel::Kernel;
use janus_kernel::http::HasKernel;
use janus_kernel::http::{ApiResult, Body, Params, reply};
use janus_session::serve;
use serde::Deserialize;
use serde_json::json;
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
        .route("/api/runs", post(create))
        .route("/api/runs/preflight", get(preflight))
        .route("/mcp/run/{id}/{token}/lead", post(serve::janus::<Runs>).get(serve::no_stream))
        .route("/mcp/run/{id}/{token}/subtask/{subtask}", post(serve::janus::<Runs>).get(serve::no_stream))
        .route("/mcp/run/{id}/{token}/lead/tools", post(serve::routed::<Runs>).get(serve::no_stream))
        .route("/mcp/run/{id}/{token}/subtask/{subtask}/tools", post(serve::routed::<Runs>).get(serve::no_stream))
}

/// A new goal run in a project, queued for its turn.
async fn create(State(runs): State<Arc<Runs>>, Body(req): Body<NewRun>) -> ApiResult {
    reply(json!({ "id": runs.create_run(req).await? }))
}

#[derive(Deserialize)]
struct PreflightQuery {
    project: String,
}

/// What to remind the person of before a run starts in a project (they may go ahead anyway).
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_preflight
async fn preflight(State(runs): State<Arc<Runs>>, Params(q): Params<PreflightQuery>) -> ApiResult {
    reply(json!(runs.preflight(&q.project).await?))
}
