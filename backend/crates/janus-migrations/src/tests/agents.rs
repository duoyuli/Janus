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

/// Version 148: a checked Grok Agent offers its permission modes, at the one its sessions ran in before; one
/// not checked and an Agent of another kind are left alone, and a second run changes nothing.
#[test]
fn a_grok_agent_offers_its_permission_modes() {
    let path = temp_path("grok-mode");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 147);
    let agent = |id: &str, kind: &str, options: Value| {
        let data = json!({ "id": id, "kind": kind, "name": id, "auth": "import", "env": {}, "status": "ok", "options": options });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('agent', ?1, ?2, 0)",
            params![id, data.to_string()],
        )
        .unwrap();
    };
    let checked = json!({ "model": { "id": "model", "current": "grok-4.7", "options": [] }, "controls": [], "planToggles": [], "effortByModel": {} });
    agent("gk", "grok", checked.clone());
    agent("oc", "opencode", checked.clone());
    agent("new", "grok", Value::Null);
    let mut conn = Connection::open(&path).unwrap();
    let step = MIGRATIONS.iter().find(|m| m.version == 148).unwrap().steps.first().unwrap();
    let mut run = || {
        let tx = conn.transaction().unwrap();
        let n = apply(&tx, step, &given(None)).unwrap();
        tx.commit().unwrap();
        n
    };
    assert_eq!((run(), run()), (1, 0));
    let now = config(&conn, "agent", "gk")["options"].clone();
    let mode = &now["controls"][0];
    assert_eq!((&mode["id"], &mode["via"], &mode["permission"]), (&json!("mode"), &json!("opening"), &json!(true)));
    assert_eq!((&mode["current"], &now["mode"]["current"]), (&json!("always-approve"), &json!("always-approve")));
    let values: Vec<&str> = mode["options"].as_array().unwrap().iter().map(|o| o["value"].as_str().unwrap()).collect();
    assert_eq!(values, ["ask", "auto-review", "always-approve"]);
    assert_eq!(now["model"], checked["model"]);
    assert_eq!(config(&conn, "agent", "oc")["options"], checked);
    assert_eq!(config(&conn, "agent", "new")["options"], Value::Null);
}

