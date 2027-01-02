//! The MCP router (`janus-mcp-router`): one MCP endpoint per run serving each session the MCP servers
//! pinned in its member's snapshot (the whole library), whatever their transport, in place of
//! handing each server to each session. After magpie's MCP router, the agent is given three tools
//! and never the servers' own: `find_tools` finds them (`find`), `call_tool` runs one by name, and
//! `run_code` runs a script that calls them (`code`); `initialize`'s instructions name each server,
//! what it is for and its tools (`say`). A server starts (or is connected) on its first call; a
//! command runs in the run's working directory and a sandbox like an agent's. The run's sessions
//! share one backend of each, stopped after `IDLE` unused. What a server said of itself and the
//! tools it listed are kept on disk by revision (a card), so describing and listing start nothing
//! that ever answered. Stopping, cancelling or failing the run stops them all, each command with
//! the processes it spawned (its process group). The transports themselves are in `library::mcp::client`.

use crate::Holder;
use crate::Member;
use crate::Sessions;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_base::zh;
use janus_code_mode::tool_text;
use janus_library::mcp::cards::{Card, START_WAIT, callable};
use janus_library::mcp::client::{Backend, TurnedAway};
use janus_library::mcp::open::Opening;
use janus_library::mcp::rpc::*;
use janus_library::{Resource, ResourceKind};
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::session::SessionKey;
use serde_json::Value;
use serde_json::json;
use sha2::Digest;
use sha2::Sha256;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex as StdMutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

mod code;
mod find;
mod say;

/// A server with no request for this long is stopped by the sweep; the next call starts it again.
const IDLE: Duration = Duration::from_secs(10 * 60);
/// How often the sweep looks for idle servers.
const SWEEP_EVERY: Duration = Duration::from_secs(60);
/// How long listing waits for the servers: agents give an MCP server about ten seconds to start
/// and list, and one slow server must not cost the session every routed tool.
const LIST_WAIT: Duration = Duration::from_secs(8);
/// How long `initialize` waits for servers that never described themselves, to name their tools.
const DESCRIBE_WAIT: Duration = Duration::from_secs(5);
/// How long one tool call may take: as long as a whole `run_code` script, under the 60 seconds
/// Claude Code and Codex give an MCP call, so the agent gets the router's answer and not its own
/// time-out.
const CALL_WAIT: Duration = janus_code_mode::Limits::DEFAULT.wait;
/// What separates a server's name from its tool's in the names the router gives.
const SEP: &str = "__";
/// The longest name the router gives: models take tool names of at most 64 characters, and
/// agents put `mcp__<server>__` in front of a name they are given directly.
const NAME_MAX: usize = 64 - "mcp____".len() - janus_library::MCP_ROUTER.len();

/// One tool of a server behind the router: its server as the library has it now, its own name,
/// the name the router gives it (`routed_name`) and its definition as the server listed it.
#[derive(Clone)]
pub struct Routed {
    pub item: Resource,
    pub tool: String,
    pub name: String,
    pub spec: Value,
}

/// The run's servers, by item id. Each slot is locked while its server starts, so two requests at
/// once start it once, while different servers start side by side.
// @project-doc docs/domains/20261116-resource_library.md#mcp_router
#[derive(Default)]
pub struct McpRouter {
    backends: StdMutex<HashMap<String, Arc<Slot>>>,
    /// The idle sweep runs for this run.
    sweeping: AtomicBool,
    /// The run stopped: every server is stopped and none starts again.
    closed: AtomicBool,
    /// The tool calls in progress, by session and the id the agent gave the request, so
    /// the agent's `notifications/cancelled` reaches the server doing the work: every call a
    /// `run_code` script makes goes with its request.
    calls: StdMutex<HashMap<(SessionKey, String), CancellationToken>>,
}

/// A request in progress, until it ends; `cancel` with its session and request id stops it.
struct Calling<'a> {
    router: &'a McpRouter,
    key: (SessionKey, String),
    stop: CancellationToken,
}

impl Drop for Calling<'_> {
    fn drop(&mut self) {
        self.router.calls.lock().unwrap().remove(&self.key);
    }
}

/// One server's place in the router: empty until it starts.
type Slot = tokio::sync::Mutex<Option<Arc<Backend>>>;

