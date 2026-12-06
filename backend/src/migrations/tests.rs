//! Data upgrade tests: old data reaches the latest shape, and a shape change cannot ship without
//! a migration.

use super::*;
use serde_json::json;

/// Where the database of a fresh home for `name` is (`data/janus.db`).
fn temp_path(name: &str) -> PathBuf {
    let dir = crate::scratch::dir(&format!("migrate-{name}"));
    let db = Layout::new(&dir).db();
    std::fs::create_dir_all(db.parent().unwrap()).unwrap();
    db
}

/// The home a test database belongs to.
fn home_of(db: &Path) -> &Path {
    db.parent().and_then(Path::parent).unwrap()
}

/// Open the database the way the service does, upgrading it.
fn open(db: &Path) -> Result<(crate::db::Db, Report)> {
    crate::db::Db::open(&Layout::new(home_of(db)))
}

/// A database as Janus 2026.11.18 left it (`testdata/upgrade/v0.sql`, written by that release).
fn old_database(name: &str) -> PathBuf {
    let path = temp_path(name);
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(BASELINE).unwrap();
    conn.execute_batch(include_str!("../../testdata/upgrade/v0.sql")).unwrap();
    path
}

fn config(conn: &Connection, kind: &str, id: &str) -> Value {
    let data: String = conn
        .query_row("SELECT data FROM configs WHERE kind = ?1 AND id = ?2", params![kind, id], |r| r.get(0))
        .unwrap();
    serde_json::from_str(&data).unwrap()
}

#[test]
fn versions_count_up_from_one() {
    for (i, m) in MIGRATIONS.iter().enumerate() {
        assert_eq!(m.version as usize, i + 1, "{}", m.name);
        assert!(!m.name.is_empty() && !m.steps.is_empty());
        for step in m.steps {
            if let Step::UndoneBy(later) = step {
                assert!(*later > m.version && MIGRATIONS.iter().any(|n| n.version == *later), "{}", m.name);
                assert_eq!(undone_by(m.version), Some(*later));
            }
        }
    }
}

#[test]
fn a_new_database_starts_at_the_latest_version_without_a_backup() {
    let path = temp_path("fresh");
    let (db, report) = open(&path).unwrap();
    assert_eq!((report.from, report.to, db.data_version().unwrap()), (0, latest(), latest()));
    assert!(report.backup.is_none(), "nothing to back up");
    assert!(!home_of(&path).join("backups").exists());
}

/// Version 30: a Loop's own session no longer names its Loop in `runs.loop_id`; a run the Loop
/// dispatched still does.
#[test]
fn loop_id_names_only_the_loop_that_dispatched_a_run() {
    let path = temp_path("loop-id");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    for (id, kind) in [("r-session", "loop"), ("r-dispatched", "goal")] {
        conn.execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at, origin, loop_id)
             VALUES (?1, ?2, 'g', '/w', '{}', 'running', 0, 'loop', 'l1')",
            params![id, kind],
        )
        .unwrap();
    }
    conn.pragma_update(None, "user_version", 29).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let loop_of = |id: &str| -> Option<String> {
        conn.query_row("SELECT loop_id FROM runs WHERE id = ?1", params![id], |r| r.get(0)).unwrap()
    };
    assert_eq!(loop_of("r-session"), None);
    assert_eq!(loop_of("r-dispatched").as_deref(), Some("l1"));
}

/// What 2026.11.18 wrote reaches the latest shape: the role label is gone from roles and run
/// members, default roles know their origin, the custom command agent is gone, everything else
/// is as it was.
#[test]
fn old_data_upgrades_with_a_backup_and_ends_in_the_latest_shape() {
    let path = old_database("old");
    let before = Connection::open(&path).unwrap();
    let workspace_before: String =
        before.query_row("SELECT data FROM configs WHERE kind = 'workspace'", [], |r| r.get(0)).unwrap();
    // A past run whose members ran on a custom command agent.
    before
        .execute("UPDATE runs SET config = replace(config, '\"kind\": \"claude\"', '\"kind\": \"custom\"') WHERE id = 'run-old'", [])
        .unwrap();
    drop(before);

    let (_db, report) = open(&path).unwrap();
    assert_eq!((report.from, report.to), (0, latest()));
    let backup = report.backup.expect("a backup before upgrading");
    assert!(backup.exists() && backup.file_name().unwrap().to_string_lossy().starts_with("janus-v0-"));
    assert_eq!(report.applied.iter().map(|a| a.0).collect::<Vec<_>>(), (1..=latest()).collect::<Vec<_>>());

    let conn = Connection::open(&path).unwrap();
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new(), "every object has the latest shape");
    let custom: String = conn
        .query_row("SELECT id FROM configs WHERE kind = 'role' AND data LIKE '%测试员%'", [], |r| r.get(0))
        .unwrap();
    let custom = config(&conn, "role", &custom);
    assert!(custom.get("role").is_none() && custom.get("seed").is_none() && custom["prompt"] == "只写测试");
    // Version 9: the custom command agent is gone, and the role bound to it is unbound.
    assert_eq!(custom["connection"], "", "the role is left without an agent");
    let agents: Vec<String> = conn
        .prepare("SELECT id FROM configs WHERE kind = 'connection'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(agents, ["claude"], "only the Claude Code agent is left");
    let workspace_after: String =
        conn.query_row("SELECT data FROM configs WHERE kind = 'workspace'", [], |r| r.get(0)).unwrap();
    // Version 17 renames the default roles it names; nothing else in it changes.
    let mut expected: Value = serde_json::from_str(&workspace_before).unwrap();
    expected["lead"] = json!("zhang-yiming");
    for (m, now) in expected["members"].as_array_mut().unwrap().iter_mut().zip(["zhang-yiming", "qiu-bojun", "lei-jun"])
    {
        m["role"] = json!(now);
    }
    assert_eq!(
        serde_json::from_str::<Value>(&workspace_after).unwrap(),
        expected,
        "the rest of the workspace is left alone"
    );
    let team: Value = serde_json::from_str(
        &conn.query_row("SELECT config FROM runs WHERE id = 'run-old'", [], |r| r.get::<_, String>(0)).unwrap(),
    )
    .unwrap();
    for m in team["team"].as_array().unwrap() {
        assert!(m.get("role").is_none() && m.get("model_label").is_none() && m["role_id"].is_string(), "{m}");
        assert_eq!(m["runtime"], "claude", "a member that ran on a custom command reads as Claude Code: {m}");
    }
    let members: Vec<crate::orchestrator::Member> =
        serde_json::from_value(team["team"].clone()).unwrap_or_else(|e| panic!("the past run's team reads: {e}"));
    assert!(!members.is_empty());
    for id in ["zhang-yiming", "li-yanhong", "zhang-xiaolong", "qiu-bojun", "lei-jun", "friend", "recruiter"] {
        assert_eq!(config(&conn, "role", id)["seed"]["id"], id, "{id} knows its origin");
    }
    drop(conn);

    // Opening again changes nothing and takes no second backup; a table a migration dropped
    // (the run leases) does not come back with the baseline.
    let (_db, again) = open(&path).unwrap();
    assert!(again.applied.is_empty() && again.backup.is_none());
    assert_eq!(std::fs::read_dir(backup.parent().unwrap()).unwrap().count(), 1);
    let leases: i64 = Connection::open(&path)
        .unwrap()
        .query_row("SELECT count(*) FROM sqlite_master WHERE name = 'leases'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(leases, 0);
}

/// Version 5 said who may use each library item and version 11 takes it back out: every item is
/// for every digital worker, in the library and in the runs, and roles no longer pick items.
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

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for id in ["i-skill", "i-mcp"] {
        assert!(config(&conn, "library_item", id).get("reach").is_none(), "{id}");
    }
    let team: Value = serde_json::from_str(
        &conn.query_row("SELECT config FROM runs WHERE id = 'run-old'", [], |r| r.get::<_, String>(0)).unwrap(),
    )
    .unwrap();
    assert!(team["team"][0]["resources"][0].get("reach").is_none());
    // Version 29: every server runs once per run; none says how.
    assert!(config(&conn, "library_item", "i-mcp")["server"].get("process").is_none());
    assert!(team["team"][0]["resources"][0]["server"].get("process").is_none());
    assert!(config(&conn, "role", "zhang-yiming").get("resources").is_none(), "roles no longer pick items");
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

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let glm = config(&conn, "connection", "glm");
    assert_eq!(
        (glm["kind"].as_str(), glm["auth"].as_str(), glm["status"].as_str()),
        (Some("claude"), Some("apikey"), Some("untested"))
    );
    assert!(glm.get("endpoint").is_none());
    let env = &glm["env"];
    assert_eq!(env["ANTHROPIC_BASE_URL"], "https://api.z.ai/api/anthropic", "the endpoint it was given");
    assert_eq!(env["ANTHROPIC_DEFAULT_OPUS_MODEL"], "glm-6", "the person's own value wins");
    assert!(env.get("API_TIMEOUT_MS").is_none(), "a variable the person unset stays unset");
    assert_eq!(env.get("MINE"), Some(&Value::Null));
    let secrets = std::fs::read(Layout::new(home_of(&path)).agent_secrets("glm")).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&secrets).unwrap()["env"]["MINE"], "1");
    assert_eq!(config(&conn, "connection", "ds")["env"]["ANTHROPIC_BASE_URL"], "https://api.deepseek.com/anthropic");
    assert_eq!(config(&conn, "connection", "cx")["status"], "ok", "other agents are left alone");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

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

    open(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let cc = config(&conn, "connection", "cc");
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
    assert_eq!(apply(&tx, &step, Some(home_of(&path))).unwrap(), 0, "a second run changes nothing");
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

    open(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let one = config(&conn, "connection", "one");
    assert_eq!(
        (one["api"].as_str(), one["baseUrl"].as_str()),
        (Some("openai-completions"), Some("https://api.deepseek.com/v1"))
    );
    assert_eq!(one["env"], json!({ "HTTPS_PROXY": "http://proxy" }), "the key leaves the environment");
    assert_eq!((one["status"].as_str(), one.get("error")), (Some("untested"), None), "checked again");
    let secrets: Value = serde_json::from_slice(&std::fs::read(layout.agent_secrets("one")).unwrap()).unwrap();
    assert_eq!(secrets, json!({ "apiKey": "sk-ds", "env": {} }));
    let two = config(&conn, "connection", "two");
    assert_eq!((two["api"].as_str(), two.get("baseUrl")), (Some("openai-completions"), None));
    assert_eq!(two["env"], json!({ "GEMINI_API_KEY": null, "OPENAI_API_KEY": null }), "several keys stay");
    let copied = config(&conn, "connection", "copied");
    assert!(copied.get("api").is_none() && copied["status"] == "error", "copying this Mac's setup is left alone");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Home(steps::agents::pi_custom_api);
    assert_eq!(apply(&tx, &step, Some(home_of(&path))).unwrap(), 0, "a second run changes nothing");
}

/// Version 15: data seeded before 老友 existed gets it as a default role with no agent bound. A
/// person's own role under that id keeps its own settings; it becomes the default role only when
/// its text is the very text shipped, and otherwise stays theirs as it is.
#[test]
fn old_friend_joins_the_default_roles() {
    let path = old_database("old-friend");
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    // Added under the id of its time, moved to its current one by version 17.
    let shipped = config(&conn, "role", "friend");
    assert_eq!((shipped["name"].as_str(), shipped["connection"].as_str()), (Some("老友"), Some("")));
    assert_eq!(shipped["seed"]["id"], "friend");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    drop(conn);

    let mine = |name: &str, prompt: &str, id: &str| {
        let path = old_database(name);
        let conn = Connection::open(&path).unwrap();
        let role = json!({ "id": "inner-grill", "name": "老友", "desc": shipped["desc"], "prompt": prompt,
            "connection": "", "model": "opus", "effort": "max", "session": {}, "lead": false, "color": "#be185d", "init": "老友" });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('role', 'inner-grill', ?1, 0)",
            params![role.to_string()],
        )
        .unwrap();
        drop(conn);
        open(&path).unwrap();
        config(&Connection::open(&path).unwrap(), "role", id)
    };
    let copied = mine("old-friend-copied", shipped["prompt"].as_str().unwrap(), "friend");
    assert_eq!(copied["seed"], shipped["seed"], "the shipped text copied by hand becomes the default role");
    assert_eq!(copied["model"], "opus", "keeping the person's own settings");
    let edited = mine("old-friend-edited", "我自己的老友", "inner-grill");
    assert!(edited.get("seed").is_none() && edited["prompt"] == "我自己的老友", "an edited one stays the person's");
}

