//! Opening an ACP session for a member: MCP servers, the system prompt, and the controls the employee
//! asks for.

use crate::Sessions;
use crate::acp::client::{AcpConn, Incoming};
use crate::*;
use anyhow::{Context, Result, anyhow, bail};
use janus_agents::kinds::{AgentKind, Launch};
use janus_base::tr;
use janus_base::util::now_ms;
use janus_base::zh;
use janus_kernel::told::Happened;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::seats::Asker;
use janus_model::seats::Seat;
use janus_model::session::SessionKey;
use janus_model::session::delivery::PromptChannel;
use janus_model::session::status::*;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

/// Spawning the runtime and opening the session; separate from the turn clock so a hung start fails fast.
pub const STARTUP_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// What a session opens with besides its working directory: the member's resources the way its
/// agent takes them, Janus's own servers (the board), the program that operates this computer
/// (`computer_use`), and the system layer. A reloaded session
/// gets the same, so it keeps its skills, servers and instructions.
// @project-doc docs/interfaces/20261031-acp_integration.md#opening
pub struct Opening {
    pub mcp_servers: Vec<Value>,
    /// The name Janus's own server has among them (`AgentKind::own_server`).
    pub own_server: String,
    pub meta: Value,
    /// Each of the member's resources and how it reached the session, for the record.
    pub resources: Vec<janus_library::Delivery>,
}

impl Opening {
    pub(crate) fn new_params(&self, cwd: &Path) -> Value {
        json!({ "cwd": cwd, "mcpServers": self.mcp_servers, "_meta": self.meta })
    }

    pub fn load_params(&self, session: &str, cwd: &Path) -> Value {
        json!({ "sessionId": session, "cwd": cwd, "mcpServers": self.mcp_servers, "_meta": self.meta })
    }

    /// The runtime of a session whose agent takes its opening when it starts (Pi, OpenCode,
    /// `Profile::opens_at_launch`) starts with it in its environment; any other runtime as it is.
    /// What the opening points at is written in the agent's temp folder (its `TMPDIR`).
    pub fn at_launch(
        &self,
        kind: AgentKind,
        mut spec: crate::acp::client::AgentSpec,
    ) -> Result<crate::acp::client::AgentSpec> {
        let scratch = spec.env.iter().find(|(k, _)| k == "TMPDIR").map(|(_, v)| v.clone()).unwrap_or_default();
        if let Some(opening) = kind.profile().launch_opening {
            let (k, v) = opening(&Launch {
                meta: &self.meta,
                mcp_servers: &self.mcp_servers,
                own_server: &self.own_server,
                scratch: Path::new(&scratch),
            })?;
            spec.env.retain(|(n, _)| n != k);
            spec.env.push((k.to_string(), v));
        }
        Ok(spec)
    }
}

impl Sessions {
    /// Start the agent of a session and make it live: its connection is registered (cancelling the
    /// run kills it), the person's commands reach it, its agent can be found by name, and Janus
    /// pushes into it when it takes steering. `who` names it in the timeout message. Everything
    /// here is taken back by `close_session`.
    /// Its process takes a seat first (`take_seat`): a collaborator's waits in line as the collaborators',
    /// the lead's as its run's (`Hub::asker`).
    pub async fn open_session<H: Holder + ?Sized>(
        &self,
        h: &H,
        owner: &Owner,
        member: &str,
        spec: &crate::acp::client::AgentSpec,
        log: &Path,
        who: &str,
    ) -> Result<(Arc<AcpConn>, mpsc::UnboundedReceiver<Incoming>, Control)> {
        let asker = match owner.session {
            SessionKey::Subtask(_) => Asker::Collaborator,
            SessionKey::Lead => h.hub().asker,
        };
        let seat = self.take_seat(h, owner, member, asker).await?;
        // The log goes in the run's folders: never once `delete_record` has marked the run (`Hub::files`).
        let open = || {
            let _files = h.hub().files.read().unwrap_or_else(|p| p.into_inner());
            if h.hub().log.closed() {
                return Err(Cancelled.into());
            }
            janus_base::util::open_log(log)
        };
        let (conn, rx) = tokio::time::timeout(STARTUP_TIMEOUT, AcpConn::spawn(spec, &h.hub().workdir, open))
            .await
            .map_err(|_| {
            let late = format!("启动超过 {} 分钟没有完成", STARTUP_TIMEOUT.as_secs() / 60);
            anyhow!(janus_base::text::joined_zh(&[who, &late]))
        })??;
        conn.hold(seat);
        let key = &owner.session;
        let (tx, steer_rx) = mpsc::unbounded_channel();
        let cancelled = {
            let mut st = h.hub().st.lock().unwrap();
            // A run being deleted (`delete_record` marks it, then stops what is registered) takes no
            // new agent either: checked while registering, so none slips in between the two.
            let deleted = h.hub().log.closed();
            if !st.stopped() && !deleted {
                let open = OpenSession {
                    conn: conn.clone(),
                    steer: tx,
                    member: member.to_string(),
                    opened: now_ms(),
                    commands: None,
                    mode: Default::default(),
                    context: None,
                    call: None,
                };
                st.sessions.insert(key.clone(), open);
            }
            st.stopped() || deleted
        };
        // Cancelling (or deleting) stops every registered agent; one that started meanwhile stops here.
        if cancelled {
            conn.kill().await;
            return Err(Cancelled.into());
        }
        let ctl = Control::new(steer_rx, conn.steering, owner.clone());
        Ok((conn, rx, ctl))
    }