impl McpRouter {
    /// A call of `seat`'s request `id` starts; it can be cancelled until the returned value drops.
    fn calling(&self, seat: &SessionKey, id: &Value) -> Calling<'_> {
        let key = (seat.clone(), id.to_string());
        let stop = CancellationToken::new();
        self.calls.lock().unwrap().insert(key.clone(), stop.clone());
        Calling { router: self, key, stop }
    }

    /// The agent gave up on its request `id` (`notifications/cancelled`): the call stops waiting
    /// and tells the server. A request already answered, or never seen, is nothing to stop.
    fn cancel(&self, seat: &SessionKey, id: &Value) {
        if let Some(stop) = self.calls.lock().unwrap().get(&(seat.clone(), id.to_string())) {
            stop.cancel();
        }
    }

    fn slot(&self, item: &str) -> Arc<Slot> {
        self.backends.lock().unwrap().entry(item.to_string()).or_default().clone()
    }

    /// The process already serving `item`, if one is running; never starts one.
    fn running(&self, item: &str) -> Option<Arc<Backend>> {
        let slot = self.backends.lock().unwrap().get(item).cloned()?;
        let held = slot.try_lock().ok()?;
        held.as_ref().filter(|b| b.usable()).cloned()
    }

    /// Stop the servers that `pick` selects, now; ones still starting are left to finish and be
    /// stopped by whoever finds them unusable.
    fn stop_where(&self, pick: impl Fn(&str) -> bool) {
        let slots: Vec<Arc<Slot>> =
            self.backends.lock().unwrap().iter().filter(|(k, _)| pick(k)).map(|(_, s)| s.clone()).collect();
        for slot in slots {
            if let Ok(mut held) = slot.try_lock()
                && let Some(b) = held.take()
            {
                b.stop();
            }
        }
    }

    /// The run stopped: stop every server and start no more. A slot someone holds right now (a
    /// server starting, a request looking at it) is emptied as soon as they let go of it, so a
    /// server stored there meanwhile does not outlive the run.
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        let slots: Vec<Arc<Slot>> = self.backends.lock().unwrap().values().cloned().collect();
        for slot in slots {
            if let Ok(mut held) = slot.try_lock() {
                if let Some(b) = held.take() {
                    b.stop();
                }
            } else if let Ok(rt) = tokio::runtime::Handle::try_current() {
                rt.spawn(async move {
                    if let Some(b) = slot.lock().await.take() {
                        b.stop();
                    }
                });
            }
        }
    }

    /// An item changed or went away: its running server stops, and the next use starts it as it
    /// is now.
    pub fn stop_item(&self, id: &str) {
        self.stop_where(|item| item == id);
    }

    /// Starts the idle sweep once; it ends when the router is closed or dropped.
    fn sweep_idle(self: &Arc<Self>) {
        if self.sweeping.swap(true, Ordering::SeqCst) {
            return;
        }
        let router = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(SWEEP_EVERY).await;
                let Some(router) = router.upgrade() else { break };
                if router.closed.load(Ordering::SeqCst) {
                    break;
                }
                router.sweep();
            }
        });
    }

    /// Stop every server now; unlike `close`, later calls start them again (the steward's library
    /// turned off, or its consent withdrawn).
    pub fn stop_all(&self) {
        self.stop_where(|_| true);
    }

    /// Stop servers left unused for `IDLE`, and any that exited.
    fn sweep(&self) {
        let slots: Vec<Arc<Slot>> = self.backends.lock().unwrap().values().cloned().collect();
        for slot in slots {
            if let Ok(mut held) = slot.try_lock()
                && held.as_ref().is_some_and(|b| !b.usable() || b.idle_for() >= IDLE)
                && let Some(b) = held.take()
            {
                b.stop();
            }
        }
    }
}

/// Whether the router's own tool `tool` only reads: `find_tools` lists what the library holds;
/// `call_tool` and `run_code` reach its servers.
pub(crate) fn only_reads(tool: &str) -> bool {
    tool == find::FIND
}

/// A tool's name as the router lists it: `<server>__<tool>` when that fits `NAME_MAX` in the
/// characters MCP clients take and reads back as one pair; otherwise cut short and ended with a
/// hash of the full pair, so two tools never share a name and a name never changes between runs.
/// A plain name splits at its first `__`, so a server name holding `__` or ending in `_` always
/// takes the hash (server `a_` with tool `b` and server `a` with tool `_b` would both be `a___b`).
pub fn routed_name(server: &str, tool: &str) -> String {
    let (name, hash) = whole_name(server, tool);
    let plain = name == format!("{server}{SEP}{tool}");
    if plain && name.len() <= NAME_MAX && !server.contains(SEP) && !server.ends_with('_') {
        return name;
    }
    format!("{}_{hash}", &name[..name.len().min(NAME_MAX - hash.len() - 1)])
}