/// Version 149: a checked Antigravity Agent offers its new default; whoever chose no permission mode goes on in
/// it, in a run, a chat and a Loop. Whoever ever chose one goes on asking, and every member has a mode then. Other
/// kinds are left alone, and a second run changes nothing.
#[test]
fn antigravity_stops_asking_only_where_no_mode_was_chosen() {
    let path = temp_path("agy-mode");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 148);
    let put = |kind: &str, id: &str, data: Value| {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, 0)",
            params![kind, id, data.to_string()],
        )
        .unwrap();
    };
    let modes = json!([{ "value": "default", "name": "Default" }, { "value": "accept-edits", "name": "Accept edits" }]);
    let options = json!({ "mode": { "id": "mode", "current": "default", "options": modes }, "controls": [
        { "id": "mode", "category": "mode", "via": "config", "current": "default", "options": modes },
        { "id": "other", "category": "x", "current": "a", "options": [{ "value": "a" }] }] });
    for (id, kind, options) in [
        ("ag", "antigravity", options.clone()),
        ("picked", "antigravity", options.clone()),
        ("new", "antigravity", Value::Null),
        ("cc", "claude", options.clone()),
    ] {
        put("agent", id, json!({ "id": id, "kind": kind, "name": id, "options": options }));
    }
    put("employee", "open", json!({ "id": "open", "agent": "ag", "session": {} }));
    put("employee", "asks", json!({ "id": "asks", "agent": "ag", "session": { "mode": "auto" } }));
    put("employee", "asked", json!({ "id": "asked", "agent": "ag", "session": {} }));
    conn.execute(
        "INSERT INTO employee_revisions (employee_id, version, data, editor, reason, created_at) VALUES ('asked', 1, ?1, '{}', '', 0)",
        [json!({ "session": { "mode": "auto" } }).to_string()],
    )
    .unwrap();
    let member = |id: &str, employee: &str, agent: &str, session: Value| {
        let kind = if agent == "cc" { "claude" } else { "antigravity" };
        json!({ "id": id, "employee": employee, "employeeVersion": (employee == "asked").then_some(1), "agent": agent,
            "kind": kind, "session": session, "permission": "Auto" })
    };
    let auto = || json!({ "mode": "auto" });
    let solo = |id: &str, kind: &str, m: Value| {
        conn.execute(
            "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES (?1, ?2, '', '/w', ?3, 'waiting', 0)",
            params![id, kind, json!({ "members": [m] }).to_string()],
        )
        .unwrap();
    };
    let in_run = json!([
        member("lead", "open", "cc", auto()),
        member("a", "open", "ag", auto()),
        member("b", "asks", "ag", auto()),
        member("c", "open", "ag", json!({ "mode": "accept-edits" })),
        member("d", "", "picked", json!({})),
        member("e", "asks", "ag", json!({})),
        member("f", "gone", "ag", auto()),
        member("g", "asked", "ag", auto()),
    ]);
    conn.execute(
        "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES ('r', 'g', '/w', ?1, 'running', 0)",
        [json!({ "members": in_run }).to_string()],
    )
    .unwrap();
    solo("chat", "chat", member("lead", "open", "ag", auto()));
    solo("agent-chat", "chat", member("lead", "", "ag", auto()));
    solo("key-chat", "chat", member("lead", "", "ag", json!({})));
    solo("switched", "chat", member("lead", "open", "ag", auto()));
    solo("picked-before", "chat", member("lead", "", "picked", json!({ "mode": "default" })));
    solo("picked-auto", "chat", member("lead", "", "picked", auto()));
    solo("loop", "loop", member("lead", "open", "ag", auto()));
    solo("agent-loop", "loop", member("lead", "", "picked", auto()));
    solo("asking-loop", "loop", member("lead", "asks", "ag", auto()));
    let switch = |record: &str, data: Value| {
        conn.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner) VALUES (?1, 1, 0, 'session.control', 'lead', '', ?2, 'solo')",
            params![record, data.to_string()],
        )
        .unwrap();
    };
    switch("switched", json!({ "id": "mode", "value": "default", "via": "config", "by": "user" }));
    // The agent's own report, and a switch of something else, chose no mode.
    switch("chat", json!({ "id": "mode", "value": "default", "via": "mode" }));
    switch("agent-chat", json!({ "id": "model", "value": "m", "via": "config", "by": "user" }));

    let mut conn = Connection::open(&path).unwrap();
    let step = MIGRATIONS.iter().find(|m| m.version == 149).unwrap().steps.first().unwrap();
    let mut run = || {
        let tx = conn.transaction().unwrap();
        let n = apply(&tx, step, &given(None)).unwrap();
        tx.commit().unwrap();
        n
    };
    assert_eq!((run(), run()), (2 + 1 + 5, 0), "two agents, the run, and five of the others");
    let values = |c: &Value| -> Vec<String> {
        c["options"].as_array().unwrap().iter().map(|o| o["value"].as_str().unwrap().to_string()).collect()
    };
    let now = config(&conn, "agent", "ag")["options"].clone();
    for offered in [&now["mode"], &now["controls"][0]] {
        assert_eq!(
            (values(offered), &offered["current"]),
            (vec!["default".into(), "accept-edits".into(), "skip-permissions".into()], &json!("default"))
        );
    }
    assert_eq!(now["controls"][1], options["controls"][1]);
    assert_eq!(config(&conn, "agent", "cc")["options"], options);
    assert_eq!(config(&conn, "agent", "new")["options"], Value::Null);
    let members = |table: &str, id: &str| -> Vec<(String, String)> {
        let sql = format!("SELECT snapshot FROM {table} WHERE id = ?1");
        let s: String = conn.query_row(&sql, [id], |r| r.get(0)).unwrap();
        let s: Value = serde_json::from_str(&s).unwrap();
        let of = |m: &Value| (m["session"]["mode"].as_str().unwrap().into(), m["permission"].as_str().unwrap().into());
        s["members"].as_array().unwrap().iter().map(of).collect()
    };
    let is = |mode: &str, permission: &str| (mode.to_string(), permission.to_string());
    let skips = || is("skip-permissions", "Skip permissions");
    assert_eq!(
        members("runs", "r"),
        [
            is("auto", "Auto"),
            skips(),
            is("auto", "Auto"),
            is("accept-edits", "Auto"),
            skips(),
            is("default", "Auto"),
            is("auto", "Auto"),
            is("auto", "Auto"),
        ]
    );
    for id in ["chat", "agent-chat", "key-chat", "loop", "agent-loop"] {
        assert_eq!(members("solos", id), [skips()], "{id}");
    }
    for id in ["switched", "picked-auto", "asking-loop"] {
        assert_eq!(members("solos", id), [is("auto", "Auto")], "{id}");
    }
    assert_eq!(members("solos", "picked-before"), [is("default", "Auto")]);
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
            "standIn": "", "outOfQuotaAt": null,
            // Version 156: no session was refused its sign-in, and the person started its check.
            "signedOutAt": null, "checkedByJanus": false })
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

