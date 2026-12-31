//! The MCP router's connection to one library server, whatever its transport: a command it starts
//! and talks to over stdio, a Streamable HTTP endpoint (`mcp::web`), or an endpoint of the older
//! SSE transport. It is spoken to as a modern or a legacy server (`Era`), which starting it settles
//! (`mcp::open`). Replies end in the same inbox: each reaches whoever waits on its id, a legacy
//! server's own requests (`roots/list`, `ping`) are answered here, and
//! `notifications/tools/list_changed` drops the tools it listed. A request the router stops waiting
//! for is cancelled on the server.

use super::era::{self, Era, MODERN, RpcError};
use super::open::Opening;
use super::rpc::*;
use super::web::{Events, Refused, Unlike, Web, cut_off, is_stream};
use crate::McpServer;
use anyhow::{Context, Result, anyhow, bail};
use janus_base::lang::Lang;
use janus_base::process::{Family, StartAsync};
use janus_base::tr;
use janus_base::zh;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::{mpsc, oneshot};

/// The session header of Streamable HTTP, before 2026-07-28.
const SESSION: &str = "mcp-session-id";
/// The header that names the protocol version agreed in `initialize`.
const VERSION: &str = "mcp-protocol-version";
/// At most this many pages of `tools/list` are read from one server.
const LIST_PAGES: usize = 100;
/// How long telling a server to stop a request may take; it is told and not waited on beyond that.
const CANCEL_WAIT: Duration = Duration::from_secs(5);
/// A modern server's tools are not asked again within this, however short it says they last: the
/// steps of one use (starting, listing, calling) ask once.
pub(super) const LIST_FRESH: Duration = Duration::from_secs(5);
/// How many times one call goes back to a server that needs something first.
const ROUNDS: usize = 8;

/// One server the router reaches, or a steward's connector (`steward::connectors`).
pub struct Backend {
    pub(super) link: Link,
    inbox: Arc<Inbox>,
    next: AtomicU64,
    pub last_used: StdMutex<Instant>,
    /// What the server said of itself, once it did.
    pub(super) said: StdMutex<Option<Said>>,
    /// The protocol version it is spoken to in, once starting it settled that.
    pub(super) version: OnceLock<&'static str>,
    /// The working directory, as `roots/list` is answered.
    root: String,
    pub(super) lang: Lang,
}

/// What a server says of itself, opening (`initialize`) or asked (`server/discover`): its title
/// (`serverInfo.title`) and one line of what it is for, its `serverInfo.description` or else its
/// `instructions`' first line. The rest of its instructions is not kept: the router's own
/// instructions name every server in a budget, and how each tool is used is in its own description.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub says: String,
}

/// How much of a server's title and of what it says it is for is kept.
const SAID_TITLE: usize = 80;
const SAID_SAYS: usize = 300;

impl Said {
    /// What the answer to `initialize` says of its server.
    pub(super) fn of(init: &Value) -> Said {
        Said::read(&init["serverInfo"], &init["instructions"])
    }

    /// What the answer to `server/discover` says of its server.
    pub(super) fn of_modern(discovered: &Value) -> Said {
        Said::read(&discovered["_meta"]["io.modelcontextprotocol/serverInfo"], &discovered["instructions"])
    }

    fn read(info: &Value, instructions: &Value) -> Said {
        let described = info["description"].as_str().unwrap_or_default().trim();
        let says = if described.is_empty() {
            instructions.as_str().unwrap_or_default().lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("")
        } else {
            described
        };
        Said {
            title: janus_base::text::one_line(info["title"].as_str().unwrap_or_default(), SAID_TITLE),
            says: janus_base::text::one_line(says, SAID_SAYS),
        }
    }
}