/// A tool's name before it is cut to fit, and the hash a cut one ends with.
fn whole_name(server: &str, tool: &str) -> (String, String) {
    let clean = |s: &str| {
        s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect::<String>()
    };
    let hash = janus_base::util::hex(&Sha256::digest(format!("{server}\0{tool}").as_bytes())[..4]);
    (format!("{}{SEP}{}", clean(server), clean(tool)), hash)
}

/// Whether `name` is the tool's own name whole, or cut at another length than `NAME_MAX`. How much fits
/// changes with the router's name, and a name once given stays in saved scripts and in an agent's session.
/// Scripts write `-` as `_`.
fn goes_by(t: &Routed, name: &str) -> bool {
    let (whole, hash) = whole_name(&t.item.name, &t.tool);
    let (whole, name) = (whole.replace('-', "_"), name.replace('-', "_"));
    name == whole || name.rsplit_once('_').is_some_and(|(cut, end)| end == hash && whole.starts_with(cut))
}

/// The run has stopped: no server starts for it any more.
fn stopped(lang: Lang) -> anyhow::Error {
    anyhow!(tr!(lang, "这个任务已经停止", "This run has stopped"))
}

/// The member whose snapshot serves the session `seat`: the lead's, or that of the member the
/// subtask is assigned to.
fn session_member<H: Holder + ?Sized>(run: &H, seat: &SessionKey) -> Option<Arc<Member>> {
    match seat {
        SessionKey::Lead => run.hub().lead().ok(),
        SessionKey::Subtask(_) => run.seat_member(seat).and_then(|a| run.hub().member(&a)),
    }
}

/// Who reaches the router: a session of a run or a Solo (`Seat`), or the steward. It says which
/// library items it has, where its servers run and log, and how a call through it is recorded;
/// the router does the rest the same for each.
pub trait Reach: Send + Sync + 'static {
    /// Its servers, started on first use, stopped when idle.
    fn router(&self) -> &Arc<McpRouter>;
    fn lang(&self) -> Lang;
    /// The library items it has: a member's snapshot, or the library as it is now. Each server
    /// runs as the library has it now (`Sessions::routed_servers`).
    fn resources(&self, s: &Sessions) -> Vec<Resource>;
    /// The `code.js` of `skill`, one of them.
    fn skill_code(&self, s: &Sessions, skill: &Resource) -> Option<String> {
        s.library.skill_code(skill)
    }
    /// The working directory its servers run in, and answer `roots/list` with.
    fn workdir(&self) -> PathBuf;
    /// Open the log a server of its writes its stderr to; refused once it is closed.
    fn server_log(&self, s: &Sessions, server: &str) -> Result<std::fs::File>;
    /// A call through the router is about to be made; refused, it is not.
    fn routing(&self, _s: &Sessions, _tool: &Routed) -> Result<()> {
        Ok(())
    }
    /// A call through the router ended: which tool, how long it took (ms), how it failed.
    fn routed(&self, s: &Sessions, tool: &Routed, ms: i64, error: Option<String>);
}

/// A session of a run or a Solo reaching the router: its holder and its seat, served the servers
/// of its member's snapshot, its calls recorded as `mcp.routed` in the holder's log.
pub struct Seat<H> {
    pub run: Arc<H>,
    pub seat: SessionKey,
}

