//! Upgrades of agents and their connections, read with today's code.

use super::*;

/// Version 5 said who may use each library item and version 11 takes it back out: every item is
/// for every digital employee, in the library and in the runs, and roles no longer pick items.
/// Version 29: a command server no longer says how the MCP router runs it (`process`): every
/// server runs once per run.
#[test]
fn every_item_is_for_everyone() {
    let path = old_database("reach");
    let conn = Connection::open(&path).unwrap();
    let skill = json!({ "id": "i-skill", "name": "pdf", "description": "", "origin": { "type": "created" }, "revision": "r1", "updatedAt": 0, "kind": "skill" });
    let mcp = json!({ "id": "i-mcp", "name": "db", "description": "", "origin": { "type": "created" }, "revision": "r2", "updatedAt": 0, "kind": "mcp",
        "server": { "transport": "stdio", "command": "db-mcp", "args": [], "envKeys": [], "process": "perSession" } });
    for item in [&skill, &mcp] {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('library_item', ?1, ?2, 0)",
            params![item["id"].as_str().unwrap(), item.to_string()],
        )
        .unwrap();
    }
    let mut snapshot: Value = serde_json::from_str(
        &conn.query_row("SELECT config FROM runs WHERE id = 'run-old'", [], |r| r.get::<_, String>(0)).unwrap(),
    )
    .unwrap();
    snapshot["team"][0]["resources"] = json!([mcp]);
    conn.execute("UPDATE runs SET config = ?1 WHERE id = 'run-old'", params![snapshot.to_string()]).unwrap();
    drop(conn);

    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for id in ["i-skill", "i-mcp"] {
        assert!(config(&conn, "resource", id).get("reach").is_none(), "{id}");
    }
    let snapshot: Value = serde_json::from_str(
        &conn.query_row("SELECT snapshot FROM runs WHERE id = 'run-old'", [], |r| r.get::<_, String>(0)).unwrap(),
    )
    .unwrap();
    assert!(snapshot["members"][0]["resources"][0].get("reach").is_none());
    // Version 29: every server runs once per run; none says how.
    assert!(config(&conn, "resource", "i-mcp")["server"].get("process").is_none());
    assert!(snapshot["members"][0]["resources"][0]["server"].get("process").is_none());
    assert!(config(&conn, "employee", "zhang-yiming").get("resources").is_none(), "roles no longer pick items");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 7: an agent made from a removed preset becomes a Claude Code agent on an API key, with
/// the preset's variables in its own environment, unless the person had set or unset them there.
#[test]
fn preset_agents_become_claude_code_agents_with_their_variables() {
    let path = old_database("presets");
    let conn = Connection::open(&path).unwrap();
    let agent = |id: &str, kind: &str, base: &str, auth: &str, env: Value, extra: Value| {
        let mut c = json!({ "id": id, "kind": kind, "base": base, "name": id, "auth": auth, "bin": "", "prompt": "",
            "env": env, "status": "ok", "createdAt": 1 });
        for (k, v) in extra.as_object().unwrap() {
            c[k] = v.clone();
        }
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('connection', ?1, ?2, 0)",
            params![id, c.to_string()],
        )
        .unwrap();
    };
    agent(
        "glm",
        "glm-claude",
        "claude",
        "",
        json!({ "API_TIMEOUT_MS": "", "ANTHROPIC_DEFAULT_OPUS_MODEL": "glm-6", "MINE": "1" }),
        json!({ "endpoint": "zai" }),
    );
    agent("ds", "deepseek-claude", "claude", "", json!({}), json!({}));
    agent("cx", "codex", "codex", "chatgpt", json!({}), json!({}));
    drop(conn);

    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let glm = config(&conn, "agent", "glm");
    assert_eq!(
        (glm["kind"].as_str(), glm["auth"].as_str(), glm["status"].as_str()),
        (Some("claude"), Some("apikey"), Some("unchecked"))
    );
    assert!(glm.get("endpoint").is_none());
    let env = &glm["env"];
    assert_eq!(env["ANTHROPIC_BASE_URL"], "https://api.z.ai/api/anthropic", "the endpoint it was given");
    assert_eq!(env["ANTHROPIC_DEFAULT_OPUS_MODEL"], "glm-6", "the person's own value wins");
    assert!(env.get("API_TIMEOUT_MS").is_none(), "a variable the person unset stays unset");
    assert_eq!(env.get("MINE"), Some(&Value::Null));
    let secrets = std::fs::read(Layout::new(home_of(&path)).agent_secrets("glm")).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&secrets).unwrap()["env"]["MINE"], "1");
    assert_eq!(config(&conn, "agent", "ds")["env"]["ANTHROPIC_BASE_URL"], "https://api.deepseek.com/anthropic");
    assert_eq!(config(&conn, "agent", "cx")["status"], "ok", "other agents are left alone");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 51: Pi's API Key sign-in becomes a custom API. One DeepSeek key becomes DeepSeek's