/// How messages reach the server.
pub(super) enum Link {
    /// A command the router started, with what it spawned (`npx` runs the
    /// real server as a child), which ends with it. Messages are lines on stdin.
    Stdio {
        stdin: tokio::sync::Mutex<ChildStdin>,
        family: Family,
        /// Killed with the backend (`kill_on_drop`) if being asked to end did not end it.
        _child: Child,
    },
    /// Streamable HTTP: each message is a POST, answered with JSON or with an event stream. Only a
    /// legacy server gives a session.
    Http { web: Web, session: StdMutex<Option<String>> },
    /// The older SSE transport: replies come on the event stream the router keeps open; messages go
    /// by POST to the endpoint the stream named, on the server's own origin.
    Sse { web: Web, endpoint: reqwest::Url, stream: tokio::task::AbortHandle },
}

/// A started server's life: running; ended on its own (its process exited, its stream closed, its
/// HTTP session expired), so the next use starts it again; or stopped by Janus, after which nothing
/// uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Life {
    Running,
    Exited,
    Stopped,
}

/// The tools a server listed.
#[derive(Clone)]
struct Listed {
    tools: Vec<Value>,
    at: Instant,
    /// How long a modern server says they last (`ttlMs`); a legacy one says when they change.
    lasts: Option<Duration>,
}

/// Where every transport delivers what the server says.
struct Inbox {
    pending: StdMutex<HashMap<u64, oneshot::Sender<Value>>>,
    /// The tools this server listed; cleared when it says they changed.
    tools: StdMutex<Option<Listed>>,
    life: StdMutex<Life>,
    /// The server's own requests, answered by the backend.
    requests: mpsc::UnboundedSender<Value>,
}

impl Inbox {
    fn receive(&self, msg: Value) {
        if msg.get("method").is_some() {
            if msg.get("id").is_some() {
                let _ = self.requests.send(msg);
            } else if msg["method"] == "notifications/tools/list_changed" {
                *self.tools.lock().unwrap() = None;
            }
            return;
        }
        if let Some(id) = msg["id"].as_u64()
            && let Some(tx) = self.pending.lock().unwrap().remove(&id)
        {
            let _ = tx.send(msg);
        }
    }

    /// The server is gone: whoever still waits gets an error instead of hanging.
    fn ended(&self) {
        {
            let mut life = self.life.lock().unwrap();
            if *life == Life::Running {
                *life = Life::Exited;
            }
        }
        self.pending.lock().unwrap().clear();
    }
}

/// The server ended before it answered.
#[derive(Debug)]
pub(super) struct Gone(Lang);

impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.pick("服务器已经退出", "The server has exited"))
    }
}

impl std::error::Error for Gone {}

/// The server did not answer in time.
#[derive(Debug)]
pub(super) struct Silent {
    pub waited: Duration,
    pub lang: Lang,
}

impl std::fmt::Display for Silent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self.waited.as_secs_f64().ceil();
        f.write_str(&tr!(self.lang, "{s} 秒内没有回应", "No answer in {s} seconds"))
    }
}

impl std::error::Error for Silent {}

/// A request the server turned away before it did anything, as one that no longer speaks MCP the way
/// it was asked (an HTTP server upgraded or put back while Janus used it): the backend has ended,
/// and once the server is started again and spoken to otherwise, the request may be made again.
#[derive(Debug)]
pub struct TurnedAway(anyhow::Error);

impl std::fmt::Display for TurnedAway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#}", self.0)
    }
}

impl std::error::Error for TurnedAway {}

