//! Upgrades of teams (stored as workspaces until version 88), read with today's code.

use super::*;

/// Version 82: how many sessions a collaborator may have at once is its `clones`, in the workspace
/// and in the copy of the workspace a run keeps; members that have it already, and runs whose
/// workspace is only a name, stay as they are.
#[test]
fn workspace_members_slots_become_clones() {
    let path = temp_path("workspace-clones");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let members = |n: &str| json!([{ "role": "pm" }, { "role": "dev", n: 3 }]);
    let workspace = |id: &str, n: &str| json!({ "id": id, "name": id, "path": "/tmp/w", "lead": "pm", "members": members(n), "brief": "" });
    for (id, n) in [("old", "slots"), ("new", "clones")] {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('workspace', ?1, ?2, 0)",
            params![id, workspace(id, n).to_string()],
        )
        .unwrap();
    }
    let runs = [
        ("old", json!({ "members": [], "workspace": workspace("old", "slots") })),
        ("new", json!({ "members": [], "workspace": workspace("new", "clones") })),
        ("named", json!({ "members": [], "workspace": "e2e" })),
    ];
    for (id, config) in &runs {
        super::before_solos(&conn);
        conn.execute(
            "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at) VALUES (?1, 'goal', 'g', '/w', ?2, 'delivered', 0)",
            params![id, config.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 81);
    drop(conn);
    open_db(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let run = |conn: &Connection, id: &str| -> Value {
        let c: String = conn.query_row("SELECT snapshot FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        serde_json::from_str(&c).unwrap()
    };
    // Since version 85 the shared context is `sharedContext`, since 86 a member names its
    // `employee`, and since 88 the workspace is a `team`.
    let upgraded = |id: &str| {
        let mut ws = workspace(id, "clones");
        let text = ws.as_object_mut().unwrap().remove("brief").unwrap();
        ws["sharedContext"] = text;
        ws["members"] = json!([{ "employee": "pm" }, { "employee": "dev", "clones": 3 }]);
        ws
    };
    for id in ["old", "new"] {
        // Since 102 a team says whether its sessions get 「关于你」, since 117 whether its
        // consolidations read its commits.
        let mut team = upgraded(id);
        team["aboutYou"] = json!(true);
        team["readCommits"] = json!(true);
        assert_eq!(config(&conn, "team", id), team, "workspace {id}");
        assert_eq!(run(&conn, id)["team"], upgraded(id), "run {id}");
    }
    assert_eq!(
        run(&conn, "named"),
        json!({ "members": [], "team": "e2e" }),
        "a workspace kept by name has no members to rename"
    );
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    // Again, on the columns of `runs` named as they were then.
    super::before_solos(&conn);
    super::before_run_records(&conn);
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::teams::workspace_members_have_clones);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
}

/// Version 85: a workspace's shared context is its `sharedContext`, in the workspace and in the
/// copy a run keeps; so is the line a lead's `remember` suggests for it, and a delivery lists them
/// as `sharedContextSuggestions`. What has the new name already, a workspace kept by name and
/// another event's `brief` stay as they are.
#[test]
fn a_workspaces_brief_becomes_its_shared_context() {
    let path = temp_path("workspace-shared-context");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    // A member names its `role` before version 86, its `employee` after.
    let workspace = |id: &str, key: &str, member: &str| {
        let mut ws = json!({ "id": id, "name": id, "path": "/tmp/w", "lead": "pm", "members": [{ member: "pm" }] });
        ws[key] = json!("用 pnpm");
        ws
    };
    for (id, key) in [("old", "brief"), ("new", "sharedContext")] {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('workspace', ?1, ?2, 0)",
            params![id, workspace(id, key, "role").to_string()],
        )
        .unwrap();
    }
    let runs = [
        ("old", json!({ "members": [], "workspace": workspace("old", "brief", "role") })),
        ("new", json!({ "members": [], "workspace": workspace("new", "sharedContext", "role") })),
        ("named", json!({ "members": [], "workspace": "e2e" })),
    ];
    for (id, config) in &runs {
        super::before_solos(&conn);
        conn.execute(
            "INSERT INTO runs (id, kind, goal, workdir, snapshot, status, created_at) VALUES (?1, 'goal', 'g', '/w', ?2, 'delivered', 0)",
            params![id, config.to_string()],
        )
        .unwrap();
    }
    let events = [
        ("memory.saved", json!({ "id": "n1", "title": "t", "brief": "用 pnpm" })),
        ("memory.saved", json!({ "id": "n2", "title": "t" })),
        ("run.delivered", json!({ "summary": "s", "briefSuggestions": ["用 pnpm"] })),
        ("run.delivered", json!({ "summary": "s", "sharedContextSuggestions": [] })),
        ("session.prompt", json!({ "brief": "其他的 brief" })),
    ];
    for (seq, (kind, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES ('old', ?1, 0, ?2, 'lead', '', ?3)",
            params![seq as i64 + 1, kind, data.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 84);
    drop(conn);
    open_db(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let run = |conn: &Connection, id: &str| -> Value {
        let c: String = conn.query_row("SELECT snapshot FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        serde_json::from_str(&c).unwrap()
    };
    for id in ["old", "new"] {
        let mut team = workspace(id, "sharedContext", "employee");
        team["aboutYou"] = json!(true);
        team["readCommits"] = json!(true);
        assert_eq!(config(&conn, "team", id), team, "workspace {id}");
        assert_eq!(run(&conn, id)["team"], workspace(id, "sharedContext", "employee"), "run {id}");
    }
    assert_eq!(
        run(&conn, "named"),
        json!({ "members": [], "team": "e2e" }),
        "a workspace kept by name has no shared context to rename"
    );
    let data: Vec<Value> = conn
        .prepare("SELECT data FROM events WHERE record_id = 'old' ORDER BY seq")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|d| serde_json::from_str(&d.unwrap()).unwrap())
        .collect();
    assert_eq!(
        data,
        [
            json!({ "id": "n1", "title": "t", "sharedContext": "用 pnpm" }),
            json!({ "id": "n2", "title": "t" }),
            json!({ "summary": "s", "sharedContextSuggestions": ["用 pnpm"] }),
            json!({ "summary": "s", "sharedContextSuggestions": [] }),
            json!({ "brief": "其他的 brief" }),
        ]
    );
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    // Again, on the columns of `runs` named as they were then.
    super::before_solos(&conn);
    super::before_run_records(&conn);
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::teams::workspaces_have_shared_context);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
}

/// Version 88: a workspace is a `team` wherever it is stored: its kind, a Loop's, a run's copy
/// (and the index keeping a Loop's dispatch keys unique in it), the notes and their versions, the
/// steward's drafts and a queued run's event. What has the new name already stays, and a second
/// run changes nothing.
#[test]
fn workspaces_become_teams() {
    let path = temp_path("teams");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 87);
    let ws = json!({ "id": "w", "name": "W", "path": "/tmp/w", "lead": "pm", "members": [], "sharedContext": "" });
    conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('workspace', 'w', ?1, 0)", [ws.to_string()])
        .unwrap();
    let l = json!({ "id": "l", "workspace": "w", "name": "", "prompt": "p", "schedule": null, "state": "active", "run": "" });
    conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('loop', 'l', ?1, 0)", [l.to_string()])
        .unwrap();
    for (id, config, key) in [
        ("old", json!({ "members": [], "workspace": { "id": "w", "name": "W" } }), Some("k")),
        ("new", json!({ "members": [], "team": { "id": "t", "name": "T" } }), None),
    ] {
        conn.execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at, dispatch_key)
             VALUES (?1, 'goal', 'g', '/w', ?2, 'delivered', 0, ?3)",
            params![id, config.to_string(), key],
        )
        .unwrap();
    }
    conn.execute_batch(
        "INSERT INTO memories (id, workspace, kind, title, hook, body, run_id, who, author, created_at, updated_at)
           VALUES ('m1', 'w', 'fact', 't', 'h', 'b', NULL, 'lead', 'lead', 0, 0);
         INSERT INTO memory_revisions (memory_id, workspace, kind, title, hook, body, refs, external, run_id, who,
           author, created_at, written_at, change, changed_at, changed_in, reason, into_id)
           VALUES ('m1', 'w', 'fact', 't', 'h', 'b', '[]', 0, NULL, 'lead', 'lead', 0, 0, 'rewritten', 0, NULL, '', NULL);
         INSERT INTO steward_delegations (id, said, via, said_at, words, workspace, goal, context, state, created_at)
           VALUES ('d1', 'msg', 'app', 0, '帮我', 'w', 'g', '', 'draft', 0);",
    )
    .unwrap();
    for (seq, data) in [
        (1, json!({ "goal": "g", "workspace": { "id": "w", "name": "W" } })),
        (2, json!({ "goal": "g", "team": { "id": "t" } })),
    ] {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES ('old', ?1, 0, 'run.queued', 'user', '', ?2)",
            params![seq, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    open_db(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();

    let mut team = ws.clone();
    team["aboutYou"] = json!(true);
    team["readCommits"] = json!(true);
    assert_eq!(config(&conn, "team", "w"), team);
    assert_eq!(config(&conn, "loop", "l")["team"], "w");
    assert!(config(&conn, "loop", "l").get("workspace").is_none());
    let run = |conn: &Connection, id: &str| -> Value {
        let c: String = conn.query_row("SELECT snapshot FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        serde_json::from_str(&c).unwrap()
    };
    assert_eq!(run(&conn, "old"), json!({ "members": [], "team": { "id": "w", "name": "W" } }));
    assert_eq!(run(&conn, "new"), json!({ "members": [], "team": { "id": "t", "name": "T" } }));
    let team_of = |sql: &str| -> String { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(team_of("SELECT team FROM memories WHERE id = 'm1'"), "w");
    assert_eq!(team_of("SELECT team FROM memory_revisions WHERE memory_id = 'm1'"), "w");
    assert_eq!(team_of("SELECT team FROM steward_dispatches WHERE id = 'd1'"), "w");
    let indexes: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND name LIKE 'memor%' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert!(
        indexes.contains(&"memories_team".into()) && indexes.contains(&"memory_revisions_team".into()),
        "{indexes:?}"
    );
    assert!(!indexes.iter().any(|i| i.ends_with("_workspace")), "{indexes:?}");
    let dispatched = conn.execute(
        "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at, dispatch_key)
         VALUES ('again', 'g', '/w', ?1, 'queued', 0, 'k')",
        [json!({ "team": { "id": "w" } }).to_string()],
    );
    assert!(dispatched.is_err(), "a Loop's key is still unique in its team");
    let events: Vec<Value> = conn
        .prepare("SELECT data FROM events WHERE record_id = 'old' ORDER BY seq")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .map(|d| serde_json::from_str(&d.unwrap()).unwrap())
        .collect();
    assert_eq!(
        events,
        [json!({ "goal": "g", "team": { "id": "w", "name": "W" } }), json!({ "goal": "g", "team": { "id": "t" } })]
    );
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    // Again, on the columns of `runs` named as they were then.
    super::before_solos(&conn);
    super::before_run_records(&conn);
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(janus_migrations::steps::teams::workspaces_become_teams);
    assert_eq!(apply(&tx, &step, &given(None)).unwrap(), 0, "a second run changes nothing");
}
