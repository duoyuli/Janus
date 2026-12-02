//! Runs and chats: listing, creating, acting on and deleting them, their usage and files, and the
//! usage bill and model prices across runs.

use super::{ApiError, ApiResult, ok, reply};
use crate::orchestrator::{ActionReply, ActionRequest, App, NewChat, NewRun};
use crate::status::{RunKind, RunStatus};
use crate::{bill, db, prices, usage};
use axum::Json;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::header;
use axum::response::IntoResponse;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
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
    /// `zh` or `en`, for what the service writes about each run; the app's language without.
    lang: Option<String>,
}

/// Runs of one kind, newest first, a page at a time: goals (the default), chats (`?kind=chat`) or
/// Loop sessions (`?kind=loop`), of one workspace with `?workspace=`, dispatched by one Loop with `?loop=`. A page has `limit` runs (50 by default, at most 500) and
/// `next`, the cursor of the page after it (`null` on the last page).
// @project-doc docs/interfaces/20261031-http_api.md#run_list
pub(super) async fn list(State(app): State<Arc<App>>, Query(q): Query<RunsQuery>) -> ApiResult {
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
    let lang = super::views::lang_of(&app, q.lang.as_deref())?;
    let (runs, more) = app.db.runs_page(&page)?;
    let next = runs.last().filter(|_| more).map(|r| format!("{}:{}", r.created_at, r.id.as_str()));
    reply(json!({ "runs": app.listed(runs, lang), "next": next }))
}

/// Every workspace that goal runs were made in, as their snapshots name it, deleted ones included
/// and marked (`deleted`), and the workspaces with something at work now (`working`).
// @project-doc docs/interfaces/20261031-http_api.md#run_list
pub(super) async fn workspaces(State(app): State<Arc<App>>) -> ApiResult {
    let current = app.workspaces()?;
    let mut listed = app.db.run_workspaces()?;
    for w in listed.iter_mut() {
        w["deleted"] = json!(!current.iter().any(|c| w["id"] == c.id.as_str()));
    }
    reply(json!({ "workspaces": listed, "working": app.working_workspaces()? }))
}

/// Start a conversation with one digital employee; it opens with the first message.
// @project-doc docs/interfaces/20261031-http_api.md#chats
pub(super) async fn create_chat(State(app): State<Arc<App>>, Json(req): Json<NewChat>) -> ApiResult {
    reply(json!({ "id": app.create_chat(req).await? }))
}

#[derive(Deserialize)]
pub(super) struct PreflightQuery {
    workspace: String,
}

/// What to remind the person of before a run starts in a workspace (they may go ahead anyway).
// @project-doc docs/interfaces/20261031-http_api.md#run_preflight
pub(super) async fn preflight(State(app): State<Arc<App>>, Query(q): Query<PreflightQuery>) -> ApiResult {
    reply(json!(app.preflight(&q.workspace).await?))
}

pub(super) async fn create(State(app): State<Arc<App>>, Json(req): Json<NewRun>) -> ApiResult {
    reply(json!({ "id": app.create_run(req).await? }))
}

/// Remove a run with every record and file Janus kept for it. Only a run that is not working can
/// go; the workspace's own files are not touched.
// @project-doc docs/interfaces/20261031-http_api.md#run_delete
pub(super) async fn remove(State(app): State<Arc<App>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    app.delete_run_or_loop(&id).await?;
    ok()
}

#[derive(Deserialize)]
pub(super) struct After {
    pub(super) after: Option<i64>,
    /// The language a run's stream words its running calls in.
    pub(super) lang: Option<String>,
}

