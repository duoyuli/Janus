//! The session layer's HTTP routes (docs/interfaces/20261213-http_api_routes.md#routes): checking
//! an agent's configuration and signing it in, both run as sessions of their own (`checks`, `login`).

use crate::Sessions;
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::routing::post;
use janus_kernel::Kernel;
use janus_kernel::http::{ApiResult, Body, HasKernel, ok, reply};
use std::sync::Arc;

impl HasKernel for Sessions {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// The session layer's routes, over the service object; the service merges them with the others.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn routes() -> Router<Arc<Sessions>> {
    Router::new()
        .route("/api/agents/{id}/check", post(check_agent))
        .route("/api/agents/{id}/login", post(login_agent))
        .route("/api/agents/{id}/login/cancel", post(cancel_login))
}

async fn check_agent(State(sessions): State<Arc<Sessions>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    reply(sessions.start_check(&id)?)
}

/// What starts a sign-in says: that the person `confirmed` what it changes, for an account the whole
/// Mac shares.
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct LoginAsked {
    confirmed: bool,
}

async fn login_agent(
    State(sessions): State<Arc<Sessions>>,
    UrlPath(id): UrlPath<String>,
    asked: Option<Body<LoginAsked>>,
) -> ApiResult {
    sessions.start_login(&id, asked.is_some_and(|Body(b)| b.confirmed))?;
    ok()
}

async fn cancel_login(State(sessions): State<Arc<Sessions>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    sessions.cancel_login(&id)?;
    ok()
}
