//! The flow tests' harness: an app served as a real Janus runs one, a team of scripted agents
//! (testdata/fake_acp.py) in a scratch repository, and the waits and calls every flow uses.

use super::*;
use crate::app::Configs;
use crate::engine::holding::Holding;
use crate::engine::holding::on_holding;
use janus_kernel::records::RecordsDb;
use janus_session::action::ActionRequest;

pub(super) struct Harness {
    pub(super) app: Arc<App>,
    pub(super) dir: PathBuf,
    pub(super) repo: PathBuf,
}

impl Harness {
    /// What the scripted agent has logged so far (`fake/calls.log`), empty before its first line.
    pub(super) fn calls(&self) -> String {
        std::fs::read_to_string(self.dir.join("fake/calls.log")).unwrap_or_default()
    }
}

/// A request to act on a run, as the HTTP API reads it from its JSON body.
pub(super) fn req(body: Value) -> ActionRequest {
    serde_json::from_value(body).expect("a valid action request")
}

/// An action on a live run, as `req` reads it.
pub(super) fn action_of(body: Value) -> janus_session::action::RecordAction {
    serde_json::from_value(body).expect("a valid action")
}

/// The branch checked out in `repo`.
pub(super) fn git_branch(repo: &Path) -> String {
    let out = std::process::Command::new("git").args(["branch", "--show-current"]).current_dir(repo).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

pub(super) fn sh(cwd: &Path, args: &[&str]) {
    janus_base::testkit::git(cwd, args);
}

/// `members`: (employee id, writable). The first one leads.
// @project-doc docs/operations/20261031-testing.md#harness
pub(super) fn harness(name: &str, members: &[(&str, bool)], script: Value) -> Harness {
    harness_with(name, members, script, |_| {})
}

/// An app over `dir` as a real Janus runs one: its routes served on a free local port, which the
/// MCP URLs it hands to agents point at, so the scripted agent calls the janus tools over HTTP as
/// a real one does. `set` changes some of its settings. Restarts in the tests make a new one.
pub(super) fn served_app(dir: &Path, set: impl FnOnce(&mut Configs)) -> Arc<App> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let app = test_app_with(dir, |cfg| {
        cfg.shared.addr = addr;
        set(cfg)
    });
    let served = app.clone();
    tokio::spawn(async move {
        let listener = tokio::net::TcpListener::from_std(listener).unwrap();
        let service = crate::api::router(served, crate::api::Via::Local)
            .into_make_service_with_connect_info::<std::net::SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    app
}

/// The service behind `app` exits, leaving what a process that ends leaves: its agents are killed
/// and it reads and writes the database no more. The real service's home lock lets a new one start
/// only then, so a restart in these tests stops the old `App` before making the new one.
pub(super) async fn stop(app: &App) {
    janus_store::testkit::detach(&app.k.db);
    for run in janus_session::testkit::drain(&app.runs.registry) {
        stop_hub(&run.hub).await;
    }
    // A chat's, a Loop's or a consolidation's agent too: one left running beside the new app's
    // took the same session after a restart, as no real restart does.
    for solo in janus_session::testkit::drain(&app.solos) {
        stop_hub(&solo.hub).await;
    }
}

async fn stop_hub<X>(hub: &janus_session::hub::Hub<X>) {
    let conns: Vec<_> = hub.st.lock().unwrap().sessions.drain().map(|(_, s)| s.conn).collect();
    for c in conns {
        c.kill().await;
    }
    hub.router.close();
}

/// `harness` with some of the app's settings changed by `set`.
pub(super) fn harness_with(
    name: &str,
    members: &[(&str, bool)],
    script: Value,
    set: impl FnOnce(&mut Configs),
) -> Harness {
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
    let app = served_app(&dir, set);
    // What a check of the fake agent reads: whether a member writes follows from its mode.
    let modes: Vec<Value> =
        ["read-only", "ask", "agent", "full"].iter().map(|v| json!({ "value": v, "name": v })).collect();
    // The scripted agent, through the stand-in Claude Code runtime (`stand_in_runtimes`).
    app.k.db.put_config(ConfigKind::Agent, "fake", &janus_agents::testkit::test_agent("fake", "claude", json!({
        "name": "Fake",
        "env": { "FAKE_DIR": fake.to_string_lossy() },
        "options": { "controls": [{ "id": "mode", "name": "Mode", "category": "mode", "type": "select", "via": "config", "current": "ask", "permission": true, "options": modes }] }
    })), now_ms()).unwrap();
    for (i, (id, writable)) in members.iter().enumerate() {
        app.k
            .db
            .put_config(
                ConfigKind::Employee,
                id,
                &janus_library::testkit::test_employee(
                    id,
                    json!({
                        "agent": "fake",
                        "lead": i == 0,
                        "session": if *writable { json!({}) } else { json!({ "mode": "read-only" }) },
                    }),
                ),
                now_ms(),
            )
            .unwrap();
    }
    let ms: Vec<Value> = members.iter().map(|(id, _)| json!({ "employee": id })).collect();
    app.k.db
        .put_config(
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
    Harness { app, dir, repo }
}

pub(super) fn events(app: &App, run: &str) -> Vec<Event> {
    app.k.db.events(run, 0).unwrap()
}

/// Wait until `ok` holds, for `limit` at most: looking again as soon as the app records an event
/// or a run's status changes, and every 50 ms for what has no signal (`calls.log`, a run's
/// state). Whether it came to hold.
pub(super) async fn settle(app: &App, limit: Duration, mut ok: impl FnMut() -> bool) -> bool {
    let mut events = app.k.events.subscribe();
    let mut changes = app.k.changes.subscribe();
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

pub(super) async fn wait_until(app: &App, run: &str, what: &str, f: impl Fn(&[Event]) -> bool) {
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
pub(super) async fn wait_logged(h: &Harness, line: &str) {
    if settle(&h.app, Duration::from_secs(60), || h.calls().lines().any(|l| l == line)).await {
        return;
    }
    panic!("not logged: {line}\n{}", h.calls());
}

/// The global stream's `run` notices, as a client hears them: how many it has had of each record
/// since `Notices::new`.
pub(super) struct Notices {
    rx: tokio::sync::broadcast::Receiver<janus_kernel::Change>,
    heard: HashMap<String, usize>,
}

impl Notices {
    pub(super) fn new(app: &App) -> Self {
        Notices { rx: app.k.changes.subscribe(), heard: HashMap::new() }
    }

    /// How many notices of record `id` have come so far.
    pub(super) fn of(&mut self, id: &str) -> usize {
        while let Ok(c) = self.rx.try_recv() {
            if let janus_kernel::Change::Run { run, .. } = c {
                *self.heard.entry(run).or_default() += 1;
            }
        }
        self.heard.get(id).copied().unwrap_or_default()
    }
}

/// Wait until the global stream has told of record `id` `n` times since `notices` began.
pub(super) async fn told(app: &App, notices: &mut Notices, id: &str, n: usize, what: &str) {
    if settle(app, Duration::from_secs(60), || notices.of(id) >= n).await {
        return;
    }
    panic!("the global stream told of {id} {} times, waiting for {what}", notices.of(id));
}

/// While it is there, the scripted agents asked to stop (TERM) wait before they exit, as an agent
/// slow to stop: what the service shows between its last event and leaving memory holds still.
pub(super) fn hold_exit(h: &Harness, on: bool) {
    let gate = h.dir.join("fake/exit-hold");
    match on {
        true => std::fs::write(gate, "").unwrap(),
        false => std::fs::remove_file(gate).unwrap(),
    }
}

pub(super) fn has(evs: &[Event], kind: &str) -> bool {
    evs.iter().any(|e| e.kind == kind)
}

pub(super) fn status(app: &App, run: &str) -> String {
    serde_json::to_value(app.k.db.record(run).unwrap().unwrap()).unwrap()["status"].as_str().unwrap().to_string()
}

/// Wait for a delivery: its event, then the run's stored status, which is set just after the
/// event, so a test that only saw the event may still read the status from before.
pub(super) async fn wait_delivered(app: &App, run: &str) {
    wait_until(app, run, "delivery", |e| has(e, "run.delivered")).await;
    wait_status(app, run, "delivered").await;
}

/// Wait for the run's stored status.
pub(super) async fn wait_status(app: &App, run: &str, want: &str) {
    if settle(app, Duration::from_secs(60), || status(app, run) == want).await {
        return;
    }
    panic!("{run} is {} and not {want}", status(app, run));
}

/// Start a run and play its lead: submit `subtasks` as one orchestration through the board.
/// The scripted lead keeps working until `finish_lead`.
/// A real lead submits from its open session, so its agent already holds a seat when the
/// subtasks ask for theirs: the orchestration waits for that, not just for the lead's token.
pub(super) async fn start(h: &Harness, subtasks: Value) -> String {
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    let open = settle(&h.app, Duration::from_secs(60), || {
        h.app.runs.run(&run).is_some_and(|r| r.hub.st.lock().unwrap().sessions.contains_key(&SessionKey::Lead))
    })
    .await;
    assert!(open, "the lead's session of {run} never opened");
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": subtasks })).await;
    assert!(!err, "{text}");
    run
}

/// The scripted lead (Claude Code) was already told how to wait in its own way and has done
/// nothing since: its `wait` holds as any lead's does (`NativeWait`).
pub(super) fn holding_lead(h: &Harness, run: &str) {
    h.app.runs.run(run).unwrap().tell_lead_rests(true);
}

pub(super) fn finish_lead(h: &Harness) {
    release(h, "lead-go", "目标已完成");
}

/// Let the scripted agent go on past file `name` it waits for in its folder, with `text`, what it
/// says next. Put in place whole: it reads the file as soon as it is there.
pub(super) fn release(h: &Harness, name: &str, text: &str) {
    let (fake, part) = (h.dir.join("fake"), h.dir.join(format!("fake/{name}.part")));
    std::fs::write(&part, text).unwrap();
    std::fs::rename(&part, fake.join(name)).unwrap();
}

/// The person's action `a` on live run or Solo `run`.
pub(super) fn act(h: &Harness, run: &str, a: Value) {
    match h.app.holding(run).unwrap() {
        Holding::Run(r) => h.app.runs.action(&r, &action_of(a)).unwrap(),
        Holding::Solo(s) => h.app.solo_action(&s, &action_of(a)).unwrap(),
    }
}

pub(super) fn subtask(id: &str, member: &str, extra: Value) -> Value {
    let mut t =
        json!({ "id": id, "title": id, "description": id, "member": member, "accept": [format!("{id} 的结果写清楚")] });
    for (k, v) in extra.as_object().unwrap() {
        t[k] = v.clone();
    }
    t
}

pub(super) fn subtask_event(evs: &[Event], kind: &str, subtask: &str) -> bool {
    evs.iter().any(|e| e.kind == kind && e.subtask.as_deref() == Some(subtask))
}

/// The owner, id, token and seat in a session's MCP URL (`…/mcp/<owner>/<id>/<token>/lead[/tools]`
/// or `…/mcp/run/<run>/<token>/subtask/<id>[/tools]`): the credential a real client holds.
pub(super) fn mcp_credential(url: &str) -> Option<(LogOwner, String, String, SessionKey)> {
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
pub(super) async fn mcp_as(app: &Arc<App>, run: &str, seat: &SessionKey, method: &str, params: Value) -> Value {
    // A run that was just started or resumed gets its board token when its lead starts.
    let r = app.holding(run).unwrap();
    let secret = || on_holding!(&r, h => h.hub.st.lock().unwrap().mcp_token.clone());
    settle(app, Duration::from_secs(60), || !secret().is_empty()).await;
    let token = session_token(&secret(), seat);
    let req = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let owner = r.owner();
    app.mcp(owner, run, &token, seat, req).await.unwrap().unwrap()["result"].clone()
}

/// Call a board tool from the session in `seat`.
pub(super) async fn tool_as(app: &Arc<App>, run: &str, seat: &SessionKey, name: &str, args: Value) -> (String, bool) {
    let r = mcp_as(app, run, seat, "tools/call", json!({ "name": name, "arguments": args })).await;
    (r["content"][0]["text"].as_str().unwrap_or("").to_string(), r["isError"] == true)
}

/// Call a board tool as the lead (`lead`) or as the session of subtask `who`.
pub(super) async fn tool(app: &Arc<App>, run: &str, who: &str, name: &str, args: Value) -> (String, bool) {
    let seat = if who == "lead" { SessionKey::Lead } else { SessionKey::Subtask(who.to_string()) };
    tool_as(app, run, &seat, name, args).await
}

/// Extract the `(token, who)` credential handed to a session over ACP (`mcp [...]` in `calls.log`),
/// never reading `HubState::mcp_token` directly (`AGENTS.md` Rule 1).
pub(super) async fn client_mcp_cred(h: &Harness, expected_who: &str) -> (String, SessionKey) {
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

pub(super) async fn call_with_cred(
    app: &Arc<App>,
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
    let r = app.mcp(LogOwner::Run, run, token, seat, req).await?.unwrap();
    Ok((r["result"]["content"][0]["text"].as_str().unwrap_or("").to_string(), r["result"]["isError"] == true))
}
