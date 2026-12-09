//! Runs and chats: listing, creating, acting on and deleting them, their usage and files, and the
//! usage bill and model prices across runs.

use super::Wording;
use super::{ApiError, ApiResult, Body, Params, ok, reply};
use crate::orchestrator::{ActionReply, ActionRequest, App, NewChat, NewRun};
use crate::status::{RunKind, RunStatus};
use crate::{bill, db, prices, usage};
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Deserialize)]
pub(super) struct RunsQuery {
    kind: Option<String>,
    workspace: Option<String>,
    /// `1`: only runs that may need the person (working, delivered, stopped part-way), however old.
    attention: Option<u8>,
    /// Only the runs this Loop dispatched.
    r#loop: Option<String>,
    /// `next` of the previous page.
    cursor: Option<String>,
    limit: Option<usize>,
}

/// Runs of one kind, newest first, a page at a time: goals (the default), chats (`?kind=chat`) or
/// Loop sessions (`?kind=loop`), of one workspace with `?workspace=`, dispatched by one Loop with `?loop=`. A page has `limit` runs (50 by default, at most 500) and
/// `next`, the cursor of the page after it (`null` on the last page).
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
pub(super) async fn list(
    State(app): State<Arc<App>>,
    Params(q): Params<RunsQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let kind = match q.kind.as_deref() {
        None => RunKind::Goal,
        Some(k) => RunKind::parse(k).ok_or_else(|| ApiError::bad_request(format!("未知的类型：{k}")))?,
    };
    let before = match q.cursor.as_deref() {
        None => None,
        Some(c) => Some(
            c.split_once(':')
                .and_then(|(t, id)| Some((t.parse::<i64>().ok()?, id.to_string())))
                .ok_or_else(|| ApiError::bad_request(format!("cursor 不对：{c}")))?,
        ),
    };
    use RunStatus::*;
    let statuses = (q.attention == Some(1)).then(|| vec![Planning, Running, Delivered, Interrupted, Failed]);
    let page = db::RunsPage {
        kind,
        workspace: q.workspace,
        statuses,
        loop_id: q.r#loop,
        before,
        limit: q.limit.unwrap_or(50).clamp(1, 500),
    };
    let (runs, more) = app.db.runs_page(&page)?;
    let next = runs.last().filter(|_| more).map(|r| format!("{}:{}", r.created_at, r.id.as_str()));
    reply(json!({ "runs": app.listed(runs, lang)?, "next": next }))
}

/// Every workspace that goal runs were made in, as their snapshots name it, deleted ones included
/// and marked (`deleted`), and the workspaces with something at work now (`working`).
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
pub(super) async fn workspaces(State(app): State<Arc<App>>) -> ApiResult {
    let current = app.workspaces()?;
    let mut listed = app.db.run_workspaces()?;
    for w in listed.iter_mut() {
        w["deleted"] = json!(!current.iter().any(|c| w["id"] == c.id.as_str()));
    }
    reply(json!({ "workspaces": listed, "working": app.working_workspaces()? }))
}

/// Start a conversation with a digital employee or an Agent itself, in a directory of its own or
/// a project folder of the person's, with its first message if there is one.
// @project-doc docs/interfaces/20261206-http_api_runs.md#chats
pub(super) async fn create_chat(State(app): State<Arc<App>>, Body(req): Body<NewChat>) -> ApiResult {
    reply(json!({ "id": app.create_chat(req).await? }))
}

/// The session controls a chat would start with, at the values it would take (the picks in
/// `controls`, else the employee's or the Agent's own), labelled as a session's.
// @project-doc docs/interfaces/20261206-http_api_runs.md#chats
pub(super) async fn chat_draft(State(app): State<Arc<App>>, Body(req): Body<NewChat>) -> ApiResult {
    let options = app.chat_options(&req)?;
    reply(json!({ "controls": crate::run_view::session_controls(&options, app.language()) }))
}