    /// The session is open and working: the watchdog follows it from now on.
    pub fn watch_session<H: Holder + ?Sized>(&self, h: &H, key: &SessionKey, attempt: i64) {
        let now = now_ms();
        h.hub().watch.lock().unwrap().insert(
            key.clone(),
            Watch { attempt, started_ms: now, last_ms: now, phase: MemberStatus::Thinking, ..Default::default() },
        );
    }

    /// Take back what `open_session` and `watch_session` set up, withdraw the decisions the
    /// session still waited on, and stop its agent. Entries a newer session of the same key put
    /// in place stay.
    pub async fn close_session<H: Holder + ?Sized>(
        &self,
        h: &H,
        owner: &Owner,
        conn: Option<&Arc<AcpConn>>,
        why: &str,
    ) {
        let key = &owner.session;
        {
            let mut watch = h.hub().watch.lock().unwrap();
            if watch.get(key).is_some_and(|w| w.attempt == owner.attempt) {
                watch.remove(key);
            }
        }
        let stopped = {
            let mut st = h.hub().st.lock().unwrap();
            let mine = match (st.sessions.get(key), conn) {
                (Some(registered), Some(conn)) => Arc::ptr_eq(&registered.conn, conn),
                _ => true,
            };
            if mine { st.sessions.remove(key).map(|s| s.conn) } else { None }
        };
        self.withdraw_owned(h, owner, why);
        if let Some(conn) = stopped.or_else(|| conn.cloned()) {
            conn.kill().await;
        }
    }
}

/// Whether the agent declared image input (`promptCapabilities.image`) when it started.
pub fn takes_images(conn: &AcpConn) -> bool {
    conn.capabilities["promptCapabilities"]["image"] == true
}

/// Swallow the history a `session/load` replays. Updates may trail the response, so wait until
/// the agent has been quiet for a moment; anything it asks meanwhile is declined. The last command
/// list among them is not history but what the session offers now: it is put back for whoever
/// reads the session next to record (`Sessions::record_commands`).
async fn drain_replay(conn: &AcpConn, rx: &mut mpsc::UnboundedReceiver<Incoming>) {
    let quiet = Duration::from_millis(500);
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    let mut commands = None;
    while tokio::time::Instant::now() < until {
        match tokio::time::timeout(quiet, rx.recv()).await {
            Ok(Some(n @ Incoming::Notification { .. })) => {
                if let Incoming::Notification { params, .. } = &n
                    && params["update"]["sessionUpdate"] == "available_commands_update"
                {
                    commands = Some(n);
                }
            }
            Ok(Some(Incoming::Request { id, .. })) => {
                let _ = conn.respond_error(id, "session is still loading").await;
            }
            Ok(Some(Incoming::Closed)) | Ok(None) | Err(_) => break,
        }
    }
    if let Some(commands) = commands {
        conn.put_back(commands);
    }
}

/// How long Codex may take to let go of a session whose process just stopped.
const WRITER_GONE: Duration = Duration::from_secs(15);

/// Codex refuses to load a thread another process of its still writes (`thread_active_writer`).
fn held_by_a_writer(err: &anyhow::Error) -> bool {
    format!("{err:#}").contains("thread_active_writer")
}

