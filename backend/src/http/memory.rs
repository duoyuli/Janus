//! A workspace's team memory: its notes and their consolidation, for the app. Agents reach the
//! notes through the `janus` MCP tools, never here.
// @project-doc docs/interfaces/20261031-http_api.md#memories

use super::{ApiError, ApiResult, ok, reply};
use crate::orchestrator::App;
use axum::Json;
use axum::extract::{Path as UrlPath, Query, State};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Deserialize)]
pub(super) struct MemoriesQuery {
    /// `zh` or `en`, for what the service writes about the notes; the app's language without.
    lang: Option<String>,
}

/// A workspace's notes, with the consolidation running now, the last one and the runs since.
pub(super) async fn list(
    State(app): State<Arc<App>>,
    UrlPath(workspace): UrlPath<String>,
    Query(q): Query<MemoriesQuery>,
) -> ApiResult {
    let lang = super::views::lang_of(&app, q.lang.as_deref())?;
    reply(app.memories(&workspace, lang)?)
}

/// Consolidate a workspace's notes now; the consolidation's run comes back.
pub(super) async fn consolidate(State(app): State<Arc<App>>, UrlPath(workspace): UrlPath<String>) -> ApiResult {
    reply(json!({ "run": app.consolidate(&workspace).await? }))
}

/// The person rewrites a note: any of `kind`, `title`, `hook` and `body`.
pub(super) async fn update(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    match app.edit_memory(&id, &body)? {
        Some(note) => reply(note),
        None => Err(ApiError::not_found(format!("笔记 {id} 不存在"))),
    }
}

/// A note's versions, newest first: as it is now (none when a consolidation took it out) and each
/// earlier one with what ended it.
pub(super) async fn history(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<MemoriesQuery>,
) -> ApiResult {
    let lang = super::views::lang_of(&app, q.lang.as_deref())?;
    match app.memory_history(&id, lang)? {
        Some(versions) => reply(versions),
        None => Err(ApiError::not_found(format!("笔记 {id} 不存在"))),
    }
}

#[derive(Deserialize)]
pub(super) struct RestoreBody {
    /// The version to put back; none brings back a note a consolidation took out.
    seq: Option<i64>,
}

/// Put a version of a note back, or bring back a note a consolidation took out.
pub(super) async fn restore(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<RestoreBody>,
) -> ApiResult {
    match app.restore_memory(&id, body.seq)? {
        Some(note) => reply(note),
        None => Err(ApiError::not_found(format!("笔记 {id} 没有这个版本"))),
    }
}

/// What a consolidation changed, note by note, and whether it can be undone.
pub(super) async fn changes(
    State(app): State<Arc<App>>,
    UrlPath(run): UrlPath<String>,
    Query(q): Query<MemoriesQuery>,
) -> ApiResult {
    let lang = super::views::lang_of(&app, q.lang.as_deref())?;
    reply(app.consolidation_changes(&run, lang)?)
}

/// Undo a consolidation: the notes it changed that nobody changed since go back.
pub(super) async fn undo(State(app): State<Arc<App>>, UrlPath(run): UrlPath<String>) -> ApiResult {
    reply(app.undo_consolidation(&run)?)
}

pub(super) async fn remove(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    if !app.delete_memory(&id)? {
        return Err(ApiError::not_found(format!("笔记 {id} 不存在")));
    }
    ok()
}
