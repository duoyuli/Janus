//! Version 132, when a team became a project and a preset, read with today's code.

use super::*;

/// The database at version 131, for a test to fill, and its path.
fn at_131(tag: &str) -> (std::path::PathBuf, Connection) {
    let path = temp_path(tag);
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 131);
    (path, conn)
}

fn put(conn: &Connection, kind: &str, id: &str, at: i64, data: Value) {
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, ?4)",
        params![kind, id, data.to_string(), at],
    )
    .unwrap();
}

fn run(conn: &Connection, id: &str, at: i64, snapshot: Value, key: Option<&str>) {
    conn.execute(
        "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at, dispatch_key)
         VALUES (?1, 'g', '/copies/1', ?2, 'delivered', ?3, ?4)",
        params![id, snapshot.to_string(), at, key],
    )
    .unwrap();
}

fn solo(conn: &Connection, id: &str, kind: &str, workdir: &str, at: i64, snapshot: Value) {
    conn.execute(
        "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES (?1, ?2, '', ?3, ?4, 'done', ?5)",
        params![id, kind, workdir, snapshot.to_string(), at],
    )
    .unwrap();
}

fn snapshot(conn: &Connection, table: &str, id: &str) -> Value {
    let s: String = conn.query_row(&format!("SELECT snapshot FROM {table} WHERE id = ?1"), [id], |r| r.get(0)).unwrap();
    serde_json::from_str(&s).unwrap()
}

fn team(id: &str, path: &str, context: &str, about_you: bool) -> Value {
    json!({
        "id": id, "name": id.to_uppercase(), "path": path, "lead": "pm",
        "members": [{ "employee": "pm", "clones": 1 }, { "employee": "dev", "clones": 2 }],
        "sharedContext": context, "aboutYou": about_you, "readCommits": true,
    })
}