/// endpoint with the key moved to the custom API's; several keys stay where they were, with the
/// common format and no endpoint; Pi agents that copy this Mac's setup are left alone. Running the
/// step again changes nothing.
#[test]
fn pi_api_keys_become_a_custom_api() {
    let path = old_database("pi-custom-api");
    let conn = Connection::open(&path).unwrap();
    let pi = |id: &str, auth: &str, env: Value| {
        json!({ "id": id, "kind": "pi", "base": "pi", "name": id, "auth": auth, "bin": "", "prompt": "", "env": env,
                "status": "error", "error": "401", "createdAt": 1 })
    };
    for c in [
        pi("one", "apikey", json!({ "DEEPSEEK_API_KEY": null, "HTTPS_PROXY": "http://proxy" })),
        pi("two", "apikey", json!({ "GEMINI_API_KEY": null, "OPENAI_API_KEY": null })),
        pi("copied", "import", json!({})),
    ] {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('connection', ?1, ?2, 0)",
            params![c["id"].as_str().unwrap(), c.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    let layout = Layout::new(home_of(&path));
    for (id, secrets) in [
        ("one", r#"{"env":{"DEEPSEEK_API_KEY":"sk-ds"}}"#),
        ("two", r#"{"env":{"GEMINI_API_KEY":"g","OPENAI_API_KEY":"o"}}"#),
    ] {
        std::fs::create_dir_all(layout.agent_secrets(id).parent().unwrap()).unwrap();
        std::fs::write(layout.agent_secrets(id), secrets).unwrap();
    }

    open_db(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let one = config(&conn, "agent", "one");
    assert_eq!(
        (one["api"].as_str(), one["baseUrl"].as_str()),
        (Some("openai-completions"), Some("https://api.deepseek.com/v1"))
    );
    assert_eq!(one["env"], json!({ "HTTPS_PROXY": "http://proxy" }), "the key leaves the environment");
    assert_eq!((one["status"].as_str(), one.get("error")), (Some("unchecked"), None), "checked again");
    let secrets: Value = serde_json::from_slice(&std::fs::read(layout.agent_secrets("one")).unwrap()).unwrap();
    assert_eq!(secrets, json!({ "apiKey": "sk-ds", "env": {} }));
    let two = config(&conn, "agent", "two");
    assert_eq!((two["api"].as_str(), two.get("baseUrl")), (Some("openai-completions"), None));
    assert_eq!(two["env"], json!({ "GEMINI_API_KEY": null, "OPENAI_API_KEY": null }), "several keys stay");
    let copied = config(&conn, "agent", "copied");
    assert!(copied.get("api").is_none() && copied["status"] == "error", "copying this Mac's setup is left alone");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Home(janus_migrations::steps::agents::pi_custom_api);
    assert_eq!(apply(&tx, &step, &given(Some(home_of(&path)))).unwrap(), 0, "a second run changes nothing");
}

/// Version 90: an Agent's records are kind `agent`, the Agent an employee is bound to is its
/// `agent`, and each member of a run's snapshot names its Agent and the Agent's name `agent` and
/// `agent_name`. Something already renamed is left as it is.
#[test]
fn connections_become_agents() {
    let path = temp_path("connections-agents");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 89);
    let put = |kind: &str, id: &str, data: &Value| {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, 0)",
            params![kind, id, data.to_string()],
        )
        .unwrap();
    };
    put("connection", "cx", &janus_agents::testkit::test_agent("cx", "codex", json!({ "name": "Codex" })));
    put("connection", "both", &janus_agents::testkit::test_agent("both", "claude", json!({ "name": "old" })));
    put("agent", "both", &janus_agents::testkit::test_agent("both", "claude", json!({ "name": "new" })));
    let mut bound = janus_library::testkit::test_employee("dev", json!({}));
    let o = bound.as_object_mut().unwrap();
    o.remove("agent");
    o.insert("connection".into(), json!("cx"));
    put("employee", "dev", &bound);
    put("employee", "done", &janus_library::testkit::test_employee("done", json!({ "agent": "cx" })));
    let members = json!({ "members": [
        { "id": "lead", "connection": "cx", "connection_name": "Codex", "model": "m" },
        { "id": "m1", "agent": "cx", "agent_name": "Codex" },
    ] });
    conn.execute(
        "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES ('r', 'goal', 'g', '/w', ?1, 'delivered', 0)",
        params![members.to_string()],
    )
    .unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "agent", "cx")["name"], "Codex");
    assert_eq!(config(&conn, "agent", "both")["name"], "new", "an Agent already under the new kind stays");
    assert_eq!(config(&conn, "employee", "dev")["agent"], "cx");
    assert!(config(&conn, "employee", "dev").get("connection").is_none());
    assert_eq!(config(&conn, "employee", "done")["agent"], "cx");
    let snapshot: Value = serde_json::from_str(
        &conn.query_row("SELECT snapshot FROM runs WHERE id = 'r'", [], |r| r.get::<_, String>(0)).unwrap(),
    )
    .unwrap();
    assert_eq!(
        snapshot["members"],
        json!([
            { "id": "lead", "agent": "cx", "agentName": "Codex", "model": "m", "employeeVersion": null, "canDispatch": false },
            { "id": "m1", "agent": "cx", "agentName": "Codex", "employeeVersion": null, "canDispatch": false },
        ])
    );
    let left: i64 = conn.query_row("SELECT COUNT(*) FROM configs WHERE kind = 'connection'", [], |r| r.get(0)).unwrap();
    assert_eq!(left, 1, "the old record of an Agent already renamed is left, not lost");
}