impl Drop for Backend {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Backend {
    /// Start `o`'s command or reach its URL, nothing said to it yet but opening an SSE stream. A
    /// command runs in `cwd`, in a sandbox of its own (`sandbox_vars(sandbox)`), never in Janus's
    /// environment: it sees the sandbox variables and the values saved on it, which can't override
    /// them; its stderr goes to the file `log` opens. A URL gets the headers saved on it, from this
    /// process. `roots/list` from the server is answered with `cwd`.
    pub(super) async fn launch(o: &Opening<'_>) -> Result<Arc<Backend>> {
        let lang = o.lang;
        let (requests_tx, mut requests) = mpsc::unbounded_channel::<Value>();
        let inbox = Arc::new(Inbox {
            pending: StdMutex::default(),
            tools: StdMutex::default(),
            life: StdMutex::new(Life::Running),
            requests: requests_tx,
        });
        let set = o.server.set_values(o.values);
        let link = match o.server {
            McpServer::Stdio { command, args, .. } => {
                let err = (o.log)()?;
                let own = set.into_iter().filter(|(k, _)| !janus_agents::sandbox::is_sandbox_var(k));
                let mut cmd = tokio::process::Command::new(janus_base::sys::found(command));
                let (mut child, family) = cmd
                    .args(args)
                    .env_clear()
                    .envs(janus_agents::sandbox::sandbox_vars(o.sandbox)?)
                    .envs(own)
                    .current_dir(o.cwd)
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::from(err))
                    .kill_on_drop(true)
                    .start_family()
                    .with_context(|| tr!(lang, "启动 {command} 失败", "Could not start {command}"))?;
                let stdin = child.stdin.take().context("no stdin")?;
                let stdout = child.stdout.take().context("no stdout")?;
                let reading = inbox.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stdout).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if let Ok(msg) = serde_json::from_str::<Value>(&line) {
                            reading.receive(msg);
                        }
                    }
                    reading.ended();
                });
                Link::Stdio { stdin: tokio::sync::Mutex::new(stdin), family, _child: child }
            }
            McpServer::Http { url, .. } => Link::Http { web: Web::new(url, set, lang)?, session: StdMutex::default() },
            McpServer::Sse { url, .. } => {
                let web = Web::new(url, set, lang)?;
                let (endpoint, stream) = open_sse(&web, inbox.clone(), o.wait, lang).await?;
                Link::Sse { web, endpoint, stream }
            }
        };
        let backend = Arc::new(Backend {
            link,
            inbox,
            next: AtomicU64::new(1),
            last_used: StdMutex::new(Instant::now()),
            said: StdMutex::default(),
            version: OnceLock::new(),
            root: janus_base::paths::file_url(o.cwd),
            lang,
        });
        let answering = Arc::downgrade(&backend);
        tokio::spawn(async move {
            while let Some(req) = requests.recv().await {
                let Some(b) = answering.upgrade() else { break };
                let id = req["id"].clone();
                let reply = match req["method"].as_str() {
                    Some("roots/list") => rpc_result(id, era::roots(&b.root)),
                    Some("ping") => rpc_result(id, json!({})),
                    _ => rpc_error(
                        id,
                        METHOD_NOT_FOUND,
                        lang.pick("Janus 不支持这个请求", "Janus does not support this request"),
                    ),
                };
                let _ = b.send(&reply).await;
            }
        });
        Ok(backend)
    }

    /// How it speaks MCP, for keeping (`Card::era`, a connector's); none for the SSE transport,
    /// which has one way only.
    pub fn era(&self) -> Option<Era> {
        match &self.link {
            Link::Sse { .. } => None,
            Link::Stdio { .. } | Link::Http { .. } => Some(if self.modern() { Era::Modern } else { Era::Legacy }),
        }
    }

    pub(super) fn modern(&self) -> bool {
        self.version.get() == Some(&MODERN)
    }

    /// What the server said of itself while starting; none when it was started as a modern server
    /// known to be one, which says it only when asked (`introduction`).
    pub fn said(&self) -> Option<Said> {
        self.said.lock().unwrap().clone()
    }

    /// What the server says of itself, asked now if it did not yet. One that cannot say has said
    /// nothing: its tools are what counts.
    pub async fn introduction(&self, wait: Duration) -> Said {
        if let Some(said) = self.said() {
            return said;
        }
        let asked = self.request("server/discover", json!({}), wait).await;
        let said = asked.map(|r| Said::of_modern(&r)).unwrap_or_default();
        *self.said.lock().unwrap() = Some(said.clone());
        said
    }

    /// Its tools: the list it gave, while that holds, or asked now, all within `wait`.
    pub async fn tools(&self, wait: Duration) -> Result<Vec<Value>> {
        let kept = self.inbox.tools.lock().unwrap().clone();
        match kept {
            Some(l) if l.lasts.is_none_or(|lasts| l.at.elapsed() < lasts.max(LIST_FRESH)) => Ok(l.tools),
            _ => self.list(wait, false).await.map_err(|e| self.failed(e)),
        }
    }

    /// Its tools for a use that misses one: a modern server does not say when they changed, so what
    /// it listed is asked again even while it should hold.
    pub async fn tools_anew(&self, wait: Duration) -> Result<Vec<Value>> {
        if let Some(l) = self.inbox.tools.lock().unwrap().as_mut()
            && l.lasts.is_some()
        {
            l.lasts = Some(Duration::ZERO);
        }
        self.tools(wait).await
    }

    /// Ask its tools, every page (`nextCursor`), within `wait`. `sure`: only an answer that says what
    /// kind of result it is will do, as every modern one must, to tell it from a legacy server that
    /// lists its tools unopened.
    pub(super) async fn list(&self, wait: Duration, sure: bool) -> Result<Vec<Value>> {
        let until = tokio::time::Instant::now() + wait;
        let modern = self.modern();
        let mut tools = vec![];
        let mut lasts: Option<u64> = None;
        let mut cursor: Option<String> = None;
        for _ in 0..LIST_PAGES {
            let params = cursor.as_ref().map_or_else(|| json!({}), |c| json!({ "cursor": c }));
            let left = until.saturating_duration_since(tokio::time::Instant::now());
            let page = self.request("tools/list", params, left).await?;
            if modern && !page["tools"].is_array() || sure && page["resultType"] != "complete" {
                return Err(self.unlike().into());
            }
            tools.extend(page["tools"].as_array().cloned().unwrap_or_default());
            let ttl = page["ttlMs"].as_u64().unwrap_or(0);
            lasts = Some(lasts.map_or(ttl, |l| l.min(ttl)));
            match page["nextCursor"].as_str() {
                // A server handing back the cursor it was given would never end.
                Some(next) if cursor.as_deref() != Some(next) => cursor = Some(next.to_string()),
                _ => break,
            }
        }
        if modern && matches!(self.link, Link::Http { .. }) {
            tools.retain(|t| match era::marked(&t["inputSchema"]) {
                Ok(_) => true,
                Err(why) => {
                    let name = t["name"].as_str().unwrap_or_default();
                    janus_base::config::log(zh!("MCP 工具 {name} 的定义不符合规范，不列出：{why}"));
                    false
                }
            });
        }
        let lasts = modern.then(|| Duration::from_millis(lasts.unwrap_or(0)));
        *self.inbox.tools.lock().unwrap() = Some(Listed { tools: tools.clone(), at: Instant::now(), lasts });
        Ok(tools)
    }

    pub fn usable(&self) -> bool {
        *self.inbox.life.lock().unwrap() == Life::Running
    }

    pub fn idle_for(&self) -> Duration {
        self.last_used.lock().unwrap().elapsed()
    }

    /// Let it go; a call still waiting on it gets an error. A command is ended with
    /// all it started (`Family::stop`), even when the server itself already exited, since what it
    /// spawned may not have. A Streamable HTTP session is ended on the
    /// server; an SSE stream is closed.
    pub fn stop(&self) {
        if std::mem::replace(&mut *self.inbox.life.lock().unwrap(), Life::Stopped) == Life::Stopped {
            return;
        }
        self.inbox.pending.lock().unwrap().clear();
        match &self.link {
            Link::Stdio { family, .. } => family.stop(),
            Link::Http { web, session, .. } => {
                if let Some(id) = session.lock().unwrap().take() {
                    web.end_session(header(SESSION, &id));
                }
            }
            Link::Sse { stream, .. } => stream.abort(),
        }
    }

    pub(super) async fn send(&self, msg: &Value) -> Result<()> {
        match &self.link {
            Link::Stdio { stdin, .. } => {
                let mut line = serde_json::to_vec(msg)?;
                line.push(b'\n');
                let mut stdin = stdin.lock().await;
                stdin.write_all(&line).await?;
                stdin.flush().await?;
                Ok(())
            }
            Link::Http { web, session } => self.post_http(web, session, msg).await,
            Link::Sse { web, endpoint, .. } => web.post(endpoint, HeaderMap::new(), msg).await.map(|_| ()),
        }
    }

    /// One message to a legacy server over Streamable HTTP. The reply comes back as JSON (one
    /// message or a batch) or as an event stream read in the background; either way into the inbox.
    /// The session the server gives in `initialize` goes on every later message; a session it no
    /// longer knows (404) ends this backend, so the next use initializes again.
    async fn post_http(&self, web: &Web, session: &StdMutex<Option<String>>, msg: &Value) -> Result<()> {
        let held = session.lock().unwrap().clone();
        let mut own = held.as_deref().map(|id| header(SESSION, id)).unwrap_or_default();
        if let Some(v) = self.version.get() {
            own.extend(header(VERSION, v));
        }
        let resp = match web.post(&web.url, own, msg).await {
            Err(e) if held.is_some() && e.downcast_ref::<Refused>().is_some_and(|r| r.status == 404) => {
                self.inbox.ended();
                return Err(TurnedAway(anyhow!(tr!(
                    self.lang,
                    "服务器结束了这个会话，下次调用时重新连接",
                    "The server ended this session; the next call connects again"
                )))
                .into());
            }
            other => other?,
        };
        if let Some(id) = resp.headers().get(SESSION).and_then(|v| v.to_str().ok()) {
            *session.lock().unwrap() = Some(id.to_string());
        }
        if is_stream(&resp) {
            let inbox = self.inbox.clone();
            // A reply to a request of the server's has an id too, one of the server's own.
            let asked = msg.get("method").and_then(|_| msg["id"].as_u64());
            tokio::spawn(async move {
                let mut events = Events::new(resp);
                while let Ok(Some(e)) = events.next().await {
                    if let Ok(msg) = serde_json::from_str::<Value>(&e.data) {
                        inbox.receive(msg);
                    }
                }
                // The answer comes on this stream or not at all: whoever still waits for it is told
                // (`unanswered`).
                if let Some(id) = asked {
                    inbox.pending.lock().unwrap().remove(&id);
                }
            });
            return Ok(());
        }
        let body = web.body(resp).await?;
        if !body.is_empty() {
            let all = serde_json::from_slice::<Value>(&body)
                .map_err(|_| Unlike(tr!(self.lang, "服务器的回应不是 JSON", "The server’s answer is not JSON")))?;
            match all {
                Value::Array(all) => all.into_iter().for_each(|m| self.inbox.receive(m)),
                one => self.inbox.receive(one),
            }
        }
        Ok(())
    }

    /// Send a request and wait for its reply elsewhere: the reply comes on what this returns, which
    /// closes without one when the server ends.
    pub(super) async fn begin(&self, method: &str, params: Value) -> Result<oneshot::Receiver<Value>> {
        let (id, rx) = self.expect_reply();
        let sent = self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })).await;
        if sent.is_err() {
            self.inbox.pending.lock().unwrap().remove(&id);
        }
        sent.map(|()| rx)
    }

    fn expect_reply(&self) -> (u64, oneshot::Receiver<Value>) {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.inbox.pending.lock().unwrap().insert(id, tx);
        *self.last_used.lock().unwrap() = Instant::now();
        (id, rx)
    }

    /// One request; its result, or the server's error as an error. `wait` covers sending it too:
    /// over HTTP the reply may come with the response.
    pub(super) async fn request(&self, method: &str, params: Value, wait: Duration) -> Result<Value> {
        self.request_until(method, params, wait, std::future::pending()).await
    }

    /// A request the caller may give up on early (`cancel`). Whenever the wait ends without a
    /// reply, out of time or cancelled, the server is told, so it can stop the work instead of
    /// finishing it for no one: by `notifications/cancelled`, or a modern server over HTTP by
    /// closing the response. `initialize` is never cancelled, as MCP requires.
    async fn request_until(
        &self,
        method: &str,
        params: Value,
        wait: Duration,
        cancel: impl Future<Output = ()>,
    ) -> Result<Value> {
        let (id, rx) = self.expect_reply();
        let params = if self.modern() { era::with_meta(params) } else { params };
        let msg = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        let on_its_own = match &self.link {
            Link::Http { web, .. } if self.modern() => Some(web),
            _ => None,
        };
        let asked = tokio::time::timeout(wait, async {
            let Some(web) = on_its_own else {
                self.send(&msg).await?;
                return rx.await.map_err(|_| self.unanswered());
            };
            let headers = era::request_headers(method, &msg["params"], self.listed(&msg["params"]["name"]).as_ref());
            tokio::select! {
                reply = web.ask(headers, &msg) => reply,
                // Nothing answers here: it ends when the backend is stopped.
                ended = rx => ended.map_err(|_| self.unanswered()),
            }
        });
        // A cancel that came before the request was sent wins: the request is not sent at all.
        let (reason, err) = tokio::select! {
            biased;
            () = cancel => (
                "cancelled by the client",
                anyhow!(self.lang.pick("调用已取消", "The call was cancelled")),
            ),
            asked = asked => match asked {
                Ok(answer) => {
                    self.inbox.pending.lock().unwrap().remove(&id);
                    return self.result(answer?);
                }
                Err(_) => ("timed out", Silent { waited: wait, lang: self.lang }.into()),
            },
        };
        self.inbox.pending.lock().unwrap().remove(&id);
        if method != "initialize" && on_its_own.is_none() && self.usable() {
            let cancelled = json!({
                "jsonrpc": "2.0",
                "method": "notifications/cancelled",
                "params": { "requestId": id, "reason": reason }
            });
            let _ = tokio::time::timeout(CANCEL_WAIT, self.send(&cancelled)).await;
        }
        Err(err)
    }

    /// Why a request that was sent will get no reply. A stream its reply was to come on may have
    /// dropped: over Streamable HTTP that ends this request alone, over SSE the backend.
    fn unanswered(&self) -> anyhow::Error {
        let life = *self.inbox.life.lock().unwrap();
        match (&self.link, life) {
            (Link::Http { .. }, Life::Running) | (Link::Sse { .. }, Life::Running | Life::Exited) => {
                anyhow!(cut_off(self.lang))
            }
            _ => Gone(self.lang).into(),
        }
    }

    /// Tool `name` as the server listed it last.
    fn listed(&self, name: &Value) -> Option<Value> {
        let kept = self.inbox.tools.lock().unwrap();
        kept.as_ref()?.tools.iter().find(|t| t["name"] == *name).cloned()
    }

    /// Run tool `name` with `args`, until it answers, `wait` passes or `cancel` is done. A modern
    /// server that needs something first is given it if Janus has it (`era::answered`); one that
    /// turns the call away over its headers is asked for its tools and called once more, since
    /// nothing ran. Nothing else is ever sent twice from here (`TurnedAway`).
    pub async fn call_tool(
        &self,
        name: &str,
        args: Value,
        wait: Duration,
        cancel: impl Future<Output = ()>,
    ) -> Result<Value> {
        let until = tokio::time::Instant::now() + wait;
        let first = json!({ "name": name, "arguments": args });
        let mut params = first.clone();
        let mut relisted = false;
        tokio::pin!(cancel);
        for _ in 0..ROUNDS {
            let left = until.saturating_duration_since(tokio::time::Instant::now());
            let result = match self.request_until("tools/call", params.clone(), left, &mut cancel).await {
                Ok(result) => result,
                Err(e) if self.modern() && !relisted && code(&e) == Some(era::HEADER_MISMATCH) => {
                    relisted = true;
                    self.list(until.saturating_duration_since(tokio::time::Instant::now()), false).await?;
                    continue;
                }
                Err(e) => return Err(self.failed(e)),
            };
            match result["resultType"].as_str() {
                Some("input_required") if self.modern() => {
                    params = era::answered(&first, &result, &self.root, self.lang)?;
                }
                Some(kind) if self.modern() && kind != "complete" => return Err(self.unlike().into()),
                _ => return Ok(result),
            }
        }
        bail!(tr!(
            self.lang,
            "工具没有完成：服务器一直说还需要信息",
            "The tool did not finish: the server keeps asking for more"
        ))
    }

    /// The error a request ended with once it was started, as the caller is given it: one that says the server no longer
    /// speaks MCP this way ends the backend, so the next use finds out how it does.
    fn failed(&self, e: anyhow::Error) -> anyhow::Error {
        let Link::Http { .. } = &self.link else { return self.in_words(e) };
        let away = match e.downcast_ref::<Refused>() {
            Some(r) if !matches!(r.status, 400 | 404 | 405) => false,
            Some(r) if self.modern() => r.error.as_ref().is_none_or(era::may_turn_modern_away),
            Some(r) => r.error.as_ref().is_some_and(era::turns_legacy_away),
            None => false,
        };
        if !away {
            return self.in_words(e);
        }
        self.inbox.ended();
        TurnedAway(e).into()
    }

    fn in_words(&self, e: anyhow::Error) -> anyhow::Error {
        match rpc_error_of(&e) {
            Some(rpc) if rpc.code == era::MISSING_CAPABILITY => era::plainly(rpc.clone(), self.lang).into(),
            _ => e,
        }
    }

    /// A reply's result, or its error as an error.
    pub(super) fn result(&self, reply: Value) -> Result<Value> {
        match RpcError::of(&reply, self.lang) {
            Some(e) => Err(e.into()),
            None => Ok(reply["result"].clone()),
        }
    }

    pub(super) fn unlike(&self) -> Unlike {
        Unlike(tr!(self.lang, "看不懂服务器的回应", "The server’s answer makes no sense to Janus"))
    }
}

