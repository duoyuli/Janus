//! How a kind of holder serves its sessions' MCP servers (`SessionServers`): goal runs and the
//! Solos each serve theirs, at `/mcp/<owner>/…` (`janus`, `routed`), with the tools every holder's sessions
//! share beside their own: the project memory's, which a part above asks through a `Caller`, and the
//! artifacts' (`artifact_tool`). `tool_list` and `tool_instructions` put them in one order.

use crate::Holder;
use crate::Sessions;
use crate::artifact_tool::ArtifactTool;
use anyhow::Result;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::response::sse::{Event, KeepAlive, Sse};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::http::{ApiError, ApiResult, Body, reply};
use janus_model::record::Actor;
use janus_model::record::log::Ev;
use janus_model::session::SessionKey;
use janus_model::tools::{MemoryAccess, Tools};
use serde_json::Value;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::UnboundedReceiverStream;

/// A session's holder as a `janus` tool every kind of holder offers sees it (the project memory's),
/// whatever its kind: a part that names neither kind is handed one (`Calling`).
pub trait Caller: Sync {
    /// The holder's id, which names its log.
    fn id(&self) -> &str;
    /// The language its sessions are told things in.
    fn lang(&self) -> Lang;
    /// Where its sessions work.
    fn workdir(&self) -> &Path;
    /// What its member `id` is called (`id` itself when it has no such member).
    fn member_name(&self, id: &str) -> String;
    /// The member whose session `seat` is (`Holder::seat_member`).
    fn seat_member(&self, seat: &SessionKey) -> Option<String>;
    /// Who did what the session in `seat` did (`Holder::seat_actor`).
    fn seat_actor(&self, seat: &SessionKey) -> Actor;
    /// Write `e` to its log; its seq (0 when it could not be stored).
    fn emit(&self, e: Ev) -> i64;
}

/// Holder `h` as a `Caller`, writing through `sessions`.
pub struct Calling<'a, H: ?Sized> {
    pub sessions: &'a Sessions,
    pub holder: &'a H,
}

impl<H: Holder + Sync + ?Sized> Caller for Calling<'_, H> {
    fn id(&self) -> &str {
        &self.holder.hub().id
    }

    fn lang(&self) -> Lang {
        self.holder.hub().lang
    }

    fn workdir(&self) -> &Path {
        &self.holder.hub().workdir
    }

    fn member_name(&self, id: &str) -> String {
        self.holder.hub().member_name(id)
    }

    fn seat_member(&self, seat: &SessionKey) -> Option<String> {
        self.holder.seat_member(seat)
    }

    fn seat_actor(&self, seat: &SessionKey) -> Actor {
        self.holder.seat_actor(seat)
    }

    fn emit(&self, e: Ev) -> i64 {
        self.sessions.emit(self.holder, e)
    }
}

/// Every tool a session with `tools` has (`tools/list`): its holder's own (`own`), then the project
/// memory's it may use (`memory`), then the artifacts, described in `lang`.
pub fn tool_list(tools: Tools, own: Vec<Value>, memory: Vec<Value>, lang: Lang) -> Vec<Value> {
    let artifacts = ArtifactTool::ALL.iter().filter(|_| tools.artifacts).map(|t| t.definition(lang));
    own.into_iter().chain(memory).chain(artifacts).collect()
}

/// What `initialize` says of the server to a session with `tools`, whose holder's own tools say
/// `own`: its tools, one line each, saying only what each is for. Agents load MCP tools on demand
/// (Claude Code starts with their names and each server's instructions, Codex with each server's
/// namespace and these words), so this is how a session learns which tools it has; their usage
/// and limits are in their descriptions.
pub fn tool_instructions(tools: Tools, own: &[(&str, &str)], lang: Lang) -> String {
    let head = tr!(
        lang,
        "Janus 内置的协作工具。每个工具的详细用法和限制写在它自己的说明里，用到时再看：",
        "Janus's built-in collaboration tools. Each tool's own description has its full usage and limits; read it when you need the tool:"
    );
    let memory = tools.memory.map_or(&[][..], MemoryAccess::lines);
    let artifacts = if tools.artifacts { ArtifactTool::LINES } else { &[] };
    let lines: Vec<String> =
        own.iter().chain(memory).chain(artifacts).map(|(zh, en)| format!("- {}", lang.pick(zh, en))).collect();
    format!("{head}\n{}", lines.join("\n"))
}

