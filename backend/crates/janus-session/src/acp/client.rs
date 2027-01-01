//! ACP client built on the official `agent-client-protocol` SDK: JSON-RPC 2.0 over the agent's
//! stdio, one JSON object per line. Janus is the ACP client; the agents' ACP runtimes (a
//! package such as `pi-acp`, or the agent's own program) are the agents.
//!
//! The SDK owns framing, request ids, response routing and cancellation. Janus still starts the
//! subprocess itself, because an agent must see only `AgentSpec.env` (nothing inherited), run in
//! the Run's project and write stderr to its own log file.

use crate::acp::rewind::Prompts;
use agent_client_protocol::{
    Agent, ByteStreams, Client, Error as AcpError, RawJsonRpcId, Responder, UntypedMessage, V1,
    is_connection_terminated, is_incoming_transport_closed,
};
use anyhow::{Context, Result, anyhow, bail};
use janus_agents::kinds::background::Background;
use janus_agents::kinds::refusal::Refusal;
use janus_agents::quota::account::QuotaReporter;
use janus_base::process::{Family, StartAsync};
use janus_base::zh;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex as StdMutex};
use std::task;
use tokio::io::{AsyncRead, ReadBuf};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, mpsc, oneshot, watch};
use tokio_util::compat::{TokioAsyncReadCompatExt, TokioAsyncWriteCompatExt};

const ACP_REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30 * 60);
/// How long an agent may take to say how its account's quota stands. Nothing waits for it.
const QUOTA_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// ACP's error of a turn refused because the account's quota is used up.
const QUOTA_EXCEEDED: i32 = -32003;

/// The wire id of an incoming ACP request, as the SDK saw it.
pub(crate) type RequestId = RawJsonRpcId;

#[derive(Clone, Debug)]
pub struct AgentSpec {
    pub id: String,
    /// Decides runtime-specific session settings.
    pub kind: janus_agents::kinds::AgentKind,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
    /// The complete environment. Nothing is inherited from Janus's own process: an agent sees
    /// only these variables, so the user's shell setup, credentials and agent settings cannot leak in.
    pub env: Vec<(String, String)>,
    /// The runtime version the session runs from and its agent's copy of the program that operates
    /// this computer, kept as they are while the session lives.
    pub pins: Vec<Arc<janus_agents::runtimes::VersionPin>>,
    /// Takes what it reports of its account's quota; none for a kind whose runtime does not.
    pub quota: Option<Arc<QuotaReporter>>,
    /// The session may leave commands running in the background (`background::allow`).
    pub background: bool,
}

pub enum Incoming {
    Notification { method: String, params: Value },
    Request { id: RequestId, method: String, params: Value },
    Closed,
}

/// Responses are sent by the orchestrator later, so the SDK's responder is parked here until then.
type Pending = Arc<StdMutex<HashMap<RequestId, Responder<Value, V1>>>>;
type Connection = agent_client_protocol::v1::ConnectionTo<Agent>;

/// The agent's output, which lets go of `open` as it ends.
struct UntilEnd<R> {
    inner: R,
    open: Option<watch::Sender<()>>,
}

impl<R: AsyncRead + Unpin> AsyncRead for UntilEnd<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut task::Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> task::Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        let read = Pin::new(&mut self.inner).poll_read(cx, buf);
        if matches!(&read, task::Poll::Ready(r) if r.is_err() || buf.filled().len() == before && buf.remaining() > 0) {
            self.open = None;
        }
        read
    }
}

pub struct AcpConn {
    cx: Connection,
    child: Mutex<Child>,
    /// The runtime with the agent it started.
    family: Family,
    pending: Pending,
    task: StdMutex<Option<tokio::task::JoinHandle<()>>>,
    /// Its sender goes when the agent's output ends (`UntilEnd`, `closed`).
    open: watch::Receiver<()>,
    pub agent_info: Value,
    pub capabilities: Value,
    /// The agent accepts `_session/steering` mid-turn (top-level `_meta.steering`).
    pub steering: bool,
    /// Where its session can be taken back to (`acp::rewind`).
    pub(crate) prompts: Arc<Prompts>,
    /// The kind of agent it is, for what its driver says of its sessions.
    pub kind: janus_agents::kinds::AgentKind,
    /// How it tells of what it runs in the background, for a session that may and an agent that does.
    pub(crate) background: Option<&'static Background>,
    /// Takes what it reports of its account's quota, when it declared that it does.
    quota: Option<Arc<QuotaReporter>>,
    /// Keeps what this session was started from (`AgentSpec::pins`).
    _pins: Vec<Arc<janus_agents::runtimes::VersionPin>>,
    /// The place this process takes among the open agent processes (`seats`), given back when it is
    /// killed or dropped.
    seat: StdMutex<Option<janus_model::seats::Seat>>,
    /// The server it operates this computer through, from its first message on; it ends with the session.
    computer_use: StdMutex<Option<janus_agents::computer_use::relay::Served>>,
    /// Where its messages go, for one taken out that was not the startup banner. Weak: the
    /// orchestrator learns the session ended when every sender is gone (`kill` aborts the reader).
    incoming: mpsc::WeakUnboundedSender<Incoming>,
}