/// Version 17: the default roles take ids that name what they do, everywhere they are named: the
/// record, a workspace's lead and members, the members of past runs, and the picture's folder.
/// A role of the person's own under an old id, or a default whose new id is taken, stays.
#[test]
fn default_roles_take_ids_that_name_what_they_do() {
    let path = old_database("rename");
    let home = home_of(&path).to_path_buf();
    let conn = Connection::open(&path).unwrap();
    // The person made their own "pmo" before, so the PMO keeps its old id.
    let pmo = json!({ "id": "pmo", "name": "我的 PMO", "desc": "", "prompt": "", "connection": "", "model": "", "effort": "",
        "session": {}, "lead": false, "color": "#64748b", "init": "PM" });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('role', 'pmo', ?1, 0)",
        params![pmo.to_string()],
    )
    .unwrap();
    drop(conn);
    // A picture where version 16 kept it.
    let picture = home.join("data/roles/implementer/avatar.png");
    std::fs::create_dir_all(picture.parent().unwrap()).unwrap();
    std::fs::write(&picture, b"png").unwrap();

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (then, now) in [("researcher", "li-yanhong"), ("implementer", "qiu-bojun"), ("reviewer", "lei-jun")] {
        assert!(
            conn.query_row("SELECT 1 FROM configs WHERE kind = 'role' AND id = ?1", [then], |_| Ok(())).is_err(),
            "{then} is gone"
        );
        let role = config(&conn, "role", now);
        assert_eq!((role["id"].as_str(), role["seed"]["id"].as_str()), (Some(now), Some(now)));
    }
    assert_eq!(config(&conn, "role", "coordinator")["seed"]["id"], "coordinator", "its new id was taken");
    assert_eq!(config(&conn, "role", "pmo")["name"], "我的 PMO", "the person's own role is theirs");
    let ws: String = conn.query_row("SELECT data FROM configs WHERE kind = 'workspace'", [], |r| r.get(0)).unwrap();
    let ws: Value = serde_json::from_str(&ws).unwrap();
    assert_eq!(ws["lead"], "coordinator");
    let members: Vec<&str> = ws["members"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(&members[..3], ["coordinator", "qiu-bojun", "lei-jun"]);
    let team: String = conn.query_row("SELECT config FROM runs WHERE id = 'run-old'", [], |r| r.get(0)).unwrap();
    let team: Value = serde_json::from_str(&team).unwrap();
    let roles: Vec<&str> = team["team"].as_array().unwrap().iter().map(|m| m["role_id"].as_str().unwrap()).collect();
    assert_eq!(roles, ["coordinator", "qiu-bojun"], "past runs show the roles they came from");
    assert!(!picture.exists() && home.join("data/roles/qiu-bojun/avatar.png").exists(), "the picture follows its role");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

#[test]
fn a_database_from_a_newer_janus_is_refused() {
    let path = temp_path("newer");
    open(&path).unwrap();
    Connection::open(&path).unwrap().pragma_update(None, "user_version", latest() + 1).unwrap();
    let err = open(&path).err().expect("refused").to_string();
    assert!(err.contains("更新的 Janus") && err.contains("backups"), "{err}");
}

#[test]
fn the_preview_leaves_the_database_alone() {
    let path = old_database("dry-run");
    let text = dry_run(&path).unwrap();
    assert!(text.contains(&format!("数据版本 0 → {}", latest())) && text.contains("所有数据都符合"), "{text}");
    let conn = Connection::open(&path).unwrap();
    assert_eq!(conn.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0)).unwrap(), 0);
    assert!(!home_of(&path).join("backups").exists());
}

/// Field steps change only what they apply to, so running one again changes nothing.
#[test]
fn field_steps_apply_once() {
    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(BASELINE).unwrap();
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('workspace', 'w', ?1, 1)",
        params![json!({ "id": "w", "old": 1, "keep": true }).to_string()],
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    let steps = [
        Step::Add { at: Target::Config("workspace"), field: "limit", default: || json!(4) },
        Step::Add { at: Target::Config("workspace"), field: "keep", default: || json!(false) },
        Step::Drop { at: Target::Config("workspace"), field: "old" },
        Step::Drop { at: Target::Config("workspace"), field: "gone" },
        Step::Sql("CREATE TABLE extra (id TEXT)"),
    ];
    let changed: Vec<usize> = steps.iter().map(|s| apply(&tx, s, None).unwrap()).collect();
    assert_eq!(changed, [1, 0, 1, 0, 0], "an existing field keeps its value; a missing one is not dropped");
    let again: Vec<usize> = steps[..4].iter().map(|s| apply(&tx, s, None).unwrap()).collect();
    assert_eq!(again, [0, 0, 0, 0]);
    tx.commit().unwrap();
    let data: String = conn.query_row("SELECT data FROM configs WHERE id = 'w'", [], |r| r.get(0)).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&data).unwrap(), json!({ "id": "w", "keep": true, "limit": 4 }));
}