/// Two teams of one folder are one project, the one used last keeping its id, with both shared
/// contexts, both sets of memories and what one of them had off; each team's people are a preset.
/// Runs, Loops and memories name the project, and a key both teams used stays the newer run's.
#[test]
fn teams_of_one_folder_are_one_project_and_a_preset_each() {
    let (path, conn) = at_131("projects-merged");
    put(&conn, "team", "a", 2, team("a", "/w", "甲的资料", true));
    put(&conn, "team", "b", 1, team("b", "/w", "乙的资料", false));
    run(&conn, "ra", 10, json!({ "team": team("a", "/w", "", true), "members": [] }), Some("k"));
    run(&conn, "rb", 20, json!({ "team": team("b", "/w", "", true), "members": [] }), Some("k"));
    run(&conn, "queued", 30, json!({ "team": team("b", "/w", "", true) }), None);
    run(&conn, "gone", 5, json!({ "team": { "id": "x", "name": "X", "path": "/elsewhere" }, "members": [] }), None);
    put(
        &conn,
        "loop",
        "l",
        0,
        json!({
            "id": "l", "team": "a", "name": "", "prompt": "p", "schedule": null, "state": "active", "solo": "s",
        }),
    );
    conn.execute_batch(
        "INSERT INTO memories (id, team, kind, title, hook, body, who, author, created_at, updated_at)
           VALUES ('m1', 'a', 'fact', 't', 'h', 'b', 'lead', 'lead', 0, 0), ('m2', 'b', 'fact', 't', 'h', 'b', 'lead', 'lead', 0, 0);",
    )
    .unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    // Its work went to the preset of its team until version 165; there is no Agent here.
    assert_eq!(
        config(&conn, "project", "b"),
        json!({
            "id": "b", "name": "B", "path": "/w", "who": { "agent": "" }, "sharedContext": "乙的资料\n\n甲的资料",
            "aboutYou": false, "readCommits": true,
        })
    );
    let kinds = |kind: &str| -> i64 {
        conn.query_row("SELECT count(*) FROM configs WHERE kind = ?1", [kind], |r| r.get(0)).unwrap()
    };
    assert_eq!((kinds("project"), kinds("preset"), kinds("team")), (1, 2, 0));
    assert_eq!(
        config(&conn, "preset", "p-a")["seats"],
        json!([{ "employee": "pm" }, { "employee": "dev", "clones": 2 }])
    );
    let ra = snapshot(&conn, "runs", "ra");
    assert_eq!(
        (&ra["project"]["id"], &ra["who"], &ra["team"]),
        (&json!("b"), &json!({ "preset": "p-a" }), &json!({ "name": "A", "changed": false }))
    );
    let queued = snapshot(&conn, "runs", "queued");
    assert_eq!(
        (&queued["who"], queued.get("team")),
        (&json!({ "preset": "p-b" }), None),
        "its team is taken when it starts"
    );
    assert_eq!(snapshot(&conn, "runs", "gone")["project"]["id"], "x", "a deleted team's run keeps its own");
    let key = |id: &str| -> String {
        conn.query_row("SELECT dispatch_key FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap()
    };
    assert_eq!((key("rb").as_str(), key("ra").as_str()), ("k", "k (ra)"));
    let l = config(&conn, "loop", "l");
    assert_eq!(l["project"], "b");
    // Its own team goes on with what it finds, not the one used last in the folder.
    // Its session is gone, so whoever is in charge of the project watches (data version 134).
    assert_eq!((&l["by"], &l["to"]), (&json!({ "employee": "pm" }), &json!({ "preset": "p-a" })));
    let memories: i64 = conn.query_row("SELECT count(*) FROM memories WHERE project = 'b'", [], |r| r.get(0)).unwrap();
    assert_eq!(memories, 2);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(home_of(&path));
}

/// Rows that cannot be read stop no upgrade: a team stays as it is, and a run whose snapshot is no
/// JSON is in no project.
#[test]
fn rows_that_cannot_be_read_stay_and_stop_nothing() {
    let (path, conn) = at_131("projects-unreadable");
    put(&conn, "team", "a", 1, team("a", "/w", "", true));
    conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('team', 'bad', '{broken', 0)", []).unwrap();
    run(&conn, "r", 1, json!({}), None);
    solo(&conn, "s", "chat", "/w", 1, json!({}));
    conn.execute_batch(
        "UPDATE runs SET snapshot = '{broken'; UPDATE solos SET snapshot = '{broken', status = 'delivered';",
    )
    .unwrap();
    conn.execute(
        "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner) VALUES ('r', 1, 0, 'run.accepted', 'user', '', '{}', 'run'), ('r', 2, 0, 'run.delivered', 'lead', '', '{}', 'run')",
        [],
    )
    .unwrap();
    drop(conn);
    let db = open_db(&path).unwrap();
    use janus_kernel::records::RecordsDb;
    let heads = db.0.record_heads().unwrap();
    assert!(heads.len() == 2 && heads.iter().all(|h| h.project.is_none()), "{heads:?}");
    drop(db);
    let conn = Connection::open(&path).unwrap();
    let left: String =
        conn.query_row("SELECT data FROM configs WHERE kind = 'team' AND id = 'bad'", [], |r| r.get(0)).unwrap();
    assert_eq!(left, "{broken");
    assert!(config(&conn, "project", "a").is_object());
    let _ = std::fs::remove_dir_all(home_of(&path));
}

/// The start of an MCP call says whose it is, as its end does; another call's start stays as it was.
#[test]
fn a_started_mcp_call_names_its_server() {
    let (path, conn) = at_131("projects-started-calls");
    run(&conn, "r", 1, json!({}), None);
    let mcp = json!({ "server": "janus", "tool": "wait" });
    let rows = [
        ("tool.started", json!({ "callId": "a", "live": true }).to_string()),
        ("tool.started", json!({ "callId": "b", "live": true }).to_string()),
        ("tool.started", "{broken".into()),
        ("tool.call", json!({ "callId": "a", "mcp": mcp }).to_string()),
        ("tool.call", json!({ "callId": "b" }).to_string()),
    ];
    for (i, (kind, data)) in rows.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner) VALUES ('r', ?1, 0, ?2, 'lead', '', ?3, 'run')",
            rusqlite::params![i as i64 + 1, kind, data],
        )
        .unwrap();
    }
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let data = |seq: i64| -> String {
        conn.query_row("SELECT data FROM events WHERE record_id = 'r' AND seq = ?1", [seq], |r| r.get(0)).unwrap()
    };
    assert_eq!(serde_json::from_str::<Value>(&data(1)).unwrap()["mcp"], mcp);
    assert!(serde_json::from_str::<Value>(&data(2)).unwrap().get("mcp").is_none());
    assert_eq!(data(3), "{broken");
    let _ = std::fs::remove_dir_all(home_of(&path));
}