impl AcpConn {
    /// Start the runtime in `cwd`; its stderr goes to the file `stderr_log` opens (`open_log`, or
    /// one that first checks the run still has folders to write in).
    pub async fn spawn(
        spec: &AgentSpec,
        cwd: &Path,
        stderr_log: impl FnOnce() -> Result<std::fs::File>,
    ) -> Result<(Arc<AcpConn>, mpsc::UnboundedReceiver<Incoming>)> {
        let log = stderr_log()?;
        let mut cmd = Command::new(&spec.program);
        let (mut child, family) = cmd
            .env_clear()
            .args(&spec.args)
            .envs(spec.env.iter().cloned())
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(log))
            .kill_on_drop(true)
            .start_family()
            .with_context(|| zh!("启动 {} 失败", spec.name))?;
        let stdin = child.stdin.take().context("no stdin")?;
        let stdout = child.stdout.take().context("no stdout")?;

        let pending: Pending = Arc::default();
        let (tx, rx) = mpsc::unbounded_channel();
        let (ready_tx, ready_rx) = oneshot::channel();
        let (open_tx, open) = watch::channel(());
        let stdout = UntilEnd { inner: stdout, open: Some(open_tx) };
        let transport = ByteStreams::new(stdin.compat_write(), stdout.compat());
        let incoming = tx.downgrade();
        let request_tx = tx.clone();
        let notification_tx = tx.clone();
        let handler_pending = pending.clone();
        let quota = spec.quota.clone();
        let air = air(spec);
        let prompts: Arc<Prompts> = Arc::default();
        let heard = prompts.clone();
        let task = tokio::spawn(async move {
            let result = Client
                .v1()
                .name("janus")
                .on_receive_notification(
                    async move |msg: UntypedMessage, _cx| {
                        // Of the account, not of a session: whoever reads the session has no use for it.
                        if msg.method == "quota/status_update" {
                            if let Some(quota) = &quota {
                                quota.said(&msg.params);
                            }
                            return Ok(());
                        }
                        if msg.method == "session/update" {
                            heard.heard(&msg.params);
                        }
                        let _ = notification_tx.send(Incoming::Notification { method: msg.method, params: msg.params });
                        Ok::<(), AcpError>(())
                    },
                    agent_client_protocol::on_receive_notification!(),
                )
                .on_receive_request(
                    async move |msg: UntypedMessage, responder: Responder<Value, V1>, _cx| {
                        // The person may answer much later, so hand the responder to the
                        // orchestrator instead of answering inside the dispatch loop.
                        let id = responder.raw_id().clone();
                        handler_pending.lock().unwrap().insert(id.clone(), responder);
                        if request_tx
                            .send(Incoming::Request { id: id.clone(), method: msg.method, params: msg.params })
                            .is_err()
                        {
                            handler_pending.lock().unwrap().remove(&id);
                        }
                        Ok::<(), AcpError>(())
                    },
                    agent_client_protocol::on_receive_request!(),
                )
                .connect_with(transport, async move |cx| {
                    let init = cx
                        .send_request(UntypedMessage::new(
                            "initialize",
                            json!({
                                "protocolVersion": 1,
                                // Forms and links an agent asks the person to fill in or open (AskUserQuestion, MCP input,
                                // plan feedback) are rendered in the inbox next to permission requests.
                                "clientCapabilities": {
                                    "fs": { "readTextFile": false, "writeTextFile": false },
                                    "terminal": false,
                                    "elicitation": { "form": {}, "url": {} },
                                    "session": {
                                        // Notices (a server unavailable, a fallback) are shown as a
                                        // line in the session, never passed back to the agent.
                                        "notices": {},
                                        // What each model call used, as it ends (`tokens`).
                                        "tokenUsage": {},
                                        // It makes room in its context, and how that went (`compaction`).
                                        "compaction": {},
                                        // A cursor for each prompt: where its session can be taken back to.
                                        "cursors": {}
                                    },
                                    // An agent it hands work to has a session of its own (`subagents`).
                                    "subagents": {},
                                    // AIR clients get the goal extension and the AIR tool-call report. A
                                    // command's output comes in `_meta.terminal_output_delta` pieces: an AIR
                                    // client that does not take them gets no output from Codex at all.
                                    "_meta": {
                                        "jetbrains": { "air": air },
                                        "opencode/child-session-updates": true,
                                        "terminal_output_delta": true,
                                    },
                                },
                                "clientInfo": { "name": "janus", "version": janus_base::config::version() }
                            }),
                        )?)
                        .block_task()
                        .await;
                    match init {
                        Ok(response) => {
                            let _ = ready_tx.send(Ok((cx, response)));
                            // The connection lives until the orchestrator kills the session.
                            std::future::pending::<()>().await;
                            Ok(())
                        }
                        Err(err) => {
                            let _ = ready_tx.send(Err(err.to_string()));
                            Err(err)
                        }
                    }
                })
                .await;
            // Every way the session ends reaches the orchestrator as Incoming::Closed; a request
            // still waiting on the connection fails with the SDK's transport error.
            drop(result);
            let _ = tx.send(Incoming::Closed);
        });

