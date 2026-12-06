//! What stays open or comes from the agents: a run's event stream, the app's global stream, and
//! the MCP endpoints of a run's sessions (the shared board and the library router).

use super::Wording;
use super::runs::After;
use super::{ApiError, ApiResult, Body, Params, reply};
use crate::db;
use crate::lang::Lang;
use crate::orchestrator::{App, Change, SessionKey};
use crate::run_view::preview::Previews;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use serde_json::{Value, json};
use std::convert::Infallible;
use std::sync::Arc;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::{BroadcastStream, ReceiverStream};

/// Tells the app it missed events and should read again rather than silently skip them.
fn lagged() -> Result<SseEvent, Infallible> {
    Ok(SseEvent::default().event("lagged").data("{}"))
}

/// A run's events from `after` on: the backlog, then each new one as it is stored. Beside them,
/// `live` frames preview what its conversations are writing and running before it is on record
/// (`run_view::preview`): each frame holds the whole preview of the conversations it changed, or
/// null for one with nothing left to preview, and the seq of the newest event it goes with: the app
/// puts it in place once its view covers that event, so a preview gives way to its record in one
/// redraw. A frame missed is not worth a reload, so they never ask for one. A backlog that cannot
/// be read is an error, not an empty one: the stream would go on from the newest event and the
/// client would never see the ones in between.
// @project-doc docs/interfaces/20261031-acp_integration.md#live_frames
pub(super) async fn run(
    State(app): State<Arc<App>>,
    UrlPath(id): UrlPath<String>,
    Params(q): Params<After>,
    Wording(lang): Wording,
) -> ApiResult {
    let events = run_events(&app, id, q.after.unwrap_or(0), lang)?;
    Ok(Sse::new(events).keep_alive(KeepAlive::default()).into_response())
}

/// Run `id`'s events after `after` and its `live` frames, as the stream sends them (unnamed
/// events and `live`), until the client goes.
fn run_events(
    app: &Arc<App>,
    id: String,
    after: i64,
    lang: Lang,
) -> anyhow::Result<ReceiverStream<Result<SseEvent, Infallible>>> {
    // Subscribe before reading the backlog so nothing falls between the two.
    let mut events = app.tx.subscribe();
    let mut frames = app.live.subscribe();
    let cwd = app.db.run(&id)?.map(|r| r.cwd).unwrap_or_default();
    let backlog = app.db.events(&id, after)?;
    let last = backlog.last().map(|e| e.seq).unwrap_or(after);
    let (out, rx) = tokio::sync::mpsc::channel::<Result<SseEvent, Infallible>>(256);
    tokio::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        let to_sse = |e: &db::Event| Ok(SseEvent::default().data(serde_json::to_string(e).unwrap()));
        let live = |f: Value| Ok(SseEvent::default().event("live").data(f.to_string()));
        let mut previews = Previews::new(lang, cwd);
        for e in &backlog {
            previews.recorded(e);
            if out.send(to_sse(e)).await.is_err() {
                return;
            }
        }
        // The newest event this stream has sent: a frame goes with it, or with a newer one the
        // frame was made after.
        let mut newest = last;
        loop {
            let sent = tokio::select! {
                _ = out.closed() => return,
                msg = events.recv() => match msg {
                    Ok(e) if e.run_id == id && e.seq > last => {
                        let keys = previews.recorded(&e);
                        let ok = out.send(to_sse(&e)).await.is_ok();
                        newest = newest.max(e.seq);
                        match previews.frame(&keys, newest) {
                            Some(f) if ok => out.send(live(f)).await.is_ok(),
                            _ => ok,
                        }
                    }
                    Ok(_) => true,
                    Err(RecvError::Lagged(_)) => out.send(lagged()).await.is_ok(),
                    Err(RecvError::Closed) => return,
                },
                msg = frames.recv() => match msg {
                    Ok(f) if f.run == id => {
                        let keys = previews.apply(&f.data);
                        match previews.frame(&keys, newest.max(f.data["seq"].as_i64().unwrap_or(0))) {
                            Some(f) => out.send(live(f)).await.is_ok(),
                            None => true,
                        }
                    }
                    Err(RecvError::Closed) => return,
                    _ => true,
                },
            };
            if !sent {
                return;
            }
        }
    });
    Ok(ReceiverStream::new(rx))
}

