//! What a run's or a Solo's log comes to and what waits on the person, as `record_view` works them out: the app
//! and any other client draw these and compute none of it.

use crate::app::App;
use crate::inbox::marks::InboxMark;
use axum::extract::{Path as UrlPath, State};
use janus_kernel::http::Wording;
use janus_kernel::http::{ApiError, ApiResult, Body, Params, ok, reply};
use janus_view::Layout;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize)]
pub(super) struct ViewQuery {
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
pub(super) async fn view(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<ViewQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let layout =
        Layout { detail: q.detail == 1, session: q.session.clone(), events: q.events == 1, open: ids(&q.open) };
    let view = janus_kernel::http::blocking(move || {
        Ok(app.holding.record_view(&id, q.until, lang, layout)?.map(|v| json!(v)))
    })
    .await?;
    match view {
        Some(view) => reply(view),
        None => Err(ApiError::from(janus_session::action::Refused::NotFound)),
    }
}

/// What rows the person just opened in the shown session bring, besides what was open before
/// (`had`): their events and lines, so the client adds them without reading the whole view again.
pub(super) async fn drawn(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<ViewQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let Some(session) = q.session.clone() else { return Err(ApiError::bad_request("缺少 session")) };
    let layout = Layout { detail: q.detail == 1, session: Some(session), events: true, open: ids(&q.open) };
    let had = ids(&q.had);
    let drawn = janus_kernel::http::blocking(move || {
        Ok(app.holding.drawn(&id, q.until, lang, layout, &had)?.map(|d| json!(d)))
    })
    .await?;
    match drawn {
        Some(d) => reply(d),
        None => Err(ApiError::from(janus_session::action::Refused::NotFound)),
    }
}

#[derive(Deserialize)]
pub(super) struct SuggestQuery {
    /// The conversation: `subtask:<id>` or `member:<id>`.
    key: String,
    #[serde(default)]
    draft: String,
}

/// What the composer of conversation `key` offers for `draft`: the agent's slash commands after
/// `/`, the working directory's files after `@`, each with the draft it leaves; and a picked command's
/// arguments.
// @project-doc docs/interfaces/20261206-http_api_run_views.md#run_suggest
pub(super) async fn suggest(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<SuggestQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    // Listing a working directory's files is blocking work: on the threads kept for it, not the server's.
    let s =
        janus_kernel::http::blocking(move || Ok(app.holding.suggest(&id, &q.key, &q.draft, lang)?.map(|s| json!(s))))
            .await?;
    match s {
        Some(s) => reply(s),
        None => Err(ApiError::from(janus_session::action::Refused::NotFound)),
    }
}

#[derive(Deserialize)]
pub(super) struct ResourcesQuery {
    /// The conversation: `subtask:<id>` or `member:<id>`.
    key: String,
}

/// What reaches conversation `key` from the resource library: its MCP servers and skills, for
/// `/janus:mcp` and `/janus:skills`.
// @project-doc docs/interfaces/20261206-http_api_run_views.md#run_resources
pub(super) async fn resources(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<ResourcesQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    // Reading the library reads each skill's SKILL.md: on the threads kept for blocking work.
    let r =
        janus_kernel::http::blocking(move || Ok(app.holding.session_resources(&id, &q.key, lang)?.map(|r| json!(r))))
            .await?;
    match r {
        Some(r) => reply(r),
        None => Err(ApiError::from(janus_session::action::Refused::NotFound)),
    }
}

/// Everything that waits on the person, across runs.
// @project-doc docs/interfaces/20261206-http_api_run_views.md#inbox
pub(super) async fn inbox(State(app): State<Arc<App>>, Wording(lang): Wording) -> ApiResult {
    reply(janus_kernel::http::blocking(move || Ok(json!(app.holding.inbox(lang, janus_base::util::now_ms())?))).await?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MarkBody {
    key: String,
    /// Put off until then (ms).
    snoozed_until: Option<i64>,
    /// Not to be reminded of again.
    #[serde(default)]
    ignored: bool,
}

/// Put an inbox entry off, bring it back (neither), or stop being reminded of it; not both.
pub(super) async fn mark(State(app): State<Arc<App>>, Body(b): Body<MarkBody>) -> ApiResult {
    if b.key.is_empty() {
        return Err(ApiError::bad_request("缺少 key"));
    }
    let mark = match (b.snoozed_until, b.ignored) {
        (Some(_), true) => return Err(ApiError::bad_request("推迟和忽略只能选一个")),
        (Some(until), false) => Some(InboxMark::Snoozed { until }),
        (None, true) => Some(InboxMark::Ignored),
        (None, false) => None,
    };
    janus_kernel::http::blocking(move || match app.holding.mark_inbox(&b.key, mark) {
        Err(err) if err.is::<crate::inbox::NotInInbox>() => Err(ApiError::not_found(err.to_string())),
        r => Ok(r?),
    })
    .await?;
    ok()
}