/// Version 150: a failed sign-in of before, which does not say why, is forgotten; one that does say, and
/// every other, stays. The logs of the sign-in programs go, the checks' stay; a second run and one without
/// a home change nothing.
#[test]
fn sign_ins_that_do_not_say_why_and_their_logs_go() {
    let path = temp_path("sign-in-logs");
    drop(open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    for (id, login) in [
        ("old", json!({ "state": "failed", "at": 1 })),
        ("said", json!({ "state": "failed", "at": 1, "error": "x" })),
        ("done", json!({ "state": "done", "at": 1 })),
    ] {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('agent', ?1, ?2, 0)",
            params![id, json!({ "id": id, "kind": "codex", "login": login }).to_string()],
        )
        .unwrap();
    }
    let home = home_of(&path).to_path_buf();
    let logs = home.join("logs/agents/old");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("login.log"), "https://…").unwrap();
    std::fs::write(logs.join("check.log"), "ok").unwrap();

    let step = Step::Home(steps::agents::sign_ins_say_why_and_keep_no_log);
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 1);
    assert!(logs.join("login.log").exists(), "a dry run touches no file");
    tx.rollback().unwrap();
    for changed in [2, 0] {
        let tx = conn.transaction().unwrap();
        assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), changed);
        tx.commit().unwrap();
    }
    assert!(!logs.join("login.log").exists() && logs.join("check.log").exists());
    assert!(config(&conn, "agent", "old").get("login").is_none());
    assert_eq!(config(&conn, "agent", "said")["login"]["error"], "x");
    assert_eq!(config(&conn, "agent", "done")["login"]["state"], "done");
}

/// Version 152: a key written in the environment of Codex, Grok or Antigravity is in the agent's
/// secrets file and, apart from the backup, no longer in any file of the database; the ordinary
/// settings stay, and so does what the secrets had. Claude Code's agents are as they were.
#[test]
fn keys_leave_every_agents_environment() {
    let path = temp_path("env-keys");
    drop(open_db(&path).unwrap());
    let layout = Layout::new(home_of(&path));
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 151);
    let put = |id: &str, kind: &str, env: Value| {
        let a = json!({ "id": id, "kind": kind, "env": env }).to_string();
        conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('agent', ?1, ?2, 0)", params![id, a])
            .unwrap();
    };
    let written = json!({ "GW_KEY": "typed-in-key", "OPENAI_BASE_URL": "https://gw.example.com/v1", "DEBUG": "1",
                          "ANTHROPIC_API_KEY": "another-typed-in-key", "UNSET": "" });
    for kind in ["codex", "grok", "antigravity"] {
        put(kind, kind, written.clone());
        std::fs::create_dir_all(layout.agent_secrets(kind).parent().unwrap()).unwrap();
        std::fs::write(layout.agent_secrets(kind), r#"{"apiKey":"sk-own","env":{"GW_KEY":"older","OLD":"x"}}"#)
            .unwrap();
    }
    put("cc", "claude", json!({ "GATEWAY_TOKEN": null, "ANTHROPIC_MODEL": "m" }));
    // An edit before the upgrade: SQLite keeps the text it replaced in the file.
    put("gone", "codex", json!({ "GW_KEY": "typed-in-key" }));
    conn.execute("DELETE FROM configs WHERE id = 'gone'", []).unwrap();
    drop(conn);

    let (db, report) = open_db(&path).unwrap();
    assert!(report.applied.iter().any(|(v, _, changed)| (*v, *changed) == (152, 3)), "{:?}", report.applied);
    for kind in ["codex", "grok", "antigravity"] {
        let env = config(&db.conn(), "agent", kind)["env"].clone();
        let want = json!({ "GW_KEY": null, "OPENAI_BASE_URL": "https://gw.example.com/v1", "DEBUG": "1",
                           "ANTHROPIC_API_KEY": null, "UNSET": "" });
        assert_eq!(env, want, "{kind}");
        let secrets: Value = serde_json::from_slice(&std::fs::read(layout.agent_secrets(kind)).unwrap()).unwrap();
        let want = json!({ "apiKey": "sk-own", "env": { "GW_KEY": "typed-in-key", "ANTHROPIC_API_KEY": "another-typed-in-key", "OLD": "x" } });
        assert_eq!(secrets, want, "{kind}: its own API key is not touched");
        assert!(janus_base::testkit::system::is_owner_only(&layout.agent_secrets(kind)));
    }
    assert_eq!(config(&db.conn(), "agent", "cc")["env"], json!({ "GATEWAY_TOKEN": null, "ANTHROPIC_MODEL": "m" }));
    // The service still has the database open: its log (WAL) is looked at too.
    let has_key = |file: &Path| {
        std::fs::read(file).unwrap_or_default().windows(b"typed-in-key".len()).any(|w| w == b"typed-in-key")
    };
    for file in std::fs::read_dir(path.parent().unwrap()).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_file()) {
        assert!(!has_key(&file), "{}", file.display());
    }
    assert!(has_key(&report.backup.unwrap()), "the backup before the upgrade has it, as the security document says");
}

