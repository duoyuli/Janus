//! Artifacts for the app on this Mac: the files of a published version, which its viewer opens
//! in an isolated web view, and the person's notes on one. Both routes are the app's alone
//! (`app_only`): a page an agent wrote is never opened in a browser at Janus's own address.
// @project-doc docs/operations/20261206-security_network.md#artifacts

use super::runs::stored_run;
use super::{ApiError, ApiResult, Body, ok};
use crate::orchestrator::App;
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::IntoResponse;
use serde::Deserialize;
use std::sync::Arc;

/// What a page is served with: a sandbox without `allow-same-origin` gives it an origin of its
/// own, so a browser that opened it anyway would not lend it Janus's cookies; and its type is the
/// one Janus names, never sniffed.
const SANDBOX: &str = "sandbox allow-scripts allow-forms allow-popups allow-modals allow-downloads";

/// One file of a published version, by its path in the page.
// @project-doc docs/interfaces/20261031-http_api.md#artifacts
pub(super) async fn file(
    State(app): State<Arc<App>>,
    UrlPath((id, artifact, version, path)): UrlPath<(String, String, u32, String)>,
) -> ApiResult {
    let row = stored_run(&app, &id)?;
    let root = app.cfg.layout.run(row.kind, &row.id).artifacts();
    let real = crate::artifacts::file(&root, &artifact, version, &path)
        .ok_or_else(|| ApiError::not_found("这个版本没有这个文件"))?;
    let bytes = std::fs::read(&real).map_err(anyhow::Error::from)?;
    let headers = [
        (header::CONTENT_TYPE, crate::artifacts::content_type(&real)),
        (header::CONTENT_SECURITY_POLICY, SANDBOX),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    Ok((headers, bytes).into_response())
}

#[derive(Deserialize)]
pub(super) struct Feedback {
    version: u32,
    text: String,
}

/// The person's notes on a version, sent to the session that published it.
// @project-doc docs/interfaces/20261031-http_api.md#artifacts
pub(super) async fn feedback(
    State(app): State<Arc<App>>,
    UrlPath((id, artifact)): UrlPath<(String, String)>,
    Body(f): Body<Feedback>,
) -> ApiResult {
    app.artifact_feedback(&id, &artifact, f.version, &f.text).await?;
    ok()
}