/// The project folders the new-chat page offers.
// @project-doc docs/interfaces/20261206-http_api_runs.md#chats
pub(super) async fn chat_folders(State(app): State<Arc<App>>) -> ApiResult {
    reply(json!({ "folders": app.project_folders()? }))
}

#[derive(Deserialize)]
pub(super) struct FolderQuery {
    path: String,
}

/// What a chat in a project folder will do there, and what else is at work in it.
// @project-doc docs/interfaces/20261206-http_api_runs.md#chats
pub(super) async fn chat_folder(State(app): State<Arc<App>>, Params(q): Params<FolderQuery>) -> ApiResult {
    reply(json!(app.folder_note(&q.path).await?))
}

#[derive(Deserialize)]
pub(super) struct PreflightQuery {
    workspace: String,
}

/// What to remind the person of before a run starts in a workspace (they may go ahead anyway).
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_preflight
pub(super) async fn preflight(State(app): State<Arc<App>>, Params(q): Params<PreflightQuery>) -> ApiResult {
    reply(json!(app.preflight(&q.workspace).await?))
}

pub(super) async fn create(State(app): State<Arc<App>>, Body(req): Body<NewRun>) -> ApiResult {
    reply(json!({ "id": app.create_run(req).await? }))
}

/// Remove a run with every record and file Janus kept for it. Only a run that is not working can
/// go; the workspace's own files are not touched.
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_delete
pub(super) async fn remove(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.delete_run_or_loop(&id).await?;
    ok()
}

#[derive(Deserialize)]
pub(super) struct After {
    pub(super) after: Option<i64>,
}

/// The stored record of run `id`, or 404.
pub(super) fn stored_run(app: &App, id: &str) -> Result<db::RunRow, ApiError> {
    app.db.run(id)?.ok_or_else(|| ApiError::from(crate::orchestrator::Refused::NotFound))
}

#[derive(Deserialize)]
pub(super) struct RunQuery {
    after: Option<i64>,
    /// `0`: the run without its events (the app's run page reads what it draws with the view).
    events: Option<u8>,
}

/// One run, the seq of its newest event and its events; with `after`, only the events past that
/// seq, so a client that already holds the rest (the app's inbox) reads just what is new; with
/// `events=0`, none.
// @project-doc docs/interfaces/20261206-http_api_runs.md#runs
pub(super) async fn get(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<RunQuery>,
) -> ApiResult {
    let run = stored_run(&app, &id)?;
    let seq = app.db.max_seq(&id)?;
    let events = if q.events == Some(0) { vec![] } else { app.db.events(&id, q.after.unwrap_or(0).max(0))? };
    reply(json!({ "run": run, "seq": seq, "events": events, "live": app.run(&id).is_some() }))
}

#[derive(Deserialize)]
pub(super) struct Until {
    until: Option<i64>,
}

/// The run's read-only usage ledger over its event log up to and including seq `until` (all of it
/// without), from `backend/src/usage.rs`: the app reads it for the live run and for each replayed
/// position. A run always has its `run.created` event, so no events means no such run.
// @project-doc docs/interfaces/20261206-http_api_run_views.md#run_usage
pub(super) async fn usage(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<Until>,
    Wording(lang): Wording,
) -> ApiResult {
    let j = super::blocking(move || {
        let Some(ledger) = app.usage_ledger(&id, q.until)? else {
            return Err(ApiError::from(crate::orchestrator::Refused::NotFound));
        };
        let mut j = serde_json::to_value(&ledger).map_err(anyhow::Error::from)?;
        j["words"] = serde_json::to_value(usage::words::words(&ledger, lang)).map_err(anyhow::Error::from)?;
        Ok(j)
    })
    .await?;
    reply(j)
}

#[derive(Deserialize)]
pub(super) struct ReceiptQuery {
    /// `week`, `days30`, `thisMonth` or `lastMonth`, in Janus's time zone.
    period: String,
}