/// Go back into session `sid` (`session/load` with `params`): its replayed history swallowed, and
/// the reply naming the session, which `session/load` does not.
pub async fn load_session(
    conn: &AcpConn,
    rx: &mut mpsc::UnboundedReceiver<Incoming>,
    params: Value,
    sid: &str,
) -> Result<Value> {
    let give_up = tokio::time::Instant::now() + WRITER_GONE;
    let r = loop {
        match conn.request("session/load", params.clone()).await {
            // The agent process that had the session is still letting go of it.
            Err(err) if held_by_a_writer(&err) && tokio::time::Instant::now() < give_up => {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            r => break r?,
        }
    };
    drain_replay(conn, rx).await;
    conn.read_quota();
    let mut session = if r.is_object() { r } else { json!({}) };
    session["sessionId"] = json!(sid);
    Ok(session)
}

pub async fn new_session(
    conn: &AcpConn,
    rx: &mut mpsc::UnboundedReceiver<Incoming>,
    cwd: &Path,
    opening: &Opening,
) -> Result<Value> {
    let r = conn.request("session/new", opening.new_params(cwd)).await?;
    r["sessionId"].as_str().context("session/new 没有返回 sessionId")?;
    conn.skip_startup_banner(rx, &r).await;
    conn.read_quota();
    Ok(r)
}

impl Sessions {
    /// The opening of a member's session. `http` says whether its agent reaches HTTP MCP servers
    /// (`Profile::takes_http_mcp`); `system` is the system layer: Janus's instructions for this
    /// session, then the person's standing rules. Claude Code takes it in
    /// `_meta.systemPrompt.append`, Pi from Janus's launcher (`Opening::at_launch`); Codex has it
    /// in its process environment already (`member_spec`).
    pub fn opening<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        m: &Member,
        http: bool,
        extra: Vec<Value>,
        system: Option<&str>,
    ) -> Opening {
        let bundle = self.dirs(h).bundle(&m.id);
        let (items, given_apart) = self.routed_items(h, m);
        let launch = janus_library::launch(m.kind, &items, http, &bundle, self.tools_server(h, seat));
        let own_server = m.kind.own_server(&h.hub().id);
        // Janus's words call its tools `janus.<tool>`.
        let named = (own_server != "janus" && !extra.is_empty()).then(|| {
            tr!(
                h.hub().lang,
                "Janus 的工具在 MCP 服务器 `{own_server}` 上：文中写的 `janus.<工具>` 就是 `{own_server}.<工具>`。",
                "Janus's tools are on the MCP server `{own_server}`: where a text says `janus.<tool>`, call `{own_server}.<tool>`."
            )
        });
        let system = system.map(|s| [Some(s), named.as_deref()].into_iter().flatten().collect::<Vec<_>>().join("\n\n"));
        let mut meta = launch.meta;
        m.kind.driver().open_meta(&mut meta, system.as_deref());
        for (key, on) in m.kind.profile().opening_mode(&m.session).map_or(&[][..], |mode| mode.meta) {
            meta[*key] = json!(on);
        }
        let mut mcp_servers = launch.mcp_servers;
        mcp_servers.extend(extra);
        mcp_servers.extend(self.computer_use(h, seat, m));
        let mut resources = launch.delivered;
        resources.extend(given_apart);
        Opening { mcp_servers, own_server, meta, resources }
    }
}

/// The control values a session of this member opens with: exactly what its employee chose. Read
/// subtasks get no override; they run in a disposable snapshot whatever the mode.
pub(crate) fn session_values(m: &Member) -> Value {
    match &m.session {
        Value::Object(o) => Value::Object(o.clone()),
        _ => json!({}),
    }
}

