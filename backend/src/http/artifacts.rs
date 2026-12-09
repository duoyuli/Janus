//! Artifacts on this Mac: the address that opens a published version in the person's browser,
//! and their notes on one. The address is asked for by the app alone (`app_only`); the page is
//! then served at `/artifact/…` to whoever holds that address, on this Mac's loopback listener
//! only (`devices::guard`).
// @project-doc docs/operations/20261206-security_network.md#artifacts

use super::runs::stored_run;
use super::{ApiError, ApiResult, Body, ok, same_secret};
use crate::orchestrator::App;
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// What a page is served with: a sandbox without `allow-same-origin` gives it an origin of its
/// own, so it reaches neither Janus's address as Janus nor what the browser keeps for it.
const SANDBOX: &str = "sandbox allow-scripts allow-forms allow-popups allow-modals allow-downloads";

/// The secret in a version's address: derived from the local token, so it holds across restarts
/// without being kept anywhere, opens that one version and nothing else, and gives nothing of
/// the token away.
fn page_token(local: &str, run: &str, artifact: &str, version: u32) -> String {
    let said = format!("artifact\0{local}\0{run}\0{artifact}\0{version}");
    crate::util::hex(&Sha256::digest(said.as_bytes())[..16])
}

/// The address of a version's page (`/artifact/<run>/<artifact>/<version>/<token>/index.html`),
/// for the app to open in the browser or its own window.
// @project-doc docs/interfaces/20261031-http_api.md#artifacts
pub(super) async fn link(
    State(app): State<Arc<App>>,
    UrlPath((id, artifact, version)): UrlPath<(String, String, u32)>,
) -> ApiResult {
    let row = stored_run(&app, &id)?;
    let root = app.cfg.layout.run(row.kind, &row.id).artifacts();
    crate::artifacts::file(&root, &artifact, version, crate::artifacts::ENTRY)
        .ok_or_else(|| ApiError::not_found("没有这个版本的 Artifact"))?;
    let token = page_token(&app.local_token()?, &row.id, &artifact, version);
    let path = format!("/artifact/{}/{artifact}/{version}/{token}/{}", row.id, crate::artifacts::ENTRY);
    Ok(axum::Json(json!({ "path": path })).into_response())
}

/// One file of a version's page, to whoever holds its address. A wrong address is a 404 like a
/// missing file, so it tells nothing of what exists.
pub(super) async fn page(
    State(app): State<Arc<App>>,
    UrlPath((id, artifact, version, token, path)): UrlPath<(String, String, u32, String, String)>,
) -> ApiResult {
    let missing = || ApiError::not_found("没有这个页面");
    let row = stored_run(&app, &id).map_err(|_| missing())?;
    if !same_secret(&token, &page_token(&app.local_token()?, &row.id, &artifact, version)) {
        return Err(missing());
    }
    let root = app.cfg.layout.run(row.kind, &row.id).artifacts();
    let real = crate::artifacts::file(&root, &artifact, version, &path).ok_or_else(missing)?;
    let bytes = std::fs::read(&real).map_err(anyhow::Error::from)?;
    let headers = [
        (header::CONTENT_TYPE, crate::artifacts::content_type(&real)),
        (header::CONTENT_SECURITY_POLICY, SANDBOX),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        // Its address is its key: not sent on to the sites the page loads from.
        (header::REFERRER_POLICY, "no-referrer"),
        // The page's own origin is opaque, so its scripts read its files across origins.
        (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        (header::CACHE_CONTROL, "no-store"),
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