/// A chat in a team's folder is that project's; a folder no team had becomes a project whose work
/// goes to whom the latest chat there was with; a chat in a directory of its own stays temporary.
/// What the chat began with says the same.
#[test]
fn a_folder_the_person_chatted_in_becomes_a_project() {
    let (path, conn) = at_131("projects-chats");
    put(&conn, "team", "a", 0, team("a", "/w", "", true));
    put(&conn, "agent", "c1", 0, janus_agents::testkit::test_agent("c1", "claude", json!({})));
    let chat = |dir: &str, employee: &str| {
        let member = json!({
            "id": "lead", "name": "开发", "duty": "", "agent": "c1", "agentName": "C", "lead": true, "color": "",
            "initials": "", "model": "", "effort": "", "session": {}, "permission": "", "kind": "claude", "prompt": "",
            "employeePrompt": "", "resources": [], "employee": employee, "employeeVersion": null,
            "proposeEmployees": false,
        });
        json!({ "chat": { "with": "employee", "dir": dir }, "members": [member] })
    };
    solo(&conn, "c1", "chat", "/w", 1, chat("project", "dev"));
    solo(&conn, "c2", "chat", "/notes", 2, chat("project", "dev"));
    solo(&conn, "c3", "chat", "/notes", 3, chat("project", ""));
    solo(&conn, "c4", "chat", "/home/work/chats/c4", 4, chat("own", "dev"));
    solo(&conn, "s1", "loop", "/w", 5, json!({ "team": { "id": "a", "name": "A" }, "members": [] }));
    let created = json!({ "kind": "chat", "workdir": "/notes", "chat": { "with": "employee", "dir": "project" } });
    conn.execute(
        "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner) VALUES ('c2', 1, 0, 'run.created', 'user', '', ?1, 'solo')",
        [created.to_string()],
    )
    .unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let made = config(&conn, "project", "w-c3");
    assert_eq!(
        (&made["name"], &made["path"], &made["who"]),
        (&json!("notes"), &json!("/notes"), &json!({ "agent": "c1" })),
        "the latest chat there was with an Agent itself"
    );
    let project = |id: &str| snapshot(&conn, "solos", id)["project"]["id"].as_str().map(str::to_owned);
    assert_eq!(project("c1").as_deref(), Some("a"));
    assert_eq!((project("c2").as_deref(), project("c3").as_deref()), (Some("w-c3"), Some("w-c3")));
    assert_eq!(project("c4"), None);
    assert_eq!(project("s1").as_deref(), Some("a"));
    assert!(["c1", "c4"].iter().all(|id| snapshot(&conn, "solos", id).get("chat").is_none()));
    let data: String = conn.query_row("SELECT data FROM events WHERE record_id = 'c2'", [], |r| r.get(0)).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&data).unwrap(),
        json!({ "kind": "chat", "workdir": "/notes", "project": { "id": "w-c3", "name": "notes" } })
    );
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let _ = std::fs::remove_dir_all(home_of(&path));
}