impl<H: Holder + Send + Sync + 'static> Reach for Seat<H> {
    fn router(&self) -> &Arc<McpRouter> {
        &self.run.hub().router
    }

    fn lang(&self) -> Lang {
        self.run.hub().lang
    }

    fn resources(&self, s: &Sessions) -> Vec<Resource> {
        session_member(&*self.run, &self.seat).map(|m| s.routed_items(&*self.run, &m).0).unwrap_or_default()
    }

    /// Changed or deleted in the library since, a skill is the member's as it was: the files it reads are, too.
    fn skill_code(&self, s: &Sessions, skill: &Resource) -> Option<String> {
        s.library.skill_code(skill).or_else(|| {
            let m = session_member(&*self.run, &self.seat)?;
            janus_library::bundled_code(&s.dirs(&*self.run).bundle(&m.id), &skill.name)
        })
    }

    fn workdir(&self) -> PathBuf {
        self.run.hub().workdir.clone()
    }

    /// In the holder's folders, so not once it is closed for deleting (`Hub::files`).
    fn server_log(&self, s: &Sessions, server: &str) -> Result<std::fs::File> {
        let log = s.dirs(&*self.run).log(&format!("mcp-{server}.log"));
        let _files = self.run.hub().files.read().unwrap_or_else(|p| p.into_inner());
        if self.router().closed.load(Ordering::SeqCst) {
            return Err(stopped(self.lang()));
        }
        janus_base::util::open_log(&log)
    }

    /// Who called which server's tool, how long it took and how it ended; never the arguments,
    /// which may carry what the person typed or a credential. A goal run puts its lead's calls
    /// after handing out subtasks in front of it.
    fn routed(&self, s: &Sessions, tool: &Routed, ms: i64, error: Option<String>) {
        let e = ev(EventKind::McpRouted, self.run.seat_actor(&self.seat), zh!("经 MCP 路由调用 {}", tool.name)).data(
            json!({
                "server": tool.item.name,
                "tool": tool.name,
                "ms": ms,
                "error": error,
            }),
        );
        s.emit(&*self.run, e.in_session(&self.seat));
        self.run.routed_call_ended(&self.seat, &tool.name, &tool.item.name);
    }
}

impl Sessions {
    /// The servers the router serves `who`: the MCP servers among its items, by their name there,
    /// each as the library has it now. A run's snapshot decides which servers it has (one added to
    /// the library later is not among them); the library decides how each runs (an edited command,
    /// address or value takes effect at its next start); one deleted from the library is gone from
    /// running runs too, neither listed nor started again.
    // @project-doc docs/domains/20261116-resource_library.md#delivery
    fn routed_servers<R: Reach + ?Sized>(&self, who: &R) -> BTreeMap<String, Resource> {
        let now: std::collections::HashMap<String, Resource> = match self.library.items() {
            Ok(items) => items.into_iter().map(|i| (i.id.clone(), i)).collect(),
            Err(err) => {
                janus_base::config::log(format!("the library could not be read for the MCP router: {err:#}"));
                return BTreeMap::new();
            }
        };
        who.resources(self)
            .into_iter()
            .filter(|i| i.kind() == ResourceKind::Mcp)
            .filter_map(|i| {
                let current = now.get(&i.id).filter(|c| c.kind() == ResourceKind::Mcp)?;
                Some((i.name.clone(), Resource { name: i.name.clone(), ..current.clone() }))
            })
            .collect()
    }

    /// The running backend of `item` for `who`: the one already started, unless it exited or was
    /// stopped, in which case it starts now.
    async fn backend<R: Reach>(self: &Arc<Self>, who: &Arc<R>, item: &Resource) -> Result<Arc<Backend>> {
        let router = who.router();
        if router.closed.load(Ordering::SeqCst) {
            return Err(stopped(who.lang()));
        }
        let slot = router.slot(&item.id);
        let mut held = slot.lock().await;
        if let Some(b) = held.as_ref().filter(|b| b.usable()) {
            return Ok(b.clone());
        }
        if let Some(old) = held.take() {
            old.stop();
        }
        let janus_library::Body::Mcp { server } = &item.body else {
            bail!(tr!(who.lang(), "{} 不是 MCP 服务器", "{} is not an MCP server", item.name))
        };
        let mut sandbox = self.k.cfg.layout.server_sandbox(&item.id);
        self.agents.link_host(&mut sandbox, None)?;
        let open = || who.server_log(self, &item.name);
        let b = Backend::start(Opening {
            server,
            values: &self.library.mcp_values(&item.id),
            sandbox: &sandbox,
            cwd: &who.workdir(),
            log: &open,
            known: self.library.card(item).and_then(|c| c.era),
            wait: START_WAIT,
            lang: who.lang(),
        })
        .await?;
        self.library.note_era(item, b.era());
        if router.closed.load(Ordering::SeqCst) {
            b.stop();
            return Err(stopped(who.lang()));
        }
        *held = Some(b.clone());
        router.sweep_idle();
        Ok(b)
    }

