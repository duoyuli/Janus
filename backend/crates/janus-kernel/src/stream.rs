//! The app's global stream (`/api/stream`): a short notice of each new event of any record and of
//! each change the lists show, as the kernel tells them (`Change`). The names of a stream's
//! messages are here too, for a record's own stream (`janus_view`) and for the `janus` command
//! that follows the global one.

use crate::{Change, Kernel};
use axum::extract::State;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use serde_json::{Value, json};
use std::convert::Infallible;
use std::sync::Arc;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;

janus_base::wire_enum! {
    /// What a message of a stream is (its SSE `event:` line): the global stream's notices, and
    /// `live` and `lagged` of a run's stream too. A run's own events come with none.
    pub enum StreamEvent {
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
pub struct AgentNotice {
    pub agent: String,
}

/// A stream message named `event` with `data`.
pub fn message(event: StreamEvent, data: impl AsRef<str>) -> Result<SseEvent, Infallible> {
    Ok(SseEvent::default().event(event.as_str()).data(data))
}

/// Tells the app it missed events and should read again rather than silently skip them.
pub fn lagged() -> Result<SseEvent, Infallible> {
    message(StreamEvent::Lagged, "{}")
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
pub(crate) async fn all(
    State(k): State<Arc<Kernel>>,
) -> Sse<impl tokio_stream::Stream<Item = Result<SseEvent, Infallible>>> {
    let events = BroadcastStream::new(k.events.subscribe()).map(move |msg| match msg {
        Ok(e) => message(StreamEvent::Event, event_notice(&e).to_string()),
        Err(_) => lagged(),
    });
    let changes = BroadcastStream::new(k.changes.subscribe()).map(move |msg| match msg {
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
