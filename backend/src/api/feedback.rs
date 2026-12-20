//! The logs that go with a problem the person reports (`App::feedback_logs`): only for the app on
//! this Mac, which opens GitHub's new-issue page with them for the person to read and submit.

use crate::app::App;
use axum::extract::State;
use janus_base::problem::Logs;
use janus_kernel::http::{ApiResult, Body, Wording, blocking, reply};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize)]
pub(super) struct LogsBody {
    /// The problem's `logs`; none for one of no object.
    #[serde(default)]
    of: Option<Logs>,
}

// @project-doc docs/interfaces/20261031-http_api.md#feedback_logs
pub(super) async fn logs(State(app): State<Arc<App>>, Wording(l): Wording, Body(b): Body<LogsBody>) -> ApiResult {
    let text = blocking(move || Ok(app.feedback_logs(b.of.as_ref(), l)?)).await?;
    reply(json!({ "text": text }))
}