/// The MCP error `e` is, or the HTTP refusal it is carries.
pub(super) fn rpc_error_of(e: &anyhow::Error) -> Option<&RpcError> {
    e.downcast_ref::<RpcError>().or_else(|| e.downcast_ref::<Refused>()?.error.as_ref())
}

fn code(e: &anyhow::Error) -> Option<i64> {
    rpc_error_of(e).map(|e| e.code)
}

/// One header; none when `value` cannot be one.
fn header(name: &'static str, value: &str) -> HeaderMap {
    HeaderValue::from_str(value).map(|v| HeaderMap::from_iter([(HeaderName::from_static(name), v)])).unwrap_or_default()
}

/// Open the SSE transport's stream and wait for the endpoint it names for messages. The endpoint
/// must be on the server's own origin: the saved headers go with every message. Later events go to
/// the inbox; the stream closing ends the backend.
async fn open_sse(
    web: &Web,
    inbox: Arc<Inbox>,
    wait: Duration,
    lang: Lang,
) -> Result<(reqwest::Url, tokio::task::AbortHandle)> {
    let resp = web.listen().await?;
    let (tx, rx) = oneshot::channel();
    let base = web.url.clone();
    let reading = tokio::spawn(async move {
        let mut named = Some(tx);
        let mut events = Events::new(resp);
        while let Ok(Some(e)) = events.next().await {
            if e.event == "endpoint" {
                if let Some(tx) = named.take() {
                    let _ = tx.send(base.join(e.data.trim()));
                }
            } else if let Ok(msg) = serde_json::from_str::<Value>(&e.data) {
                inbox.receive(msg);
            }
        }
        inbox.ended();
    });
    let stream = reading.abort_handle();
    let named = tokio::time::timeout(wait, rx).await;
    let endpoint = match named {
        Ok(Ok(Ok(url))) if url.origin() == web.url.origin() => url,
        Ok(Ok(Ok(url))) => {
            stream.abort();
            bail!(tr!(
                lang,
                "SSE 服务器给的消息地址不在它自己的域名下：{url}",
                "The SSE server names an address for messages that is not on its own host: {url}"
            ))
        }
        Ok(Ok(Err(err))) => {
            stream.abort();
            bail!(tr!(
                lang,
                "SSE 服务器给的消息地址不对：{err}",
                "The SSE server names no proper address for messages: {err}"
            ))
        }
        Ok(Err(_)) => bail!(tr!(
            lang,
            "SSE 服务器没有给出消息地址就关闭了连接",
            "The SSE server closed the connection without an address for messages"
        )),
        Err(_) => {
            stream.abort();
            bail!(tr!(
                lang,
                "SSE 服务器 {} 秒内没有给出消息地址",
                "The SSE server gave no address for messages in {} seconds",
                wait.as_secs()
            ))
        }
    };
    Ok((endpoint, stream))
}
