//! Upgrades of the default digital employees: their ids, names, groups and who proposes employees.

use super::*;

/// Version 15: data seeded before 老友 existed gets it as a default role with no agent bound. A
/// person's own role under that id keeps its own settings; it becomes the default role only when
/// its text is the very text shipped, and otherwise stays theirs as it is.
#[test]
fn old_friend_joins_the_default_roles() {
    let path = old_database("old-friend");
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    // Added under the id of its time, moved to its current one by version 17.
    let shipped = config(&conn, "employee", "friend");
    assert_eq!((shipped["name"].as_str(), shipped["agent"].as_str()), (Some("老友"), Some("")));
    assert_eq!(shipped["seed"]["id"], "friend");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    drop(conn);

    let mine = |name: &str, prompt: &str, id: &str| {
        let path = old_database(name);
        let conn = Connection::open(&path).unwrap();
        let role = json!({ "id": "inner-grill", "name": "老友", "desc": shipped["duty"], "prompt": prompt,
            "connection": "", "model": "opus", "effort": "max", "session": {}, "lead": false, "color": "#be185d", "init": "老友" });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('role', 'inner-grill', ?1, 0)",
            params![role.to_string()],
        )
        .unwrap();
        drop(conn);
        open(&path).unwrap();
        config(&Connection::open(&path).unwrap(), "employee", id)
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
            conn.query_row("SELECT 1 FROM configs WHERE kind = 'employee' AND id = ?1", [then], |_| Ok(())).is_err(),
            "{then} is gone"
        );
        let role = config(&conn, "employee", now);
        assert_eq!((role["id"].as_str(), role["seed"]["id"].as_str()), (Some(now), Some(now)));
    }
    assert_eq!(config(&conn, "employee", "coordinator")["seed"]["id"], "coordinator", "its new id was taken");
    assert_eq!(config(&conn, "employee", "pmo")["name"], "我的 PMO", "the person's own role is theirs");
    let ws: String = conn.query_row("SELECT data FROM configs WHERE kind = 'team'", [], |r| r.get(0)).unwrap();
    let ws: Value = serde_json::from_str(&ws).unwrap();
    assert_eq!(ws["lead"], "coordinator");
    let members: Vec<&str> =
        ws["members"].as_array().unwrap().iter().map(|m| m["employee"].as_str().unwrap()).collect();
    assert_eq!(&members[..3], ["coordinator", "qiu-bojun", "lei-jun"]);
    let snapshot: String = conn.query_row("SELECT snapshot FROM runs WHERE id = 'run-old'", [], |r| r.get(0)).unwrap();
    let snapshot: Value = serde_json::from_str(&snapshot).unwrap();
    let roles: Vec<&str> =
        snapshot["members"].as_array().unwrap().iter().map(|m| m["employee"].as_str().unwrap()).collect();
    assert_eq!(roles, ["coordinator", "qiu-bojun"], "past runs show the roles they came from");
    assert!(
        !picture.exists() && home.join("data/employees/qiu-bojun/avatar.png").exists(),
        "the picture follows its role"
    );
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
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
    rewind(&conn, 31);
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
    let mine = crate::employee::test_employee("zhang-ruimin", json!({ "name": "我的质量" }));
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('role', 'zhang-ruimin', ?1, 0)",
        params![mine.to_string()],
    )
    .unwrap();
    std::fs::create_dir_all(home.join("data/roles/developer")).unwrap();
    std::fs::write(home.join("data/roles/developer/avatar.png"), b"png").unwrap();
    drop(conn);
    open(&path).unwrap();

    let conn = Connection::open(&path).unwrap();
    for (id, name, init) in [
        ("zhang-yiming", "我的 PMO", "LD"),
        ("li-yanhong", "李彦宏", "彦宏"),
        ("zhang-xiaolong", "张小龙", "小龙"),
        ("qiu-bojun", "求伯君", "伯君"),
    ] {
        let role = config(&conn, "employee", id);
        assert_eq!((role["name"].as_str(), role["initials"].as_str()), (Some(name), Some(init)), "{id}");
        assert_eq!(role["seed"]["id"], id, "{id} knows its origin");
    }
    for then in ["pmo", "marketing", "product-manager", "developer"] {
        assert!(
            conn.query_row("SELECT 1 FROM configs WHERE kind = 'employee' AND id = ?1", [then], |_| Ok(())).is_err(),
            "{then} is gone"
        );
    }
    assert!(home.join("data/employees/qiu-bojun/avatar.png").exists(), "the picture follows its role");
    // The new id of QA was taken, so that default stays where it was, name and all.
    assert_eq!(config(&conn, "employee", "qa")["name"], "质量工程师");
    assert_eq!(config(&conn, "employee", "zhang-ruimin")["name"], "我的质量");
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
        rewind(&conn, 32);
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
        drop(conn);
        open(&path).unwrap();

        let conn = Connection::open(&path).unwrap();
        let role = config(&conn, "employee", "lei-jun");
        assert_eq!((role["name"].as_str(), role["initials"].as_str()), (Some(now.0), Some(now.1)), "{name}");
        assert_eq!(role["seed"]["id"], "lei-jun");
        assert!(
            conn.query_row("SELECT 1 FROM configs WHERE kind = 'employee' AND id = 'zhang-ruimin'", [], |_| Ok(()))
                .is_err()
        );
        let members: Vec<String> = conn
            .prepare("SELECT data FROM configs WHERE kind = 'team'")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|d| {
                serde_json::from_str::<Value>(&d.unwrap()).unwrap()["members"][0]["employee"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();
        assert!(members.iter().all(|m| m == "lei-jun"), "{members:?}");
        assert!(home.join("data/employees/lei-jun/avatar.png").exists(), "the picture follows its role");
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
        assert_eq!(config(&conn, "employee", id)["group"], group, "{id}");
    }
    assert_eq!(config(&conn, "employee", "recruiter")["seed"]["id"], "recruiter", "招聘顾问 arrives as a default role");
}

