//! The view's HTTP routes (docs/interfaces/20261213-http_api_routes.md#routes): a record's pages
//! as its fold and the parts beside it answer them (`Pages`): its view at a position, the rows a
//! newly opened one draws, the composer's suggestions, a session's resources and its usage. The
//! service nests them under the goal runs' prefix and the Solos' and checks each serves only its
//! own records, as it does its own record pages. The app and any other client draw these and
//! compute none of it.

use crate::{Layout, Pages};
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::routing::{get, post};
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, ApiResult, HasKernel, Params, Wording, reply};
use janus_session::action::Refused;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

impl HasKernel for Pages {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// The view's pages of a record, under its id; the service nests them under each prefix of its
/// record pages.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn record_pages() -> Router<Arc<Pages>> {
    Router::new()
        .route("/{id}/stream", get(crate::stream::record))
        .route("/{id}/doc", get(crate::files::doc))
        .route("/{id}/doc/asset", get(crate::files::doc_asset))
        .route("/{id}/image", get(crate::files::image))
        .route("/{id}/diff", get(crate::files::diff))
        .route("/{id}/diff/message", post(crate::files::review_message))
        .route("/{id}/view", get(view))
        .route("/{id}/drawn", get(drawn))
        .route("/{id}/suggest", get(suggest))
        .route("/{id}/resources", get(resources))
        .route("/{id}/usage", get(usage))
}

/// A page's JSON, or 404 when there is no such record.
fn found(page: Option<Value>) -> ApiResult {
    match page {
        Some(page) => reply(page),
        None => Err(ApiError::from(Refused::NotFound)),
    }
}

#[derive(Deserialize)]
struct ViewQuery {
    /// Up to and including this seq (a replayed position); the whole log without.
    until: Option<i64>,
    /// `1`: the conversations at the detail level, every tool call shown.
    #[serde(default)]
    detail: u8,
    /// The one session the client shows (`member:lead`, `subtask:T1`): only it in rows; all without.
    session: Option<String>,
    /// `1`: with the events the shown session's rows are made of (`events`).
    #[serde(default)]
    events: u8,
    /// The ids of the rows the person opened, comma-separated: their events come too.
    #[serde(default)]
    open: String,
    /// `drawn` only: the rows open before, whose events the client has already.
    #[serde(default)]
    had: String,
}

fn ids(list: &str) -> Vec<i64> {
    list.split(',').filter_map(|id| id.trim().parse().ok()).collect()
}

/// Run or Solo `id`'s subtasks, members, requests, messages, deliveries, board and review at one
/// position.
// @project-doc docs/interfaces/20261206-http_api_run_views.md#run_view
async fn view(
    State(pages): State<Arc<Pages>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<ViewQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let layout =
        Layout { detail: q.detail == 1, session: q.session.clone(), events: q.events == 1, open: ids(&q.open) };
    found(
        janus_kernel::http::blocking(move || Ok(pages.record_view(&id, q.until, lang, layout)?.map(|v| json!(v))))
            .await?,
    )
}

/// What rows the person just opened in the shown session bring, besides what was open before
/// (`had`): their events and lines, so the client adds them without reading the whole view again.
async fn drawn(
    State(pages): State<Arc<Pages>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<ViewQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let Some(session) = q.session.clone() else { return Err(ApiError::bad_request("缺少 session")) };
    let layout = Layout { detail: q.detail == 1, session: Some(session), events: true, open: ids(&q.open) };
    let had = ids(&q.had);
    found(
        janus_kernel::http::blocking(move || Ok(pages.drawn(&id, q.until, lang, layout, &had)?.map(|d| json!(d))))
            .await?,
    )
}

#[derive(Deserialize)]
struct SuggestQuery {
    /// The conversation: `subtask:<id>` or `member:<id>`.
    key: String,
    #[serde(default)]
    draft: String,
}

/// What the composer of conversation `key` offers for `draft`: the agent's slash commands after
/// `/`, the working directory's files after `@`, each with the draft it leaves; and a picked command's
/// arguments.
// @project-doc docs/interfaces/20261206-http_api_run_views.md#run_suggest
async fn suggest(
    State(pages): State<Arc<Pages>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<SuggestQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    // Listing a working directory's files is blocking work: on the threads kept for it, not the server's.
    found(
        janus_kernel::http::blocking(move || Ok(pages.suggest(&id, &q.key, &q.draft, lang)?.map(|s| json!(s)))).await?,
    )
}

#[derive(Deserialize)]
struct ResourcesQuery {
    /// The conversation: `subtask:<id>` or `member:<id>`.
    key: String,
}

/// What reaches conversation `key` from the resource library: its MCP servers and skills, for
/// `/janus:mcp` and `/janus:skills`.
// @project-doc docs/interfaces/20261206-http_api_run_views.md#run_resources
async fn resources(
    State(pages): State<Arc<Pages>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<ResourcesQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    // Reading the library reads each skill's SKILL.md: on the threads kept for blocking work.
    found(
        janus_kernel::http::blocking(move || Ok(pages.session_resources(&id, &q.key, lang)?.map(|r| json!(r)))).await?,
    )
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
    State(pages): State<Arc<Pages>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<Until>,
    Wording(lang): Wording,
) -> ApiResult {
    let j = janus_kernel::http::blocking(move || {
        let Some(ledger) = pages.views.usage_ledger(&id, q.until)? else {
            return Err(ApiError::from(Refused::NotFound));
        };
        let mut j = serde_json::to_value(&ledger).map_err(anyhow::Error::from)?;
        j["words"] =
            serde_json::to_value(janus_agents::usage::words::words(&ledger, lang)).map_err(anyhow::Error::from)?;
        Ok(j)
    })
    .await?;
    reply(j)
}
