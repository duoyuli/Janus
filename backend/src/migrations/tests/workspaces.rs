//! Upgrades of workspaces: what their members store and what their shared context is called.

use super::*;

/// Version 82: how many sessions a collaborator may have at once is its `clones`, in the workspace
/// and in the copy of the workspace a run keeps; members that have it already, and runs whose
/// workspace is only a name, stay as they are.
#[test]
fn workspace_members_slots_become_clones() {
    let path = temp_path("workspace-clones");
    drop(open(&path).unwrap());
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
        conn.execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES (?1, 'goal', 'g', '/w', ?2, 'delivered', 0)",
            params![id, config.to_string()],
        )
        .unwrap();
    }
    rewind(&conn, 81);
    drop(conn);
    open(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let run = |conn: &Connection, id: &str| -> Value {
        let c: String = conn.query_row("SELECT config FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        serde_json::from_str(&c).unwrap()
    };
    // Since version 85 the shared context is `sharedContext`, and since 86 a member names its
    // `employee`.
    let upgraded = |id: &str| {
        let mut ws = workspace(id, "clones");
        let text = ws.as_object_mut().unwrap().remove("brief").unwrap();
        ws["sharedContext"] = text;
        ws["members"] = json!([{ "employee": "pm" }, { "employee": "dev", "clones": 3 }]);
        ws
    };
    for id in ["old", "new"] {
        assert_eq!(config(&conn, "workspace", id), upgraded(id), "workspace {id}");
        assert_eq!(run(&conn, id)["workspace"], upgraded(id), "run {id}");
    }
    assert_eq!(run(&conn, "named"), runs[2].1, "a workspace kept by name has no members to rename");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::workspaces::workspace_members_have_clones);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}

/// Version 85: a workspace's shared context is its `sharedContext`, in the workspace and in the
/// copy a run keeps; so is the line a lead's `remember` suggests for it, and a delivery lists them
/// as `sharedContextSuggestions`. What has the new name already, a workspace kept by name and
/// another event's `brief` stay as they are.
#[test]
fn a_workspaces_brief_becomes_its_shared_context() {
    let path = temp_path("workspace-shared-context");
    drop(open(&path).unwrap());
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
        conn.execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES (?1, 'goal', 'g', '/w', ?2, 'delivered', 0)",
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
    open(&path).unwrap();
    let mut conn = Connection::open(&path).unwrap();
    let run = |conn: &Connection, id: &str| -> Value {
        let c: String = conn.query_row("SELECT config FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        serde_json::from_str(&c).unwrap()
    };
    for id in ["old", "new"] {
        assert_eq!(config(&conn, "workspace", id), workspace(id, "sharedContext", "employee"), "workspace {id}");
        assert_eq!(run(&conn, id)["workspace"], workspace(id, "sharedContext", "employee"), "run {id}");
    }
    assert_eq!(run(&conn, "named"), runs[2].1, "a workspace kept by name has no shared context to rename");
    let data: Vec<Value> = conn
        .prepare("SELECT data FROM events WHERE run_id = 'old' ORDER BY seq")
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
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::workspaces::workspaces_have_shared_context);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}
