//! What waits on the person across every record (`Holding::inbox`), and what they did with an
//! entry: the app and any other client draw it and compute none of it.

use crate::app::App;
use crate::inbox::marks::InboxMark;
use axum::extract::State;
use janus_kernel::http::Wording;
use janus_kernel::http::{ApiError, ApiResult, Body, ok, reply};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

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
