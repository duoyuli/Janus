//! The HTTP routes of where goal runs and Solos meet (docs/interfaces/20261213-http_api_routes.md#routes):
//! the lists, the inbox and what the person did with an entry, deleting an agent, and the pages
//! of a record that only this part answers (the record, an action on it, deleting it, its log
//! exported). The service nests the record pages under the goal runs' prefix and the Solos' and
//! checks each serves only its own records.

use crate::Holding;
use crate::inbox::NotInInbox;
use crate::inbox::marks::InboxMark;
use crate::store::HoldingDb;
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, ApiResult, Body, HasKernel, Params, Wording, ok, reply};
use janus_kernel::records::{RecordsDb, RecordsPage};
use janus_model::record::{LogOwner, RecordKind, SoloKind};
use janus_session::action::{ActionReply, ActionRequest, RecordAction, Refused};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

impl HasKernel for Holding {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// The lists, the inbox and deleting an agent.
// @project-doc docs/interfaces/20261213-http_api_routes.md#routes
pub fn routes() -> Router<Arc<Holding>> {
    Router::new()
        .route("/api/setup/agents/{id}", delete(delete_agent))
        .route("/api/runs", get(list))
        .route("/api/solos", get(list_solos))
        .route("/api/runs/projects", get(projects))
        .route("/api/inbox", get(inbox))
        .route("/api/inbox/marks", post(mark))
}

/// This part's pages of a record, under its id; the service nests them under each prefix of its
/// record pages.
pub fn record_pages() -> Router<Arc<Holding>> {
    Router::new()
        .route("/{id}", get(record).delete(remove))
        .route("/{id}/actions", post(action))
        .route("/{id}/export", get(export))
}

/// Delete agent `id`, unless a run or a Solo still holds it.
async fn delete_agent(State(holding): State<Arc<Holding>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    holding.delete_agent(&id)?;
    ok()
}

/// Where a list page starts and how long it is. (Each query names these fields itself: a
/// flattened struct reads every value of a query as a string.)
struct Paging {
    /// `1`: only what may need the person (working, delivered, stopped part-way), however old.
    attention: Option<u8>,
    /// `next` of the previous page.
    cursor: Option<String>,
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct RunsQuery {
    project: Option<String>,
    /// Only the runs this Loop dispatched.
    r#loop: Option<String>,
    attention: Option<u8>,
    cursor: Option<String>,
    limit: Option<usize>,
}

/// Goal runs, newest first, a page at a time: of one project with `?project=`, dispatched by one Loop
/// with `?loop=`. A page has `limit` runs (50 by default, at most 500) and `next`, the cursor of
/// the page after it (`null` on the last page).
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
async fn list(State(holding): State<Arc<Holding>>, Params(q): Params<RunsQuery>, Wording(lang): Wording) -> ApiResult {
    let paging = Paging { attention: q.attention, cursor: q.cursor, limit: q.limit };
    listed(&holding, RecordKind::Goal, q.project, q.r#loop, paging, lang)
}

#[derive(Deserialize)]
struct SolosQuery {
    kind: SoloKind,
    attention: Option<u8>,
    cursor: Option<String>,
    limit: Option<usize>,
}

/// Solos of one kind (`?kind=chat`, `loop` or `consolidation`), newest first, paged as the runs
/// are.
async fn list_solos(
    State(holding): State<Arc<Holding>>,
    Params(q): Params<SolosQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let paging = Paging { attention: q.attention, cursor: q.cursor, limit: q.limit };
    listed(&holding, RecordKind::Solo(q.kind), None, None, paging, lang)
}

/// One page of the records of `kind`, as the lists show them.
fn listed(
    holding: &Holding,
    kind: RecordKind,
    project: Option<String>,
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
    let page = RecordsPage { kind, project, statuses, loop_id, before, limit: q.limit.unwrap_or(50).clamp(1, 500) };
    let (runs, more) = holding.k.db.records_page(&page)?;
    let next = runs.last().filter(|_| more).map(|r| format!("{}:{}", r.created_at, r.id.as_str()));
    reply(json!({ "runs": holding.listed(runs, lang)?, "next": next }))
}

/// Every project that goal runs were made in, as their snapshots name it, deleted ones included
/// and marked (`deleted`), and the projects with something at work now (`working`).
async fn projects(State(holding): State<Arc<Holding>>) -> ApiResult {
    let current = holding.library.projects()?;
    let mut listed = holding.k.db.run_projects()?;
    for w in listed.iter_mut() {
        w["deleted"] = json!(!current.iter().any(|c| w["id"] == c.id.as_str()));
    }
    reply(json!({ "projects": listed, "working": holding.working_projects()? }))
}

/// Everything that waits on the person, across runs.
// @project-doc docs/interfaces/20261206-http_api_run_views.md#inbox
async fn inbox(State(holding): State<Arc<Holding>>, Wording(lang): Wording) -> ApiResult {
    reply(janus_kernel::http::blocking(move || Ok(json!(holding.inbox(lang, janus_base::util::now_ms())?))).await?)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MarkBody {
    key: String,
    /// Put off until then (ms).
    snoozed_until: Option<i64>,
    /// Not to be reminded of again.
    #[serde(default)]
    ignored: bool,
}

/// Put an inbox entry off, bring it back (neither), or stop being reminded of it; not both.
async fn mark(State(holding): State<Arc<Holding>>, Body(b): Body<MarkBody>) -> ApiResult {
    if b.key.is_empty() {
        return Err(ApiError::bad_request("缺少 key"));
    }
    let mark = match (b.snoozed_until, b.ignored) {
        (Some(_), true) => return Err(ApiError::bad_request("推迟和忽略只能选一个")),
        (Some(until), false) => Some(InboxMark::Snoozed { until }),
        (None, true) => Some(InboxMark::Ignored),
        (None, false) => None,
    };
    janus_kernel::http::blocking(move || match holding.mark_inbox(&b.key, mark) {
        Err(err) if err.is::<NotInInbox>() => Err(ApiError::not_found(err.to_string())),
        r => Ok(r?),
    })
    .await?;
    ok()
}

#[derive(Deserialize)]
struct RecordQuery {
    after: Option<i64>,
    /// `0`: the run without its events (the app's run page reads what it draws with the view).
    events: Option<u8>,
}

/// One run or Solo (under `run`, with its `label` as the lists show it: a queued run's place in
/// the queue), the seq of its newest event and its events; with `after`, only the events past that
/// seq, so a client that already holds the rest (the app's inbox) reads just what is new; with
/// `events=0`, none.
// @project-doc docs/interfaces/20261206-http_api_runs.md#runs
async fn record(
    State(holding): State<Arc<Holding>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<RecordQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let record = holding.k.db.record(&id)?.ok_or(Refused::NotFound)?;
    let seq = holding.k.db.max_seq(&id)?;
    let events = if q.events == Some(0) { vec![] } else { holding.k.db.events(&id, q.after.unwrap_or(0).max(0))? };
    let mut run = json!(record);
    run["label"] = json!(holding.row_label(&record, lang));
    reply(json!({ "run": run, "seq": seq, "events": events, "live": holding.live(&id) }))
}

/// Remove a run with every record and file Janus kept for it. Only a run that is not working can
/// go; the project's own files are not touched.
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_delete
async fn remove(
    State(holding): State<Arc<Holding>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    let deleted = holding.delete_record(&id).await?;
    reply(json!({ "ok": true, "note": deleted.note(lang) }))
}

async fn action(
    State(holding): State<Arc<Holding>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
    Body(req): Body<ActionRequest>,
) -> ApiResult {
    // The action runs to its end on a task of its own. A client that goes away mid-way makes the
    // server drop this handler, and the action with it, between claiming its `commandId` and
    // recording how it ended: every retry with that id would then be refused as still running.
    let command_id = req.command_id.clone();
    // A chat others are brought into is a goal run from then on: the client reads it as one.
    let becomes_run = matches!(req.action, RecordAction::Crew { .. });
    let done = detached(async move { holding.request_action(&id, &req).await }).await?;
    match done? {
        ActionReply::Done if becomes_run => reply(json!({ "ok": true, "owner": LogOwner::Run })),
        ActionReply::Done => ok(),
        ActionReply::Duplicate => reply(json!({ "ok": true, "duplicate": true, "commandId": command_id })),
        ActionReply::Settled(how) => reply(json!({ "ok": true, "settled": how, "note": how.text(lang) })),
    }
}

/// `work`, run to its end on a task of its own even when the request that started it is dropped.
async fn detached<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static) -> Result<T, ApiError> {
    tokio::spawn(work).await.map_err(|e| ApiError::from(anyhow::Error::from(e)))
}

async fn export(State(holding): State<Arc<Holding>>, UrlPath(id): UrlPath<String>) -> ApiResult {
    let lines: Vec<String> = holding.k.db.events(&id, 0)?.iter().map(|e| serde_json::to_string(e).unwrap()).collect();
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