    /// A running process's card (started if need be), written down.
    async fn live_card<R: Reach>(self: &Arc<Self>, who: &Arc<R>, item: &Resource) -> Result<Card> {
        let mut b = self.backend(who, item).await?;
        let mut tools = b.tools_anew(START_WAIT).await;
        // It no longer knows Janus as it was opened (`TurnedAway`): opened again, it is asked again.
        if tools.as_ref().is_err_and(|e| e.is::<TurnedAway>()) {
            b = self.backend(who, item).await?;
            tools = b.tools_anew(START_WAIT).await;
        }
        let card = Card { tools: tools?, said: b.introduction(START_WAIT).await, era: b.era() };
        self.library.remember_card(item, &card);
        Ok(card)
    }

    /// Each server's card. Starts nothing it can avoid: a running process gives its own, otherwise
    /// the card the server last gave; a server that never gave one is started to ask, waiting at
    /// most `until` (it keeps starting after). With `fresh`, each server is asked by a running
    /// process, started if need be: a call looking for a tool the remembered card does not have.
    async fn cards<R: Reach>(
        self: &Arc<Self>,
        who: &Arc<R>,
        until: tokio::time::Instant,
        fresh: bool,
    ) -> Vec<(Resource, Card)> {
        let mut out = vec![];
        let mut asking = vec![];
        for item in self.routed_servers(&**who).into_values() {
            let running = if fresh { None } else { who.router().running(&item.id) };
            let known = if fresh { None } else { self.library.card(&item) };
            let listed = match (running, known) {
                (Some(b), known) => match (b.tools(START_WAIT).await, known) {
                    (Ok(tools), known) => {
                        let said = b.said().or(known.map(|c| c.said)).unwrap_or_default();
                        Some(Ok(Card { tools, said, era: b.era() }))
                    }
                    (Err(e), _) if e.is::<TurnedAway>() => None,
                    // Down for now: what it gave last stands, and a call says what is wrong.
                    (Err(_), Some(card)) => Some(Ok(card)),
                    (Err(e), None) => Some(Err(e)),
                },
                (None, Some(card)) => Some(Ok(card)),
                (None, None) => None,
            };
            match listed {
                Some(Ok(card)) => out.push((item, card)),
                Some(Err(err)) => janus_base::config::log(zh!("MCP 路由列不出 {} 的工具：{err:#}", item.name)),
                None => {
                    let (sessions, w, i) = (self.clone(), who.clone(), item.clone());
                    asking.push((item, tokio::spawn(async move { sessions.live_card(&w, &i).await })));
                }
            }
        }
        for (item, job) in asking {
            match tokio::time::timeout_at(until, job).await {
                Ok(Ok(Ok(card))) => out.push((item, card)),
                Ok(Ok(Err(err))) => janus_base::config::log(zh!("MCP 路由列不出 {} 的工具：{err:#}", item.name)),
                Ok(Err(_)) => {}
                Err(_) => janus_base::config::log(zh!("MCP 路由的 {} 还在启动，这次先不列出", item.name)),
            }
        }
        out
    }

    /// Every tool behind the router for `who`, as `cards` finds them.
    pub(crate) async fn routed_tools<R: Reach>(
        self: &Arc<Self>,
        who: &Arc<R>,
        until: tokio::time::Instant,
        fresh: bool,
    ) -> Vec<Routed> {
        self.cards(who, until, fresh)
            .await
            .into_iter()
            .flat_map(|(item, card)| {
                card.tools.into_iter().filter(callable).map(move |spec| {
                    let tool = spec["name"].as_str().unwrap_or_default().to_string();
                    Routed { name: routed_name(&item.name, &tool), tool, item: item.clone(), spec }
                })
            })
            .collect()
    }

    /// The servers behind the router as its words name them: what each is for (the library's
    /// description, else what the server says of itself), its title and its tools.
    async fn described<R: Reach>(self: &Arc<Self>, who: &Arc<R>, wait: Duration) -> Vec<say::Server> {
        self.cards(who, tokio::time::Instant::now() + wait, false)
            .await
            .into_iter()
            .map(|(item, card)| say::Server {
                about: if item.description.trim().is_empty() { card.said.says } else { item.description.clone() },
                title: card.said.title,
                tools: card
                    .tools
                    .iter()
                    .filter(|t| callable(t))
                    .map(|t| {
                        let s = |k: &str| t[k].as_str().unwrap_or_default().to_string();
                        (s("name"), s("description"))
                    })
                    .collect(),
                name: item.name,
            })
            .collect()
    }