        let (cx, init) = match tokio::time::timeout(ACP_REQUEST_TIMEOUT, ready_rx).await {
            Ok(Ok(Ok(ready))) => ready,
            Ok(Ok(Err(message))) => {
                task.abort();
                bail!(zh!("{} 的 ACP initialize 失败：{message}", spec.name));
            }
            Ok(Err(_)) => {
                task.abort();
                bail!(zh!("{} 的 ACP initialize 失败：连接已结束", spec.name));
            }
            Err(_) => {
                task.abort();
                bail!(zh!(
                    "{} 的 ACP initialize 失败：超过 {} 分钟没有响应",
                    spec.name,
                    ACP_REQUEST_TIMEOUT.as_secs() / 60
                ));
            }
        };
        prompts.declared(&init);
        let conn = AcpConn {
            family,
            cx,
            child: Mutex::new(child),
            pending,
            task: StdMutex::new(Some(task)),
            open,
            agent_info: init["agentInfo"].clone(),
            quota: spec.quota.clone().filter(|q| q.declares(&init["agentCapabilities"])),
            capabilities: init["agentCapabilities"].clone(),
            steering: init["_meta"]["steering"]["supported"] == true,
            prompts,
            kind: spec.kind,
            background: spec.kind.profile().background.as_ref().filter(|b| spec.background && (b.tells)(&init)),
            _pins: spec.pins.clone(),
            seat: StdMutex::new(None),
            computer_use: StdMutex::new(None),
            incoming,
        };
        Ok((Arc::new(conn), rx))
    }

    /// Once the agent is gone, for a wait that reads neither the session's messages nor the answer to
    /// its prompt meanwhile: the SDK keeps the connection when the output ends, and only fails the
    /// requests still out.
    pub(crate) async fn closed(&self) {
        while self.open.clone().changed().await.is_ok() {}
    }

    /// Its agent is gone (`closed`).
    pub(crate) fn gone(&self) -> bool {
        self.open.has_changed().is_err()
    }

    /// Hand `message` to the server it operates this computer through, which `start` starts when it is the first.
    pub(crate) fn computer_use(
        &self,
        start: impl FnOnce() -> Result<janus_agents::computer_use::relay::Served>,
        message: Value,
    ) -> Result<Option<mpsc::UnboundedReceiver<Value>>> {
        let mut served = self.computer_use.lock().unwrap();
        if served.is_none() {
            *served = Some(start()?);
        }
        Ok(served.as_ref().and_then(|s| s.take(message)))
    }

    /// Swallow the startup banner a runtime sends right after `session/new` (`session`, its
    /// response): `pi-acp` names it in `_meta.piAcp.startupInfo` and sends it as the agent's text
    /// before anything else. It describes the runtime's own setup (Pi's version, its context
    /// files, an update notice), not the agent's work, so it is neither part of the first turn's
    /// reply nor a sign that the model answered. Anything else that comes first goes back, behind
    /// whatever arrived meanwhile: `pi-acp` sends the banner before anything else, so that does
    /// not happen with it.
    pub(crate) async fn skip_startup_banner(&self, rx: &mut mpsc::UnboundedReceiver<Incoming>, session: &Value) {
        let Some(banner) = session["_meta"]["piAcp"]["startupInfo"].as_str().filter(|t| !t.is_empty()) else {
            return;
        };
        let Ok(Some(next)) = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await else {
            return;
        };
        let banner_came = matches!(&next, Incoming::Notification { params, .. }
            if params["update"]["sessionUpdate"] == "agent_message_chunk" && params["update"]["content"]["text"] == banner);
        if !banner_came {
            self.put_back(next);
        }
    }

    /// Put a message back where the session's messages go, for whoever reads them next.
    pub fn put_back(&self, msg: Incoming) {
        if let Some(tx) = self.incoming.upgrade() {
            let _ = tx.send(msg);
        }
    }

    /// Ask how the account's quota stands, now that a session is open: Claude Code can tell only
    /// through one. It reports what changes by itself from then on. Nobody waits for the answer, and
    /// one that does not come changes nothing.
    pub(crate) fn read_quota(&self) {
        let Some(quota) = self.quota.clone() else { return };
        let answer = self.send_request("quota/status", json!({}), Some(QUOTA_TIMEOUT));
        tokio::spawn(async move {
            match answer.await {
                Ok(report) => quota.said(&report),
                // What it failed with may tell of the account.
                Err(_) => janus_base::config::log(format!("{quota:?}: no answer to quota/status")),
            }
        });
    }

    pub async fn request(&self, method: &str, params: Value) -> Result<Value> {
        self.send_request(method, params, Some(ACP_REQUEST_TIMEOUT)).await
    }

    /// A request with a deadline of its own. `None` waits until the agent answers or exits: the
    /// caller enforces its own deadline, e.g. a prompt turn whose clock stops while a person
    /// decides on a permission request. The request goes out now, not when the answer is first
    /// awaited: whatever is sent after this call reaches the agent after it.
    pub(crate) fn send_request(
        &self,
        method: &str,
        params: Value,
        timeout: Option<std::time::Duration>,
    ) -> impl Future<Output = Result<Value>> + Send + 'static {
        let exchange = self.exchange(method, params, timeout);
        async move {
            match exchange.await {
                Exchange::Answered(result) => Ok(result),
                Exchange::Failed(err) | Exchange::Unknown(err) => Err(err),
            }
        }
    }

    /// `send_request`, telling apart how it ended: the caller of a request the agent may have
    /// acted on without saying so (a steered message) must not take silence for a refusal.
    pub(crate) fn exchange(
        &self,
        method: &str,
        params: Value,
        timeout: Option<std::time::Duration>,
    ) -> impl Future<Output = Exchange> + Send + 'static {
        self.prompts.sent(method, &params);
        let method = method.to_string();
        let sent = UntypedMessage::new(&method, params).map(|m| self.cx.send_request(m));
        let quota = self.quota.clone();
        async move {
            let sent = match sent {
                Ok(sent) => sent,
                Err(err) => return Exchange::Failed(err.into()),
            };
            let waited = match timeout {
                Some(limit) => tokio::time::timeout(limit, sent.block_task()).await.map_err(|_| limit),
                None => Ok(sent.block_task().await),
            };
            match waited {
                Err(limit) => Exchange::Unknown(anyhow!("{method}: ACP 请求超时（{} 秒）", limit.as_secs())),
                Ok(answer) => answered(&method, answer, quota.as_deref()),
            }
        }
    }

    /// A request whose answer parts what the agent sent before it from what it sends after: the first goes to
    /// `before`, each update as it comes, and nothing of the second is read while the returned `NotYet` is
    /// there, so what is put back meanwhile is ahead of it. What the agent asks before it answers is
    /// declined: it may wait for that.
    pub(crate) async fn exchange_apart(
        &self,
        method: &str,
        params: Value,
        rx: &mut mpsc::UnboundedReceiver<Incoming>,
        mut before: impl FnMut(Incoming),
    ) -> (Exchange, NotYet) {
        let (not_yet, held) = oneshot::channel::<()>();
        let not_yet = NotYet(not_yet);
        self.prompts.sent(method, &params);
        let sent = match UntypedMessage::new(method, params) {
            Ok(msg) => self.cx.send_request(msg),
            Err(err) => return (Exchange::Failed(err.into()), not_yet),
        };
        let (answer_tx, mut answer) = oneshot::channel();
        let registered = sent.on_receiving_result(async move |result| {
            let _ = answer_tx.send(result);
            let _ = held.await;
            Ok(())
        });
        if let Err(err) = registered {
            return (Exchange::Unknown(err.into()), not_yet);
        }
        // Read first, so all that came before the answer is taken once it is there.
        let result = loop {
            tokio::select! {
                biased;
                Some(msg) = rx.recv() => match msg {
                    Incoming::Request { id, .. } => {
                        let _ = self.respond_error(id, "session is still loading").await;
                    }
                    Incoming::Notification { .. } => before(msg),
                    // No answer comes any more; whoever reads `rx` next finds it ended.
                    Incoming::Closed => {}
                },
                result = &mut answer => break result,
            }
        };
        let exchange = match result {
            Ok(answer) => answered(method, answer, self.quota.as_deref()),
            Err(_) => Exchange::Unknown(anyhow!("{method}: Agent 进程已退出")),
        };
        (exchange, not_yet)
    }

    pub async fn respond(&self, id: RequestId, result: Value) -> Result<()> {
        if let Some(responder) = self.pending.lock().unwrap().remove(&id) {
            responder.respond(result).map_err(|err| anyhow!("回应 ACP 请求失败：{err}"))?;
        }
        Ok(())
    }

    pub(crate) async fn respond_error(&self, id: RequestId, message: &str) -> Result<()> {
        if let Some(responder) = self.pending.lock().unwrap().remove(&id) {
            let mut err = AcpError::method_not_found();
            err.message = message.to_string();
            responder.respond_with_error(err).map_err(|err| anyhow!("回应 ACP 请求失败：{err}"))?;
        }
        Ok(())
    }

    pub async fn notify(&self, method: &str, params: Value) -> Result<()> {
        self.cx.send_notification(UntypedMessage::new(method, params)?)?;
        Ok(())
    }

    /// Hold `seat` for as long as this process is open.
    pub fn hold(&self, seat: janus_model::seats::Seat) {
        *self.seat.lock().unwrap() = Some(seat);
    }

    pub async fn kill(&self) {
        if let Some(task) = self.task.lock().unwrap().take() {
            task.abort();
        }
        drop(self.computer_use.lock().unwrap().take());
        let mut child = self.child.lock().await;
        // The agent does not outlive its runtime (AT-02), even when the runtime goes first.
        let stopping = child.id().is_some();
        if stopping {
            self.family.stop();
        }
        let last = std::time::Duration::from_secs(3);
        if tokio::time::timeout(janus_base::process::STOP_GRACE + last, child.wait()).await.is_err() {
            let _ = child.start_kill();
            // A process stuck in the kernel may not go even now; closing the session goes on.
            let _ = tokio::time::timeout(last, child.wait()).await;
        }
        drop(child);
        // The agent its runtime started may hold the session a little longer: closed means it can be gone
        // back into.
        let until = tokio::time::Instant::now() + janus_base::process::STOP_GRACE + last;
        while stopping && self.family.is_running() && tokio::time::Instant::now() < until {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        self.seat.lock().unwrap().take();
    }
}

