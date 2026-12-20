//! The kernel's HTTP routes (docs/interfaces/20261213-http_api_routes.md#routes): the person's
//! app-wide choices, the language and the time zone (`prefs`).

use crate::Kernel;
use crate::http::{ApiResult, Body, Wording, reply};
use axum::Router;
use axum::extract::State;
use axum::routing::get;
use serde_json::{Value, json};
use std::sync::Arc;

/// The kernel's routes; the service merges them with the others.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn routes() -> Router<Arc<Kernel>> {
    Router::new()
        .route("/api/stream", get(crate::stream::all))
        .route("/api/language", get(language).put(save_language))
        .route("/api/time-zone", get(time_zone).put(save_time_zone))
}

// @project-doc docs/domains/20261031-goal_mode.md#prompt_language
async fn language(State(k): State<Arc<Kernel>>) -> ApiResult {
    reply(json!({ "language": k.language() }))
}

async fn save_language(State(k): State<Arc<Kernel>>, Body(body): Body<Value>) -> ApiResult {
    reply(k.save_language(&body)?)
}

/// The time zone Janus keeps time in, and the zones to choose from.
// @project-doc docs/domains/20261202-time_zone.md#rules
async fn time_zone(State(k): State<Arc<Kernel>>, Wording(lang): Wording) -> ApiResult {
    reply(k.time_zone_view(lang)?)
}

async fn save_time_zone(State(k): State<Arc<Kernel>>, Body(body): Body<Value>) -> ApiResult {
    reply(k.save_time_zone(&body)?)
}