    /// The tool `name` means for `who`: among the tools it can find now, else among what the
    /// servers give when asked again (a tool added since a card was written down).
    async fn named_tool<R: Reach>(self: &Arc<Self>, who: &Arc<R>, name: &str) -> (Option<Routed>, Vec<Routed>) {
        let mut tools = vec![];
        for (wait, fresh) in [(LIST_WAIT, false), (START_WAIT, true)] {
            tools = self.routed_tools(who, tokio::time::Instant::now() + wait, fresh).await;
            if let Some(t) = find::named(&tools, name) {
                return (Some(t.clone()), tools);
            }
        }
        (None, tools)
    }

    /// Run one tool behind the router for `who`, until it answers, `CALL_WAIT` passes or `stop`
    /// is cancelled; recorded as `who` records it (`Reach::routed`). A failure is the tool's
    /// error, which the model can act on.
    async fn call_routed<R: Reach>(
        self: &Arc<Self>,
        who: &Arc<R>,
        tool: &Routed,
        args: Value,
        stop: &CancellationToken,
    ) -> Value {
        if let Err(err) = who.routing(self, tool) {
            return tool_text(&format!("{err:#}"), true);
        }
        let started = now_ms();
        let outcome = async {
            let b = self.backend(who, &tool.item).await?;
            let first = b.call_tool(&tool.tool, args.clone(), CALL_WAIT, stop.cancelled()).await;
            // Turned away before anything ran: when the server turns out to speak MCP another way
            // now, the call is made that way; otherwise what it said stands.
            if first.as_ref().is_err_and(|e| e.is::<TurnedAway>())
                && let Ok(again) = self.backend(who, &tool.item).await
                && again.era() != b.era()
            {
                return again.call_tool(&tool.tool, args, CALL_WAIT, stop.cancelled()).await;
            }
            first
        }
        .await;
        who.routed(self, tool, now_ms() - started, outcome.as_ref().err().map(|e| format!("{e:#}")));
        outcome.unwrap_or_else(|err| tool_text(&format!("{err:#}"), true))
    }

    /// `find_tools` for `who`: its words, the tools found or why none were.
    pub async fn find_routed<R: Reach>(self: &Arc<Self>, who: &Arc<R>, args: &Value) -> Value {
        let tools = self.routed_tools(who, tokio::time::Instant::now() + LIST_WAIT, false).await;
        let (text, failed) = find::find(&tools, args, who.lang());
        tool_text(&text, failed)
    }

    /// `call_tool` for `who`: the tool its arguments name, run with theirs.
    pub async fn call_named<R: Reach>(self: &Arc<Self>, who: &Arc<R>, args: &Value, stop: &CancellationToken) -> Value {
        let lang = who.lang();
        let (name, inner) = find::call_args(args);
        if name.is_empty() {
            return tool_text(
                &tr!(
                    lang,
                    "call_tool 要写明调用哪个工具；find_tools 给出工具的名字。",
                    "call_tool needs the name of the tool to run; find_tools gives the tools' names."
                ),
                true,
            );
        }
        match self.named_tool(who, &name).await {
            (Some(tool), _) => self.call_routed(who, &tool, inner, stop).await,
            (None, tools) => tool_text(&find::no_such(&tools, &name, lang), true),
        }
    }

    /// The router's own tools as `who` is given them, in MCP's form: `find_tools` and `call_tool`
    /// naming each server, and `run_code` when some server has a tool (`say::gives_code`).
    pub async fn router_tools<R: Reach>(self: &Arc<Self>, who: &Arc<R>) -> Vec<Value> {
        let lang = who.lang();
        let servers = self.described(who, LIST_WAIT).await;
        let mut tools = find::specs(say::find_description(&servers, lang), lang).to_vec();
        if say::gives_code(&servers) {
            tools.push(code::spec(&self.code_skills(&**who), lang));
        }
        tools
    }