/// Writing the database anew is owed until it was done: when something reads the old log just then,
/// or Janus stops before it, the next start does it.
#[test]
fn old_keys_are_written_over_at_a_later_start_when_they_could_not_be() {
    let path = temp_path("env-keys-owed");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 151);
    let a = json!({ "id": "a", "kind": "codex", "env": { "GW_KEY": "typed-in-key" } }).to_string();
    conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('agent', 'a', ?1, 0)", params![a]).unwrap();
    drop(conn);
    let has_key = || {
        let files = std::fs::read_dir(path.parent().unwrap()).unwrap().flatten().map(|e| e.path());
        files
            .filter(|p| p.is_file())
            .any(|f| std::fs::read(f).unwrap_or_default().windows(b"typed-in-key".len()).any(|w| w == b"typed-in-key"))
    };
    let owed = Layout::new(home_of(&path)).rewrite_owed();
    // A reader keeps the log from being emptied.
    let reader = Connection::open(&path).unwrap();
    reader.execute_batch("BEGIN; SELECT count(*) FROM configs;").unwrap();
    let (db, _) = open_db(&path).unwrap();
    assert!(config(&db.conn(), "agent", "a")["env"]["GW_KEY"].is_null(), "the upgrade itself went through");
    assert!(has_key() && owed.is_file());
    drop(reader);
    drop(db);
    let (_db, again) = open_db(&path).unwrap();
    assert!(again.applied.is_empty() && !has_key() && !owed.exists());
}

/// Version 152 stopped halfway keeps every value: the secrets file is written before the database
/// changes, and when a later agent cannot be done nothing in the database has. Done again it ends the
/// same, and again after that it changes nothing. A dry run touches no file.
#[test]
fn keys_that_were_leaving_are_never_lost() {
    let path = temp_path("env-keys-halfway");
    drop(open_db(&path).unwrap());
    let layout = Layout::new(home_of(&path));
    let mut conn = Connection::open(&path).unwrap();
    for id in ["a", "b"] {
        let a = json!({ "id": id, "kind": "grok", "env": { "GW_KEY": format!("key-of-{id}") } }).to_string();
        conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('agent', ?1, ?2, 0)", params![id, a])
            .unwrap();
    }
    let home = home_of(&path).to_path_buf();
    let step = Step::Home(steps::agents::every_agents_env_keeps_its_keys_out);
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 2);
    assert!(!layout.agent_secrets("a").exists());
    tx.rollback().unwrap();

    // The second agent's secrets cannot be read.
    std::fs::create_dir_all(layout.agent_secrets("b").parent().unwrap()).unwrap();
    std::fs::write(layout.agent_secrets("b"), "{ cut off").unwrap();
    let tx = conn.transaction().unwrap();
    assert!(apply(&tx, &step, &given(Some(&home))).is_err());
    drop(tx);
    for id in ["a", "b"] {
        assert_eq!(config(&conn, "agent", id)["env"]["GW_KEY"], format!("key-of-{id}"), "still in the database");
    }
    assert_eq!(
        std::fs::read_to_string(layout.agent_secrets("b")).unwrap(),
        "{ cut off",
        "and the file is left as it is"
    );

    std::fs::write(layout.agent_secrets("b"), r#"{"apiKey":"sk-own"}"#).unwrap();
    for changed in [2, 0] {
        let tx = conn.transaction().unwrap();
        assert_eq!(apply(&tx, &step, &given(Some(&home))).unwrap(), changed);
        tx.commit().unwrap();
    }
    for id in ["a", "b"] {
        assert_eq!(config(&conn, "agent", id)["env"], json!({ "GW_KEY": null }));
        let secrets: Value = serde_json::from_slice(&std::fs::read(layout.agent_secrets(id)).unwrap()).unwrap();
        assert_eq!(secrets["env"]["GW_KEY"], format!("key-of-{id}"));
    }
}

