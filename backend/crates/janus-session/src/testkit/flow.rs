//! What flow tests share, the service's and each feature package's own: a project of scripted
//! agents (testdata/fake_acp.py) in a scratch repository, served on a local port as a real Janus
//! serves one, so the agents call the `janus` tools over HTTP; and the waits and calls every flow
//! uses. What serves the sessions is the test's (`Serving`): the whole service, or one feature
//! alone; what only goal runs' flows use is `janus_runs::testkit::flow`.

use crate::action::{ActionRequest, RecordAction};
use crate::hub::Hub;
use crate::mcp::session_token;
use crate::serve::{SessionServers, janus, routed};
use anyhow::Result;
use axum::Router;
use janus_base::paths::Written;
use janus_base::process::Start;
use janus_base::sys::RealPath;
use janus_base::util::now_ms;
use janus_kernel::http::HasKernel;
use janus_kernel::records::RecordsDb;
use janus_model::record::LogOwner;
use janus_model::record::log::Event;
use janus_model::run::origin::NewGoal;
use janus_model::session::SessionKey;
use janus_model::who::Who;
use janus_store::ConfigKind;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// What serves the sessions of a flow test: the `janus` server their agents call, and the
/// library's router, as the part under test serves them (`SessionServers`).
pub trait Serving: SessionServers + HasKernel {
    /// The secret the tokens of live record `id`'s sessions derive from; empty while it has none.
    fn secret(&self, id: &str) -> String;
}

impl<T: Serving> Serving for Arc<T> {
    fn secret(&self, id: &str) -> String {
        (**self).secret(id)
    }
}

/// A flow test's scene: what serves it, and the folder of its scripted agents (`fake/`, with
/// their script and the log of what they did) beside the project's repository.
pub trait Stage {
    type App: Serving;

    fn app(&self) -> &Self::App;

    fn dir(&self) -> &Path;

    /// What the scripted agent has logged so far (`fake/calls.log`), empty before its first line.
    fn calls(&self) -> String {
        std::fs::read_to_string(self.dir().join("fake/calls.log")).unwrap_or_default()
    }
}

/// What happened, printed when the test fails (each harness calls it as it is dropped): every
/// record's events, and what the scripted agents logged. Read from the database in `dir` itself:
/// the harness's own service has let go of it once the test restarted (`janus_store::testkit::detach`).
pub fn show_if_failed(dir: &Path) {
    let layout = janus_base::layout::Layout::new(dir.to_path_buf());
    if !std::thread::panicking() || !layout.db().exists() {
        return;
    }
    let Ok((db, ())) = janus_store::Db::open_with(&layout, |_, _| Ok(())) else { return };
    for kind in janus_model::record::RecordKind::ALL {
        for record in db.records(kind).unwrap_or_default() {
            println!("== {} ({:?})", record.id, record.status);
            for e in db.events(&record.id, 0).unwrap_or_default() {
                let data = e.data.map(|d| d.to_string()).unwrap_or_default();
                println!("#{} {} {} {} {:?} {} {data:.300}", e.seq, e.ts, e.kind, e.actor, e.subtask, e.text);
            }
        }
    }
    println!("== calls.log\n{}", std::fs::read_to_string(dir.join("fake/calls.log")).unwrap_or_default());
}

/// A file of the person's in `scene`'s repository that they have not committed.
pub const LEFT_OPEN: &str = "left-open.txt";

/// Make `dir` a git repository that is the same on every computer. Its settings are its own, since the scripted
/// agents' git does not read the person's: accepting a run commits as this identity, the branch is `main`, and
/// files are checked out as they were committed (Git for Windows writes `\r\n` otherwise).
pub fn init_repo(dir: &Path) {
    sh(dir, &["init", "-q", "-b", "main"]);
    let line_ends = janus_base::git::AS_STORED.iter().filter_map(|s| s.split_once('='));
    for (name, value) in [("user.name", "t"), ("user.email", "t@t")].into_iter().chain(line_ends) {
        sh(dir, &["config", name, value]);
    }
}

