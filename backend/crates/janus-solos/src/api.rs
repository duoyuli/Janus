//! The Solos' own HTTP routes (docs/interfaces/20261213-http_api_routes.md#routes): a chat's
//! proposals; the project Loops; a project's memories and their consolidations; and the MCP servers
//! of their sessions (`tools`). Starting a chat, the lists, a Solo's pages and the actions on it are
//! served where goal runs and Solos meet, which knows both.
//! Agents reach the memories through the `janus` MCP tools, never here.

use crate::Solos;
use crate::loops::{LoopInput, words};
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::routing::{get, post, put};
use janus_base::wire_enum;
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, ApiResult, Body, HasKernel, Params, Wording, ok, reply};
use janus_kernel::records::RecordsDb;
use janus_model::record::LogOwner;
use janus_model::schedule::Schedule;
use janus_session::action::Refused;
use janus_session::serve;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

impl HasKernel for Solos {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// The Solos' routes; the service merges them with the rest.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn routes() -> Router<Arc<Solos>> {
    Router::new()
        .route("/api/employees/tidy/ask", post(ask_tidy))
        .route("/api/chats/{id}/proposal", get(proposal).post(create_proposed))
        .route("/api/chats/{id}/proposal/decline", post(decline_proposed))
        .route("/api/loops", get(loops))
        .route("/api/loops/schedule", get(schedule))
        .route("/api/projects/{id}/loops", post(create_loop))
        .route("/api/loops/{id}", put(update_loop).delete(remove_loop))
        .route("/api/loops/{id}/log", get(loop_log))
        .route("/api/loops/{id}/{action}", post(act_on_loop))
        .route("/api/projects/{id}/memories", get(memories))
        .route("/api/projects/{id}/memories/consolidate", post(consolidate))
        .route("/api/memories/{id}", put(update_memory).delete(remove_memory))
        .route("/api/memories/{id}/history", get(memory_history))
        .route("/api/memories/{id}/restore", post(restore_memory))
        .route("/api/memories/consolidations/{solo}", get(consolidation_changes))
        .route("/api/memories/consolidations/{solo}/undo", post(undo_consolidation))
        .route("/mcp/solo/{id}/{token}/lead", post(serve::janus::<Solos>).get(serve::no_stream))
        .route("/mcp/solo/{id}/{token}/subtask/{subtask}", post(serve::janus::<Solos>).get(serve::no_stream))
        .route("/mcp/solo/{id}/{token}/lead/tools", post(serve::routed::<Solos>).get(serve::no_stream))
        .route("/mcp/solo/{id}/{token}/subtask/{subtask}/tools", post(serve::routed::<Solos>).get(serve::no_stream))
}

// Chats.

/// Start a chat that looks the digital employees over and suggests what to tidy up; its id.
// @project-doc docs/domains/20261031-agents_and_employees.md#tidy
async fn ask_tidy(State(solos): State<Arc<Solos>>) -> ApiResult {
    reply(json!({ "id": solos.ask_tidy()? }))
}

/// Solo `id` is on record: a goal run's id, or one that does not exist, is not found, as under
/// `/api/solos/`.
fn stored_solo(solos: &Solos, id: &str) -> Result<(), ApiError> {
    match solos.k.db.record(id)? {
        Some(r) if r.kind.owner() == LogOwner::Solo => Ok(()),
        _ => Err(Refused::NotFound.into()),
    }
}

/// The digital employees a chat proposed and the person has not acted on yet (`null`: none),
/// numbered, a new one marked with a saved one of the same name and a change with the employee it
/// changes and what it changes (`change.summary`), and in the color it goes by among them (`hue`), and listed in groups the way the settings list
/// digital employees (`groups`, each with its employees' numbers).
// @project-doc docs/interfaces/20261213-http_api_routes.md#proposed_employees
async fn proposal(State(solos): State<Arc<Solos>>, UrlPath(id): UrlPath<String>, Wording(lang): Wording) -> ApiResult {
    stored_solo(&solos, &id)?;
    let Some(open) = solos.open_proposal(&id)? else { return reply(Value::Null) };
    let mut out = json!(open);
    out["groups"] = json!(open.groups(lang));
    let looks = solos.library.looks()?;
    let hues = looks.together(open.employees.iter().map(|e| (e.known_as(), e.employee.lead)));
    for (row, employee) in out["employees"].as_array_mut().into_iter().flatten().zip(&open.employees) {
        row["hue"] = json!(hues[employee.known_as()]);
        if let Some(change) = &employee.change {
            row["change"]["summary"] = json!(change.summary(lang));
        }
    }
    reply(out)
}