/// Version 27: only the default 招聘顾问 proposes digital employees; everyone else, and every
/// member of a past run, does not.
#[test]
fn only_the_recruiter_proposes_employees() {
    let path = old_database("hires");
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (id, hires) in [("recruiter", true), ("zhang-yiming", false), ("rmwm60uas", false)] {
        assert_eq!(config(&conn, "employee", id)["proposeEmployees"], hires, "{id}");
    }
    let snapshots: Vec<String> = conn
        .prepare("SELECT snapshot FROM runs")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let members: Vec<Value> = snapshots
        .iter()
        .flat_map(|c| serde_json::from_str::<Value>(c).unwrap()["members"].as_array().cloned().unwrap_or_default())
        .collect();
    assert!(!members.is_empty() && members.iter().all(|m| m["proposeEmployees"] == false), "{members:?}");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 28: the defaults keep the groups 产品研发 (renamed from 产品上线, with everyone in it)
/// and 对话. The general digital employee, a default until now, goes when no workspace uses it and
/// the person never edited it, picture and all; used or edited, it stays as the person's own, out
/// of the 通用 group. Data from before it existed (version 6, undone) never gets it.
#[test]
fn the_general_worker_leaves_the_defaults() {
    let (seed_desc, seed_prompt) = ("通用", "什么都做");
    let general = |prompt: &str| {
        json!({ "id": "generalist", "name": "通用数字员工", "desc": seed_desc, "group": "通用", "prompt": prompt,
            "connection": "", "model": "", "effort": "", "session": {}, "lead": false, "hires": false, "color": "#64748b",
            "init": "通用", "avatar": "abc", "seed": { "id": "generalist", "desc": crate::store::migrations::steps::employees::text_hash(seed_desc),
            "prompt": crate::store::migrations::steps::employees::text_hash(seed_prompt) } })
    };
    // At data version 27, as the last release left it.
    let at_27 = |name: &str, role: Value, workspace: Option<Value>| {
        let path = temp_path(name);
        let mut conn = Connection::open(&path).unwrap();
        conn.execute_batch(BASELINE).unwrap();
        conn.execute_batch(include_str!("../../../../testdata/upgrade/v0.sql")).unwrap();
        drop(conn);
        open(&path).unwrap();
        conn = Connection::open(&path).unwrap();
        rewind(&conn, 27);
        conn.execute("DELETE FROM configs WHERE kind = 'role' AND id = 'generalist'", []).unwrap();
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('role', 'generalist', ?1, 0)",
            params![role.to_string()],
        )
        .unwrap();
        let mine = crate::employee::test_employee("mine", json!({ "group": "产品上线" }));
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
        let picture = home_of(&path).join("data/roles/generalist/avatar.png");
        std::fs::create_dir_all(picture.parent().unwrap()).unwrap();
        std::fs::write(&picture, b"png").unwrap();
        drop(conn);
        open(&path).unwrap();
        // Where version 86 keeps it.
        (Connection::open(&path).unwrap(), home_of(&path).join("data/employees/generalist/avatar.png"))
    };
    let exists = |conn: &Connection| {
        conn.query_row("SELECT 1 FROM configs WHERE kind = 'employee' AND id = 'generalist'", [], |_| Ok(())).is_ok()
    };

    let (conn, picture) = at_27("generalist-unused", general(seed_prompt), None);
    assert!(!exists(&conn) && !picture.exists(), "unused and untouched: it goes, picture and all");
    assert_eq!(config(&conn, "employee", "zhang-yiming")["group"], "产品研发");
    assert_eq!(config(&conn, "employee", "mine")["group"], "产品研发", "the person's own in the group move along");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());

    let (conn, picture) = at_27("generalist-edited", general("我自己的写法"), None);
    let kept = config(&conn, "employee", "generalist");
    assert!(kept.get("seed").is_none() && kept["group"] == "" && kept["prompt"] == "我自己的写法" && picture.exists());

    let team = json!({ "id": "w", "name": "W", "path": "/tmp/w", "lead": "pmo", "brief": "",
        "members": [{ "role": "pmo" }, { "role": "generalist", "slots": 3 }] });
    let (conn, _) = at_27("generalist-used", general(seed_prompt), Some(team));
    let kept = config(&conn, "employee", "generalist");
    assert!(kept.get("seed").is_none() && kept["group"] == "", "a workspace uses it: it stays, the person's own");
    assert_eq!(config(&conn, "team", "w")["members"][1]["employee"], "generalist");

    // Data from before version 6 never had it, and does not get it now.
    let path = old_database("generalist-never");
    open(&path).unwrap();
    assert!(!exists(&Connection::open(&path).unwrap()));
}

