//! The view's HTTP routes (docs/interfaces/20261213-http_api_routes.md#routes): a record's pages
//! that only its fold answers. The service nests them under the goal runs' prefix and the Solos'
//! and checks each serves only its own records, as it does its own record pages. The record page's
//! view, the rows it draws, the composer's suggestions and a session's resources are put together
//! where goal runs and Solos meet, which knows whether the record is in memory and what can be
//! done to it, and are served there.

use crate::Views;
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::routing::get;
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, ApiResult, HasKernel, Params, Wording, reply};
use serde::Deserialize;
use std::sync::Arc;

impl HasKernel for Views {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// The view's pages of a record, under its id; the service nests them under each prefix of its
/// record pages.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn record_pages() -> Router<Arc<Views>> {
    Router::new().route("/{id}/usage", get(usage))
}

#[derive(Deserialize)]
struct Until {
    until: Option<i64>,
}

/// The run's read-only usage ledger over its event log up to and including seq `until` (all of it
/// without), from `backend/crates/janus-agents/src/usage/mod.rs`: the app reads it for the live
/// run and for each replayed position. A run always has its `run.created` event, so no events
/// means no such run.
// @project-doc docs/interfaces/20261213-usage.md#run_usage
async fn usage(
    State(views): State<Arc<Views>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<Until>,
    Wording(lang): Wording,
) -> ApiResult {
    let j = janus_kernel::http::blocking(move || {
        let Some(ledger) = views.usage_ledger(&id, q.until)? else {
            return Err(ApiError::from(janus_session::action::Refused::NotFound));
        };
        let mut j = serde_json::to_value(&ledger).map_err(anyhow::Error::from)?;
        j["words"] =
            serde_json::to_value(janus_agents::usage::words::words(&ledger, lang)).map_err(anyhow::Error::from)?;
        Ok(j)
    })
    .await?;
    reply(j)
}
