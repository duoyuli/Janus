//! A team memory: its memories and their consolidation, for the app. Agents reach the
//! memories through the `janus` MCP tools, never here.

use crate::app::App;
use axum::extract::{Path as UrlPath, State};
use janus_kernel::http::Wording;
use janus_kernel::http::{ApiError, ApiResult, Body, ok, reply};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// A team's memories, with the consolidation running now, the last one and the runs since.
// @project-doc docs/interfaces/20261216-http_api_solos.md#memories
pub(super) async fn list(
    State(app): State<Arc<App>>,
    UrlPath(team): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    // It runs git in the team's folder.
    let memories = tokio::task::spawn_blocking(move || app.memories(&team, lang)).await.map_err(anyhow::Error::from)?;
    reply(memories?)
}

/// Consolidate a team's memories now; the consolidation's Solo comes back.
pub(super) async fn consolidate(State(app): State<Arc<App>>, UrlPath(team): UrlPath<String>) -> ApiResult {
    reply(json!({ "solo": app.consolidate(&team).await? }))
}

/// The person rewrites a memory: any of `kind`, `title`, `hook` and `body`.
pub(super) async fn update(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    match app.edit_memory(&id, &body)? {
        Some(memory) => reply(memory),
        None => Err(ApiError::not_found(format!("记忆 {id} 不存在"))),
    }
}

/// A memory's versions, newest first: as it is now (none when a consolidation took it out) and each
/// earlier one with what ended it.
pub(super) async fn history(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    match app.memory_history(&id, lang)? {
        Some(versions) => reply(versions),
        None => Err(ApiError::not_found(format!("记忆 {id} 不存在"))),
    }
}

#[derive(Deserialize)]
pub(super) struct RestoreBody {
    /// The version to put back; none brings back a memory a consolidation took out.
    seq: Option<i64>,
}

/// Put a version of a memory back, or bring back a memory a consolidation took out.
pub(super) async fn restore(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<RestoreBody>,
) -> ApiResult {
    match app.restore_memory(&id, body.seq)? {
        Some(memory) => reply(memory),
        None => Err(ApiError::not_found(format!("记忆 {id} 没有这个版本"))),
    }
}

/// What a consolidation changed, memory by memory, and whether it can be undone.
pub(super) async fn changes(
    State(app): State<Arc<App>>,
    UrlPath(solo): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    reply(app.consolidation_changes(&solo, lang)?)
}

/// Undo a consolidation: the memories it changed that nobody changed since go back.
pub(super) async fn undo(State(app): State<Arc<App>>, UrlPath(solo): UrlPath<String>) -> ApiResult {
    reply(app.undo_consolidation(&solo)?)
}

pub(super) async fn remove(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    if !app.delete_memory(&id)? {
        return Err(ApiError::not_found(format!("记忆 {id} 不存在")));
    }
    ok()
}
