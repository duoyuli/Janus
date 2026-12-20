//! Runs and Solos: listing, creating, acting on and deleting them, their usage; a chat's
//! proposals.

use crate::app::App;
use crate::chat::NewChat;
use crate::team::run::orchestrator::NewRun;
use crate::team::run::store::RunsDb;
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::IntoResponse;
use janus_agents::usage;
use janus_kernel::http::Wording;
use janus_kernel::http::{ApiError, ApiResult, Body, Params, ok, reply};
use janus_kernel::records;
use janus_kernel::records::RecordsDb;
use janus_model::record::{RecordKind, SoloKind};
use janus_session::action::{ActionReply, ActionRequest};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// Where a list page starts and how long it is. (Each query names these fields itself: a
/// flattened struct reads every value of a query as a string.)
pub(super) struct Paging {
    /// `1`: only what may need the person (working, delivered, stopped part-way), however old.
    attention: Option<u8>,
    /// `next` of the previous page.
    cursor: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
pub(super) struct RunsQuery {
    team: Option<String>,
    /// Only the runs this Loop dispatched.
    r#loop: Option<String>,
    attention: Option<u8>,
    cursor: Option<String>,
    limit: Option<usize>,
}

/// Goal runs, newest first, a page at a time: of one team with `?team=`, dispatched by one Loop
/// with `?loop=`. A page has `limit` runs (50 by default, at most 500) and `next`, the cursor of
/// the page after it (`null` on the last page).
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
pub(super) async fn list(
    State(app): State<Arc<App>>,
    Params(q): Params<RunsQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let paging = Paging { attention: q.attention, cursor: q.cursor, limit: q.limit };
    listed(&app, RecordKind::Goal, q.team, q.r#loop, paging, lang)
}

#[derive(Deserialize)]
pub(super) struct SolosQuery {
    kind: SoloKind,
    attention: Option<u8>,
    cursor: Option<String>,
    limit: Option<usize>,
}

/// Solos of one kind (`?kind=chat`, `loop` or `consolidation`), newest first, paged as the runs
/// are.
pub(super) async fn list_solos(
    State(app): State<Arc<App>>,
    Params(q): Params<SolosQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let paging = Paging { attention: q.attention, cursor: q.cursor, limit: q.limit };
    listed(&app, RecordKind::Solo(q.kind), None, None, paging, lang)
}

/// One page of the records of `kind`, as the lists show them.
fn listed(
    app: &App,
    kind: RecordKind,
    team: Option<String>,
    loop_id: Option<String>,
    q: Paging,
    lang: janus_base::lang::Lang,
) -> ApiResult {
    let before = match q.cursor.as_deref() {
        None => None,
        Some(c) => Some(
            c.split_once(':')
                .and_then(|(t, id)| Some((t.parse::<i64>().ok()?, id.to_string())))
                .ok_or_else(|| ApiError::bad_request(format!("cursor 不对：{c}")))?,
        ),
    };
    let statuses = (q.attention == Some(1)).then(|| janus_model::record::status::RecordStatus::ASKING.to_vec());
    let page =
        records::RecordsPage { kind, team, statuses, loop_id, before, limit: q.limit.unwrap_or(50).clamp(1, 500) };
    let (runs, more) = app.k.db.records_page(&page)?;
    let next = runs.last().filter(|_| more).map(|r| format!("{}:{}", r.created_at, r.id.as_str()));
    reply(json!({ "runs": app.listed(runs, lang)?, "next": next }))
}

/// Every team that goal runs were made in, as their snapshots name it, deleted ones included
/// and marked (`deleted`), and the teams with something at work now (`working`).
pub(super) async fn teams(State(app): State<Arc<App>>) -> ApiResult {
    let current = app.library.teams()?;
    let mut listed = app.k.db.run_teams()?;
    for w in listed.iter_mut() {
        w["deleted"] = json!(!current.iter().any(|c| w["id"] == c.id.as_str()));
    }
    reply(json!({ "teams": listed, "working": app.working_teams()? }))
}

/// Start a conversation with a digital employee or an Agent itself, in a directory of its own or
/// a project of the person's, with its first message if there is one.
// @project-doc docs/interfaces/20261216-http_api_solos.md#chats
pub(super) async fn create_chat(State(app): State<Arc<App>>, Body(req): Body<NewChat>) -> ApiResult {
    reply(json!({ "id": app.create_chat(req).await? }))
}

/// The session controls a chat would start with, at the values it would take (the picks in
/// `controls`, else the employee's or the Agent's own), labelled as a session's.
pub(super) async fn chat_draft(State(app): State<Arc<App>>, Body(req): Body<NewChat>) -> ApiResult {
    let options = app.chat_options(&req)?;
    reply(json!({ "controls": crate::engine::view::session_controls(&options, app.k.language()) }))
}

/// The projects the new-chat page offers.
pub(super) async fn chat_projects(State(app): State<Arc<App>>) -> ApiResult {
    reply(json!({ "projects": app.chat_projects()? }))
}

#[derive(Deserialize)]
pub(super) struct ProjectQuery {
    path: String,
}

/// What a chat in a project will do there, and what else is at work in it.
pub(super) async fn chat_project(State(app): State<Arc<App>>, Params(q): Params<ProjectQuery>) -> ApiResult {
    reply(json!(app.project_note(&q.path).await?))
}

#[derive(Deserialize)]
pub(super) struct PreflightQuery {
    team: String,
}

/// What to remind the person of before a run starts in a team (they may go ahead anyway).
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_preflight
pub(super) async fn preflight(State(app): State<Arc<App>>, Params(q): Params<PreflightQuery>) -> ApiResult {
    reply(json!(app.preflight(&q.team).await?))
}

pub(super) async fn create(State(app): State<Arc<App>>, Body(req): Body<NewRun>) -> ApiResult {
    reply(json!({ "id": app.create_run(req).await? }))
}

/// Remove a run with every record and file Janus kept for it. Only a run that is not working can
/// go; the team's own files are not touched.
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_delete
pub(super) async fn remove(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    let deleted = app.delete_run_or_loop(&id).await?;
    reply(json!({ "ok": true, "note": deleted.note(lang) }))
}

#[derive(Deserialize)]
pub(super) struct After {
    pub(super) after: Option<i64>,
}

/// The stored record of run or Solo `id`, or 404.
pub(super) fn stored_record(app: &App, id: &str) -> Result<records::RecordRow, ApiError> {
    app.k.db.record(id)?.ok_or_else(|| ApiError::from(janus_session::action::Refused::NotFound))
}

#[derive(Deserialize)]
pub(super) struct RecordQuery {
    after: Option<i64>,
    /// `0`: the run without its events (the app's run page reads what it draws with the view).
    events: Option<u8>,
}

/// One run or Solo (under `run`, with its `label` as the lists show it: a queued run's place in
/// the queue), the seq of its newest event and its events; with `after`, only the events past that
/// seq, so a client that already holds the rest (the app's inbox) reads just what is new; with
/// `events=0`, none.
// @project-doc docs/interfaces/20261206-http_api_runs.md#runs
pub(super) async fn get(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<RecordQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let record = stored_record(&app, &id)?;
    let seq = app.k.db.max_seq(&id)?;
    let events = if q.events == Some(0) { vec![] } else { app.k.db.events(&id, q.after.unwrap_or(0).max(0))? };
    let mut run = json!(record);
    run["label"] = json!(app.row_label(&record, lang));
    reply(json!({ "run": run, "seq": seq, "events": events, "live": app.holding(&id).is_some() }))
}

#[derive(Deserialize)]
pub(super) struct Until {
    until: Option<i64>,
}

/// The run's read-only usage ledger over its event log up to and including seq `until` (all of it
/// without), from `backend/crates/janus-agents/src/usage/mod.rs`: the app reads it for the live run and for each replayed
/// position. A run always has its `run.created` event, so no events means no such run.
// @project-doc docs/interfaces/20261213-usage.md#run_usage
pub(super) async fn usage(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<Until>,
    Wording(lang): Wording,
) -> ApiResult {
    let j = janus_kernel::http::blocking(move || {
        let Some(ledger) = app.views.usage_ledger(&id, q.until)? else {
            return Err(ApiError::from(janus_session::action::Refused::NotFound));
        };
        let mut j = serde_json::to_value(&ledger).map_err(anyhow::Error::from)?;
        j["words"] = serde_json::to_value(usage::words::words(&ledger, lang)).map_err(anyhow::Error::from)?;
        Ok(j)
    })
    .await?;
    reply(j)
}

/// The digital employees a chat proposed and the person has not acted on yet (`null`: none),
/// numbered, a new one marked with a saved one of the same name and a change with the employee it
/// changes and what it changes (`change.summary`), and listed in groups the way the settings list
/// digital employees (`groups`, each with its employees' numbers).
// @project-doc docs/interfaces/20261213-http_api_routes.md#proposed_employees
pub(super) async fn proposal(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    stored_record(&app, &id)?;
    let Some(open) = app.open_proposal(&id)? else { return reply(Value::Null) };
    let mut out = json!(open);
    out["groups"] = json!(open.groups(lang));
    for (row, employee) in out["employees"].as_array_mut().into_iter().flatten().zip(&open.employees) {
        row["displayInitials"] = json!(janus_library::employee::initials(
            row["initials"].as_str().unwrap_or(""),
            row["name"].as_str().unwrap_or("")
        ));
        if let Some(change) = &employee.change {
            row["change"]["summary"] = json!(change.summary(lang));
        }
    }
    reply(out)
}

#[derive(Deserialize)]
pub(super) struct Proposed {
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
pub(super) async fn create_proposed(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(p): Body<Proposed>,
) -> ApiResult {
    stored_record(&app, &id)?;
    reply(app.create_proposed(&id, p.proposal, &p.picks, &p.edits, &p.agent)?)
}

/// Create none of the chat's open proposal.
pub(super) async fn decline_proposed(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(p): Body<Proposed>,
) -> ApiResult {
    stored_record(&app, &id)?;
    app.decline_proposed(&id, p.proposal)?;
    ok()
}

pub(super) async fn action(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
    Body(req): Body<ActionRequest>,
) -> ApiResult {
    // The action runs to its end on a task of its own. A client that goes away mid-way makes the
    // server drop this handler, and the action with it, between claiming its `commandId` and
    // recording how it ended: every retry with that id would then be refused as still running.
    let command_id = req.command_id.clone();
    let done = detached(async move { app.request_action(&id, &req).await }).await?;
    match done? {
        ActionReply::Done => ok(),
        ActionReply::Duplicate => reply(json!({ "ok": true, "duplicate": true, "commandId": command_id })),
        ActionReply::Settled(how) => reply(json!({ "ok": true, "settled": how, "note": how.text(lang) })),
    }
}

/// `work`, run to its end on a task of its own even when the request that started it is dropped.
async fn detached<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static) -> Result<T, ApiError> {
    tokio::spawn(work).await.map_err(|e| ApiError::from(anyhow::Error::from(e)))
}

pub(super) async fn export(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    let lines: Vec<String> = app.k.db.events(&id, 0)?.iter().map(|e| serde_json::to_string(e).unwrap()).collect();
    Ok((
        [
            (header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"),
            (header::CONTENT_DISPOSITION, &format!("attachment; filename=\"janus-{id}.jsonl\"")),
        ],
        lines.join("\n") + "\n",
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    /// Work started for a request finishes even when the request is dropped halfway (the client
    /// went away), so what it records at its end is recorded.
    #[tokio::test]
    async fn detached_work_outlives_its_request() {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let request = super::detached(async move {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let _ = tx.send("recorded");
        });
        assert!(tokio::time::timeout(std::time::Duration::from_millis(10), request).await.is_err(), "dropped halfway");
        assert_eq!(rx.await.unwrap(), "recorded");
    }
}
