//! The HTTP routes of where goal runs and Solos meet: the list of the records, the sidebar, the
//! inbox and what the person did with an entry, deleting an agent, and the pages of a record that
//! only this part answers (the record, an action on it, deleting it, its log exported). The service
//! nests the record pages under the goal runs' prefix and the Solos' and checks each serves only
//! its own records.

use crate::Holding;
use crate::inbox::NotInInbox;
use crate::inbox::marks::InboxMark;
use crate::lists::ListQuery;
use crate::projects::Doomed;
use axum::Router;
use axum::extract::{Path as UrlPath, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put};
use janus_base::lang::Lang;
use janus_kernel::Kernel;
use janus_kernel::http::{ApiError, ApiResult, Body, HasKernel, Params, Wording, blocking, ok, reply};
use janus_kernel::records::{RecordsDb, Within};
use janus_model::record::LogOwner;
use janus_session::action::{ActionReply, ActionRequest, RecordAction, Refused};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

impl HasKernel for Holding {
    fn kernel(&self) -> &Kernel {
        &self.k
    }
}

/// The records, the sidebar, the inbox and deleting an agent or a project.
pub fn routes() -> Router<Arc<Holding>> {
    Router::new()
        .route("/api/setup/agents/{id}", delete(delete_agent))
        .route("/api/setup/projects/{id}", delete(delete_project))
        .route("/api/setup/projects/{id}/deletion", get(project_deletion))
        .route("/api/leftovers", delete(delete_leftovers))
        .route("/api/leftovers/deletion", get(leftovers_deletion))
        .route("/api/records", get(records))
        .route("/api/sidebar", get(sidebar))
        .route("/api/get-started", put(get_started))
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

/// What deleting project `id` does, for the person to confirm.
async fn project_deletion(
    State(holding): State<Arc<Holding>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    confirmation(&holding, Doomed::Project(id), lang).await
}

/// Delete project `id` with everything Janus kept for it; it is done when this answers.
async fn delete_project(
    State(holding): State<Arc<Holding>>,
    UrlPath(id): UrlPath<String>,
    Wording(lang): Wording,
) -> ApiResult {
    discard(holding, Doomed::Project(id), lang).await
}

/// What deleting everything left of removed projects does, for the person to confirm.
async fn leftovers_deletion(State(holding): State<Arc<Holding>>, Wording(lang): Wording) -> ApiResult {
    confirmation(&holding, Doomed::Leftovers, lang).await
}

/// Delete everything left of projects removed before removing one deleted it.
async fn delete_leftovers(State(holding): State<Arc<Holding>>, Wording(lang): Wording) -> ApiResult {
    discard(holding, Doomed::Leftovers, lang).await
}

async fn confirmation(holding: &Arc<Holding>, what: Doomed, lang: Lang) -> ApiResult {
    let asked = holding.deletion(&what, lang).await?;
    reply(asked.ok_or_else(|| nothing_there(lang))?)
}

/// Delete `what` on a task of its own: the client that asked may go away.
async fn discard(holding: Arc<Holding>, what: Doomed, lang: Lang) -> ApiResult {
    let done = detached(async move { holding.delete_all_of(&what).await }).await??;
    reply(json!({ "ok": true, "note": done.ok_or_else(|| nothing_there(lang))?.note(lang) }))
}

fn nothing_there(lang: Lang) -> ApiError {
    ApiError::not_found(lang.pick("已经删除了", "Already deleted"))
}

#[derive(Deserialize)]
struct RecordsQuery {
    /// Only what was done in this project.
    project: Option<String>,
    /// `1`: only the temporary chats.
    loose: Option<u8>,
    /// `1`: only what is left of projects removed long ago.
    leftovers: Option<u8>,
    /// Only what this chat dispatched.
    chat: Option<String>,
    /// Only what this Loop dispatched.
    r#loop: Option<String>,
    /// `next` of the previous page.
    cursor: Option<String>,
    limit: Option<usize>,
}

/// The goal runs and the chats together, newest first, a page at a time. A page has `limit` of them
/// (50 by default, at most 500) and `next`, the cursor of the page after it (`null` on the last).
async fn records(
    State(holding): State<Arc<Holding>>,
    Params(q): Params<RecordsQuery>,
    Wording(lang): Wording,
) -> ApiResult {
    let within = match (q.project, q.loose == Some(1), q.leftovers == Some(1), q.chat) {
        (Some(id), false, false, None) => Some(Within::Project(id)),
        (None, true, false, None) => Some(Within::Loose),
        (None, false, true, None) => Some(Within::Leftovers),
        (None, false, false, Some(id)) => Some(Within::Chat(id)),
        (None, false, false, None) => None,
        _ => return Err(ApiError::bad_request("project、loose、leftovers 和 chat 只能选一个")),
    };
    let before = match q.cursor.as_deref() {
        None => None,
        Some(c) => Some(
            c.split_once(':')
                .and_then(|(t, id)| Some((t.parse::<i64>().ok()?, id.to_string())))
                .ok_or_else(|| ApiError::bad_request(format!("cursor 不对：{c}")))?,
        ),
    };
    let q = ListQuery { within, loop_id: q.r#loop, before, limit: q.limit.unwrap_or(50).clamp(1, 500) };
    reply(blocking(move || Ok(holding.records(q, lang)?)).await?)
}

/// The sidebar: the projects with what was last done in each, the temporary chats, what is left of
/// removed projects, and all of it by state.
async fn sidebar(State(holding): State<Arc<Holding>>, Wording(lang): Wording) -> ApiResult {
    reply(blocking(move || Ok(holding.sidebar(lang)?)).await?)
}

#[derive(Deserialize)]
struct GetStartedBody {
    open: bool,
}

/// Close the list of the first steps, or bring it back; the sidebar has it.
async fn get_started(State(holding): State<Arc<Holding>>, Body(b): Body<GetStartedBody>) -> ApiResult {
    blocking(move || Ok(holding.open_get_started(b.open)?)).await?;
    ok()
}

/// Everything that waits on the person, across runs.
async fn inbox(State(holding): State<Arc<Holding>>, Wording(lang): Wording) -> ApiResult {
    reply(blocking(move || Ok(json!(holding.inbox(lang, janus_base::util::now_ms())?))).await?)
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
    blocking(move || match holding.mark_inbox(&b.key, mark) {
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
    // Whoever has a team is a goal run, also the chat others were just brought into: the client
    // reads it as one.
    let has_team = matches!(req.action, RecordAction::Crew { .. });
    let done = detached(async move { holding.request_action(&id, &req).await }).await?;
    match done? {
        ActionReply::Done if has_team => reply(json!({ "ok": true, "owner": LogOwner::Run })),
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
