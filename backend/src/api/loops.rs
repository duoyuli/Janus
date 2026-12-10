//! Team Loops: listing, making, changing, waking, pausing and deleting them. A Loop's session
//! is a Solo of kind `loop`, read and acted on like any Solo (`/api/solos/{id}`).
// @project-doc docs/interfaces/20261206-http_api_runs.md#loops

use super::Wording;
use super::{ApiError, ApiResult, Body, Params, ok, reply};
use crate::app::App;
use crate::base::wire::wire_enum;
use crate::team::loops::model::schedule::Schedule;
use crate::team::loops::{WakeReason, words};
use axum::extract::{Path as UrlPath, State};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Deserialize)]
pub(super) struct LoopsQuery {
    team: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct ScheduleQuery {
    cron: String,
}

/// A schedule checked as a Loop would take it (`?cron=`), with the zone it is read in (Janus's),
/// the next three times it comes round, its shape and its words, so the clients show them without reading cron themselves; 400
/// with the reason when it is wrong.
pub(super) async fn schedule(
    State(app): State<Arc<App>>,
    Params(q): Params<ScheduleQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let zone = app.time_zone();
    let s = Schedule::new(&q.cron, &zone)?;
    let next = s.upcoming(crate::base::util::now_ms(), 3, &zone);
    let shape = words::shape(&s.cron);
    let words = words::words(&shape, lang);
    let upcoming = words::upcoming(&next, &app.clock(), lang);
    reply(json!({
        "cron": s.cron, "tz": crate::setup::prefs::zone_name(&zone), "next": next, "upcoming": upcoming, "shape": shape, "words": words,
    }))
}

/// Every Loop (of one team with `?team=`), with what each is doing now and what the
/// clients show of it (`words::shown`).
pub(super) async fn list(
    State(app): State<Arc<App>>,
    Params(q): Params<LoopsQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let loops: Vec<Value> =
        app.loops(q.team.as_deref())?.into_iter().map(|l| words::shown(l, lang, &app.clock())).collect();
    reply(json!({ "loops": loops }))
}

/// A new Loop in a team, run by its lead: `prompt`, `schedule` (`{cron}`, read in Janus's
/// time zone, or null for only when called) and `wakeNow`.
pub(super) async fn create(
    State(app): State<Arc<App>>,
    UrlPath(team): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    reply(app.create_loop(&team, &body).await?)
}

/// Change a Loop's `name`, `prompt` and `schedule`.
pub(super) async fn update(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    reply(app.update_loop(&id, &body)?)
}

/// Delete a Loop and its session; the runs it dispatched stay.
pub(super) async fn remove(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.delete_loop(&id).await?;
    ok()
}

wire_enum! {
    /// What `POST /api/loops/{id}/{action}` does with a loop.
    enum LoopAction {
        /// Wake it now, paused or not.
        Wake = "wake",
        Pause = "pause",
        /// Resume its schedule.
        Resume = "resume",
    }
}

/// Wake a Loop now (`wake`), or stop and start its schedule (`pause`, `resume`).
pub(super) async fn act(State(app): State<Arc<App>>, UrlPath((id, action)): UrlPath<(String, String)>) -> ApiResult {
    let action = LoopAction::parse(&action).ok_or_else(|| ApiError::not_found(format!("没有这个操作：{action}")))?;
    match action {
        LoopAction::Wake => {
            app.loop_def(&id)?;
            app.wake_loop_later(&id, WakeReason::Manual);
            ok()
        }
        LoopAction::Pause => reply(app.pause_loop(&id, true)?),
        LoopAction::Resume => reply(app.pause_loop(&id, false)?),
    }
}
