//! What flow tests share, the service's and goal runs' own: a team of scripted agents
//! (testdata/fake_acp.py) in a scratch repository, served on a local port as a real Janus serves
//! one, so the agents call the `janus` tools over HTTP; and the waits and calls every flow uses.
//! What serves the sessions is the test's (`Serving`): the whole service, or goal runs alone.

use crate::Runs;
use anyhow::Result;
use janus_base::util::now_ms;
use janus_kernel::http::HasKernel;
use janus_kernel::records::RecordsDb;
use janus_model::record::LogOwner;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::session::SessionKey;
use janus_session::action::{ActionRequest, RecordAction};
use janus_session::hub::Hub;
use janus_session::mcp::session_token;
use janus_store::ConfigKind;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// What serves the sessions of a flow test: goal runs, and the `janus` server their agents call.
pub trait Serving: HasKernel + Send + Sync {
    /// The goal runs.
    fn goal_runs(&self) -> Arc<Runs>;

    /// The secret the tokens of live record `id`'s sessions derive from; empty while it has none.
    fn secret(&self, id: &str) -> String;

    /// One MCP request to the `janus` server from the session in `seat` of live record `id`, let
    /// in by `token`.
    fn janus(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        req: Value,
    ) -> impl Future<Output = Result<Option<Value>>> + Send;

    /// One MCP request to the library's router from the session in `seat` of live record `id`,
    /// let in by `token`.
    fn routed(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        req: Value,
    ) -> impl Future<Output = Result<Option<Value>>> + Send;
}

impl<T: Serving> Serving for Arc<T> {
    fn goal_runs(&self) -> Arc<Runs> {
        (**self).goal_runs()
    }

    fn secret(&self, id: &str) -> String {
        (**self).secret(id)
    }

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
}

/// A flow test's scene: what serves it, and the folder of its scripted agents (`fake/`, with
/// their script and the log of what they did) beside the team's repository.
pub trait Stage {
    type App: Serving;

    fn app(&self) -> &Self::App;

    fn dir(&self) -> &Path;

    /// What the scripted agent has logged so far (`fake/calls.log`), empty before its first line.
    fn calls(&self) -> String {
        std::fs::read_to_string(self.dir().join("fake/calls.log")).unwrap_or_default()
    }
}

/// A scratch folder for test `name`: the scripted agents' folder with `script`, and a git
/// repository with one commit, the team's folder. Returns both.
pub fn scene(name: &str, script: Value) -> (PathBuf, PathBuf) {
    let dir = janus_base::testkit::scratch::dir(&format!("flow-{name}"));
    let (repo, fake) = (dir.join("repo"), dir.join("fake"));
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&fake).unwrap();
    std::fs::write(fake.join("script.json"), script.to_string()).unwrap();
    sh(&repo, &["init", "-q"]);
    // Accepting a run commits as the repository's own identity.
    sh(&repo, &["config", "user.name", "t"]);
    sh(&repo, &["config", "user.email", "t@t"]);
    std::fs::write(repo.join("README.md"), "test\n").unwrap();
    sh(&repo, &["add", "-A"]);
    sh(&repo, &["commit", "-q", "-m", "init"]);
    (dir, repo)
}

