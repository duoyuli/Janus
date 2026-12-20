//! What stays open or comes from the agents: a run's or a Solo's event stream, the app's global
//! stream, and the MCP endpoints of the sessions Janus holds (the janus tools and the library
//! router).

use super::records::After;
use crate::app::App;
use crate::engine::view::preview::Previews;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use janus_base::lang::Lang;
use janus_kernel::Change;
use janus_kernel::http::Wording;
use janus_kernel::http::{ApiError, ApiResult, Body, Params, reply};
use janus_kernel::records::RecordsDb;
use janus_model::record::LogOwner;
use janus_model::session::SessionKey;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::sync::Arc;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::{BroadcastStream, ReceiverStream};

janus_base::wire_enum! {
    /// What a message of a stream is (its SSE `event:` line): the global stream's notices, and
    /// `live` and `lagged` of a run's stream too. A run's own events come with none.
    pub(crate) enum StreamEvent {
        /// The stream is open: read the lists once now.
        Ready = "ready",
        /// Events were missed: read again rather than skip them.
        Lagged = "lagged",
        /// A run's new event, in short.
        Event = "event",
        Run = "run",
        Loop = "loop",
        Memory = "memory",
        Library = "library",
        Agents = "agents",
        Employees = "employees",
        Teams = "teams",
        Runtimes = "runtimes",
        Inbox = "inbox",
        Devices = "devices",
        Steward = "steward",
        TimeZone = "timeZone",
        /// A run's preview of what its conversations are doing (a run's stream only).
        Live = "live",
    }
}

/// The global stream's notice that an agent changed (`agents`).
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct AgentNotice {
    pub agent: String,
}

/// A stream message named `event` with `data`.
fn message(event: StreamEvent, data: impl AsRef<str>) -> Result<SseEvent, Infallible> {
    Ok(SseEvent::default().event(event.as_str()).data(data))
}

/// Tells the app it missed events and should read again rather than silently skip them.
fn lagged() -> Result<SseEvent, Infallible> {
    message(StreamEvent::Lagged, "{}")
}