/// Version 86: a digital employee is an `employee` wherever it is stored: its record, a
/// workspace's members and a run's copy of them, a run's members, whom a chat is with, the events
/// of a chat's proposals and of a single-member run's start, and the folder of the pictures.
/// Data already under the new names stays as it is, so it can run again.
#[test]
fn roles_become_employees() {
    let path = temp_path("employees");
    drop(open(&path).unwrap());
    let home = home_of(&path).to_path_buf();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 85);
    let role = crate::employee::test_employee("pm", json!({}));
    conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('role', 'pm', ?1, 0)", [role.to_string()])
        .unwrap();
    let members = json!([{ "role": "pm" }, { "role": "dev", "clones": 2 }]);
    let ws = json!({ "id": "w", "name": "W", "path": "/tmp/w", "lead": "pm", "sharedContext": "", "members": members });
    conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('workspace', 'w', ?1, 0)", [ws.to_string()])
        .unwrap();
    let member = json!({ "id": "lead", "role_id": "pm", "role_prompt": "只写测试" });
    let goal = json!({ "workspace": { "id": "w", "lead": "pm", "members": members }, "members": [member] });
    let chat = json!({ "chat": { "with": "role", "dir": "own" }, "members": [member] });
    let agent = json!({ "chat": { "with": "agent", "dir": "own" }, "members": [{ "id": "lead", "role_id": "" }] });
    for (id, kind, config) in [("rg", "goal", &goal), ("rc", "chat", &chat), ("ra", "chat", &agent)] {
        conn.execute(
            "INSERT INTO runs (id, kind, goal, cwd, config, status, created_at) VALUES (?1, ?2, 'g', '/w', ?3, 'delivered', 0)",
            params![id, kind, config.to_string()],
        )
        .unwrap();
    }
    let created =
        json!({ "kind": "chat", "role": { "id": "pm", "name": "PM" }, "chat": { "with": "role", "dir": "own" } });
    let events = [
        ("run.created", created),
        ("roles.proposed", json!({ "employees": [{ "name": "律师" }] })),
        ("roles.created", json!({ "proposal": 2, "roles": [{ "id": "lawyer", "name": "律师" }], "updated": [] })),
        ("roles.declined", json!({ "proposal": 2 })),
    ];
    for (seq, (kind, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (run_id, seq, ts, type, actor, text, data) VALUES ('rc', ?1, 0, ?2, 'user', '', ?3)",
            params![seq as i64 + 1, kind, data.to_string()],
        )
        .unwrap();
    }
    let picture = home.join("data/roles/pm/avatar.png");
    std::fs::create_dir_all(picture.parent().unwrap()).unwrap();
    std::fs::write(&picture, b"png").unwrap();
    drop(conn);

    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let kinds: Vec<String> = conn
        .prepare("SELECT DISTINCT kind FROM configs")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .flatten()
        .collect();
    assert!(kinds.contains(&"employee".to_string()) && !kinds.contains(&"role".to_string()), "{kinds:?}");
    assert_eq!(config(&conn, "employee", "pm")["id"], "pm");
    let named = json!([{ "employee": "pm" }, { "employee": "dev", "clones": 2 }]);
    assert_eq!(config(&conn, "team", "w")["members"], named);
    let run = |id: &str| -> Value {
        let config: String = conn
            .query_row(
                "SELECT snapshot FROM runs WHERE id = ?1 UNION ALL SELECT snapshot FROM solos WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        serde_json::from_str(&config).unwrap()
    };
    let snapshot = json!([{ "id": "lead", "employee": "pm", "employeePrompt": "只写测试", "employeeVersion": null }]);
    assert_eq!(run("rg"), json!({ "team": { "id": "w", "lead": "pm", "members": named }, "members": snapshot }));
    assert_eq!(run("rc"), json!({ "chat": { "with": "employee", "dir": "own" }, "members": snapshot }));
    assert_eq!(run("ra")["chat"]["with"], "agent", "a chat with an Agent itself stays one");
    let logged: Vec<(String, Value)> = conn
        .prepare("SELECT type, data FROM events WHERE record_id = 'rc' ORDER BY seq")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, serde_json::from_str(&r.get::<_, String>(1)?).unwrap())))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(
        logged,
        [
            (
                "run.created".into(),
                json!({ "kind": "chat", "employee": { "id": "pm", "name": "PM" }, "chat": { "with": "employee", "dir": "own" } })
            ),
            ("employees.proposed".into(), json!({ "employees": [{ "name": "律师" }] })),
            (
                "employees.created".into(),
                json!({ "proposal": 2, "employees": [{ "id": "lawyer", "name": "律师" }], "updated": [] })
            ),
            ("employees.declined".into(), json!({ "proposal": 2 })),
        ]
    );
    assert!(!picture.exists() && home.join("data/employees/pm/avatar.png").is_file(), "the picture moves along");

    // Again: nothing left to rename or move but the columns of `runs`, named as they were then.
    super::before_solos(&conn);
    super::before_run_records(&conn);
    conn.pragma_update(None, "user_version", 85).unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [
            (86, 0),
            (87, 0),
            (88, 0),
            (89, 0),
            (90, 0),
            (91, 0),
            (92, 0),
            (93, 0),
            (94, 0),
            (95, 2),
            (96, 0),
            (97, 2),
            (98, 4),
            (99, 0),
            (100, 0),
            (101, 0),
            (102, 0),
            (103, 0),
            (104, 0),
            (105, 1),
            (106, 0),
            (107, 0),
            (108, 0),
            (109, 0),
            (110, 0),
            (111, 0),
            (112, 0),
            (113, 0),
            (114, 0),
            (115, 0),
            (116, 0),
            (117, 0),
            (118, 0),
            (119, 0),
            (120, 0),
            (121, 0),
            (122, 0),
            (123, 0),
            (124, 0),
            (125, 0),
        ]
    );
}