/// The scripted agent (through the stand-in Claude Code runtime) and team `ws` in `repo` of
/// `members`: (employee id, writable), the first one leads.
pub fn cast(app: &impl HasKernel, dir: &Path, repo: &Path, members: &[(&str, bool)]) {
    let db = &app.kernel().db;
    // What a check of the fake agent reads: whether a member writes follows from its mode.
    let modes: Vec<Value> =
        ["read-only", "ask", "agent", "full"].iter().map(|v| json!({ "value": v, "name": v })).collect();
    let fake = dir.join("fake");
    db.put_config(ConfigKind::Agent, "fake", &janus_agents::testkit::test_agent("fake", "claude", json!({
        "name": "Fake",
        "env": { "FAKE_DIR": fake.to_string_lossy() },
        "options": { "controls": [{ "id": "mode", "name": "Mode", "category": "mode", "type": "select", "via": "config", "current": "ask", "permission": true, "options": modes }] }
    })), now_ms()).unwrap();
    for (i, (id, writable)) in members.iter().enumerate() {
        let session = if *writable { json!({}) } else { json!({ "mode": "read-only" }) };
        let employee =
            janus_library::testkit::test_employee(id, json!({ "agent": "fake", "lead": i == 0, "session": session }));
        db.put_config(ConfigKind::Employee, id, &employee, now_ms()).unwrap();
    }
    let ms: Vec<Value> = members.iter().map(|(id, _)| json!({ "employee": id })).collect();
    db.put_config(
        ConfigKind::Team,
        "ws",
        &json!({
            "id": "ws", "name": "ws", "path": repo.canonicalize().unwrap(), "lead": members[0].0, "members": ms, "sharedContext": "", "aboutYou": true,
            // Off here, so a consolidation is told the runs only; `memory_commits` turns it on.
            "readCommits": false
        }),
        now_ms(),
    )
    .unwrap();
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

/// Goal runs exit as a process that ends does: their agents are killed and they read and write
/// the database no more, so a restart can make new ones over the same home.
pub async fn stop_runs(runs: &Runs) {
    janus_store::testkit::detach(&runs.k.db);
    for run in janus_session::testkit::drain(&runs.registry) {
        stop_hub(&run.hub).await;
    }
}

/// What a process that ends leaves of `hub`: its agents killed, its servers closed.
pub async fn stop_hub<X>(hub: &Hub<X>) {
    let conns: Vec<_> = hub.st.lock().unwrap().sessions.drain().map(|(_, s)| s.conn).collect();
    for c in conns {
        c.kill().await;
    }
    hub.router.close();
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
    let out = std::process::Command::new("git").args(["branch", "--show-current"]).current_dir(repo).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

pub fn sh(cwd: &Path, args: &[&str]) {
    janus_base::testkit::git(cwd, args);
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

pub fn status(app: &impl HasKernel, run: &str) -> String {
    let row = app.kernel().db.record(run).unwrap().unwrap();
    serde_json::to_value(row).unwrap()["status"].as_str().unwrap().to_string()
}

/// Wait for a delivery: its event, then the run's stored status, which is set just after the
/// event, so a test that only saw the event may still read the status from before.
pub async fn wait_delivered(app: &impl HasKernel, run: &str) {
    wait_until(app, run, "delivery", |e| has(e, "run.delivered")).await;
    wait_status(app, run, "delivered").await;
}

/// Wait for the run's stored status.
pub async fn wait_status(app: &impl HasKernel, run: &str, want: &str) {
    if settle(app, Duration::from_secs(60), || status(app, run) == want).await {
        return;
    }
    panic!("{run} is {} and not {want}", status(app, run));
}

/// Start a run and play its lead: submit `subtasks` as one orchestration through the board.
/// The scripted lead keeps working until `finish_lead`.
/// A real lead submits from its open session, so its agent already holds a seat when the
/// subtasks ask for theirs: the orchestration waits for that, not just for the lead's token.
pub async fn start(h: &impl Stage, subtasks: Value) -> String {
    let runs = h.app().goal_runs();
    let new = crate::orchestrator::NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() };
    let run = runs.create_run(new).await.unwrap();
    let open = settle(h.app(), Duration::from_secs(60), || {
        runs.run(&run).is_some_and(|r| r.hub.st.lock().unwrap().sessions.contains_key(&SessionKey::Lead))
    })
    .await;
    assert!(open, "the lead's session of {run} never opened");
    let (text, err) = tool(h.app(), &run, "lead", "orchestrate", json!({ "subtasks": subtasks })).await;
    assert!(!err, "{text}");
    run
}

/// The scripted lead (Claude Code) was already told how to wait in its own way and has done
/// nothing since: its `wait` holds as any lead's does (`NativeWait`).
pub fn holding_lead(h: &impl Stage, run: &str) {
    h.app().goal_runs().run(run).unwrap().tell_lead_rests(true);
}

pub fn finish_lead(h: &impl Stage) {
    release(h, "lead-go", "目标已完成");
}

/// Let the scripted agent go on past file `name` it waits for in its folder, with `text`, what it
/// says next. Put in place whole: it reads the file as soon as it is there.
pub fn release(h: &impl Stage, name: &str, text: &str) {
    let (fake, part) = (h.dir().join("fake"), h.dir().join(format!("fake/{name}.part")));
    std::fs::write(&part, text).unwrap();
    std::fs::rename(&part, fake.join(name)).unwrap();
}

pub fn subtask(id: &str, member: &str, extra: Value) -> Value {
    let mut t =
        json!({ "id": id, "title": id, "description": id, "member": member, "accept": [format!("{id} 的结果写清楚")] });
    for (k, v) in extra.as_object().unwrap() {
        t[k] = v.clone();
    }
    t
}

pub fn subtask_event(evs: &[Event], kind: &str, subtask: &str) -> bool {
    evs.iter().any(|e| e.kind == kind && e.subtask.as_deref() == Some(subtask))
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
            for s in servers.iter().filter(|s| s["name"] == "janus") {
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

/// The goal run `goal` in team `ws`, made as the person makes one.
pub async fn new_run(app: &impl Serving, goal: &str) -> String {
    let new = crate::orchestrator::NewRun { goal: goal.into(), team: "ws".into(), ..Default::default() };
    app.goal_runs().create_run(new).await.unwrap()
}

/// Wait until goal run `run` is at work in memory.
pub async fn wait_live(app: &impl Serving, run: &str) {
    for _ in 0..300 {
        if app.goal_runs().run(run).is_some_and(|r| r.hub.st.lock().unwrap().status == RecordStatus::Running) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("{run} did not start: {}", status(app, run));
}

/// A person's action on live goal run `run` of `app`.
pub fn act_on(app: &impl Serving, run: &str, a: Value) {
    let runs = app.goal_runs();
    runs.action(&runs.run(run).unwrap(), &action_of(a)).unwrap();
}

/// What `run.interrupted` said a restart leaves the run to (`data.after`).
pub fn left_to(app: &impl HasKernel, run: &str) -> String {
    let log = events(app, run);
    let last = log.iter().rev().find(|e| e.kind == "run.interrupted").expect("interrupted");
    last.data.as_ref().unwrap()["after"].as_str().unwrap().to_string()
}

/// Wait until the lead of goal run `run` is between turns.
pub async fn lead_idle(app: &impl Serving, run: &str) {
    for _ in 0..100 {
        if app.goal_runs().run(run).is_some_and(|r| !r.hub.st.lock().unwrap().main.in_turn()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A run of one subtask, done and delivered.
pub async fn delivered_run(h: &impl Stage) -> String {
    let run = start(h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(h.app(), &run, "T1", |e| has(e, "subtask.succeeded")).await;
    finish_lead(h);
    wait_delivered(h.app(), &run).await;
    run
}

/// The folder goal run `run` works in.
pub fn cwd_of(h: &impl Stage, run: &str) -> PathBuf {
    let row = h.app().kernel().db.record(run).unwrap().unwrap();
    PathBuf::from(serde_json::to_value(row).unwrap()["workdir"].as_str().unwrap())
}

/// `employee` runs on a Pi agent with the scripted agent behind it.
pub fn on_pi(h: &impl Stage, employee: &str) {
    let fake = h.dir().join("fake");
    let pi = janus_agents::testkit::test_agent(
        "pi",
        "pi",
        json!({ "name": "Pi", "env": { "FAKE_DIR": fake.to_string_lossy() }, "options": { "controls": [] } }),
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

/// The lead's quiet spell began long ago, as the watchdog sees it.
pub fn quiet_long(run: &crate::orchestrator::Run) {
    run.hub.with_watch(&SessionKey::Lead, 0, |w| w.last_ms = now_ms() - 3_600_000);
}

/// What followed each failed attempt of `id` (`attempt.failed` `data.next`).
pub fn after_failures(evs: &[Event], id: &str) -> Vec<String> {
    evs.iter()
        .filter(|e| e.kind.as_str() == "attempt.failed" && e.subtask.as_deref() == Some(id))
        .map(|e| e.data.as_ref().unwrap()["next"].as_str().unwrap().to_string())
        .collect()
}

/// The commit `repo`'s checked-out branch is at.
pub fn head(repo: &Path) -> String {
    let out = std::process::Command::new("git").args(["rev-parse", "HEAD"]).current_dir(repo).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// What git printed for `args` in `dir`, whether or not it succeeded.
pub fn git_out(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git").args(args).current_dir(dir).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A merge back to the branch as an event's data says: its state and its note.
pub fn merge_of(d: &Value) -> (String, String) {
    (d["merge"]["state"].as_str().unwrap_or("").into(), d["merge"]["note"].as_str().unwrap_or("").into())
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