/// The stored record of run `id`, or 404.
pub(super) fn stored_run(app: &App, id: &str) -> Result<db::RunRow, ApiError> {
    app.db.run(id)?.ok_or_else(|| ApiError::not_found("任务不存在"))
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
// @project-doc docs/interfaces/20261031-http_api.md#runs
pub(super) async fn get(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<RunQuery>,
) -> ApiResult {
    let run = stored_run(&app, &id)?;
    let seq = app.db.max_seq(&id)?;
    let events = if q.events == Some(0) { vec![] } else { app.db.events(&id, q.after.unwrap_or(0).max(0))? };
    reply(json!({ "run": run, "seq": seq, "events": events, "live": app.run(&id).is_some() }))
}

#[derive(Deserialize)]
pub(super) struct Until {
    until: Option<i64>,
    /// `zh` or `en`, for the ledger's words; the app's language without.
    lang: Option<String>,
}

/// The run's read-only usage ledger over its event log up to and including seq `until` (all of it
/// without), from `backend/src/usage.rs`: the app reads it for the live run and for each replayed
/// position. A run always has its `run.created` event, so no events means no such run.
// @project-doc docs/interfaces/20261031-http_api.md#run_usage
pub(super) async fn usage(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<Until>,
) -> ApiResult {
    let lang = super::views::lang_of(&app, q.lang.as_deref())?;
    let j = super::blocking(move || {
        let Some(ledger) = app.usage_ledger(&id, q.until)? else { return Err(ApiError::not_found("任务不存在")) };
        let mut j = serde_json::to_value(&ledger).map_err(anyhow::Error::from)?;
        j["words"] = serde_json::to_value(usage::words::words(&ledger, lang)).map_err(anyhow::Error::from)?;
        Ok(j)
    })
    .await?;
    reply(j)
}

#[derive(Deserialize)]
pub(super) struct Period {
    from: i64,
    to: i64,
    /// The person's time zone in minutes east of UTC, so active days are their days.
    offset: Option<i64>,
}

/// The usage bill over a period, across runs (`backend/src/bill.rs`).
pub(super) async fn usage_bill(State(app): State<Arc<App>>, Query(p): Query<Period>) -> ApiResult {
    const MAX_DAYS: i64 = 400;
    if p.to <= p.from || p.to - p.from > MAX_DAYS * 24 * 60 * 60 * 1000 {
        return Err(ApiError::bad_request(format!("区间要在 1 毫秒到 {MAX_DAYS} 天之间")));
    }
    let prices = app.prices();
    reply(bill::period(&app.db, p.from, p.to, p.offset.unwrap_or(0), prices.as_deref())?)
}

#[derive(Deserialize)]
pub(super) struct ReceiptQuery {
    /// `week`, `days30`, `thisMonth` or `lastMonth`, in the person's calendar.
    period: String,
    /// The person's time zone in minutes east of UTC.
    offset: Option<i64>,
    lang: Option<String>,
}

/// The usage bill of a period as the settings page shows it: its lines worded in `lang`
/// (`setup_view::bill`), and the bill itself (`bill`).
// @project-doc docs/architecture/20261031-frontend.md#usage_bill
pub(super) async fn usage_receipt(State(app): State<Arc<App>>, Query(q): Query<ReceiptQuery>) -> ApiResult {
    use crate::setup_view::bill as receipt;
    let lang = super::views::lang_of(&app, q.lang.as_deref())?;
    let offset = q.offset.unwrap_or(0);
    let now = crate::util::now_ms();
    let (from, to) = receipt::range(&q.period, now, offset)
        .ok_or_else(|| ApiError::bad_request(format!("没有这个区间：{}", q.period)))?;
    let prices = app.prices();
    let raw = json!(bill::period(&app.db, from, to, offset, prices.as_deref())?);
    reply(json!({ "receipt": receipt::receipt(&raw, now, offset, lang), "bill": raw }))
}

/// Download the models.dev list now instead of waiting for the daily sync: where it came from,
/// when, and how many models it priced.
// @project-doc docs/interfaces/20261031-http_api.md#prices
pub(super) async fn sync_prices(State(app): State<Arc<App>>) -> ApiResult {
    let table = app.sync_prices(true).await?;
    reply(json!({ "source": prices::SOURCE, "fetchedAt": table.fetched_at, "count": table.models.len() }))
}

#[derive(Deserialize)]
pub(super) struct FileQuery {
    q: Option<String>,
}

/// Files in a run's workspace whose path contains `q`, for the `@` menu of the composer.
// @project-doc docs/interfaces/20261031-http_api.md#run_files
pub(super) async fn files(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<FileQuery>,
) -> ApiResult {
    let run = stored_run(&app, &id)?;
    let cwd = PathBuf::from(&run.cwd);
    // Listing the workspace is blocking work: on the threads kept for it.
    let files = super::blocking(move || Ok(app.files.search(&cwd, q.q.as_deref().unwrap_or(""), 20))).await?;
    reply(json!({ "files": files }))
}

#[derive(Deserialize)]
pub(super) struct ProposalQuery {
    /// `zh` or `en`, for the groups' titles; the app's language without.
    lang: Option<String>,
}

/// The digital employees a chat proposed and the person has not acted on yet (`null`: none),
/// numbered and marked with a saved one of the same name, and listed in groups the way the
/// settings list digital employees (`groups`, each with its employees' numbers).
// @project-doc docs/interfaces/20261031-http_api.md#proposed_employees
pub(super) async fn proposal(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<ProposalQuery>,
) -> ApiResult {
    stored_run(&app, &id)?;
    let lang = super::views::lang_of(&app, q.lang.as_deref())?;
    let Some(open) = app.open_proposal(&id)? else { return reply(Value::Null) };
    let mut out = json!(open);
    out["groups"] = json!(open.groups(lang));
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

/// Create the picked employees (`picks`, their numbers) of the chat's open proposal on one agent,
/// with the person's changes (`edits`).
// @project-doc docs/interfaces/20261031-http_api.md#proposed_employees
pub(super) async fn create_proposed(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Json(p): Json<Proposed>,
) -> ApiResult {
    stored_run(&app, &id)?;
    reply(app.create_proposed(&id, p.proposal, &p.picks, &p.edits, &p.connection)?)
}

/// Create none of the chat's open proposal.
pub(super) async fn decline_proposed(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Json(p): Json<Proposed>,
) -> ApiResult {
    stored_run(&app, &id)?;
    app.decline_proposed(&id, p.proposal)?;
    ok()
}

pub(super) async fn action(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Json(body): Json<Value>,
) -> ApiResult {
    let req: ActionRequest =
        serde_json::from_value(body).map_err(|e| ApiError::bad_request(format!("操作的内容不对：{e}")))?;
    match app.request_action(&id, &req).await? {
        ActionReply::Done => ok(),
        ActionReply::Duplicate => reply(json!({ "ok": true, "duplicate": true, "commandId": req.command_id })),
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
