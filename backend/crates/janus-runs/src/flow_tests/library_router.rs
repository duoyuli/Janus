//! The library reaches every digital employee through the MCP router (`janus-tools`): no server is
//! handed to a session; the run's router serves them behind `find_tools` and `call_tool`, and its
//! instructions name each server and its tools. A command server starts on use, shared by the
//! run's sessions, in the run's working directory and a sandbox of its own, found without starting
//! it, stopped with everything it spawned when the run stops. A URL server, Streamable HTTP or SSE,
//! is reached by Janus with the values saved on it.

use super::*;
use janus_base::process::Start;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;
use janus_session::testkit::router::*;

/// The scripted HTTP MCP server (`testdata/fake_mcp_http.py`) on a free port, stopped when this
/// is dropped.
struct HttpServer {
    child: std::process::Child,
    base: String,
}

impl HttpServer {
    fn start(log: &Path) -> HttpServer {
        use std::io::BufRead;
        let script = janus_base::testkit::testdata("fake_mcp_http.py");
        let mut child = std::process::Command::new("python3")
            .arg(script)
            .arg(log)
            .stdout(std::process::Stdio::piped())
            .start()
            .unwrap();
        let mut port = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut port).unwrap();
        HttpServer { child, base: format!("http://127.0.0.1:{}", port.trim()) }
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// A URL server is never handed to the session: Janus reaches it, Streamable HTTP or SSE, with
/// the header saved on it, which the agent never sees. A wrong value is refused by the server and
/// the call says so. A session the server forgot is started again on a later call, and stopping
/// the run ends the session on the server.
#[tokio::test(flavor = "multi_thread")]
async fn url_servers_are_reached_by_the_router_with_their_values() {
    let h = harness("library-router-http", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"] }));
    let log = h.dir.join("http-mcp.log");
    let server = HttpServer::start(&log);
    let lines = || std::fs::read_to_string(&log).unwrap_or_default().lines().map(str::to_owned).collect::<Vec<_>>();
    let auth = |v: &str| json!([{ "name": "Authorization", "value": v }]);
    for (name, transport, path, value) in [
        ("remote", "http", "/mcp", "Bearer good"),
        ("legacy", "sse", "/sse", "Bearer good"),
        ("denied", "http", "/mcp", "Bearer bad"),
    ] {
        let body = json!({ "name": name, "transport": transport, "url": format!("{}{path}", server.base), "vars": auth(value) });
        h.runs.library.save_mcp(None, &body).await.unwrap();
    }

    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    let at = router_url(&h, "T1").await;
    let calls = h.calls();
    assert!(!calls.contains("Bearer") && !calls.contains(&server.base), "the agent gets no URL server: {calls}");

    let names = found(&h, &at).await;
    for t in ["remote__whoami", "remote__expire", "legacy__whoami"] {
        assert!(names.contains(&t.to_string()), "{t} in {names:?}");
    }
    assert!(!names.iter().any(|n| n.starts_with("denied__")), "a server that refuses lists nothing: {names:?}");

    let seen: Value = serde_json::from_str(&text(&router_tool(&h, &at, "remote__whoami", json!({})).await)).unwrap();
    assert_eq!(seen, json!({ "authorization": "Bearer good", "version": "2025-06-18" }), "over Streamable HTTP");
    let seen: Value = serde_json::from_str(&text(&router_tool(&h, &at, "legacy__whoami", json!({})).await)).unwrap();
    assert_eq!(seen["authorization"], "Bearer good", "over SSE");
    unknown(&h, &at, "denied__whoami").await;
    assert_eq!(lines().iter().filter(|l| *l == "init").count(), 1, "one Streamable HTTP session for the run");

    // The server forgets the session: the call that finds out fails, the next one starts again.
    router_tool(&h, &at, "remote__expire", json!({})).await;
    let mut back = Value::Null;
    for _ in 0..3 {
        back = router_tool(&h, &at, "remote__whoami", json!({})).await;
        if back["isError"] != true {
            break;
        }
    }
    assert!(text(&back).contains("Bearer good"), "{back}");
    assert_eq!(lines().iter().filter(|l| *l == "init").count(), 2);

    let live = h.runs.run(&run).unwrap();
    h.runs.action(&live, &action_of(json!({ "type": "cancel" }))).unwrap();
    eventually("stopping the run ends the server's session", || lines().contains(&"delete".to_string())).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Names fit what models take after an agent's `mcp__janus-tools__` prefix; a long or cleaned name
/// is cut and ends with a hash of the original, so two tools never share one.
#[test]
fn routed_names_fit_and_stay_apart() {
    use janus_session::router::routed_name;
    assert_eq!(routed_name("github", "create_issue"), "github__create_issue");
    let long = "a".repeat(40);
    let one = routed_name(&long, "list_open_pull_requests_for_repository");
    let two = routed_name(&long, "list_open_pull_requests_for_organization");
    assert!(one.len() <= 46 && two.len() <= 46, "{one} {two}");
    assert_ne!(one, two);
    assert_eq!(one, routed_name(&long, "list_open_pull_requests_for_repository"), "the same every run");
    assert_ne!(routed_name("fs", "read.file"), routed_name("fs", "read_file"), "cleaned names don't collide");
    // A plain name splits at its first `__`: a server name that would blur the split is hashed.
    assert_ne!(routed_name("a_", "b"), routed_name("a", "_b"));
    assert_ne!(routed_name("a__b", "c"), routed_name("a", "b__c"));
    assert_eq!(routed_name("a", "_b"), "a___b", "a plain one still reads back as one pair");
    assert!(routed_name("fs", "read.file").chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
}

/// For a run already at work, the library decides how its servers run and whether they still
/// exist: a server deleted from the library is no longer listed or started (FL-07).
#[tokio::test(flavor = "multi_thread")]
async fn a_server_deleted_from_the_library_is_gone_from_running_runs() {
    let h = harness("library-router-deleted", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"] }));
    let script = janus_base::testkit::testdata("fake_mcp.py");
    let config = json!({ "mcpServers": { "probe": { "command": "python3", "args": [script] } } });
    h.runs.library.import_mcp_config(&config.to_string()).await.unwrap();
    let probe = h.runs.library.items().unwrap().into_iter().find(|i| i.name == "probe").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let lead = router_url(&h, "lead").await;
    assert!(found(&h, &lead).await.iter().any(|t| t.starts_with("probe__")));
    assert_eq!(text(&router_tool(&h, &lead, "probe__echo", json!({ "text": "hi" })).await), "hi");

    h.runs.library.delete_item(&probe.id).await.unwrap();
    assert!(!found(&h, &lead).await.iter().any(|t| t.starts_with("probe__")), "no longer found");
    unknown(&h, &lead, "probe__echo").await;
    let r = h.runs.run(&run).unwrap();
    h.runs.action(&r, &action_of(json!({ "type": "cancel" }))).unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// End to end through a run: the library holds servers pasted in and added by hand, of every
/// transport, and a skill, all for every digital employee. The agent's `session/new` carries none of them: only the run's MCP
/// router and the board, so the session's tool list does not grow with the library, and no value
/// reaches the agent. The run record and its events hold none of the values either. Skills reach
/// Claude Code as a plugin with the one `janus-skills`.
#[tokio::test(flavor = "multi_thread")]
async fn library_resources_reach_the_session_only_through_the_routers() {
    let h = harness("mcp-session", &[("lead", false)], json!({}));
    let pasted = r#"{"mcpServers": {
        "fetch": {"command": "uvx", "args": ["mcp-server-fetch"], "env": {"FETCH_TOKEN": "lib-env-secret"}},
        "docs": {"type": "http", "url": "https://example.com/mcp", "headers": {"Authorization": "Bearer lib-header-secret"}}
    }}"#;
    h.runs.library.import_mcp_config(pasted).await.unwrap();
    let local = h
        .runs
        .library.save_mcp(None, &json!({ "name": "local", "command": "node local.js", "vars": [{ "name": "LOCAL_TOKEN", "value": "own-env-secret" }] }))
        .await
        .unwrap();
    h.runs
        .library
        .create_skill(&json!({ "name": "notes", "description": "记笔记", "content": "写下来。" }))
        .await
        .unwrap();

    let run =
        h.runs.enqueue(NewGoal { goal: "带上 MCP".into(), project: "ws".into(), ..Default::default() }).await.unwrap();
    let mut line = String::new();
    for _ in 0..100 {
        if let Some(l) = h.calls().lines().find(|l| l.starts_with("mcp ")) {
            line = l.to_string();
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let servers: Vec<Value> =
        serde_json::from_str(line.strip_prefix("mcp ").expect("the lead opened a session")).unwrap();
    let names: Vec<&str> = servers.iter().filter_map(|s| s["name"].as_str()).collect();
    assert_eq!(names, [janus_library::MCP_ROUTER, "janus"], "only the router and the board: {servers:?}");
    for secret in ["own-env-secret", "lib-env-secret", "lib-header-secret"] {
        assert!(!line.contains(secret), "no value reaches the agent: {secret}");
    }

    wait_until(&h.runs, &run, "the lead's session record", |e| has(e, "member.status")).await;
    let evs = events(&h.runs, &run);
    let status = evs.iter().find(|e| e.kind.as_str() == "member.status").unwrap().data.clone().unwrap();
    let via: Vec<(String, String)> = status["config"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["name"].as_str().unwrap().to_string(), r["via"].as_str().unwrap().to_string()))
        .collect();
    assert!(via.contains(&("notes".into(), "skillRouter".into())), "{via:?}");
    for server in ["fetch", "docs", "local"] {
        assert!(via.contains(&(server.into(), "mcpRouter".into())), "{server}: {via:?}");
    }
    let bundle = RecordKind::Goal.dirs(&h.runs.k.cfg.layout, &run).bundle("lead");
    assert!(bundle.join("skills/janus-skills/.skills/notes/SKILL.md").is_file());
    assert!(!bundle.join("skills/notes").exists(), "the skill is not loaded on its own");
    let record = serde_json::to_string(&serde_json::to_value(h.runs.k.db.record(&run).unwrap().unwrap()).unwrap())
        .unwrap()
        + &serde_json::to_string(&evs).unwrap();
    for secret in ["own-env-secret", "lib-env-secret", "lib-header-secret"] {
        assert!(!record.contains(secret), "the run record and its events hold no values: {secret}");
    }
    assert!(record.contains(&local.id), "the items the member uses are pinned in the run");
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A server the library had before how it speaks MCP was kept (its card says nothing of it) is found
/// out at its first use, its card keeps it, and the next run asks nothing; when a server changed
/// since, or changes under a running run, the call still works, once, and the card says what it is
/// now.
#[tokio::test(flavor = "multi_thread")]
async fn how_a_server_speaks_is_kept_and_kept_up_with() {
    use janus_library::mcp::era::Era;
    let h = harness(
        "library-router-eras",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["slow"], "T2": ["slow"], "T3": ["slow"] }),
    );
    let script = janus_base::testkit::testdata("fake_mcp_eras.py");
    let file = |name: &str| h.dir.join(name);
    for f in ["local.kind", "remote.kind"] {
        std::fs::write(file(f), "legacy").unwrap();
    }
    let http = {
        use std::io::BufRead;
        let mut child = std::process::Command::new("python3")
            .arg(&script)
            .arg("http")
            .args([file("remote.log"), file("remote.kind")])
            .stdout(std::process::Stdio::piped())
            .start()
            .unwrap();
        let mut port = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut port).unwrap();
        HttpServer { child, base: format!("http://127.0.0.1:{}", port.trim()) }
    };
    let library = &h.runs.library;
    let local = json!({ "name": "local", "command": "python3", "args": [script, "stdio", file("local.log"), file("local.kind")] });
    let remote = json!({ "name": "remote", "transport": "http", "url": format!("{}/mcp", http.base) });
    let mut ids = vec![];
    for body in [local, remote] {
        let item = library.save_mcp(None, &body).await.unwrap();
        let card = json!({ "tools": [{ "name": "echo", "inputSchema": { "type": "object" } }] });
        library.remember_card(&item, &serde_json::from_value(card).unwrap());
        ids.push(item.id);
    }
    let eras = || ids.iter().map(|id| library.card(&library.item(id).unwrap()).unwrap().era).collect::<Vec<_>>();
    // What a server logged since this was last asked.
    let logged = |name: &str| {
        let path = file(&format!("{name}.log"));
        let said = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::write(&path, "");
        said.lines().map(str::to_owned).collect::<Vec<_>>()
    };
    let times = |log: &[String], line: &str| log.iter().filter(|l| *l == line).count();
    assert_eq!(eras(), [None, None]);

    // Found out at the first use; with what is kept, the next run's use asks nothing; changed since,
    // the use that finds out works all the same.
    let mut last = None;
    for (subtask_id, kind, asked, era) in
        [("T1", "legacy", 1, Era::Legacy), ("T2", "legacy", 0, Era::Legacy), ("T3", "modern", 1, Era::Modern)]
    {
        for f in ["local.kind", "remote.kind"] {
            std::fs::write(file(f), kind).unwrap();
        }
        let run = start(&h, json!([subtask(subtask_id, "m1", json!({}))])).await;
        wait_until(&h.runs, &run, subtask_id, |e| subtask_event(e, "attempt.started", subtask_id)).await;
        let at = router_url(&h, subtask_id).await;
        for name in ["local", "remote"] {
            let said = router_tool(&h, &at, &format!("{name}__echo"), json!({ "text": "hi" })).await;
            assert_eq!(text(&said), "hi", "{subtask_id} {name}: {said}");
            let log = logged(name);
            assert_eq!(times(&log, "server/discover"), asked, "{subtask_id} {name}: {log:?}");
            assert_eq!(times(&log, "ran echo"), 1, "{subtask_id} {name}: {log:?}");
        }
        assert_eq!(eras(), [Some(era), Some(era)], "{subtask_id}");
        if subtask_id == "T3" {
            last = Some((run, at));
        } else {
            h.runs.action(&h.runs.run(&run).unwrap(), &action_of(json!({ "type": "cancel" }))).unwrap();
        }
    }
    let (run, at) = last.unwrap();

    // Put back and upgraded while the run uses it, again and again: whichever request it turns away
    // (a call, or its tools being asked) is made once more, the other way.
    for (kind, era) in [("legacy", Era::Legacy), ("modern", Era::Modern), ("legacy", Era::Legacy)] {
        std::fs::write(file("remote.kind"), kind).unwrap();
        let said = router_tool(&h, &at, "remote__echo", json!({ "text": "still" })).await;
        assert_eq!(text(&said), "still", "{kind}: {said}");
        assert_eq!(times(&logged("remote"), "ran echo"), 1, "{kind}: run once");
        assert_eq!(eras(), [Some(Era::Modern), Some(era)], "{kind}");
    }

    // Down, it is said to be, and what is kept of it stays.
    std::fs::write(file("remote.kind"), "down").unwrap();
    let said = router_tool(&h, &at, "remote__echo", json!({ "text": "hi" })).await;
    assert!(said["isError"] == true && text(&said).contains("503"), "{said}");
    assert_eq!(eras(), [Some(Era::Modern), Some(Era::Legacy)]);

    h.runs.action(&h.runs.run(&run).unwrap(), &action_of(json!({ "type": "cancel" }))).unwrap();
    drop(http);
    let _ = std::fs::remove_dir_all(&h.dir);
}