/// The registered shapes and the tables match `testdata/data_shape.json`. A change to either is a
/// change of stored data: add a migration, then refresh the file with `just data-shape`.
#[test]
fn the_data_shape_matches_its_snapshot() {
    let recorded: Value = serde_json::from_str(include_str!("../../testdata/data_shape.json")).unwrap();
    let now = crate::data_shape::snapshot().unwrap();
    if recorded == now {
        return;
    }
    if recorded["dataVersion"] == now["dataVersion"] {
        panic!(
            "存储的数据结构变了，但没有新的迁移。在 backend/src/migrations.rs 的 MIGRATIONS 末尾加一条迁移，让旧数据变成新的结构，再运行 just data-shape 更新 testdata/data_shape.json。"
        );
    }
    panic!("有新的迁移：运行 just data-shape 更新 testdata/data_shape.json。");
}

/// Runs in a worktree from before data version 10 record the branch accepting merges back into:
/// the one checked out now when it has the run's start in its history, otherwise none.
#[test]
fn worktree_runs_record_where_accepting_merges_back() {
    let path = old_database("source-branch");
    let repo = home_of(&path).join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    let base = git(&["rev-parse", "HEAD"]);
    git(&["checkout", "-q", "--orphan", "other"]);
    git(&["commit", "-q", "--allow-empty", "-m", "unrelated"]);
    let other = git(&["rev-parse", "HEAD"]);
    git(&["checkout", "-q", "main"]);
    let conn = Connection::open(&path).unwrap();
    let run = |id: &str, base: &str, worktree: bool| {
        let mut c = json!({ "team": [], "git": true, "baseRef": base });
        if worktree {
            c["worktree"] = json!({ "repo": repo });
        }
        conn.execute(
            "INSERT INTO runs (id, goal, cwd, config, status, created_at) VALUES (?1, 'g', '/x', ?2, 'delivered', 0)",
            params![id, c.to_string()],
        )
        .unwrap();
    };
    run("on-main", &base, true);
    run("elsewhere", &other, true);
    run("in-place", &base, false);
    drop(conn);

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let worktree = |id: &str| {
        let c: String = conn.query_row("SELECT config FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        serde_json::from_str::<Value>(&c).unwrap()["worktree"].clone()
    };
    assert_eq!(worktree("on-main")["branch"], json!("main"));
    assert_eq!(worktree("elsewhere"), json!({ "repo": repo, "branch": null }), "main lacks its start");
    assert_eq!(worktree("in-place"), Value::Null, "a run without a worktree is left alone");
}

/// Runs no longer have a time or cost ceiling: one that waited for more budget is interrupted (the
/// person continues it), and no snapshot keeps the ceiling it was created with.
#[test]
fn runs_lose_their_budget_ceilings() {
    let path = old_database("no-budgets");
    let conn = Connection::open(&path).unwrap();
    let run = |id: &str, status: &str, config: Value| {
        conn.execute(
            "INSERT INTO runs (id, goal, cwd, config, status, created_at) VALUES (?1, 'g', '/x', ?2, ?3, 0)",
            params![id, config.to_string(), status],
        )
        .unwrap();
    };
    run("waiting", "waiting_input", json!({ "team": [], "costLimitUsd": 2.5, "tokenLimit": 1000 }));
    conn.execute(
        "INSERT INTO events (run_id, seq, ts, type, actor, text) VALUES ('waiting', 1, 0, 'run.budget_exhausted', 'janus', '预算用完')",
        [],
    )
    .unwrap();
    run("done", "delivered", json!({ "team": [] }));
    drop(conn);

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let row = |id: &str| {
        let (status, config): (String, String) = conn
            .query_row("SELECT status, config FROM runs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        (status, serde_json::from_str::<Value>(&config).unwrap())
    };
    let (status, config) = row("waiting");
    assert_eq!(status, "interrupted");
    // Its log says so too, so the run's own page shows it interrupted, with 「从中断处继续」.
    let (seq, kind): (i64, String) = conn
        .query_row("SELECT seq, type FROM events WHERE run_id = 'waiting' ORDER BY seq DESC LIMIT 1", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((seq, kind.as_str()), (2, "run.interrupted"));
    assert_eq!(config, json!({ "team": [], "tokenLimit": 1000, "lang": "zh" }), "only the cost ceiling goes");
    assert_eq!(row("done"), ("delivered".to_string(), json!({ "team": [], "lang": "zh" })));
}

/// Runs made before Loops were the person's own; a Loop's dispatch key is unique in its workspace.
#[test]
fn runs_record_who_they_are_for() {
    let path = old_database("origin");
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO runs (id, goal, cwd, config, status, created_at) VALUES ('old', 'g', '/x', '{\"workspace\":{\"id\":\"w\"}}', 'delivered', 0)",
        [],
    )
    .unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let (origin, loop_id): (String, Option<String>) = conn
        .query_row("SELECT origin, loop_id FROM runs WHERE id = 'old'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!((origin.as_str(), loop_id), ("user", None));
    let dispatch = |id: &str, ws: &str| {
        conn.execute(
            "INSERT INTO runs (id, goal, cwd, config, status, created_at, origin, loop_id, dispatch_key)
             VALUES (?1, 'g', '/x', ?2, 'queued', 0, 'loop', 'l1', 'k1')",
            params![id, json!({ "workspace": { "id": ws } }).to_string()],
        )
    };
    dispatch("a", "w").unwrap();
    assert!(dispatch("b", "w").is_err(), "one run per key in a workspace");
    dispatch("c", "other").unwrap();
}

/// A Loop's rhythm becomes a schedule: an interval comes round on the clock, a self-paced Loop
/// every 30 minutes, a manual one never by itself.
#[test]
fn loop_rhythms_become_schedules() {
    let path = old_database("schedule");
    let conn = Connection::open(&path).unwrap();
    let rhythm = |id: &str, rhythm: Value| {
        let data = json!({ "id": id, "workspace": "w", "name": "", "prompt": "p", "rhythm": rhythm, "state": "active", "run": "r" });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('loop', ?1, ?2, 0)",
            params![id, data.to_string()],
        )
        .unwrap();
    };
    rhythm("half", json!({ "kind": "interval", "minutes": 30 }));
    rhythm("hours", json!({ "kind": "interval", "minutes": 120 }));
    rhythm("day", json!({ "kind": "interval", "minutes": 1440 }));
    rhythm("self", json!({ "kind": "self_paced" }));
    rhythm("manual", json!({ "kind": "manual" }));
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (id, cron) in
        [("half", "*/30 * * * *"), ("hours", "0 */2 * * *"), ("day", "0 0 * * *"), ("self", "*/30 * * * *")]
    {
        let def = config(&conn, "loop", id);
        // Version 20 wrote the service's zone with it; version 38 drops it for Janus's.
        assert_eq!(def["schedule"], json!({ "cron": cron }), "{id}");
        assert!(def.get("rhythm").is_none());
        assert!(
            crate::data_shape::check(ConfigKind::Loop, &def).is_empty(),
            "{id}: {:?}",
            crate::data_shape::check(ConfigKind::Loop, &def)
        );
    }
    assert_eq!(config(&conn, "loop", "manual")["schedule"], Value::Null);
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
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let left: i64 = conn
        .query_row("SELECT COUNT(*) FROM configs WHERE kind IN ('host_link', 'host_env')", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

/// Version 32: the five defaults of the 产品研发 group take the names of the people they stand
/// for, and the pinyin of those names as their ids, everywhere they are named. A name the person
/// chose stays, and a default whose new id is taken keeps its old one.
#[test]
fn default_roles_take_the_names_of_their_people() {
    let path = old_database("people");
    let home = home_of(&path).to_path_buf();
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    // Back to what version 31 left: the ids, names and initials of that release.
    for (now, then, name, init) in [
        ("zhang-yiming", "pmo", "PMO", "LD"),
        ("li-yanhong", "marketing", "市场运营", "MK"),
        ("zhang-xiaolong", "product-manager", "产品经理", "PD"),
        ("qiu-bojun", "developer", "研发工程师", "RD"),
        ("lei-jun", "qa", "质量工程师", "QA"),
    ] {
        conn.execute(
            "UPDATE configs SET id = ?1, data = json_set(data, '$.id', ?1, '$.seed.id', ?1, '$.name', ?2, '$.init', ?3)
             WHERE kind = 'role' AND id = ?4",
            params![then, name, init, now],
        )
        .unwrap();
    }
    // One the person renamed keeps its name; another's new id is taken by a role of their own.
    conn.execute(
        "UPDATE configs SET data = json_set(data, '$.name', '我的 PMO') WHERE kind = 'role' AND id = 'pmo'",
        [],
    )
    .unwrap();
    let mine = crate::agents::test_role("zhang-ruimin", json!({ "name": "我的质量" }));
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('role', 'zhang-ruimin', ?1, 0)",
        params![mine.to_string()],
    )
    .unwrap();
    std::fs::create_dir_all(home.join("data/roles/developer")).unwrap();
    std::fs::write(home.join("data/roles/developer/avatar.png"), b"png").unwrap();
    conn.pragma_update(None, "user_version", 31).unwrap();
    drop(conn);
    open(&path).unwrap();

    let conn = Connection::open(&path).unwrap();
    for (id, name, init) in [
        ("zhang-yiming", "我的 PMO", "LD"),
        ("li-yanhong", "李彦宏", "彦宏"),
        ("zhang-xiaolong", "张小龙", "小龙"),
        ("qiu-bojun", "求伯君", "伯君"),
    ] {
        let role = config(&conn, "role", id);
        assert_eq!((role["name"].as_str(), role["init"].as_str()), (Some(name), Some(init)), "{id}");
        assert_eq!(role["seed"]["id"], id, "{id} knows its origin");
    }
    for then in ["pmo", "marketing", "product-manager", "developer"] {
        assert!(
            conn.query_row("SELECT 1 FROM configs WHERE kind = 'role' AND id = ?1", [then], |_| Ok(())).is_err(),
            "{then} is gone"
        );
    }
    assert!(home.join("data/roles/qiu-bojun/avatar.png").exists(), "the picture follows its role");
    // The new id of QA was taken, so that default stays where it was, name and all.
    assert_eq!(config(&conn, "role", "qa")["name"], "质量工程师");
    assert_eq!(config(&conn, "role", "zhang-ruimin")["name"], "我的质量");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 33: 张瑞敏 becomes 雷军 under the id `lei-jun`, everywhere the role is named; a name
/// the person chose stays.
#[test]
fn zhang_ruimin_becomes_lei_jun() {
    for (name, init, now) in [("张瑞敏", "瑞敏", ("雷军", "雷军")), ("我的质量", "瑞敏", ("我的质量", "瑞敏"))]
    {
        let path = old_database(&format!("lei-jun-{init}{}", name.len()));
        let home = home_of(&path).to_path_buf();
        open(&path).unwrap();
        let conn = Connection::open(&path).unwrap();
        // Back to what version 32 left.
        conn.execute(
            "UPDATE configs SET id = 'zhang-ruimin', data = json_set(data, '$.id', 'zhang-ruimin', '$.seed.id', 'zhang-ruimin', '$.name', ?1, '$.init', ?2)
             WHERE kind = 'role' AND id = 'lei-jun'",
            params![name, init],
        )
        .unwrap();
        conn.execute(
            "UPDATE configs SET data = json_set(data, '$.members', json('[{\"role\": \"zhang-ruimin\"}]')) WHERE kind = 'workspace'",
            [],
        )
        .unwrap();
        std::fs::create_dir_all(home.join("data/roles/zhang-ruimin")).unwrap();
        std::fs::write(home.join("data/roles/zhang-ruimin/avatar.png"), b"png").unwrap();
        conn.pragma_update(None, "user_version", 32).unwrap();
        drop(conn);
        open(&path).unwrap();

        let conn = Connection::open(&path).unwrap();
        let role = config(&conn, "role", "lei-jun");
        assert_eq!((role["name"].as_str(), role["init"].as_str()), (Some(now.0), Some(now.1)), "{name}");
        assert_eq!(role["seed"]["id"], "lei-jun");
        assert!(
            conn.query_row("SELECT 1 FROM configs WHERE kind = 'role' AND id = 'zhang-ruimin'", [], |_| Ok(()))
                .is_err()
        );
        let members: Vec<String> = conn
            .prepare("SELECT data FROM configs WHERE kind = 'workspace'")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|d| {
                serde_json::from_str::<Value>(&d.unwrap()).unwrap()["members"][0]["role"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();
        assert!(members.iter().all(|m| m == "lei-jun"), "{members:?}");
        assert!(home.join("data/roles/lei-jun/avatar.png").exists(), "the picture follows its role");
        assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    }
}

/// Digital employees are listed by group: the default ones join the group they ship in, the
/// person's own start in none.
#[test]
fn default_roles_join_their_groups() {
    let path = old_database("groups");
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (id, group) in [("zhang-yiming", "产品研发"), ("lei-jun", "产品研发"), ("rmwm60uas", ""), ("recruiter", "对话")]
    {
        assert_eq!(config(&conn, "role", id)["group"], group, "{id}");
    }
    assert_eq!(config(&conn, "role", "recruiter")["seed"]["id"], "recruiter", "招聘顾问 arrives as a default role");
}

/// Version 27: only the default 招聘顾问 proposes digital employees; everyone else, and every
/// member of a past run, does not.
#[test]
fn only_the_recruiter_proposes_employees() {
    let path = old_database("hires");
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (id, hires) in [("recruiter", true), ("zhang-yiming", false), ("rmwm60uas", false)] {
        assert_eq!(config(&conn, "role", id)["hires"], hires, "{id}");
    }
    let teams: Vec<String> = conn
        .prepare("SELECT config FROM runs")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let members: Vec<Value> = teams
        .iter()
        .flat_map(|c| serde_json::from_str::<Value>(c).unwrap()["team"].as_array().cloned().unwrap_or_default())
        .collect();
    assert!(!members.is_empty() && members.iter().all(|m| m["hires"] == false), "{members:?}");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 28: the defaults keep the groups 产品研发 (renamed from 产品上线, with everyone in it)
/// and 对话. The general digital worker, a default until now, goes when no workspace uses it and
/// the person never edited it, picture and all; used or edited, it stays as the person's own, out
/// of the 通用 group. Data from before it existed (version 6, undone) never gets it.
#[test]
fn the_general_worker_leaves_the_defaults() {
    let (seed_desc, seed_prompt) = ("通用", "什么都做");
    let general = |prompt: &str| {
        json!({ "id": "generalist", "name": "通用数字员工", "desc": seed_desc, "group": "通用", "prompt": prompt,
            "connection": "", "model": "", "effort": "", "session": {}, "lead": false, "hires": false, "color": "#64748b",
            "init": "通用", "avatar": "abc", "seed": { "id": "generalist", "desc": crate::agents::text_hash(seed_desc),
            "prompt": crate::agents::text_hash(seed_prompt) } })
    };
    // At data version 27, as the last release left it.
    let at_27 = |name: &str, role: Value, workspace: Option<Value>| {
        let path = temp_path(name);
        let mut conn = Connection::open(&path).unwrap();
        conn.execute_batch(BASELINE).unwrap();
        conn.execute_batch(include_str!("../../testdata/upgrade/v0.sql")).unwrap();
        drop(conn);
        open(&path).unwrap();
        conn = Connection::open(&path).unwrap();
        conn.execute("DELETE FROM configs WHERE kind = 'role' AND id = 'generalist'", []).unwrap();
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('role', 'generalist', ?1, 0)",
            params![role.to_string()],
        )
        .unwrap();
        let mine = crate::agents::test_role("mine", json!({ "group": "产品上线" }));
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('role', 'mine', ?1, 0)",
            params![mine.to_string()],
        )
        .unwrap();
        if let Some(w) = workspace {
            conn.execute(
                "INSERT INTO configs (kind, id, data, updated_at) VALUES ('workspace', 'w', ?1, 0)",
                params![w.to_string()],
            )
            .unwrap();
        }
        conn.execute(
            "UPDATE configs SET data = json_set(data, '$.group', '产品上线') WHERE kind = 'role' AND id = 'pmo'",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 27).unwrap();
        let picture = home_of(&path).join("data/roles/generalist/avatar.png");
        std::fs::create_dir_all(picture.parent().unwrap()).unwrap();
        std::fs::write(&picture, b"png").unwrap();
        drop(conn);
        open(&path).unwrap();
        (Connection::open(&path).unwrap(), picture)
    };
    let exists = |conn: &Connection| {
        conn.query_row("SELECT 1 FROM configs WHERE kind = 'role' AND id = 'generalist'", [], |_| Ok(())).is_ok()
    };

    let (conn, picture) = at_27("generalist-unused", general(seed_prompt), None);
    assert!(!exists(&conn) && !picture.exists(), "unused and untouched: it goes, picture and all");
    assert_eq!(config(&conn, "role", "zhang-yiming")["group"], "产品研发");
    assert_eq!(config(&conn, "role", "mine")["group"], "产品研发", "the person's own in the group move along");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());

    let (conn, picture) = at_27("generalist-edited", general("我自己的写法"), None);
    let kept = config(&conn, "role", "generalist");
    assert!(kept.get("seed").is_none() && kept["group"] == "" && kept["prompt"] == "我自己的写法" && picture.exists());

    let team = json!({ "id": "w", "name": "W", "path": "/tmp/w", "lead": "pmo", "brief": "",
        "members": [{ "role": "pmo" }, { "role": "generalist", "slots": 3 }] });
    let (conn, _) = at_27("generalist-used", general(seed_prompt), Some(team));
    let kept = config(&conn, "role", "generalist");
    assert!(kept.get("seed").is_none() && kept["group"] == "", "a workspace uses it: it stays, the person's own");
    assert_eq!(config(&conn, "workspace", "w")["members"][1]["role"], "generalist");

    // Data from before version 6 never had it, and does not get it now.
    let path = old_database("generalist-never");
    open(&path).unwrap();
    assert!(!exists(&Connection::open(&path).unwrap()));
}

/// Version 34: notes rest on no file and are not marked as written after outside content; their
/// earlier versions get a table of their own. Run again, it changes nothing.
#[test]
fn notes_keep_their_sources_and_versions() {
    let path = temp_path("note-history");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute(
        "INSERT INTO memories (id, workspace, kind, title, hook, body, run_id, who, author, created_at, updated_at)
         VALUES ('m1', 'ws', 'fact', 't', 'h', 'b', NULL, 'lead', 'lead', 0, 0)",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 33).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let (refs, external): (String, bool) = conn
        .query_row("SELECT refs, external FROM memories WHERE id = 'm1'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!((refs.as_str(), external), ("[]", false));
    let versions: i64 = conn.query_row("SELECT COUNT(*) FROM memory_revisions", [], |r| r.get(0)).unwrap();
    assert_eq!(versions, 0);
}

/// Version 37: the assistant's settings get a name, empty (Janus) for the ones saved before it.
#[test]
fn the_assistant_gets_a_name() {
    let path = temp_path("assistant-name");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant', 'assistant', ?1, 0)",
        params![
            json!({ "api": "openai", "baseUrl": "", "model": "m", "consentedAt": null, "briefAt": "08:30" })
                .to_string()
        ],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 36).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let s = config(&conn, "steward", "steward");
    assert_eq!((s["name"].as_str(), s["model"].as_str()), (Some(""), Some("m")));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 39: every brief written before has its row in the assistant's log, which says today's
/// brief was written even once the person deletes it; the conversation gets none.
#[test]
fn briefs_get_their_log_rows() {
    let path = temp_path("brief-log");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "INSERT INTO assistant_messages (id, kind, text, at) VALUES ('b1', 'brief', '今日简报', 100);
         INSERT INTO assistant_messages (id, kind, text, at) VALUES ('a1', 'reply', '好的', 200);",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 38).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let rows: Vec<(String, String, i64)> = conn
        .prepare("SELECT kind, data, at FROM steward_log")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    let (kind, data, at) = &rows[0];
    assert_eq!(
        (kind.as_str(), serde_json::from_str::<Value>(data).unwrap(), *at),
        ("brief", json!({ "brief": "b1", "collected": [] }), 100)
    );
}

/// Version 41: the organizing interval is kept in minutes. Only with the brief (0) becomes a day,
/// which a brief resets just the same; hours become minutes, and 12, no longer a choice, 8 hours.
#[test]
fn the_organizing_interval_turns_into_minutes() {
    let path = temp_path("organize-minutes");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    for (id, hours) in [("a0", 0), ("a2", 2), ("a12", 12)] {
        let s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "consentedAt": null, "briefAt": "08:30", "organizeEvery": hours });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    conn.pragma_update(None, "user_version", 40).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    // Then version 55 keeps 15 minutes to 4 hours: a day and 8 hours become 4 hours.
    for (id, minutes) in [("a0", 240), ("a2", 120), ("a12", 240)] {
        let s = config(&conn, "steward", id);
        assert_eq!((s["organizeMinutes"].as_u64(), s.get("organizeEvery")), (Some(minutes), None), "{id}: {s}");
    }
}

/// Version 55: the interval keeps 15 minutes to 4 hours; each other one takes the nearest.
#[test]
fn the_organizing_interval_takes_the_nearest_choice_left() {
    let path = temp_path("organize-choices");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    for (id, minutes) in
        [("m5", 5), ("m10", 10), ("m30", 30), ("m60", 60), ("m120", 120), ("m480", 480), ("m1440", 1440)]
    {
        let s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "organizeMinutes": minutes });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    conn.pragma_update(None, "user_version", 54).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (id, minutes) in
        [("m5", 15), ("m10", 15), ("m30", 30), ("m60", 60), ("m120", 120), ("m480", 240), ("m1440", 240)]
    {
        assert_eq!(config(&conn, "steward", id)["organizeMinutes"], minutes, "{id}");
    }
}

/// Version 42: sessions sources read Janus's own chats and team runs too; other sources none.
#[test]
fn sessions_sources_read_janus_chats_and_teams() {
    let path = temp_path("janus-records");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    for (id, kind) in [("s1", "sessions"), ("s2", "folder")] {
        let s = json!({ "id": id, "kind": kind, "name": "x", "enabled": true, "path": "", "records": [], "apps": [], "organize": false, "createdAt": 0 });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant_source', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    conn.pragma_update(None, "user_version", 41).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward_source", "s1")["janus"], json!(["chats", "teams"]));
    assert_eq!(config(&conn, "steward_source", "s2")["janus"], json!([]));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 43: the apps a notifications source read become apps it only collects, never ones it
/// judges; their notifications get a cursor and evidence of their own.
#[test]
fn picked_notification_apps_become_collected_only() {
    let path = temp_path("app-tiers");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    for (id, kind, apps) in [("n1", "notifications", json!(["com.a", "com.b"])), ("f1", "folder", json!([]))] {
        let s = json!({ "id": id, "kind": kind, "name": "x", "enabled": true, "path": "", "records": [], "janus": [], "apps": apps, "organize": false, "createdAt": 0 });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant_source', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    // What version 42 collected: items keyed by row id, Janus's own notifications among them.
    for (id, source, title) in [
        ("i1", "n1", "com.a · 王总"),
        ("i2", "n1", "io.github.duoyuli.janus · Janus"),
        ("i3", "f1", "io.github.duoyuli.janus · x"),
    ] {
        conn.execute(
            "INSERT INTO assistant_items (id, source, key, title, body, at, seen_at) VALUES (?1, ?2, ?1, ?3, '', 0, 0)",
            params![id, source, title],
        )
        .unwrap();
    }
    undo_45(&conn);
    conn.execute_batch(
        "DROP TABLE assistant_evidence; DROP TABLE assistant_notice_cursors; DROP TABLE assistant_gaps;",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 42).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let mut items = conn.prepare("SELECT id FROM steward_items ORDER BY id").unwrap();
    let items: Vec<String> = items.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    assert_eq!(
        items,
        ["i1", "i3"],
        "Janus's own notifications go, the others' stay (a folder's file named so stays too)"
    );
    let apps = config(&conn, "steward_source", "n1")["apps"].clone();
    let tiers: Vec<(&str, &str)> =
        apps.as_array().unwrap().iter().map(|a| (a["app"].as_str().unwrap(), a["tier"].as_str().unwrap())).collect();
    assert_eq!(tiers, [("com.a", "collect"), ("com.b", "collect")]);
    assert!(apps[0]["since"].as_i64().unwrap() > 1_700_000_000_000, "{apps}");
    assert_eq!(config(&conn, "steward_source", "f1")["apps"], json!([]));
    for table in ["steward_evidence", "steward_notice_cursors", "steward_gaps"] {
        let n: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "{table}");
    }
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 44: the conversation's messages say where they were said, the ones before it all in
/// the app; WeChat's connection, the messages seen and what went back get their tables, empty.
/// What version 43 kept (a notification's evidence) stays.
#[test]
fn messages_say_they_were_said_in_the_app() {
    let path = temp_path("message-via");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "DROP TABLE assistant_weixin; DROP TABLE assistant_weixin_seen; DROP TABLE assistant_weixin_replies;
         DROP TABLE assistant_messages;
         CREATE TABLE assistant_messages (id TEXT PRIMARY KEY, kind TEXT NOT NULL, text TEXT NOT NULL, at INTEGER NOT NULL);
         INSERT INTO assistant_messages (id, kind, text, at) VALUES ('u1', 'user', '你好', 100);
         INSERT INTO assistant_messages (id, kind, text, at) VALUES ('a1', 'reply', '收到', 200);
         INSERT INTO assistant_evidence (id, source, app, record, record_by, digest, delivered_at, observed_at)
           VALUES ('e1', 'n1', 'com.a', '1', 'rec', 'd', 1, 1);",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 43).unwrap();
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let via: Vec<crate::db::Via> = db.messages(0).unwrap().into_iter().map(|m| m.via).collect();
    assert_eq!(via, [crate::db::Via::App, crate::db::Via::App]);
    assert!(db.weixin_link().unwrap().is_none());
    drop(db);
    let conn = Connection::open(&path).unwrap();
    for (table, n) in [("steward_weixin_seen", 0), ("steward_weixin_replies", 0), ("steward_evidence", 1)] {
        let got: i64 = conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).unwrap();
        assert_eq!(got, n, "{table}");
    }
}

/// What version 45 added, taken out again: a database as version 44 left it.
fn undo_45(conn: &Connection) {
    conn.execute_batch(
        "DROP TABLE assistant_grant; DROP TABLE assistant_events; DROP TABLE assistant_batches;
         DROP TABLE assistant_batch_members; DROP TABLE assistant_attempts; DROP TABLE assistant_decisions;
         DROP TABLE assistant_digests; DROP TABLE assistant_digest_members; DROP TABLE assistant_tells;",
    )
    .unwrap();
}

/// Version 45: the assistant's settings get proactive judging (on) and the quiet hours
/// (22:00–08:00); the grant starts at 0 and the judging tables are there, empty.
#[test]
fn assistant_settings_get_proactive_judging_and_quiet_hours() {
    let path = temp_path("proactive");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    let s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "consentedAt": null, "briefAt": "08:30", "organizeMinutes": 1440 });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant', 'assistant', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    undo_45(&conn);
    conn.pragma_update(None, "user_version", 44).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let s = config(&conn, "steward", "steward");
    assert_eq!((&s["proactive"], &s["quietFrom"], &s["quietTo"]), (&json!(true), &json!("22:00"), &json!("08:00")));
    let n: i64 = conn.query_row("SELECT n FROM steward_grant", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 46: an app judged in the quiet hours too is judged as the others are, since when
/// unchanged; the other apps and sources stay as they were.
#[test]
fn apps_judged_in_the_quiet_hours_too_are_judged_as_the_others() {
    let path = temp_path("judge-always");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    let apps = json!([
        { "app": "com.a", "tier": "judge_always", "since": 5 },
        { "app": "com.b", "tier": "collect", "since": 6 },
        { "app": "com.c", "tier": "judge", "since": 7 },
    ]);
    for (id, apps) in [("n1", apps.clone()), ("n2", json!([{ "app": "com.d", "tier": "collect", "since": 8 }]))] {
        let s = json!({ "id": id, "kind": "notifications", "name": "x", "enabled": true, "path": "", "records": [], "janus": [], "apps": apps, "organize": false, "createdAt": 0 });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant_source', ?1, ?2, 0)",
            params![id, s.to_string()],
        )
        .unwrap();
    }
    conn.pragma_update(None, "user_version", 45).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let mut want = apps;
    want[0]["tier"] = json!("judge");
    assert_eq!(config(&conn, "steward_source", "n1")["apps"], want);
    assert_eq!(
        config(&conn, "steward_source", "n2")["apps"],
        json!([{ "app": "com.d", "tier": "collect", "since": 8 }])
    );
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 47: the conversation's messages say which pictures came with them; the ones before
/// had none.
#[test]
fn messages_from_before_pictures_have_none() {
    let path = temp_path("message-images");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "ALTER TABLE assistant_messages DROP COLUMN images;
         INSERT INTO assistant_messages (id, kind, text, at, via) VALUES ('u1', 'user', '你好', 100, 'weixin');",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 46).unwrap();
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let m = db.messages(0).unwrap();
    assert_eq!((m[0].text.as_str(), m[0].via, m[0].images.len()), ("你好", crate::db::Via::Weixin, 0));
}

/// Version 48: the assistant's settings say briefs do not go to WeChat until the person chooses
/// it, and what became of each brief in WeChat has its table, empty.
#[test]
fn briefs_do_not_go_to_wechat_until_chosen() {
    let path = temp_path("brief-weixin");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    let s = json!({ "name": "", "api": "openai", "baseUrl": "", "model": "m", "consentedAt": null, "briefAt": "08:30",
                    "organizeMinutes": 1440, "proactive": true, "quietFrom": "22:00", "quietTo": "08:00", "keyVersion": "" });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant', 'assistant', ?1, 0)",
        params![s.to_string()],
    )
    .unwrap();
    conn.execute_batch("DROP TABLE assistant_weixin_briefs;").unwrap();
    conn.pragma_update(None, "user_version", 47).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "steward", "steward")["briefWeixin"], json!(false));
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM steward_weixin_briefs", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 50: every chat so far was with a digital employee, in a directory of its own; a goal
/// run gets nothing, and a chat that already says where it is keeps it.
#[test]
fn earlier_chats_were_with_an_employee_in_their_own_directory() {
    let path = temp_path("chat-place");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    let project = json!({ "team": [], "chat": { "with": "agent", "dir": "project" } });
    for (id, kind, config) in
        [("c1", "chat", json!({ "team": [] })), ("c2", "chat", project.clone()), ("g1", "goal", json!({}))]
    {
        conn.execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES (?1, ?2, '', '/tmp', ?3, 'interrupted', 0)",
            params![id, kind, config.to_string()],
        )
        .unwrap();
    }
    conn.pragma_update(None, "user_version", 49).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let chat = |id: &str| -> Value {
        let c: String = conn.query_row("SELECT config FROM runs WHERE id = ?1", params![id], |r| r.get(0)).unwrap();
        serde_json::from_str::<Value>(&c).unwrap()["chat"].clone()
    };
    assert_eq!(chat("c1"), json!({ "with": "role", "dir": "own" }));
    assert_eq!(chat("c2"), project["chat"]);
    assert_eq!(chat("g1"), Value::Null);
}

/// Version 52: the memory of 「关于我」 and its log rows are gone (the wiki starts empty); each
/// todo becomes a follow-up, with no team, page or run, and its log row says so.
#[test]
fn todos_become_follow_ups_and_the_memory_goes() {
    let path = temp_path("follow-ups");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "DROP TABLE assistant_follow_ups; DROP TABLE assistant_citations; DROP TABLE assistant_suggestions;
         CREATE TABLE assistant_memory (
             id TEXT PRIMARY KEY, topic TEXT NOT NULL, text TEXT NOT NULL, basis TEXT NOT NULL,
             created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
         CREATE TABLE assistant_todos (
             id TEXT PRIMARY KEY, text TEXT NOT NULL, due INTEGER, done_at INTEGER, created_at INTEGER NOT NULL);
         INSERT INTO assistant_memory VALUES ('m1', '工作', '写 Rust', '[]', 1, 1);
         INSERT INTO assistant_todos VALUES ('t1', '回复王总', 500, NULL, 100);
         INSERT INTO assistant_log (id, kind, data, at) VALUES ('l1', 'memory', '{\"after\":{\"text\":\"写 Rust\"}}', 1);
         INSERT INTO assistant_log (id, kind, data, at) VALUES ('l2', 'todo', '{\"todo\":\"t1\",\"text\":\"回复王总\",\"by\":\"a1\"}', 2);",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 51).unwrap();
    drop(conn);
    let (db, _) = open(&path).unwrap();
    let f = db.follow_up("t1").unwrap().unwrap();
    assert_eq!((f.text.as_str(), f.due, f.created_at), ("回复王总", Some(500), 100));
    assert!(f.team.is_none() && f.page.is_none() && f.run.is_none());
    let log = db.log(10).unwrap();
    assert_eq!(log.len(), 1, "the memory's row is gone");
    assert_eq!(log[0].kind, crate::db::LogKind::FollowUp);
    assert_eq!(log[0].data, json!({ "followUp": "t1", "text": "回复王总", "by": "a1" }));
    drop(db);
    let conn = Connection::open(&path).unwrap();
    let tables: i64 = conn
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name IN ('steward_memory', 'steward_todos')", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(tables, 0);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Undo version 53 on a database at the latest version, for a test of an earlier migration: the
/// steward's tables, settings and sources take the assistant's names they had then.
fn before_steward(conn: &Connection) {
    let named = |kind: &str| -> Vec<(String, Option<String>)> {
        conn.prepare("SELECT name, sql FROM sqlite_master WHERE type = ?1 AND name LIKE 'steward\\_%' ESCAPE '\\'")
            .unwrap()
            .query_map([kind], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    let indexes = named("index");
    for (name, _) in &indexes {
        conn.execute_batch(&format!("DROP INDEX \"{name}\";")).unwrap();
    }
    for (name, _) in named("table") {
        conn.execute_batch(&format!(
            "ALTER TABLE \"{name}\" RENAME TO \"{}\";",
            name.replacen("steward_", "assistant_", 1)
        ))
        .unwrap();
    }
    for (_, sql) in indexes {
        conn.execute_batch(&sql.unwrap().replace("steward_", "assistant_")).unwrap();
    }
    conn.execute_batch(
        "UPDATE configs SET kind = 'assistant', id = 'assistant' WHERE kind = 'steward';
         UPDATE configs SET kind = 'assistant_source' WHERE kind = 'steward_source';",
    )
    .unwrap();
}

/// Version 53: the assistant is the steward. Its tables (and indexes), settings and sources, the
/// runs it passed on and their events, and its folders in the Janus home take the new name.
#[test]
fn the_assistant_becomes_the_steward() {
    let path = temp_path("steward");
    let home = home_of(&path).to_path_buf();
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    before_steward(&conn);
    conn.execute_batch(
        "INSERT INTO assistant_follow_ups (id, text, created_at) VALUES ('t1', '周五前回复', 0);
         INSERT INTO runs (id, kind, goal, cwd, config, status, created_at, origin, dispatch_key)
           VALUES ('r1', 'goal', 'g', '/w', '{}', 'running', 0, 'assistant', 'assistant:u1'),
                  ('r2', 'goal', 'g', '/w', '{}', 'running', 0, 'assistant', 'follow-up:t1');
         INSERT INTO events (run_id, seq, ts, type, actor, text, data)
           VALUES ('r1', 1, 0, 'run.queued', 'assistant', '', '{\"origin\": {\"kind\": \"assistant\", \"key\": \"assistant:u1\"}}');",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant', 'assistant', ?1, 0)",
        params![serde_json::to_string(&crate::steward::Settings::default()).unwrap()],
    )
    .unwrap();
    let source = json!({ "id": "s1", "kind": "folder", "name": "下载", "enabled": true, "path": "/d", "records": [], "janus": [],
                         "apps": [], "organize": false, "createdAt": 0 });
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('assistant_source', 's1', ?1, 0)",
        params![source.to_string()],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 52).unwrap();
    drop(conn);
    for (file, text) in [
        ("data/assistant/wiki/我.md", "# 我\n"),
        ("data/secrets/assistant/key.json", "{}"),
        ("logs/assistant.log", "log"),
    ] {
        std::fs::create_dir_all(home.join(file).parent().unwrap()).unwrap();
        std::fs::write(home.join(file), text).unwrap();
    }
    std::fs::create_dir_all(home.join("cache/assistant/v1/node_modules")).unwrap();
    open(&path).unwrap();

    let conn = Connection::open(&path).unwrap();
    let old: i64 =
        conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name LIKE '%assistant%'", [], |r| r.get(0)).unwrap();
    assert_eq!(old, 0, "no table or index keeps the old name");
    let text: String = conn.query_row("SELECT text FROM steward_follow_ups WHERE id = 't1'", [], |r| r.get(0)).unwrap();
    assert_eq!(text, "周五前回复");
    assert_eq!(config(&conn, "steward", "steward")["briefAt"], json!("08:30"));
    assert_eq!(config(&conn, "steward_source", "s1")["name"], json!("下载"));
    let runs: Vec<(String, String)> = conn
        .prepare("SELECT origin, dispatch_key FROM runs ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(runs, [("steward".into(), "steward:u1".into()), ("steward".into(), "follow-up:t1".into())]);
    let (actor, kind): (String, String) = conn
        .query_row("SELECT actor, json_extract(data, '$.origin.kind') FROM events WHERE run_id = 'r1'", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((actor.as_str(), kind.as_str()), ("steward", "steward"));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());

    let layout = Layout::new(&home);
    assert_eq!(std::fs::read_to_string(layout.steward_wiki().join("我.md")).unwrap(), "# 我\n");
    assert!(layout.steward_key().exists() && layout.steward_log().exists());
    for gone in ["data/assistant", "data/secrets/assistant", "logs/assistant.log", "cache/assistant"] {
        assert!(!home.join(gone).exists(), "{gone}");
    }
}

/// Version 54: the wiki's pages go into a folder for their kind, without their `kind:` line; the
/// person's own page and a page of no kind stay at the top; what the person had not committed is
/// committed as theirs first, so the lines stay theirs; the index is written. Running it again
/// changes nothing.
#[test]
fn wiki_pages_go_into_folders_for_their_kind() {
    use crate::lang::Lang;
    use crate::steward::wiki::store::{Author, Store};
    let path = temp_path("wiki-folders");
    let home = home_of(&path).to_path_buf();
    drop(open(&path).unwrap());
    let wiki = Layout::new(&home).steward_wiki();
    let store = Store::new(wiki.clone(), Lang::Zh);
    store.ensure(Lang::Zh).unwrap();
    for (file, text) in [
        ("我.md", "---\nkind: me\n---\n# 我\n"),
        ("张三.md", "---\nkind: person\naliases: [老张]\n---\n# 张三\n\n## 工作\n- 管评审 ^i1\n"),
        ("Janus.md", "---\nkind: project\n---\n# Janus\n"),
        ("随笔.md", "---\nkind: note\n---\n# 随笔\n"),
    ] {
        std::fs::write(wiki.join(file), text).unwrap();
    }
    store.commit(&[], Author::Steward, "old").unwrap();
    std::fs::write(wiki.join("Janus.md"), "---\nkind: project\n---\n# Janus\n\n本地优先。\n").unwrap();

    let mut conn = Connection::open(&path).unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Home(steps::steward::wiki_into_folders);
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 4);
    tx.commit().unwrap();
    assert_eq!(store.names(), ["人/张三", "我", "随笔", "项目/Janus"]);
    let read = |n: &str| store.read(n).unwrap().unwrap().text;
    assert_eq!(read("人/张三"), "---\naliases: [老张]\n---\n# 张三\n\n## 工作\n- 管评审 ^i1\n");
    assert_eq!((read("我"), read("随笔")), ("# 我\n".into(), "# 随笔\n".into()));
    assert!(store.pending().is_empty());
    let blame = store.blame("项目/Janus");
    let line = read("项目/Janus").lines().position(|l| l == "本地优先。").unwrap();
    assert_eq!(blame[line], Some(Author::Person), "what the person wrote stays theirs: {blame:?}");
    let index = std::fs::read_to_string(wiki.join("index.md")).unwrap();
    assert!(index.contains("## 人\n\n- [[张三]]") && index.contains("## 项目\n\n- [[Janus]]：本地优先。"), "{index}");

    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 0, "a second run changes nothing");
}

/// Version 56: a suggestion names its page by its path; one whose page is gone keeps the title.
/// Running it again changes nothing.
#[test]
fn suggestions_name_their_page_by_its_path() {
    use crate::lang::Lang;
    use crate::steward::wiki::store::{Author, Store};
    let path = temp_path("suggestion-paths");
    let home = home_of(&path).to_path_buf();
    drop(open(&path).unwrap());
    let store = Store::new(Layout::new(&home).steward_wiki(), Lang::Zh);
    store.ensure(Lang::Zh).unwrap();
    store.write("人/张三", "# 张三\n").unwrap();
    store.commit(&[], Author::Person, "old").unwrap();
    let mut conn = Connection::open(&path).unwrap();
    for (id, page) in [("g1", "张三"), ("g2", "李四")] {
        conn.execute(
            "INSERT INTO steward_suggestions (id, page, item, action, was, text, why, refs, state, created_at)
             VALUES (?1, ?2, 'i1', 'update', 'a', 'b', 'c', '[]', 'open', 0)",
            params![id, page],
        )
        .unwrap();
    }
    let tx = conn.transaction().unwrap();
    let step = Step::Home(steps::steward::suggestions_name_pages_by_path);
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 1);
    tx.commit().unwrap();
    let pages: Vec<String> = conn
        .prepare("SELECT page FROM steward_suggestions ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(pages, ["人/张三", "李四"]);
    let tx = conn.transaction().unwrap();
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 0, "a second run changes nothing");
}

/// Version 56: each brief keeps how many items came in before it, from the collection rows it
/// replaces; once the wiki has been written, the next look reads on from the upgrade, not a
/// month back; and folder changes made keep the folder they were made in.
#[test]
fn briefs_keep_what_came_in_and_looks_read_on() {
    let path = temp_path("brief-collected");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        r#"INSERT INTO steward_log (id, kind, data, at) VALUES
             ('c1', 'collected', '{"source":"s1","name":"收件箱","count":2}', 100),
             ('c2', 'collected', '{"source":"s1","name":"收件箱","count":3}', 150),
             ('b1', 'brief', '{"brief":"m1"}', 200),
             ('c3', 'collected', '{"source":"s2","name":"通知","count":1}', 250),
             ('b2', 'brief', '{"brief":"m2"}', 300),
             ('w1', 'wiki', '{"commit":"abc"}', 310),
             ('a1', 'applied', '{"source":"s1","done":[]}', 320),
             ('a2', 'applied', '{"source":"gone","done":[]}', 330);
           INSERT INTO configs (kind, id, data, updated_at)
             VALUES ('steward_source', 's1', '{"kind":"folder","path":"/Users/me/Downloads"}', 0);"#,
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 55).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let rows: Vec<(String, String, String)> = conn
        .prepare("SELECT id, kind, data FROM steward_log ORDER BY at, id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let data = |id: &str| -> Value { serde_json::from_str(&rows.iter().find(|r| r.0 == id).unwrap().2).unwrap() };
    assert!(rows.iter().all(|r| r.1 != "collected"), "{rows:?}");
    assert_eq!(data("b1")["collected"], json!([{ "source": "s1", "name": "收件箱", "count": 5 }]));
    assert_eq!(data("b2")["collected"], json!([{ "source": "s2", "name": "通知", "count": 1 }]));
    let organized = rows.iter().filter(|r| r.1 == "organized").count();
    assert_eq!(organized, 1, "the wiki was written: the next look reads on from now");
    assert!(data("l-organized-56")["until"].as_i64().unwrap() > 1_000_000_000_000);
    // Version 57 then drops what folder changes left: the steward no longer changes folders.
    assert!(rows.iter().all(|r| r.1 != "applied"), "{rows:?}");
}

/// Version 58: a follow-up keeps why the steward closed it; those there were open, or the person's.
#[test]
fn follow_ups_keep_why_the_steward_closed_them() {
    let path = temp_path("follow-up-closed");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        "ALTER TABLE steward_follow_ups DROP COLUMN closed_why;
         INSERT INTO steward_follow_ups (id, text, created_at, done_at) VALUES ('t1', '回复', 0, 5);",
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 57).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let (done, why): (Option<i64>, Option<String>) = conn
        .query_row("SELECT done_at, closed_why FROM steward_follow_ups WHERE id = 't1'", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((done, why), (Some(5), None), "ticked off by the person");
}

/// Version 57: the steward no longer tidies folders: proposals and their log rows go, and a folder
/// source loses `organize`.
#[test]
fn folder_tidying_goes() {
    let path = temp_path("no-folder-changes");
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        r#"INSERT INTO steward_log (id, kind, data, at) VALUES
             ('p1', 'proposed', '{"proposal":"p1","title":"t","count":1}', 100),
             ('a1', 'applied', '{"proposal":"p1","done":[]}', 200),
             ('f1', 'follow_up', '{"followUp":"t1","text":"x"}', 300);
           INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', 's1',
             '{"id":"s1","kind":"folder","name":"x","enabled":true,"path":"/x","records":[],"janus":[],"apps":[],"organize":true,"createdAt":0}', 0);"#,
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 56).unwrap();
    drop(conn);
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let kinds: Vec<String> = conn
        .prepare("SELECT kind FROM steward_log")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(kinds, ["follow_up"]);
    let tables: i64 = conn
        .query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'steward_proposals'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(tables, 0);
    let source = config(&conn, "steward_source", "s1");
    assert!(source.get("organize").is_none() && source["path"] == "/x", "{source}");
}

/// Version 60: a Gmail connector reads over IMAP with a password and a GitHub one signs in
/// through the browser; both lose their old sign-in, a Notion one keeps its own.
#[test]
fn gmail_and_github_connectors_sign_in_anew() {
    let path = temp_path("connectors-sign-in-anew");
    let home = home_of(&path).to_path_buf();
    drop(open(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let source = |id: &str, preset: &str, login: &str| {
        format!(
            r#"INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', '{id}',
                 '{{"id":"{id}","connector":{{"preset":"{preset}","url":"https://x/mcp","transport":"http","login":"{login}"}}}}', 0);"#
        )
    };
    conn.execute_batch(
        &[source("g", "gmail", "oauth"), source("h", "github", "token"), source("n", "notion", "oauth")].concat(),
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 59).unwrap();
    drop(conn);
    let secrets = Layout::new(&home).steward_sources_secrets();
    std::fs::create_dir_all(&secrets).unwrap();
    for id in ["g", "h", "n"] {
        std::fs::write(secrets.join(format!("{id}.json")), "{}").unwrap();
    }

    let mut conn = Connection::open(&path).unwrap();
    let tx = conn.transaction().unwrap();
    let step = Step::Home(steps::steward::gmail_over_imap_and_github_in_the_browser);
    assert_eq!(apply(&tx, &step, Some(&home)).unwrap(), 2);
    tx.commit().unwrap();
    let c = |id: &str| config(&conn, "steward_source", id)["connector"].clone();
    assert_eq!(
        (c("g")["url"].as_str(), c("g")["transport"].as_str(), c("g")["login"].as_str()),
        (Some("imaps://imap.gmail.com:993"), Some("imap"), Some("password"))
    );
    assert_eq!(c("h")["login"], "oauth");
    assert_eq!(c("n"), json!({ "preset": "notion", "url": "https://x/mcp", "transport": "http", "login": "oauth" }));
    assert!(!secrets.join("g.json").exists() && !secrets.join("h.json").exists());
    assert!(secrets.join("n.json").exists(), "Notion keeps its sign-in");
}

/// Version 61: what came in from Messages, Contacts and Photos goes; WeChat's stays.
#[test]
fn red_line_notifications_are_forgotten() {
    let path = temp_path("red-line-notifications");
    drop(open(&path).unwrap());
    let mut conn = Connection::open(&path).unwrap();
    conn.execute_batch(
        r#"INSERT INTO configs (kind, id, data, updated_at) VALUES ('steward_source', 'n',
             '{"id":"n","kind":"notifications","apps":[{"app":"com.apple.MobileSMS","tier":"judge"},
               {"app":"com.tencent.xinWeChat","tier":"collect"},{"app":"com.apple.Photos","tier":"off"}]}', 0);
           INSERT INTO steward_evidence (id, source, app, record, record_by, digest, title, subtitle, body,
             delivered_at, observed_at) VALUES
             ('v1', 'n', 'com.apple.MobileSMS', 'a', 'uuid', 'd', '妈妈', '', '验证码 1234', 1, 1),
             ('v2', 'n', 'com.tencent.xinWeChat', 'b', 'uuid', 'd', '同事', '', '开会', 1, 1),
             ('v3', 'n', 'com.apple.Photos', '7:9@1.5', 'row', 'd', '回忆', '', '去年今天', 1, 1);
           INSERT INTO steward_items (id, source, key, title, body, at, seen_at) VALUES
             ('i1', 'n', 'uuid:a', 'com.apple.MobileSMS · 妈妈', '验证码 1234', 1, 1),
             ('i2', 'n', 'uuid:b', 'com.tencent.xinWeChat · 同事', '开会', 1, 1),
             ('i3', 'n', 'row:7:9@1.5', 'com.apple.Photos · 回忆', '去年今天', 1, 1);"#,
    )
    .unwrap();

    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::steward::red_line_notifications_forgotten);
    assert_eq!(apply(&tx, &step, None).unwrap(), 2);
    tx.commit().unwrap();
    let items: Vec<String> = conn
        .prepare("SELECT id FROM steward_items")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(items, ["i2"]);
    let words: Vec<(String, Option<String>)> = conn
        .prepare("SELECT id, body FROM steward_evidence ORDER BY id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(words, [("v1".into(), None), ("v2".into(), Some("开会".into())), ("v3".into(), None)]);
    assert_eq!(
        config(&conn, "steward_source", "n")["apps"],
        json!([{ "app": "com.tencent.xinWeChat", "tier": "collect" }])
    );
}