/// Version 109: an Agent that passed a check before checks read each model's effort stands
/// `outdated` with no efforts read; one that has them, and one never checked, are left alone.
#[test]
fn agents_checked_before_efforts_by_model_are_outdated() {
    let path = temp_path("agents-efforts");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let read = json!({ "deep": { "id": "effort", "current": "high" } });
    for (id, extra) in [
        ("before", json!({ "status": "ok", "options": { "effort": null } })),
        ("failed", json!({ "status": "error", "options": { "effort": null } })),
        ("after", json!({ "status": "ok", "options": { "effort": null, "effortByModel": read } })),
        ("never", json!({ "status": "unchecked" })),
    ] {
        let agent = janus_agents::testkit::test_agent(id, "opencode", extra);
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('agent', ?1, ?2, 0)",
            params![id, agent.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 108);
    drop(conn);

    let (_, report) = open_db(&path).unwrap();
    assert_eq!(changed(&report), [(109, 2), (112, 2), (123, 4), (124, 2), (132, 2), (137, 1)]);
    let conn = Connection::open(&path).unwrap();
    let agent = |id: &str| {
        let v = config(&conn, "agent", id);
        (v["status"].as_str().unwrap().to_string(), v["options"]["effortByModel"].clone())
    };
    assert_eq!(agent("before"), ("outdated".into(), json!({})));
    assert_eq!(agent("failed"), ("error".into(), json!({})));
    assert_eq!(agent("after"), ("ok".into(), read));
    assert_eq!(agent("never"), ("unchecked".into(), Value::Null));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// A connection saved with `kind` beside `base` loses `kind` and nothing else, reads as the
/// latest shape, and a second run changes nothing.
#[test]
fn a_connection_keeps_its_base_and_drops_its_kind() {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(BASELINE).unwrap();
    let old = serde_json::json!({ "id": "cc", "kind": "claude", "base": "claude", "name": "Claude", "auth": "apikey",
        "bin": "", "prompt": "", "env": {}, "status": "ok", "createdAt": 1 });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('connection', 'cc', ?1, 0)",
        params![old.to_string()],
    )
    .unwrap();
    let drop_kind = &MIGRATIONS.iter().find(|m| m.version == 68).unwrap().steps[0];
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, drop_kind, &given(None)).unwrap(), 1);
    assert_eq!(apply(&tx, drop_kind, &given(None)).unwrap(), 0, "a second run changes nothing");
    let data: String = tx.query_row("SELECT data FROM configs WHERE id = 'cc'", [], |r| r.get(0)).unwrap();
    let mut expected = old;
    expected.as_object_mut().unwrap().remove("kind");
    let now: Value = serde_json::from_str(&data).unwrap();
    assert_eq!(now, expected);
    // Data versions 90 and 92 name it and its fields as the screens do, 135 gives it its quota's
    // fields, 156 when its sign-in was refused and who checked it; then it reads as the latest shape.
    let steps = |version: u32| MIGRATIONS.iter().find(|m| m.version == version).unwrap().steps;
    for step in [&steps(90)[0], &steps(92)[0], &steps(135)[0], &steps(135)[1], &steps(156)[1], &steps(156)[2]] {
        assert_eq!(apply(&tx, step, &given(None)).unwrap(), 1);
    }
    let data: String = tx.query_row("SELECT data FROM configs WHERE id = 'cc'", [], |r| r.get(0)).unwrap();
    assert!(crate::app::data_shape::check(ConfigKind::Agent, &serde_json::from_str(&data).unwrap()).is_empty());
}