/// Apply the employee's model, effort and session controls (permission mode and whatever else its
/// agent declares). Returns what was applied, so the attempt records the exact settings it ran with.
// @project-doc docs/interfaces/20261031-acp_integration.md#settings
pub async fn configure_session(conn: &AcpConn, session: &Value, m: &Member) -> Result<Value> {
    let sid = session["sessionId"].as_str().unwrap_or_default();
    // What the agent lists, and the same with the mode the session keeps as it opened.
    let options = |session: &Value| {
        let listed = janus_agents::session_options::session_options(session);
        let mut opts = listed.clone();
        janus_agents::plan_mode::for_opening(&mut opts, m.kind, &m.session);
        (listed, opts)
    };
    let (mut listed, mut opts) = options(session);
    let mut applied = json!({ "controls": {} });
    for (cat, want, required) in [("model", m.model.as_str(), true), ("effort", m.effort.as_str(), false)] {
        let opt = opts[cat].clone();
        if opt.is_null() {
            continue;
        }
        let current = opt["current"].as_str().unwrap_or_default();
        if want.is_empty() || want == current {
            applied[cat] = json!(current);
            continue;
        }
        if !opt["options"].as_array().is_some_and(|o| o.iter().any(|x| x["value"] == want)) {
            if required {
                bail!("{} 不提供模型 {want}，请在数字员工设置中重新选择", m.agent_name);
            }
            applied[cat] = json!(current);
            continue;
        }
        match conn
            .request("session/set_config_option", json!({ "sessionId": sid, "configId": opt["id"], "value": want }))
            .await
        {
            Ok(r) => {
                applied[cat] = json!(want);
                // A model switch can change what else is on offer (Claude Code drops Auto on some models).
                if r["configOptions"].is_array() {
                    (listed, opts) = options(&r);
                }
            }
            Err(err) if required => return Err(err.context(format!("设置模型 {want} 失败"))),
            Err(_) => applied[cat] = json!(current),
        }
    }
    let wants = session_values(m);
    for c in opts["controls"].as_array().cloned().unwrap_or_default() {
        let id = c["id"].as_str().unwrap_or_default();
        let current = c["current"].clone();
        let mut want = wants.get(id).cloned().unwrap_or(Value::Null);
        // A session that starts in a plan mode nobody chose (the agent's own default) moves to the first other option.
        if want.is_null() && janus_agents::session_options::is_plan_value(&current) {
            want = c["options"][0]["value"].clone();
        }
        let offered = match &want {
            Value::Bool(_) => c["type"] == "boolean",
            Value::String(_) => c["options"].as_array().is_some_and(|o| o.iter().any(|x| x["value"] == want)),
            _ => false,
        };
        if want.is_null() || want == current || !offered {
            if c["permission"] == true || !want.is_null() {
                applied["controls"][id] = current;
            }
            continue;
        }
        let res = set_control_value(conn, sid, &c, &want).await;
        applied["controls"][id] = if res.is_ok() { want } else { current };
    }
    // A mode kept as it opened (`AT_OPENING`) covers the one the agent has the session in: not a plan mode either.
    let covered = |c: &&Value| {
        let over = |o: &Value| o["id"] == c["id"] && o["via"] == janus_agents::session_options::AT_OPENING;
        c["category"] == "mode" && opts["controls"].as_array().is_some_and(|a| a.iter().any(over))
    };
    if !janus_agents::plan_mode::plans(&wants)
        && let Some(c) = listed["controls"].as_array().and_then(|a| a.iter().find(covered))
        && janus_agents::session_options::is_plan_value(&c["current"])
        && let Err(err) = set_control_value(conn, sid, c, &c["options"][0]["value"]).await
    {
        bail!("关闭 {} 的 {} 失败：{err}", m.agent_name, str_of_value(&c["name"], "mode"));
    }
    // Plan toggles are switched off (Codex will not pursue /goal in a plan mode).
    for t in opts["planToggles"].as_array().cloned().unwrap_or_default() {
        if let Some(off) = janus_agents::session_options::plan_off_value(&t) {
            let id = t["id"].as_str().unwrap_or_default();
            if let Err(err) = conn
                .request("session/set_config_option", json!({ "sessionId": sid, "configId": id, "value": off }))
                .await
            {
                bail!("关闭 {} 的 {} 失败：{err}", m.agent_name, str_of_value(&t["name"], id));
            }
        }
    }
    if let Some(mode) = opts["controls"].as_array().and_then(|a| a.iter().find(|c| c["category"] == "mode")) {
        applied["mode"] = applied["controls"][mode["id"].as_str().unwrap_or_default()].clone();
    }
    applied["label"] = json!(applied_label(&opts, &applied["controls"]));
    Ok(applied)
}

/// Switches control `c` of session `sid`, as the agent lists it, to `value`.
async fn set_control_value(conn: &AcpConn, sid: &str, c: &Value, value: &Value) -> Result<Value> {
    if c["via"] == "mode" {
        return conn.request("session/set_mode", json!({ "sessionId": sid, "modeId": value })).await;
    }
    conn.request("session/set_config_option", json!({ "sessionId": sid, "configId": c["id"], "value": value })).await
}

pub(crate) fn str_of_value<'a>(v: &'a Value, fallback: &'a str) -> &'a str {
    v.as_str().filter(|s| !s.is_empty()).unwrap_or(fallback)
}