/// A scratch folder for test `name`: the scripted agents' folder with `script`, and a git
/// repository with one commit, the project's folder. Returns both. The person has a file there they
/// have not committed (`LEFT_OPEN`), so a team works in a copy; without it, in the folder itself.
pub fn scene(name: &str, script: Value) -> (PathBuf, PathBuf) {
    let dir = janus_base::testkit::scratch::dir(&format!("flow-{name}"));
    let (repo, fake) = (dir.join("repo"), dir.join("fake"));
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&fake).unwrap();
    std::fs::write(fake.join("script.json"), script.to_string()).unwrap();
    init_repo(&repo);
    std::fs::write(repo.join("README.md"), "test\n").unwrap();
    sh(&repo, &["add", "-A"]);
    sh(&repo, &["commit", "-q", "-m", "init"]);
    std::fs::write(repo.join(LEFT_OPEN), "mine\n").unwrap();
    (dir, repo)
}

/// The scripted agent (through the stand-in Claude Code runtime) and project `ws` in `repo` of
/// team `WS_TEAM` of `members`: (employee id, writable), the first one leads; a lead alone gets a
/// `mate`, so it is a team.
pub fn cast(app: &impl HasKernel, dir: &Path, repo: &Path, members: &[(&str, bool)]) {
    let db = &app.kernel().db;
    let alone = [members[0], ("mate", false)];
    let members = if members.len() == 1 { &alone[..] } else { members };
    // What a check of the fake agent reads: whether a member writes follows from its mode.
    let modes: Vec<Value> =
        ["read-only", "ask", "agent", "full"].iter().map(|v| json!({ "value": v, "name": v })).collect();
    let fake = dir.join("fake");
    db.put_config(ConfigKind::Agent, "fake", &janus_agents::testkit::test_agent("fake", "claude", json!({
        "name": "Fake",
        "env": { "FAKE_DIR": fake.written() },
        "options": { "controls": [{ "id": "mode", "name": "Mode", "category": "mode", "type": "select", "via": "config", "current": "ask", "permission": true, "options": modes }] }
    })), now_ms()).unwrap();
    for (i, (id, writable)) in members.iter().enumerate() {
        let session = if *writable { json!({}) } else { json!({ "mode": "read-only" }) };
        let employee =
            janus_library::testkit::test_employee(id, json!({ "agent": "fake", "lead": i == 0, "session": session }));
        db.put_config(ConfigKind::Employee, id, &employee, now_ms()).unwrap();
    }
    let ms: Vec<Value> = members.iter().map(|(id, _)| json!({ "employee": id })).collect();
    let team = json!({ "id": WS_TEAM, "name": "ws", "lead": { "employee": members[0].0 }, "seats": ms });
    db.put_config(ConfigKind::Preset, WS_TEAM, &team, now_ms()).unwrap();
    db.put_config(
        ConfigKind::Project,
        "ws",
        &json!({
            "id": "ws", "name": "ws", "path": repo.real_path().unwrap(), "who": { "agent": "fake" },
            "sharedContext": "", "aboutYou": true,
            // Off here, so a consolidation is told the runs only; `memory_commits` turns it on.
            "readCommits": false
        }),
        now_ms(),
    )
    .unwrap();
}

/// The team preset `cast` makes of its members.
pub const WS_TEAM: &str = "ws-team";

/// It, as who work goes to.
pub fn ws_team() -> Who {
    Who::Preset(WS_TEAM.into())
}

/// `goal` for that team in project `ws`, as the person gives one.
pub fn ws_goal(goal: &str) -> NewGoal {
    NewGoal { goal: goal.into(), project: "ws".into(), who: ws_team(), ..NewGoal::default() }
}

/// A free local port to serve on, and its address, which the MCP URLs handed to agents name.
pub fn local_port() -> (std::net::TcpListener, String) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    (listener, addr)
}