/// The usage bill of a period as the settings page shows it: its lines worded in `lang`
/// (`setup_view::bill`), and the bill itself (`bill`).
// @project-doc docs/architecture/20261206-macos_run_page.md#usage_bill
pub(super) async fn usage_receipt(
    State(app): State<Arc<App>>,
    Params(q): Params<ReceiptQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    use crate::setup_view::bill as receipt;
    let zone = app.time_zone();
    let now = crate::util::now_ms();
    let period = receipt::Period::parse(&q.period)
        .ok_or_else(|| ApiError::bad_request(format!("没有这个区间：{}", q.period)))?;
    let (from, to) = receipt::range(period, now, &zone).ok_or_else(|| ApiError::bad_request("算不出这个区间"))?;
    let prices = app.prices();
    let raw = json!(bill::period(&app.db, from, to, &zone, prices.as_deref())?);
    reply(json!({ "receipt": receipt::receipt(&raw, now, &zone, lang), "bill": raw }))
}

/// Download the models.dev list now instead of waiting for the daily sync: where it came from,
/// when, and how many models it priced.
// @project-doc docs/interfaces/20261206-http_api_run_views.md#prices
pub(super) async fn sync_prices(State(app): State<Arc<App>>) -> ApiResult {
    let table = app.sync_prices(true).await?;
    reply(json!({ "source": prices::SOURCE, "fetchedAt": table.fetched_at, "count": table.models.len() }))
}

/// The digital employees a chat proposed and the person has not acted on yet (`null`: none),
/// numbered, a new one marked with a saved one of the same name and a change with the employee it
/// changes and what it changes (`change.summary`), and listed in groups the way the settings list
/// digital employees (`groups`, each with its employees' numbers).
// @project-doc docs/interfaces/20261031-http_api.md#proposed_employees
pub(super) async fn proposal(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    stored_run(&app, &id)?;
    let Some(open) = app.open_proposal(&id)? else { return reply(Value::Null) };
    let mut out = json!(open);
    out["groups"] = json!(open.groups(lang));
    for (r, role) in out["roles"].as_array_mut().into_iter().flatten().zip(&open.roles) {
        r["displayInit"] =
            json!(crate::setup_view::initials(r["init"].as_str().unwrap_or(""), r["name"].as_str().unwrap_or("")));
        if let Some(change) = &role.change {
            r["change"]["summary"] = json!(change.summary(lang));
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
    connection: String,
    /// The person's changes to some of them, by number: each one whole, as the proposal reads.
    #[serde(default)]
    edits: std::collections::HashMap<String, crate::agents::RoleFile>,
}

/// Save the picked employees (`picks`, their numbers) of the chat's open proposal, with the
/// person's changes (`edits`): the new ones created on one agent, the changes made to the saved
/// employees they name.
// @project-doc docs/interfaces/20261031-http_api.md#proposed_employees
pub(super) async fn create_proposed(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(p): Body<Proposed>,
) -> ApiResult {
    stored_run(&app, &id)?;
    reply(app.create_proposed(&id, p.proposal, &p.picks, &p.edits, &p.connection)?)
}

/// Create none of the chat's open proposal.
pub(super) async fn decline_proposed(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Body(p): Body<Proposed>,
) -> ApiResult {
    stored_run(&app, &id)?;
    app.decline_proposed(&id, p.proposal)?;
    ok()
}

pub(super) async fn action(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
    Body(req): Body<ActionRequest>,
) -> ApiResult {
    match app.request_action(&id, &req).await? {
        ActionReply::Done => ok(),
        ActionReply::Duplicate => reply(json!({ "ok": true, "duplicate": true, "commandId": req.command_id })),
        ActionReply::Settled(how) => reply(json!({ "ok": true, "settled": how, "note": how.text(lang) })),
    }
}

pub(super) async fn export(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    let lines: Vec<String> = app.db.events(&id, 0)?.iter().map(|e| serde_json::to_string(e).unwrap()).collect();
    Ok((
        [
            (header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"),
            (header::CONTENT_DISPOSITION, &format!("attachment; filename=\"janus-{id}.jsonl\"")),
        ],
        lines.join("\n") + "\n",
    )
        .into_response())
}
