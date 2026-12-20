//! Usage across every run, for Settings › 用量: a period's usage and the model prices its
//! estimate uses.

use super::{ApiError, ApiResult, Params, Wording, reply};
use crate::app::App;
use axum::extract::State;
use janus_agents::usage::period_usage;
use janus_agents::usage::prices;
use janus_agents::usage::view as summary;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

#[derive(Deserialize)]
pub(super) struct PeriodQuery {
    /// `week`, `days30`, `thisMonth` or `lastMonth`, in Janus's time zone.
    period: String,
}

/// A period's usage as the settings page shows it: its lines worded in `lang`
/// (`setup_view::usage`, `summary`), and the usage itself (`usage`).
// @project-doc docs/architecture/20261206-macos_run_page.md#usage_summary
pub(super) async fn usage(
    State(app): State<Arc<App>>,
    Params(q): Params<PeriodQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let zone = app.k.time_zone();
    let now = janus_base::util::now_ms();
    let period = summary::Period::parse(&q.period)
        .ok_or_else(|| ApiError::bad_request(format!("没有这个区间：{}", q.period)))?;
    let (from, to) = summary::range(period, now, &zone).ok_or_else(|| ApiError::bad_request("算不出这个区间"))?;
    let prices = app.agents.prices();
    let usage = period_usage::of(&app.k.db, from, to, &zone, prices.as_deref())?;
    reply(json!({ "summary": summary::summary(&usage, now, &zone, lang), "usage": usage }))
}

/// Download the models.dev list now instead of waiting for the daily sync: where it came from,
/// when, and how many models it priced.
// @project-doc docs/interfaces/20261213-usage.md#prices
pub(super) async fn sync_prices(State(app): State<Arc<App>>) -> ApiResult {
    let table = app.agents.sync_prices(true).await?;
    reply(json!({ "source": prices::SOURCE, "fetchedAt": table.fetched_at, "count": table.models.len() }))
}