/// A run's or a Solo's events from `after` on: the backlog, then each new one as it is stored. Beside them,
/// `live` frames preview what its conversations are writing and running before it is on record
/// (`view::preview`): each frame holds the whole preview of the conversations it changed, or
/// null for one with nothing left to preview, and the seq of the newest event it goes with: the app
/// puts it in place once its view covers that event, so a preview gives way to its record in one
/// redraw. A frame missed is not worth a reload, so they never ask for one. A backlog that cannot
/// be read is an error, not an empty one: the stream would go on from the newest event and the
/// client would never see the ones in between.
// @project-doc docs/interfaces/20261031-acp_integration.md#live_frames
pub(super) async fn record(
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
    let mut events = app.k.events.subscribe();
    let mut frames = app.k.live.subscribe();
    let workdir = app.k.db.record(&id)?.map(|r| r.workdir).unwrap_or_default();
    let backlog = app.k.db.events(&id, after)?;
    let last = backlog.last().map(|e| e.seq).unwrap_or(after);
    let (out, rx) = tokio::sync::mpsc::channel::<Result<SseEvent, Infallible>>(256);
    tokio::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        let to_sse =
            |e: &janus_model::record::log::Event| Ok(SseEvent::default().data(serde_json::to_string(e).unwrap()));
        let live = |f: Value| message(StreamEvent::Live, f.to_string());
        let mut previews = Previews::new(lang, workdir);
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
                    Ok(e) if e.record_id == id && e.seq > last => {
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

/// The global stream's notice of a run's new event: which run, which event, what kind; a
/// published artifact names itself and its version too, for the app to open it.
fn event_notice(e: &janus_model::record::log::Event) -> Value {
    let mut notice = json!({ "run": e.record_id, "owner": e.owner, "seq": e.seq, "type": e.kind });
    if e.kind() == janus_model::record::events::EventKind::ArtifactPublished
        && let Some(d) = &e.data
    {
        notice["artifact"] = d["artifact"].clone();
        notice["version"] = d["version"].clone();
    }
    notice
}

/// Everything the app follows across runs and Solos, as it happens: a short notice for each new
/// event of any of them (`event`: run (the record's id), owner, seq, type; `artifact` and
/// `version` too for a published one), each change the lists show (`run`: run, owner, status, and
/// `loop` for a run a Loop dispatched; a record made, deleted, or given another status or title), each change of a team Loop (`loop`: loop) and of a team's
/// team memory (`memory`: team). The app
/// reads what it needs about a run only when that run has news, instead of polling every run.
/// `ready` opens the stream (the app reads its lists once then), `lagged` asks it to read again.
// @project-doc docs/interfaces/20261206-http_api_runs.md#global_stream
pub(super) async fn all(
    State(app): State<Arc<App>>,
) -> Sse<impl tokio_stream::Stream<Item = Result<SseEvent, Infallible>>> {
    let events = BroadcastStream::new(app.k.events.subscribe()).map(move |msg| match msg {
        Ok(e) => message(StreamEvent::Event, event_notice(&e).to_string()),
        Err(_) => lagged(),
    });
    let changes = BroadcastStream::new(app.k.changes.subscribe()).map(move |msg| match msg {
        Ok(Change::Run { run, owner, status, loop_id }) => {
            let mut notice = json!({ "run": run, "owner": owner, "status": status });
            // A run a Loop dispatched names its Loop, whose page counts and lists it.
            if let Some(l) = loop_id {
                notice["loop"] = json!(l);
            }
            message(StreamEvent::Run, notice.to_string())
        }
        Ok(Change::Loop(id)) => message(StreamEvent::Loop, json!({ "loop": id }).to_string()),
        Ok(Change::Memory { team }) => message(StreamEvent::Memory, json!({ "team": team }).to_string()),
        Ok(Change::Library) => message(StreamEvent::Library, "{}"),
        Ok(Change::Agents(agent)) => message(StreamEvent::Agents, json!(AgentNotice { agent }).to_string()),
        Ok(Change::Employees) => message(StreamEvent::Employees, "{}"),
        Ok(Change::Teams) => message(StreamEvent::Teams, "{}"),
        Ok(Change::Runtimes) => message(StreamEvent::Runtimes, "{}"),
        Ok(Change::Inbox) => message(StreamEvent::Inbox, "{}"),
        Ok(Change::Devices) => message(StreamEvent::Devices, "{}"),
        Ok(Change::Steward) => message(StreamEvent::Steward, "{}"),
        Ok(Change::TimeZone) => message(StreamEvent::TimeZone, "{}"),
        Err(_) => lagged(),
    });
    let ready = tokio_stream::once(message(StreamEvent::Ready, "{}"));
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
    UrlPath((owner, id, token)): UrlPath<(LogOwner, String, String)>,
    Body(body): Body<Value>,
) -> ApiResult {
    mcp_reply(app.mcp(owner, &id, &token, &SessionKey::Lead, body).await)
}

pub(super) async fn subtask_board(
    State(app): State<Arc<App>>,
    UrlPath((owner, id, token, subtask)): UrlPath<(LogOwner, String, String, String)>,
    Body(body): Body<Value>,
) -> ApiResult {
    mcp_reply(app.mcp(owner, &id, &token, &SessionKey::Subtask(subtask), body).await)
}

/// The run's MCP router (`janus-tools`): the library's servers for everyone.
// @project-doc docs/domains/20261116-resource_library.md#mcp_router
pub(super) async fn lead_tools(
    State(app): State<Arc<App>>,
    UrlPath((owner, id, token)): UrlPath<(LogOwner, String, String)>,
    Body(body): Body<Value>,
) -> ApiResult {
    mcp_reply(app.mcp_tools(owner, &id, &token, &SessionKey::Lead, body).await)
}

pub(super) async fn subtask_tools(
    State(app): State<Arc<App>>,
    UrlPath((owner, id, token, subtask)): UrlPath<(LogOwner, String, String, String)>,
    Body(body): Body<Value>,
) -> ApiResult {
    mcp_reply(app.mcp_tools(owner, &id, &token, &SessionKey::Subtask(subtask), body).await)
}

/// No server-initiated stream: every response comes back on its POST.
pub(super) async fn no_stream() -> StatusCode {
    StatusCode::METHOD_NOT_ALLOWED
}