#[derive(Deserialize)]
struct Proposed {
    proposal: i64,
    #[serde(default)]
    picks: Vec<String>,
    #[serde(default)]
    agent: String,
    /// The person's changes to some of them, by number: each one whole, as the proposal reads.
    #[serde(default)]
    edits: std::collections::HashMap<String, janus_model::employee::file::EmployeeFile>,
}

/// Save the picked employees (`picks`, their numbers) of the chat's open proposal, with the
/// person's changes (`edits`): the new ones created on one agent, the changes made to the saved
/// employees they name.
async fn create_proposed(
    State(solos): State<Arc<Solos>>,
    UrlPath(id): UrlPath<String>,
    Body(p): Body<Proposed>,
) -> ApiResult {
    stored_solo(&solos, &id)?;
    reply(solos.create_proposed(&id, p.proposal, &p.picks, &p.edits, &p.agent)?)
}

/// Create none of the chat's open proposal.
async fn decline_proposed(
    State(solos): State<Arc<Solos>>,
    UrlPath(id): UrlPath<String>,
    Body(p): Body<Proposed>,
) -> ApiResult {
    stored_solo(&solos, &id)?;
    solos.decline_proposed(&id, p.proposal)?;
    ok()
}

// Project Loops. A Loop's session is a Solo of kind `loop`, read and acted on like any Solo
// (`/api/solos/{id}`).

#[derive(Deserialize)]
struct LoopsQuery {
    project: Option<String>,
}

#[derive(Deserialize)]
struct ScheduleQuery {
    cron: String,
}

/// A schedule checked as a Loop would take it (`?cron=`), with the zone it is read in (Janus's),
/// the next three times it comes round, its shape and its words, so the clients show them without
/// reading cron themselves; 400 with the reason when it is wrong.
async fn schedule(
    State(solos): State<Arc<Solos>>,
    Params(q): Params<ScheduleQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let zone = solos.k.time_zone();
    let s = Schedule::new(&q.cron, &zone)?;
    let next = s.upcoming(janus_base::util::now_ms(), 3, &zone);
    let shape = words::shape(&s.cron);
    let words = words::words(&shape, lang);
    let upcoming = words::upcoming(&next, &solos.k.clock(), lang);
    reply(json!({
        "cron": s.cron, "tz": janus_kernel::prefs::zone_name(&zone), "next": next, "upcoming": upcoming, "shape": shape, "words": words,
    }))
}

/// Every Loop (of one project with `?project=`), with what each is doing now and what the
/// clients show of it (`Solos::loop_shown`).
// @project-doc docs/interfaces/20261216-http_api_solos.md#loops
async fn loops(State(solos): State<Arc<Solos>>, Params(q): Params<LoopsQuery>, Wording(lang): Wording) -> ApiResult {
    let loops: Vec<Value> = solos.loops(q.project.as_deref())?.into_iter().map(|l| solos.loop_shown(l, lang)).collect();
    reply(json!({ "loops": loops }))
}

/// A new Loop in a project (`LoopInput`): who watches (`by`), `prompt`, `schedule` (`{cron}`, read
/// in Janus's time zone, or null for only when called), who gets what it finds (`to`, or null) and
/// `wakeNow`; as `loops` lists it.
async fn create_loop(
    State(solos): State<Arc<Solos>>,
    UrlPath(project): UrlPath<String>,
    Wording(lang): Wording,
    Body(input): Body<LoopInput>,
) -> ApiResult {
    let made = solos.create_loop(&project, input).await?;
    reply(solos.loop_shown(made, lang))
}

/// Change a Loop: everything but `wakeNow` of what makes one.
async fn update_loop(
    State(solos): State<Arc<Solos>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
    Body(input): Body<LoopInput>,
) -> ApiResult {
    let changed = solos.update_loop(&id, input).await?;
    reply(solos.loop_shown(changed, lang))
}