/// Everything the app follows across runs, as it happens: a short notice for each new event of any
/// run (`event`: run, seq, type), each change of a run's status (`run`: run, status, and `loop` for
/// a run a Loop dispatched), each change of a workspace Loop (`loop`: loop) and of a workspace's
/// team memory (`memory`: workspace). The app
/// reads what it needs about a run only when that run has news, instead of polling every run.
/// `ready` opens the stream (the app reads its lists once then), `lagged` asks it to read again.
// @project-doc docs/interfaces/20261031-http_api.md#global_stream
pub(super) async fn all(
    State(app): State<Arc<App>>,
) -> Sse<impl tokio_stream::Stream<Item = Result<SseEvent, Infallible>>> {
    let events = BroadcastStream::new(app.tx.subscribe()).map(move |msg| match msg {
        Ok(e) => Ok(SseEvent::default()
            .event("event")
            .data(json!({ "run": e.run_id, "seq": e.seq, "type": e.kind }).to_string())),
        Err(_) => lagged(),
    });
    let changes = BroadcastStream::new(app.changes.subscribe()).map(move |msg| match msg {
        Ok(Change::Run { run, status, loop_id }) => {
            let mut notice = json!({ "run": run, "status": status });
            // A run a Loop dispatched names its Loop, whose page counts and lists it.
            if let Some(l) = loop_id {
                notice["loop"] = json!(l);
            }
            Ok(SseEvent::default().event("run").data(notice.to_string()))
        }
        Ok(Change::Loop(id)) => Ok(SseEvent::default().event("loop").data(json!({ "loop": id }).to_string())),
        Ok(Change::Memory { workspace }) => {
            Ok(SseEvent::default().event("memory").data(json!({ "workspace": workspace }).to_string()))
        }
        Ok(Change::Library) => Ok(SseEvent::default().event("library").data("{}")),
        Ok(Change::Connection(id)) => {
            Ok(SseEvent::default().event("connection").data(json!({ "connection": id }).to_string()))
        }
        Ok(Change::Roles) => Ok(SseEvent::default().event("roles").data("{}")),
        Ok(Change::Adapters) => Ok(SseEvent::default().event("adapters").data("{}")),
        Ok(Change::Inbox) => Ok(SseEvent::default().event("inbox").data("{}")),
        Ok(Change::Devices) => Ok(SseEvent::default().event("devices").data("{}")),
        Ok(Change::Steward) => Ok(SseEvent::default().event("steward").data("{}")),
        Ok(Change::TimeZone) => Ok(SseEvent::default().event("timeZone").data("{}")),
        Err(_) => lagged(),
    });
    let ready = tokio_stream::once(Ok(SseEvent::default().event("ready").data("{}")));
    Sse::new(ready.chain(events.merge(changes))).keep_alive(KeepAlive::default())
}

/// The answer to one MCP message: its response, or 202 for a notification. A request whose
/// session is not let in (another run, a wrong token) is refused with 403.
fn mcp_reply(answer: anyhow::Result<Option<Value>>) -> ApiResult {
    match answer {
        Ok(Some(response)) => reply(response),
        Ok(None) => Ok(StatusCode::ACCEPTED.into_response()),
        Err(err) => Err(ApiError::forbidden(format!("{err:#}"))),
    }
}

/// The shared board as an MCP server (streamable HTTP, JSON responses) for the sessions of one
/// run: the lead's orchestration tools, or a collaborator's. The token keeps other runs and
/// other local processes out; the path says whose session it is (`SessionKey`).
pub(super) async fn lead_board(
    State(app): State<Arc<App>>,
    UrlPath((run, token)): UrlPath<(String, String)>,
    Body(body): Body<Value>,
) -> ApiResult {
    mcp_reply(app.mcp(&run, &token, &SessionKey::Lead, body).await)
}

pub(super) async fn task_board(
    State(app): State<Arc<App>>,
    UrlPath((run, token, task)): UrlPath<(String, String, String)>,
    Body(body): Body<Value>,
) -> ApiResult {
    mcp_reply(app.mcp(&run, &token, &SessionKey::Task(task), body).await)
}

/// The run's MCP router (`janus-tools`): the library's servers for everyone.
// @project-doc docs/domains/20261116-resource_library.md#mcp_router
pub(super) async fn lead_tools(
    State(app): State<Arc<App>>,
    UrlPath((run, token)): UrlPath<(String, String)>,
    Body(body): Body<Value>,
) -> ApiResult {
    mcp_reply(app.mcp_tools(&run, &token, &SessionKey::Lead, body).await)
}

pub(super) async fn task_tools(
    State(app): State<Arc<App>>,
    UrlPath((run, token, task)): UrlPath<(String, String, String)>,
    Body(body): Body<Value>,
) -> ApiResult {
    mcp_reply(app.mcp_tools(&run, &token, &SessionKey::Task(task), body).await)
}

/// No server-initiated stream: every response comes back on its POST.
pub(super) async fn no_stream() -> StatusCode {
    StatusCode::METHOD_NOT_ALLOWED
}
