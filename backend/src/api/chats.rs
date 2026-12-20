//! What a chat would start with (`/api/chats/draft`): the Solos' choices for it labelled as the
//! view labels a session's, so it is served where the two meet.

use crate::app::App;
use axum::extract::State;
use janus_kernel::http::{ApiResult, Body, reply};
use janus_solos::chat::NewChat;
use serde_json::json;
use std::sync::Arc;

/// The session controls a chat would start with, at the values it would take (the picks in
/// `controls`, else the employee's or the Agent's own), labelled as a session's.
pub(super) async fn chat_draft(State(app): State<Arc<App>>, Body(req): Body<NewChat>) -> ApiResult {
    let options = app.solos.chat_options(&req)?;
    reply(json!({ "controls": janus_view::session_controls(&options, app.k.language()) }))
}