/// A kind of holder that serves its live sessions' MCP servers: the `janus` tools and the
/// library's router, each let in by the token its URL carries.
pub trait SessionServers: Send + Sync + 'static {
    /// One MCP request to the `janus` server from the session in `seat` of record `id`.
    fn janus(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        req: Value,
    ) -> impl Future<Output = Result<Option<Value>>> + Send;

    /// One MCP request to the library's router from the session in `seat` of record `id`.
    fn routed(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        req: Value,
    ) -> impl Future<Output = Result<Option<Value>>> + Send;

    /// One MCP message to the server the session in `seat` of record `id` operates this computer through; for a
    /// request, what comes of it.
    fn computer_use(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        message: Value,
    ) -> Result<Option<UnboundedReceiver<Value>>>;
}

impl<T: SessionServers> SessionServers for Arc<T> {
    fn janus(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        req: Value,
    ) -> impl Future<Output = Result<Option<Value>>> + Send {
        (**self).janus(id, token, seat, req)
    }

    fn routed(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        req: Value,
    ) -> impl Future<Output = Result<Option<Value>>> + Send {
        (**self).routed(id, token, seat, req)
    }

    fn computer_use(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        message: Value,
    ) -> Result<Option<UnboundedReceiver<Value>>> {
        (**self).computer_use(id, token, seat, message)
    }
}

/// The answer to one MCP message: its response, or 202 for a notification. A request whose
/// session is not let in (another record, a wrong token) is refused with 403.
fn mcp_reply(answer: Result<Option<Value>>) -> ApiResult {
    match answer {
        Ok(Some(response)) => reply(response),
        Ok(None) => Ok(StatusCode::ACCEPTED.into_response()),
        Err(err) => Err(ApiError::forbidden(format!("{err:#}"))),
    }
}

/// Whose session a request to one of the sessions' MCP servers is from, as its path says
/// (`/mcp/<owner>/<id>/<token>/lead` or `…/subtask/<subtask>`, with `/tools` for the router and
/// `/computer-use` for operating this computer).
#[derive(serde::Deserialize)]
pub struct Seat {
    id: String,
    token: String,
    subtask: Option<String>,
}

impl Seat {
    fn key(&self) -> SessionKey {
        self.subtask.clone().map_or(SessionKey::Lead, SessionKey::Subtask)
    }
}

// The MCP servers (streamable HTTP, JSON responses) of the sessions of a kind of holder, served by
// `S`: the `janus` server and the library's router of a lead's and a subtask's session, at the
// URLs those sessions are given (`Sessions::mcp_url`). Each kind's routes name its own paths. The
// token keeps other records and other local processes out; the path says whose session it is.

/// A message to a session's `janus` server.
pub async fn janus<S: SessionServers>(
    State(a): State<Arc<S>>,
    UrlPath(at): UrlPath<Seat>,
    Body(b): Body<Value>,
) -> ApiResult {
    mcp_reply(a.janus(&at.id, &at.token, &at.key(), b).await)
}

/// A message to a session's router of the library's MCP servers.
pub async fn routed<S: SessionServers>(
    State(a): State<Arc<S>>,
    UrlPath(at): UrlPath<Seat>,
    Body(b): Body<Value>,
) -> ApiResult {
    mcp_reply(a.routed(&at.id, &at.token, &at.key(), b).await)
}

/// A message to the server a session operates this computer through. A request is answered with a stream: the call may
/// first ask the client whether an app may be used (`elicitation/create`), and that answer is a message of its own.
pub async fn computer_use<S: SessionServers>(
    State(a): State<Arc<S>>,
    UrlPath(at): UrlPath<Seat>,
    Body(b): Body<Value>,
) -> ApiResult {
    match a.computer_use(&at.id, &at.token, &at.key(), b) {
        Ok(Some(said)) => {
            let events = UnboundedReceiverStream::new(said)
                .map(|message| Ok::<_, std::convert::Infallible>(Event::default().data(message.to_string())));
            Ok(Sse::new(events).keep_alive(KeepAlive::default()).into_response())
        }
        Ok(None) => mcp_reply(Ok(None)),
        Err(err) => mcp_reply(Err(err)),
    }
}

/// No server-initiated stream: every response comes back on its POST.
pub async fn no_stream() -> StatusCode {
    StatusCode::METHOD_NOT_ALLOWED
}