#[derive(Deserialize)]
struct LogQuery {
    limit: Option<usize>,
}

/// What a Loop did, wake by wake, the last `?limit=` (20, at most 200), newest first.
async fn loop_log(
    State(solos): State<Arc<Solos>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<LogQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    reply(json!(solos.loop_log(&id, q.limit.unwrap_or(20).clamp(1, 200), lang)?))
}

/// Delete a Loop and its session; the runs and chats it dispatched stay.
async fn remove_loop(State(solos): State<Arc<Solos>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    solos.delete_loop(&id).await?;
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
async fn act_on_loop(
    State(solos): State<Arc<Solos>>,
    UrlPath((id, action)): UrlPath<(String, String)>,
    Wording(lang): Wording,
) -> ApiResult {
    let action = LoopAction::parse(&action).ok_or_else(|| ApiError::not_found(format!("没有这个操作：{action}")))?;
    match action {
        LoopAction::Wake => {
            solos.wake_loop_now(&id)?;
            ok()
        }
        LoopAction::Pause => reply(solos.loop_shown(solos.pause_loop(&id, true).await?, lang)),
        LoopAction::Resume => reply(solos.loop_shown(solos.pause_loop(&id, false).await?, lang)),
    }
}

// A project's memories and their consolidations.

/// A project's memories, with the consolidation running now, the last one and the runs since.
// @project-doc docs/interfaces/20261216-http_api_solos.md#memories
async fn memories(
    State(solos): State<Arc<Solos>>,
    UrlPath(project): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    // It runs git in the project's folder.
    let memories =
        tokio::task::spawn_blocking(move || solos.memories(&project, lang)).await.map_err(anyhow::Error::from)?;
    reply(memories?)
}

/// Consolidate a project's memories now; the consolidation's Solo comes back.
async fn consolidate(State(solos): State<Arc<Solos>>, UrlPath(project): UrlPath<String>) -> ApiResult {
    reply(json!({ "solo": solos.consolidate(&project).await? }))
}

/// The person rewrites a memory: any of `kind`, `title`, `hook` and `body`.
async fn update_memory(
    State(solos): State<Arc<Solos>>,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<Value>,
) -> ApiResult {
    match solos.memories.edit_memory(&id, &body)? {
        Some(memory) => reply(memory),
        None => Err(ApiError::not_found(format!("记忆 {id} 不存在"))),
    }
}

/// A memory's versions, newest first: as it is now (none when a consolidation took it out) and each
/// earlier one with what ended it.
async fn memory_history(
    State(solos): State<Arc<Solos>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    match solos.memories.memory_history(&id, lang)? {
        Some(versions) => reply(versions),
        None => Err(ApiError::not_found(format!("记忆 {id} 不存在"))),
    }
}

#[derive(Deserialize)]
struct RestoreBody {
    /// The version to put back; none brings back a memory a consolidation took out.
    seq: Option<i64>,
}

/// Put a version of a memory back, or bring back a memory a consolidation took out.
async fn restore_memory(
    State(solos): State<Arc<Solos>>,
    UrlPath(id): UrlPath<String>,
    Body(body): Body<RestoreBody>,
) -> ApiResult {
    match solos.memories.restore_memory(&id, body.seq)? {
        Some(memory) => reply(memory),
        None => Err(ApiError::not_found(format!("记忆 {id} 没有这个版本"))),
    }
}

/// What a consolidation changed, memory by memory, and whether it can be undone.
async fn consolidation_changes(
    State(solos): State<Arc<Solos>>,
    UrlPath(solo): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    reply(solos.memories.consolidation_changes(&solo, lang)?)
}

/// Undo a consolidation: the memories it changed that nobody changed since go back.
async fn undo_consolidation(State(solos): State<Arc<Solos>>, UrlPath(solo): UrlPath<String>) -> ApiResult {
    reply(solos.undo_consolidation(&solo)?)
}

async fn remove_memory(State(solos): State<Arc<Solos>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    if !solos.memories.delete_memory(&id)? {
        return Err(ApiError::not_found(format!("记忆 {id} 不存在")));
    }
    ok()
}