/// Version 165: a project's work goes to an Agent, whoever it went to before. One that went to an
/// Agent keeps it; an employee's, a preset's and a team's go to the Agent that employee or the lead
/// runs on, a clone's too; where someone on the way is gone it is the Agent last chatted with. A
/// run that waits and named nobody keeps the team its project had, one that named another keeps that.
#[test]
fn a_projects_work_goes_to_an_agent() {
    use janus_model::who::{JustAgent, Who};
    let path = temp_path("projects-agent");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 164);
    let put = |kind: &str, id: &str, data: Value| {
        let sql = "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, 0)";
        conn.execute(sql, params![kind, id, data.to_string()]).unwrap();
    };
    for (id, status) in [("first", "error"), ("fine", "ok"), ("codex", "ok"), ("claude", "ok")] {
        put("agent", id, janus_agents::testkit::test_agent(id, "codex", json!({ "status": status })));
    }
    for (id, agent) in [("pm", "claude"), ("dev", "codex"), ("unbound", ""), ("stale", "gone")] {
        put("employee", id, janus_library::testkit::test_employee(id, json!({ "agent": agent })));
    }
    let seats = json!([{ "employee": "dev" }, { "employee": "pm" }]);
    put("preset", "p", json!({ "id": "p", "name": "研发", "lead": { "employee": "pm" }, "seats": seats }));
    let led_by = |lead: Value| json!({ "team": { "lead": lead, "seats": [lead, { "employee": "dev" }] } });
    let was = [
        ("agent", json!({ "agent": "codex" }), "codex"),
        ("employee", json!({ "employee": "dev" }), "codex"),
        ("preset", json!({ "preset": "p" }), "claude"),
        ("team", led_by(json!({ "employee": "pm" })), "claude"),
        ("team-agent", led_by(json!({ "agent": "codex" })), "codex"),
        ("no-agent", json!({ "agent": "gone" }), "fine"),
        ("no-employee", json!({ "employee": "gone" }), "fine"),
        ("no-preset", json!({ "preset": "gone" }), "fine"),
        ("no-lead", led_by(json!({ "employee": "gone" })), "fine"),
        ("unbound", json!({ "employee": "unbound" }), "fine"),
        ("stale", json!({ "employee": "stale" }), "fine"),
    ];
    let project = |id: &str, who: &Value| {
        json!({
            "id": id, "name": id, "path": format!("/{id}"), "who": who, "sharedContext": "", "aboutYou": true,
            "readCommits": true,
        })
    };
    for (id, who, _) in &was {
        put("project", id, project(id, who));
        let clone = json!({ "project": project(id, who), "url": "https://h/x.git", "startedAt": 1, "failure": null });
        put("project_clone", id, clone);
    }
    let run = |id: &str, status: &str, snapshot: Value| {
        let sql =
            "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES (?1, 'g', '/w', ?2, ?3, 0)";
        conn.execute(sql, params![id, snapshot.to_string(), status]).unwrap();
    };
    let of = |project: &str| json!({ "project": { "id": project, "name": project } });
    let with = |mut v: Value, key: &str, value: Value| {
        v[key] = value;
        v
    };
    run("r-preset", "queued", of("preset"));
    run("r-team", "failed", of("team"));
    run("r-named", "queued", with(of("preset"), "who", json!({ "preset": "other" })));
    run("r-one", "queued", of("employee"));
    run("r-begun", "running", with(of("preset"), "members", json!([])));
    drop(conn);

    let (db, _) = open_db(&path).unwrap();
    for (id, _, agent) in &was {
        let now = JustAgent { agent: agent.to_string() };
        assert_eq!(db.get::<janus_library::project::Project>(id).unwrap().unwrap().who, now, "{id}");
        let clone = db.get::<janus_library::clone::ProjectClone>(id).unwrap().unwrap();
        assert_eq!(clone.project.who, now, "{id} being cloned");
    }
    let conn = Connection::open(&path).unwrap();
    let who = |id: &str| -> Option<Who> {
        let snapshot: String = conn.query_row("SELECT snapshot FROM runs WHERE id = ?1", [id], |r| r.get(0)).unwrap();
        janus_session::RecordSnapshot::of(&serde_json::from_str(&snapshot).unwrap()).unwrap().who
    };
    assert_eq!(who("r-preset"), Some(Who::Preset("p".into())), "the team it waited for");
    assert_eq!(json!(who("r-team")), was[3].1);
    assert_eq!(who("r-named"), Some(Who::Preset("other".into())));
    assert_eq!((who("r-one"), who("r-begun")), (None, None));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());

    // The one the person chatted with last comes before the first that works.
    conn.execute(
        "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at)
         VALUES ('c', 'chat', '', '/w', '{\"members\":[{\"agent\":\"codex\"}]}', 'idle', 5)",
        [],
    )
    .unwrap();
    let ask = |who: &Value| {
        let sql = "UPDATE configs SET data = ?1 WHERE kind = 'project' AND id = 'agent'";
        conn.execute(sql, [project("agent", who).to_string()]).unwrap();
        rewind(&conn, 164);
        drop(open_db(&path).unwrap());
        config(&conn, "project", "agent")["who"].clone()
    };
    assert_eq!(ask(&json!({ "employee": "gone" })), json!({ "agent": "codex" }));
    // With no Agent at all Janus still starts, and the project is there to be given one.
    conn.execute("DELETE FROM configs WHERE kind = 'agent'", []).unwrap();
    assert_eq!(ask(&json!({ "employee": "dev" })), json!({ "agent": "" }));
    let _ = std::fs::remove_dir_all(home_of(&path));
}
