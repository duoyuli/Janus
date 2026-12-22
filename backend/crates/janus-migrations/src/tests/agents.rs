//! Upgrades of agents and the library: removed presets, API keys, shared host paths, library items.

use super::*;

/// Version 13: Claude's custom API keeps its id; the key saved apart from the environment becomes
/// its `ANTHROPIC_API_KEY`, and a private value typed into the environment leaves SQLite. Running
/// the step again changes nothing.
#[test]
fn claude_custom_api_keys_become_private_environment() {
    let path = old_database("claude-env");
    let conn = Connection::open(&path).unwrap();
    let c = json!({ "id": "cc", "kind": "claude", "base": "claude", "name": "cc", "auth": "apikey", "bin": "", "prompt": "",
        "env": { "ANTHROPIC_MODEL": "m1", "GATEWAY_TOKEN": "typed-in" }, "status": "ok", "createdAt": 1 });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('connection', 'cc', ?1, 0)",
        params![c.to_string()],
    )
    .unwrap();
    drop(conn);
    // Where version 13 found it; version 14 moves it.
    let agent = home_of(&path).join("agents/cc");
    std::fs::create_dir_all(&agent).unwrap();
    std::fs::write(agent.join("secrets.json"), r#"{"apiKey":"sk-ant-old"}"#).unwrap();

    open_db(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let cc = config(&conn, "agent", "cc");
    assert_eq!(cc["auth"], "apikey", "the auth keeps its id");
    assert_eq!(cc["env"], json!({ "ANTHROPIC_MODEL": "m1", "ANTHROPIC_API_KEY": null, "GATEWAY_TOKEN": null }));
    assert!(!cc.to_string().contains("typed-in") && !cc.to_string().contains("sk-ant-old"));
    let secrets: Value =
        serde_json::from_slice(&std::fs::read(Layout::new(home_of(&path)).agent_secrets("cc")).unwrap()).unwrap();
    assert_eq!(
        (secrets["apiKey"].as_str(), secrets["env"]["GATEWAY_TOKEN"].as_str()),
        (Some("sk-ant-old"), Some("typed-in"))
    );
    let tx = conn.transaction().unwrap();
    let step = Step::Home(steps::agents::migrate_claude_env);
    assert_eq!(apply(&tx, &step, &given(Some(home_of(&path)))).unwrap(), 0, "a second run changes nothing");
}

/// The paths shared one by one before mean nothing once agents' HOME mirrors the home folder: they
/// go, and the hidden list starts as the defaults.
#[test]
fn shared_host_paths_go() {
    let path = old_database("host-links");
    let conn = Connection::open(&path).unwrap();
    for p in [".config/gh", "Library/Keychains"] {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('host_link', ?1, ?2, 0)",
            params![p, json!({ "path": p }).to_string()],
        )
        .unwrap();
    }
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let left: i64 = conn
        .query_row("SELECT COUNT(*) FROM configs WHERE kind IN ('host_link', 'host_env')", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

/// Version 92: an Agent, the members of a run and its attempts use the screens' words, and Janus
/// home's runtimes and check logs take their names; a second run changes nothing.
#[test]
fn agents_and_runtimes_take_the_screens_words() {
    let path = temp_path("screens-words");
    drop(open_db(&path).unwrap());
    let home = home_of(&path).to_path_buf();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 91);
    let step = |name: &str, ok: Value| json!({ "step": name, "ok": ok, "detail": "" });
    let old = json!({ "id": "cx", "base": "codex", "name": "Codex", "auth": "apikey", "bin": "/opt/codex", "prompt": "",
        "env": {}, "status": "testing", "createdAt": 1, "testStartedAt": 5,
        "check": [step("运行组件", json!(true)), step("运行时", Value::Null)] });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('agent', 'cx', ?1, 0)",
        params![old.to_string()],
    )
    .unwrap();
    let members = json!({ "members": [
        { "id": "lead", "runtime": "codex", "agent_name": "Codex", "employee_prompt": "只写测试", "employee_id": "pm" },
    ] });
    conn.execute(
        "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES ('r', 'goal', 'g', '/w', ?1, 'delivered', 0)",
        params![members.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO attempts (run_id, subtask, n, member, runtime, status, started_at) VALUES ('r', 'T1', 1, 'lead', 'cx', 'running', 0)",
        [],
    )
    .unwrap();
    let started = json!({ "session": "s", "runtime": "Codex", "path": "/w", "kind": "codex" });
    conn.execute(
        "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES ('r', 1, 0, 'attempt.started', 'janus', '', ?1)",
        params![started.to_string()],
    )
    .unwrap();
    drop(conn);
    for file in ["cache/adapters/codex/1.0.0/.janus-adapter.json", "logs/adapters/codex.log", "logs/agents/cx/test.log"]
    {
        let file = home.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "{}").unwrap();
    }

    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(
        config(&conn, "agent", "cx"),
        json!({ "id": "cx", "kind": "codex", "name": "Codex", "auth": "apikey", "commandPath": "/opt/codex", "prompt": "",
            "env": {}, "status": "checking", "createdAt": 1, "checkStartedAt": 5,
            "check": [step("运行组件", json!(true)), step("启动命令", Value::Null)],
            // Version 133: nobody stands in for it, and its quota is not out.
            "standIn": "", "outOfQuotaAt": null })
    );
    let snapshot: Value = serde_json::from_str(
        &conn.query_row("SELECT snapshot FROM runs WHERE id = 'r'", [], |r| r.get::<_, String>(0)).unwrap(),
    )
    .unwrap();
    assert_eq!(
        snapshot["members"],
        json!([{ "id": "lead", "kind": "codex", "agentName": "Codex", "employeePrompt": "只写测试", "employee": "pm",
            "employeeVersion": null }])
    );
    let agent: String = conn.query_row("SELECT agent FROM attempts WHERE run_id = 'r'", [], |r| r.get(0)).unwrap();
    assert_eq!(agent, "cx");
    let data: String = conn.query_row("SELECT data FROM events WHERE record_id = 'r'", [], |r| r.get(0)).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&data).unwrap(),
        json!({ "session": "s", "agentName": "Codex", "workdir": "/w", "kind": "codex" })
    );
    for (old, new) in [
        ("cache/adapters", "cache/runtimes/codex/1.0.0/.janus-runtime.json"),
        ("logs/adapters", "logs/runtimes/codex.log"),
        ("logs/agents/cx/test.log", "logs/agents/cx/check.log"),
    ] {
        assert!(!home.join(old).exists() && home.join(new).is_file(), "{old} → {new}");
    }

    // Again, on the columns of `runs` named as they were then.
    let mut conn = Connection::open(&path).unwrap();
    super::before_solos(&conn);
    super::before_run_records(&conn);
    let tx = conn.transaction().unwrap();
    for step in MIGRATIONS.iter().find(|m| m.version == 92).unwrap().steps {
        assert_eq!(apply(&tx, step, &given(Some(&home))).unwrap(), 0, "a second run changes nothing");
    }
}
