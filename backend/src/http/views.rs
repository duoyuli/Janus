//! What a run's log comes to and what waits on the person, as `run_view` works them out: the app
//! and any other client draw these and compute none of it.

use super::{ApiError, ApiResult, ok, reply};
use crate::db::InboxMark;
use crate::lang::Lang;
use crate::orchestrator::App;
use crate::run_view::Layout;
use axum::Json;
use axum::extract::{Path as UrlPath, Query, State};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize)]
pub(super) struct ViewQuery {
    /// Up to and including this seq (a replayed position); the whole log without.
    until: Option<i64>,
    /// `zh` or `en`; the app's language without.
    lang: Option<String>,
    /// `1`: the conversations at the detail level, every tool call shown.
    #[serde(default)]
    detail: u8,
    /// The one session the client shows (`agent:lead`, `task:T1`): only it in rows; all without.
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

/// The language a request asks for, or the app's.
pub(super) fn lang_of(app: &App, lang: Option<&str>) -> Result<Lang, ApiError> {
    match lang {
        None => Ok(app.language()),
        Some(l) => Lang::parse(l).ok_or_else(|| ApiError::bad_request(format!("未知的语言：{l}"))),
    }
}

/// Run `id`'s tasks, agents, requests, messages, deliveries, board and review at one position.
// @project-doc docs/interfaces/20261031-http_api.md#run_view
pub(super) async fn run(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<ViewQuery>,
) -> ApiResult {
    let lang = lang_of(&app, q.lang.as_deref())?;
    let layout =
        Layout { detail: q.detail == 1, session: q.session.clone(), events: q.events == 1, open: ids(&q.open) };
    let view = super::blocking(move || Ok(app.run_view(&id, q.until, lang, layout)?.map(|v| json!(v)))).await?;
    match view {
        Some(view) => reply(view),
        None => Err(ApiError::not_found("任务不存在")),
    }
}

/// What rows the person just opened in the shown session bring, besides what was open before
/// (`had`): their events and lines, so the client adds them without reading the whole view again.
// @project-doc docs/interfaces/20261031-http_api.md#run_view
pub(super) async fn drawn(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<ViewQuery>,
) -> ApiResult {
    let lang = lang_of(&app, q.lang.as_deref())?;
    let Some(session) = q.session.clone() else { return Err(ApiError::bad_request("缺少 session")) };
    let layout = Layout { detail: q.detail == 1, session: Some(session), events: true, open: ids(&q.open) };
    let had = ids(&q.had);
    let drawn = super::blocking(move || Ok(app.drawn(&id, q.until, lang, layout, &had)?.map(|d| json!(d)))).await?;
    match drawn {
        Some(d) => reply(d),
        None => Err(ApiError::not_found("任务不存在")),
    }
}

#[derive(Deserialize)]
pub(super) struct SuggestQuery {
    /// The conversation: `task:<id>` or `agent:<id>`.
    key: String,
    #[serde(default)]
    draft: String,
    lang: Option<String>,
}

/// What the composer of conversation `key` offers for `draft`: the agent's slash commands after
/// `/`, the workspace's files after `@`, each with the draft it leaves; and a picked command's
/// arguments.
// @project-doc docs/interfaces/20261031-http_api.md#run_suggest
pub(super) async fn suggest(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<SuggestQuery>,
) -> ApiResult {
    let lang = lang_of(&app, q.lang.as_deref())?;
    // Listing a workspace's files is blocking work: on the threads kept for it, not the server's.
    let s = super::blocking(move || {
        let row = app.db.run(&id)?.ok_or_else(|| ApiError::not_found("任务不存在"))?;
        let cwd = std::path::PathBuf::from(&row.cwd);
        // The run's fold only for the agent's commands: a workspace listed after `@` does not
        // hold up the run's view.
        let Some(commands) = app.with_fold(&id, None, |f| f.commands(&q.key))? else {
            return Ok(Default::default());
        };
        let files = |q: &str| app.files.search(&cwd, q, 20);
        Ok(crate::run_view::suggest::suggestions(&commands, &q.draft, lang, files))
    })
    .await?;
    reply(json!(s))
}

#[derive(Deserialize)]
pub(super) struct InboxQuery {
    lang: Option<String>,
}

/// Everything that waits on the person, across runs.
// @project-doc docs/interfaces/20261031-http_api.md#inbox
pub(super) async fn inbox(State(app): State<Arc<App>>, Query(q): Query<InboxQuery>) -> ApiResult {
    let lang = lang_of(&app, q.lang.as_deref())?;
    reply(super::blocking(move || Ok(json!(app.inbox(lang, crate::util::now_ms())?))).await?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MarkBody {
    key: String,
    /// Put off until then (ms); none brings it back.
    snoozed_until: Option<i64>,
    #[serde(default)]
    ignored: bool,
}

/// Put an inbox entry off, bring it back, or stop being reminded of it.
// @project-doc docs/interfaces/20261031-http_api.md#inbox
pub(super) async fn mark(State(app): State<Arc<App>>, Json(b): Json<MarkBody>) -> ApiResult {
    if b.key.is_empty() {
        return Err(ApiError::bad_request("缺少 key"));
    }
    app.mark_inbox(&b.key, InboxMark { snoozed_until: b.snoozed_until, ignored: b.ignored })?;
    ok()
}