    /// One MCP request to the router from the session in `seat` of `run`.
    pub async fn router_request<H: Holder + Send + Sync + 'static>(
        self: &Arc<Self>,
        run: &Arc<H>,
        seat: &SessionKey,
        req: Value,
    ) -> Result<Option<Value>> {
        let Some(id) = req.get("id").cloned() else {
            if req["method"] == "notifications/cancelled" {
                run.hub().router.cancel(seat, &req["params"]["requestId"]);
            }
            return Ok(None);
        };
        let who = Arc::new(Seat { run: run.clone(), seat: seat.clone() });
        let lang = who.lang();
        let result = match req["method"].as_str().unwrap_or("") {
            "initialize" => {
                let servers = self.described(&who, DESCRIBE_WAIT).await;
                initialize(&req, janus_library::MCP_ROUTER, &say::instructions(&servers, lang))
            }
            "ping" => json!({}),
            "tools/list" => json!({ "tools": self.router_tools(&who).await }),
            "tools/call" => {
                // From now on the agent can cancel it, even while the tool is still looked up.
                let calling = run.hub().router.calling(seat, &id);
                let args = &req["params"]["arguments"];
                match req["params"]["name"].as_str().unwrap_or_default() {
                    find::FIND => self.find_routed(&who, args).await,
                    code::CODE => self.run_code(&who, args, &calling.stop).await,
                    find::CALL => self.call_named(&who, args, &calling.stop).await,
                    // A tool's own routed name still runs it, whatever was listed.
                    name => match self.named_tool(&who, name).await {
                        (Some(tool), _) => self.call_routed(&who, &tool, args.clone(), &calling.stop).await,
                        // A name nothing gives is a protocol error (MCP: unknown tool, -32602).
                        (None, tools) => {
                            return Ok(Some(rpc_error(id, INVALID_PARAMS, find::no_such(&tools, name, lang))));
                        }
                    },
                }
            }
            other => {
                let said = tr!(lang, "不支持 {other}", "{other} is not supported");
                return Ok(Some(rpc_error(id, METHOD_NOT_FOUND, said)));
            }
        };
        Ok(Some(rpc_result(id, result)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::paths::Written;
    use janus_library::{McpServer, McpValues};

    fn opening<'a>(
        server: &'a McpServer,
        values: &'a McpValues,
        sandbox: &'a janus_base::layout::Sandbox,
        cwd: &'a std::path::Path,
        log: &'a (dyn Fn() -> Result<std::fs::File> + Send + Sync),
    ) -> Opening<'a> {
        Opening { server, values, sandbox, cwd, log, known: None, wait: START_WAIT, lang: Lang::Zh }
    }

    /// The sweep stops a server left unused for `IDLE` and leaves one in use.
    #[tokio::test]
    async fn idle_servers_stop() {
        let dir = janus_base::testkit::scratch::dir("sweep");
        let script = janus_base::testkit::testdata("fake_mcp.py");
        let server = McpServer::Stdio { command: "python3".into(), args: vec![script.written()], env_keys: vec![] };
        let (values, log) = (McpValues::default(), dir.join("log"));
        let log_file = || janus_base::util::open_log(&log);
        let sandbox = janus_base::layout::Sandbox::new(dir.join("home"), dir.join("tmp"));
        let start = || Backend::start(opening(&server, &values, &sandbox, &dir, &log_file));
        let router = McpRouter::default();
        let (idle, busy) = (start().await.unwrap(), start().await.unwrap());
        *router.slot("idle").try_lock().unwrap() = Some(idle.clone());
        *router.slot("busy").try_lock().unwrap() = Some(busy.clone());
        *idle.last_used.lock().unwrap() = std::time::Instant::now() - IDLE - Duration::from_secs(60);
        router.sweep();
        assert!(!idle.usable(), "an idle server stops");
        assert!(busy.usable(), "a server in use stays");
        router.close();
        assert!(!busy.usable());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A run that stops while one of its servers is starting (its slot held) stops that server once
    /// the start is through, instead of leaving it running in its slot until the run is dropped.
    #[tokio::test]
    async fn closing_stops_a_server_stored_while_closing() {
        let dir = janus_base::testkit::scratch::dir("close-held");
        let script = janus_base::testkit::testdata("fake_mcp.py");
        let server = McpServer::Stdio { command: "python3".into(), args: vec![script.written()], env_keys: vec![] };
        let (values, log) = (McpValues::default(), dir.join("log"));
        let log_file = || janus_base::util::open_log(&log);
        let sandbox = janus_base::layout::Sandbox::new(dir.join("home"), dir.join("tmp"));
        let started = Backend::start(opening(&server, &values, &sandbox, &dir, &log_file)).await.unwrap();
        let router = McpRouter::default();
        let slot = router.slot("late");
        let mut held = slot.lock().await;
        router.close();
        *held = Some(started.clone());
        drop(held);
        for _ in 0..200 {
            if !started.usable() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(!started.usable(), "the server stored while the run closed is stopped");
        assert!(slot.lock().await.is_none(), "and its slot is empty");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