/// Serve `router` on `listener` until the test ends.
pub fn serve(listener: std::net::TcpListener, router: axum::Router) {
    tokio::spawn(async move {
        let listener = tokio::net::TcpListener::from_std(listener).unwrap();
        let service = router.into_make_service_with_connect_info::<std::net::SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
}

/// What a process that ends leaves of `hub`: its agents killed, its servers closed. An agent
/// still being started is killed as it is ready (`Sessions::open_session` looks at the log, as when
/// a record is deleted): left alive, it would take what the next app's agent waits for.
pub async fn stop_hub<X>(hub: &Hub<X>) {
    hub.log.close();
    let conns: Vec<_> = hub.st.lock().unwrap().sessions.drain().map(|(_, s)| s.conn).collect();
    for c in conns {
        c.kill().await;
    }
    hub.router.close();
}

/// The sessions' MCP servers at the paths the service serves them at, answered by `app`: the
/// `janus` server and the library's router of a lead's and a subtask's session, for a record of
/// either owner. A test that serves one part alone serves these; the service's tests serve its
/// whole API.
pub fn mcp_router<S: Serving + 'static>(app: Arc<S>) -> Router {
    use axum::routing::post;
    Router::new()
        .route("/mcp/{owner}/{id}/{token}/lead", post(janus::<S>))
        .route("/mcp/{owner}/{id}/{token}/subtask/{subtask}", post(janus::<S>))
        .route("/mcp/{owner}/{id}/{token}/lead/tools", post(routed::<S>))
        .route("/mcp/{owner}/{id}/{token}/subtask/{subtask}/tools", post(routed::<S>))
        .with_state(app)
}

/// A request to act on a record, as the HTTP API reads it from its JSON body.
pub fn req(body: Value) -> ActionRequest {
    serde_json::from_value(body).expect("a valid action request")
}

/// An action on a live record, as `req` reads it.
pub fn action_of(body: Value) -> RecordAction {
    serde_json::from_value(body).expect("a valid action")
}

/// The branch checked out in `repo`.
pub fn git_branch(repo: &Path) -> String {
    let out =
        std::process::Command::new("git").args(["branch", "--show-current"]).current_dir(repo).start_output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

pub fn sh(cwd: &Path, args: &[&str]) {
    janus_base::testkit::git(cwd, args);
}

/// Commit in `scene`'s repository everything but what the person left open there.
pub fn commit_all(repo: &Path, message: &str) {
    sh(repo, &["add", "-A", "--", ".", &format!(":!{LEFT_OPEN}")]);
    sh(repo, &["commit", "-q", "-m", message]);
}

pub fn events(app: &impl HasKernel, run: &str) -> Vec<Event> {
    app.kernel().db.events(run, 0).unwrap()
}

/// Wait until `ok` holds, for `limit` at most: looking again as soon as an event is recorded or
/// a record's status changes, and every 50 ms for what has no signal (`calls.log`, a run's
/// state). Whether it came to hold.
pub async fn settle(app: &impl HasKernel, limit: Duration, mut ok: impl FnMut() -> bool) -> bool {
    let mut events = app.kernel().events.subscribe();
    let mut changes = app.kernel().changes.subscribe();
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        if ok() {
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::select! {
            _ = events.recv() => {}
            _ = changes.recv() => {}
            _ = tokio::time::sleep(Duration::from_millis(50)) => {}
        }
    }
}

pub async fn wait_until(app: &impl HasKernel, run: &str, what: &str, f: impl Fn(&[Event]) -> bool) {
    if settle(app, Duration::from_secs(60), || f(&events(app, run))).await {
        return;
    }
    let tail: Vec<String> = events(app, run)
        .iter()
        .rev()
        .take(25)
        .rev()
        .map(|e| format!("#{} {} {:?} {}", e.seq, e.kind, e.subtask, e.text))
        .collect();
    panic!("timed out waiting for {what}:\n{}", tail.join("\n"));
}

/// Wait until the scripted agent's `calls.log` has `line`, for example the step it took ("T3 slow"):
/// an attempt is on record as started before its agent reads the prompt, so the agent of an
/// attempt stopped right after `attempt.started` may not have taken its step yet, and the next
/// attempt takes it instead.
pub async fn wait_logged(h: &impl Stage, line: &str) {
    if settle(h.app(), Duration::from_secs(60), || h.calls().lines().any(|l| l == line)).await {
        return;
    }
    panic!("not logged: {line}\n{}", h.calls());
}

/// While it is there, the scripted agents asked to stop (TERM) wait before they exit, as an agent
/// slow to stop: what the service shows between its last event and leaving memory holds still.
pub fn hold_exit(h: &impl Stage, on: bool) {
    let gate = h.dir().join("fake/exit-hold");
    match on {
        true => std::fs::write(gate, "").unwrap(),
        false => std::fs::remove_file(gate).unwrap(),
    }
}

pub fn has(evs: &[Event], kind: &str) -> bool {
    evs.iter().any(|e| e.kind == kind)
}

/// How many of `evs` are of `kind`.
pub fn count(evs: &[Event], kind: &str) -> usize {
    evs.iter().filter(|e| e.kind == kind).count()
}

/// Whether the stand-in agent answered `text` (it replies `回复：<text>`).
pub fn replied(evs: &[Event], text: &str) -> bool {
    evs.iter().any(|e| e.kind.as_str() == "member.message" && e.text.contains(&format!("回复：{text}")))
}

pub fn status(app: &impl HasKernel, run: &str) -> String {
    let row = app.kernel().db.record(run).unwrap().unwrap();
    serde_json::to_value(row).unwrap()["status"].as_str().unwrap().to_string()
}

/// Wait for the run's stored status.
pub async fn wait_status(app: &impl HasKernel, run: &str, want: &str) {
    if settle(app, Duration::from_secs(60), || status(app, run) == want).await {
        return;
    }
    panic!("{run} is {} and not {want}", status(app, run));
}

/// Let the scripted agent go on past file `name` it waits for in its folder, with `text`, what it
/// says next. Put in place whole: it reads the file as soon as it is there.
pub fn release(h: &impl Stage, name: &str, text: &str) {
    let (fake, part) = (h.dir().join("fake"), h.dir().join(format!("fake/{name}.part")));
    std::fs::write(&part, text).unwrap();
    std::fs::rename(&part, fake.join(name)).unwrap();
}

/// The owner, id, token and seat in a session's MCP URL (`…/mcp/<owner>/<id>/<token>/lead[/tools]`
/// or `…/mcp/run/<run>/<token>/subtask/<id>[/tools]`): the credential a real client holds.
pub fn mcp_credential(url: &str) -> Option<(LogOwner, String, String, SessionKey)> {
    let rest = url.split("/mcp/").nth(1)?;
    let rest = rest.strip_suffix("/tools").unwrap_or(rest);
    let mut parts = rest.splitn(4, '/');
    let (owner, run, token, seat) = (LogOwner::parse(parts.next()?)?, parts.next()?, parts.next()?, parts.next()?);
    let seat = match seat {
        "lead" => SessionKey::Lead,
        subtask => SessionKey::Subtask(subtask.strip_prefix("subtask/")?.to_string()),
    };
    Some((owner, run.to_string(), token.to_string(), seat))
}

/// One MCP request from the session in `seat`, its response's `result`.
pub async fn mcp_as(app: &impl Serving, run: &str, seat: &SessionKey, method: &str, params: Value) -> Value {
    // A run that was just started or resumed gets its board token when its lead starts.
    settle(app, Duration::from_secs(60), || !app.secret(run).is_empty()).await;
    let token = session_token(&app.secret(run), seat);
    let req = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    app.janus(run, &token, seat, req).await.unwrap().unwrap()["result"].clone()
}

/// Call a `janus` tool from the session in `seat`.
pub async fn tool_as(app: &impl Serving, run: &str, seat: &SessionKey, name: &str, args: Value) -> (String, bool) {
    let r = mcp_as(app, run, seat, "tools/call", json!({ "name": name, "arguments": args })).await;
    (r["content"][0]["text"].as_str().unwrap_or("").to_string(), r["isError"] == true)
}

/// Call a `janus` tool as the lead (`lead`) or as the session of subtask `who`.
pub async fn tool(app: &impl Serving, run: &str, who: &str, name: &str, args: Value) -> (String, bool) {
    let seat = if who == "lead" { SessionKey::Lead } else { SessionKey::Subtask(who.to_string()) };
    tool_as(app, run, &seat, name, args).await
}

/// Extract the `(token, who)` credential handed to a session over ACP (`mcp [...]` in `calls.log`),
/// never reading `HubState::mcp_token` directly (`AGENTS.md` Rule 1).
pub async fn client_mcp_cred(h: &impl Stage, expected_who: &str) -> (String, SessionKey) {
    for _ in 0..200 {
        let content = h.calls();
        for line in content.lines().rev() {
            let Some(rest) = line.strip_prefix("mcp ") else { continue };
            let Ok(servers) = serde_json::from_str::<Vec<Value>>(rest) else { continue };
            for s in servers.iter().filter(|s| s["name"] != janus_library::MCP_ROUTER) {
                let Some((_, _, token, seat)) = mcp_credential(s["url"].as_str().unwrap_or_default()) else { continue };
                if seat.who() == expected_who {
                    return (token, seat);
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no MCP URL for {expected_who} in {}", h.calls());
}

/// Call a `janus` tool with the credential `token` a session holds.
pub async fn call_with_cred(
    app: &impl Serving,
    run: &str,
    token: &str,
    seat: &SessionKey,
    name: &str,
    args: Value,
) -> Result<(String, bool)> {
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": name, "arguments": args }
    });
    let r = app.janus(run, token, seat, req).await?.unwrap();
    Ok((r["result"]["content"][0]["text"].as_str().unwrap_or("").to_string(), r["result"]["isError"] == true))
}

/// What `run.interrupted` said a restart leaves the run to (`data.after`).
pub fn left_to(app: &impl HasKernel, run: &str) -> String {
    let log = events(app, run);
    let last = log.iter().rev().find(|e| e.kind == "run.interrupted").expect("interrupted");
    last.data.as_ref().unwrap()["after"].as_str().unwrap().to_string()
}

/// The folder goal run `run` works in.
pub fn cwd_of(h: &impl Stage, run: &str) -> PathBuf {
    let row = h.app().kernel().db.record(run).unwrap().unwrap();
    PathBuf::from(serde_json::to_value(row).unwrap()["workdir"].as_str().unwrap())
}

/// Another account the scripted agent runs on: Agent `id` of `kind`, checked.
pub fn account(h: &impl Stage, id: &str, kind: &str) {
    let fake = h.dir().join("fake");
    let agent = janus_agents::testkit::test_agent(
        id,
        kind,
        json!({ "env": { "FAKE_DIR": fake.written(), "FAKE_ACCOUNT": id } }),
    );
    h.app().kernel().db.put_config(ConfigKind::Agent, id, &agent, now_ms()).unwrap();
}

/// `employee` runs on Agent `agent` from its next record on.
pub fn on_agent(h: &impl Stage, employee: &str, agent: &str) {
    let db = &h.app().kernel().db;
    let mut r = db.get_config(ConfigKind::Employee, employee).unwrap().unwrap();
    r["agent"] = json!(agent);
    db.put_config(ConfigKind::Employee, employee, &r, now_ms()).unwrap();
}

/// Agent `account` of the scene has no quota left, or has some again.
pub fn quota_out(h: &impl Stage, account: &str, out: bool) {
    let file = h.dir().join(format!("fake/quota-{account}"));
    match out {
        true => std::fs::write(file, "").unwrap(),
        false => std::fs::remove_file(file).unwrap(),
    }
}

/// Agent `id` as it is stored now.
pub fn stored_agent(h: &impl Stage, id: &str) -> Value {
    h.app().kernel().db.get_config(ConfigKind::Agent, id).unwrap().unwrap()
}

/// The data of `kind`'s events, in order.
pub fn data_of(evs: &[Event], kind: &str) -> Vec<Value> {
    evs.iter().filter(|e| e.kind == kind).map(|e| e.data.clone().unwrap_or_default()).collect()
}

/// `employee` runs on a Pi agent with the scripted agent behind it.
pub fn on_pi(h: &impl Stage, employee: &str) {
    let fake = h.dir().join("fake");
    let pi = janus_agents::testkit::test_agent(
        "pi",
        "pi",
        json!({ "name": "Pi", "env": { "FAKE_DIR": fake.written() }, "options": { "controls": [] } }),
    );
    let db = &h.app().kernel().db;
    db.put_config(ConfigKind::Agent, "pi", &pi, now_ms()).unwrap();
    let mut r = db.get_config(ConfigKind::Employee, employee).unwrap().unwrap();
    r["agent"] = json!("pi");
    db.put_config(ConfigKind::Employee, employee, &r, now_ms()).unwrap();
}

/// Nothing the person sees carries the Pi runtime's startup banner.
pub fn no_banner(evs: &[Event]) -> bool {
    !evs.iter().any(|e| {
        e.text.contains("pi v0.0.0-fake") || e.data.as_ref().is_some_and(|d| d.to_string().contains("pi v0.0.0-fake"))
    })
}

/// The commit `repo`'s checked-out branch is at.
pub fn head(repo: &Path) -> String {
    let out = std::process::Command::new("git").args(["rev-parse", "HEAD"]).current_dir(repo).start_output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// What git printed for `args` in `dir`, whether or not it succeeded.
pub fn git_out(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git").args(args).current_dir(dir).start_output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Polls `check` for up to five seconds.
pub async fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    for _ in 0..250 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{what}");
}

/// The system layer the session of `subtask` (none: the lead's, or a Solo's one session) of
/// record `id` was opened with; empty before it opened.
pub fn layer(app: &impl HasKernel, id: &str, subtask: Option<&str>) -> String {
    events(app, id)
        .iter()
        .find(|e| {
            e.kind.as_str() == "session.prompt"
                && e.subtask.as_deref() == subtask
                && e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration")
        })
        .and_then(|e| e.data.as_ref().unwrap()["prompt"].as_str().map(str::to_owned))
        .unwrap_or_default()
}