/// "Agent · Plan 关闭": the permission controls a session actually runs with, by display name.
pub(crate) fn applied_label(opts: &Value, values: &Value) -> String {
    janus_agents::session_options::session_label(
        values,
        opts["controls"].as_array().map(Vec::as_slice).unwrap_or_default(),
    )
}

/// What limits this session, as shown with the attempt: only the agent's own permission mode.
pub fn enforcement(applied: &Value) -> String {
    let mode = match applied["label"].as_str() {
        Some(l) if !l.is_empty() => format!("权限 {l}"),
        _ => "Agent 没有权限模式".into(),
    };
    format!("{mode}：直接在工作目录中执行，能做什么由 Agent 的权限模式决定")
}

impl Sessions {
    /// The places of a run or chat (`Layout::record`).
    pub fn dirs<H: Holder + ?Sized>(&self, h: &H) -> janus_base::layout::RecordDirs {
        h.dirs(&self.k.cfg.layout)
    }

    /// A seat for an agent of `run` (`owner`'s session), waiting in line as `asker` when every
    /// seat is taken: the idlest session is asked to close, and the agent's status says it waits.
    /// A run cancelled or deleted meanwhile stops waiting.
    pub async fn take_seat<H: Holder + ?Sized>(
        &self,
        h: &H,
        owner: &Owner,
        member: &str,
        asker: Asker,
    ) -> Result<Seat> {
        let mut line = match self.seats.take(asker) {
            Ok(seat) => return Ok(seat),
            Err(line) => line,
        };
        let subtask = match &owner.session {
            SessionKey::Subtask(t) => t.as_str(),
            SessionKey::Lead => "",
        };
        let seats = self.seats.cap() as u64;
        let attempt = (owner.attempt > 0).then_some(owner.attempt);
        let mut e = status_ev(member, MemberStatus::WaitingForSeat, StatusNote::SeatsFull, seats)
            .subtask(subtask)
            .also(json!({ "seats": seats }));
        e.attempt = attempt;
        self.emit(h, e);
        self.k.tell(Happened::SeatWanted);
        // The wait is timed from its own `member.status`: a restart ends it, and the session
        // waits anew, from a new one, once it opens again.
        let since = now_ms();
        let notice = tokio::time::sleep(self.cfg.wait_notice_after);
        tokio::pin!(notice);
        let watched = h.tells_waits();
        let mut told = false;
        let seat_waited = |text: String, data: Value| {
            let mut e = ev(EventKind::MemberSeatWaited, Actor::Janus, text).subtask(subtask).to(Actor::User).data(data);
            e.attempt = attempt;
            e
        };
        let who = if subtask.is_empty() { "负责人".to_string() } else { subtask.to_string() };
        loop {
            tokio::select! {
                seat = &mut line => {
                    // Told it waited: the entry goes once it has its seat.
                    if told {
                        let data = json!({ "member": member, "resolved": true });
                        self.emit(h, seat_waited(zh!("{who} 等到了 Agent 空位"), data));
                    }
                    return seat.map_err(|_| anyhow!("Janus 正在退出"));
                }
                () = &mut notice, if watched && !told => {
                    told = true;
                    let waited = now_ms() - since;
                    let text = zh!("{who} 等 Agent 空位已 {}", janus_base::text::span(waited, janus_base::lang::Lang::Zh));
                    self.emit(h, seat_waited(text, json!({ "member": member, "waitedMs": waited, "seats": seats })));
                }
                () = tokio::time::sleep(SEAT_RETRY) => {
                    let gone = h.hub().st.lock().unwrap().stopped() || h.hub().log.closed();
                    if gone {
                        return Err(Cancelled.into());
                    }
                    // A session may have gone idle since.
                    self.k.tell(Happened::SeatWanted);
                }
            }
        }
    }

    pub fn record_session_prompt<H: Holder + ?Sized>(
        &self,
        h: &H,
        ctx: &Ctx<'_>,
        sid: &str,
        channel: PromptChannel,
        prompt: &str,
    ) {
        self.emit(
            h,
            ev(EventKind::SessionPrompt, Actor::Janus, channel.label())
                .to(Actor::of(ctx.member))
                .scope(ctx.subtask, ctx.attempt)
                .data(json!({ "channel": channel, "session": sid, "prompt": prompt })),
        );
    }
}

/// How often one waiting for a seat looks again for an idle session to close.
const SEAT_RETRY: Duration = Duration::from_secs(10);