/// Version 154: a runtime's pin comes into the database as it held: not one on a version that is not
/// the current one, nor an empty one. One the database has stays; without a home nothing changes.
#[test]
fn pins_leave_the_cache() {
    let path = temp_path("pins");
    drop(open_db(&path).unwrap());
    let runtimes = home_of(&path).join("cache/runtimes");
    for (id, current, pin) in [
        ("claude", Some("9.9.9"), Some("9.9.9\n")),
        ("codex", Some("2.0.0"), Some("1.0.0")),
        ("opencode", Some("1.0.0"), None),
        ("grok", None, Some("1.0.0")),
        ("antigravity", Some("1.0.0"), Some("")),
    ] {
        std::fs::create_dir_all(runtimes.join(id)).unwrap();
        if let Some(v) = current {
            janus_base::sys::link(v, runtimes.join(id).join("current")).unwrap();
        }
        if let Some(v) = pin {
            std::fs::write(runtimes.join(id).join("pinned"), v).unwrap();
        }
    }
    let mut conn = Connection::open(&path).unwrap();
    let step = Step::Home(steps::agents::pins_leave_the_cache);
    for (home, changed) in [(None, 0), (Some(home_of(&path)), 1), (Some(home_of(&path)), 0)] {
        let tx = conn.transaction().unwrap();
        assert_eq!(apply(&tx, &step, &given(home)).unwrap(), changed);
        tx.commit().unwrap();
    }
    let pins: Vec<String> = conn
        .prepare("SELECT data FROM configs WHERE kind = 'pinned_runtime'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(pins, [r#"{"id":"claude","version":"9.9.9"}"#]);
}

/// Version 178: a checked Agent says what its own plan mode is, so a chat offers it before the next check; one of a
/// kind without one, one that does not list the control and one not checked have none, and a second run changes nothing.
#[test]
fn a_checked_agent_says_what_its_plan_mode_is() {
    let path = temp_path("plan-mode");
    drop(open_db(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    rewind(&conn, 176);
    let select = |id: &str| json!({ "id": id, "type": "select", "via": "config", "current": "default", "options": [{ "value": "default" }] });
    for (id, kind, options) in [
        ("cc", "claude", json!({ "controls": [select("mode")] })),
        ("cx", "codex", json!({ "controls": [select("mode"), select("collaboration_mode")] })),
        ("old", "codex", json!({ "controls": [select("mode")] })),
        ("gk", "grok", json!({ "controls": [select("mode")] })),
        ("new", "claude", Value::Null),
    ] {
        let data = json!({ "id": id, "kind": kind, "name": id, "options": options });
        let sql = "INSERT INTO configs (kind, id, data, updated_at) VALUES ('agent', ?1, ?2, 0)";
        conn.execute(sql, params![id, data.to_string()]).unwrap();
    }
    let step = MIGRATIONS.iter().find(|m| m.version == 178).unwrap().steps.first().unwrap();
    let mut run = || {
        let tx = conn.transaction().unwrap();
        let n = apply(&tx, step, &given(None)).unwrap();
        tx.commit().unwrap();
        n
    };
    assert_eq!((run(), run()), (4, 0));
    let plan = |id: &str| config(&conn, "agent", id)["options"]["plan"].clone();
    assert_eq!((&plan("cc")["control"], &plan("cc")["option"]["value"]), (&json!("mode"), &json!("plan")));
    assert_eq!(plan("cx")["control"], "collaboration_mode");
    assert_eq!((plan("old"), plan("gk")), (Value::Null, Value::Null));
    assert_eq!(config(&conn, "agent", "new")["options"], Value::Null);
}