/// Version 120: each employee begins its history with what it is now, kept by the upgrade at the
/// time it was last saved, without its id and where a default came from; a row that is not JSON is
/// left out. The members of runs and Solos made before have no version. Running it again adds
/// nothing.
#[test]
fn employees_begin_their_history() {
    let path = temp_path("employee-history");
    open(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 119);
    let pm = crate::employee::test_employee(
        "pm",
        json!({ "prompt": "写 PRD", "seed": { "id": "pm", "duty": "d", "prompt": "p" } }),
    );
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('employee', 'pm', ?1, 42)",
        [pm.to_string()],
    )
    .unwrap();
    conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('employee', 'bad', 'not json', 1)", [])
        .unwrap();
    let members = json!({ "members": [{ "id": "lead", "employee": "pm" }] });
    conn.execute(
        "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES ('r1', 'g', '/w', ?1, 'done', 1)",
        [members.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES ('c1', 'chat', 't', '/w', ?1, 'done', 1)",
        [members.to_string()],
    )
    .unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(
        report.applied.iter().map(|a| (a.0, a.2)).collect::<Vec<_>>(),
        [(120, 2), (121, 0), (122, 0), (123, 4), (124, 2), (125, 0)],
        "two members"
    );

    let conn = Connection::open(&path).unwrap();
    let kept: Vec<(String, i64, String, String, i64)> = conn
        .prepare("SELECT employee_id, version, data, editor, created_at FROM employee_revisions")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let mut expected = pm.clone();
    expected.as_object_mut().unwrap().retain(|k, _| k != "id" && k != "seed");
    assert_eq!(kept.len(), 1, "the row that is not JSON is left out");
    let (id, version, data, editor, at) = &kept[0];
    assert_eq!((id.as_str(), *version, editor.as_str(), *at), ("pm", 1, r#"{"kind":"migration"}"#, 42));
    assert_eq!(serde_json::from_str::<Value>(data).unwrap(), expected);
    for table in ["runs", "solos"] {
        let snapshot: String = conn.query_row(&format!("SELECT snapshot FROM {table}"), [], |r| r.get(0)).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&snapshot).unwrap()["members"][0]["employeeVersion"], Value::Null);
    }

    conn.pragma_update(None, "user_version", 119).unwrap();
    drop(conn);
    let (_, report) = open(&path).unwrap();
    assert_eq!(report.applied.iter().map(|a| a.2).collect::<Vec<_>>(), [0, 0, 0, 0, 0, 0], "nothing to do again");
}
