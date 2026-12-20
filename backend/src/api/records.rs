//! A record's parts that the service still serves itself: what a chat would start with, and the
//! stored record the file, stream and Artifact pages open.

use crate::app::App;
use axum::extract::State;
use janus_kernel::http::{ApiError, ApiResult, Body, reply};
use janus_kernel::records;
use janus_kernel::records::RecordsDb;
use janus_solos::chat::NewChat;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

/// The session controls a chat would start with, at the values it would take (the picks in
/// `controls`, else the employee's or the Agent's own), labelled as a session's.
pub(super) async fn chat_draft(State(app): State<Arc<App>>, Body(req): Body<NewChat>) -> ApiResult {
    let options = app.solos.chat_options(&req)?;
    reply(json!({ "controls": janus_view::session_controls(&options, app.k.language()) }))
}

#[derive(Deserialize)]
pub(super) struct After {
    pub(super) after: Option<i64>,
}

/// The stored record of run or Solo `id`, or 404.
pub(super) fn stored_record(app: &App, id: &str) -> Result<records::RecordRow, ApiError> {
    app.k.db.record(id)?.ok_or_else(|| ApiError::from(janus_session::action::Refused::NotFound))
}