impl Drop for AcpConn {
    fn drop(&mut self) {
        if let Ok(slot) = self.task.get_mut()
            && let Some(task) = slot.take()
        {
            task.abort();
        }
    }
}

/// What Janus takes of the AIR extension, beside what every AIR client gets.
fn air(spec: &AgentSpec) -> Value {
    let mut takes = vec!["sessionRewind", "nativeSubagentSessions"];
    if spec.background || spec.kind.profile().background.as_ref().is_some_and(|b| b.always_told) {
        takes.push("asyncTasks");
    }
    json!({ "version": 1, "capabilities": takes })
}

/// Keeps what the agent sent after an answer unread (`AcpConn::exchange_apart`) until it is dropped.
pub(crate) struct NotYet(#[expect(dead_code, reason = "held for its drop")] oneshot::Sender<()>);

/// How a request ended (`AcpConn::exchange`).
pub(crate) enum Exchange {
    /// The agent's result.
    Answered(Value),
    /// The agent answered with an error, or the request never went out: it did not act on it.
    Failed(anyhow::Error),
    /// No answer: the deadline passed or the connection went. The agent may have acted on it.
    Unknown(anyhow::Error),
}

/// How the agent's answer to `method` ended the request, its account's quota told when that is why.
fn answered(method: &str, answer: Result<Value, AcpError>, quota: Option<&QuotaReporter>) -> Exchange {
    match answer {
        Ok(result) => Exchange::Answered(result),
        Err(err) if is_incoming_transport_closed(&err) || is_connection_terminated(&err) => {
            Exchange::Unknown(anyhow!("{method}: Agent 进程已退出"))
        }
        Err(err) => {
            let code = i32::from(err.code);
            let data = err.data.unwrap_or_default();
            if let Some(quota) = quota.filter(|_| code == QUOTA_EXCEEDED) {
                quota.refused(&data);
            }
            Exchange::Failed(Refusal { method: method.into(), code, message: err.message, data }.into())
        }
    }
}
