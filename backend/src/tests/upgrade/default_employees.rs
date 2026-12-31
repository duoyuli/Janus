//! Upgrades of the default employees since their defaults are named after people (143 on), read
//! with today's code.

use super::*;

const THEN: &str = "zhang-xiaolong";
const NOW: &str = "ma-huateng";

/// A database at version 142 with the default product manager called `name`, a version of theirs,
/// and their picture's folder.
fn at_142(file: &str, name: &str) -> (std::path::PathBuf, Connection) {
    let path = old_database(file);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 142);
    conn.execute(
        "UPDATE configs SET id = ?1, data = json_set(data, '$.id', ?1, '$.seed.id', ?1, '$.seed.avatar', 'shipped',
             '$.avatar', 'shipped', '$.name', ?2)
         WHERE kind = 'employee' AND id = ?3",
        [THEN, name, NOW],
    )
    .unwrap();
    conn.execute(
        "UPDATE employee_revisions SET employee_id = ?1, data = json_set(data, '$.name', '张小龙')
         WHERE employee_id = ?2",
        [THEN, NOW],
    )
    .unwrap();
    let picture = home_of(&path).join("data/employees").join(THEN).join("avatar.png");
    std::fs::create_dir_all(picture.parent().unwrap()).unwrap();
    std::fs::write(&picture, b"png").unwrap();
    (path, conn)
}

/// Every row that names an employee, naming `id`, called `name` where the employee is written whole.
fn everywhere(id: &str, name: &str) -> Vec<(&'static str, Value)> {
    let who = json!({ "employee": id });
    let team = json!({ "team": { "lead": who, "seats": [who, { "employee": "qiu-bojun", "clones": 2 }] } });
    let project = json!({ "id": "w", "name": "官网", "path": "/w", "who": team, "keeper": who, "sharedContext": "", "aboutYou": true, "readCommits": true });
    let member = |member: &str| {
        json!({
            "id": member, "name": "张小龙", "duty": "", "agent": "claude", "agentName": "Claude Code", "lead": false,
            "model": "", "effort": "", "session": {}, "permission": "", "kind": "claude", "prompt": "",
            "employeePrompt": "", "resources": [], "employee": id, "employeeVersion": 1,
        })
    };
    let snapshot = json!({ "project": { "id": "w", "name": "官网" }, "who": team, "members": [member(THEN)] });
    vec![
        ("preset", json!({ "id": "p", "name": "研发", "lead": who, "seats": [who, { "employee": "qiu-bojun" }] })),
        ("project", project.clone()),
        ("project_clone", json!({ "project": project, "url": "u", "startedAt": 0, "failure": null })),
        (
            "loop",
            json!({ "id": "l", "project": "w", "name": "", "by": who, "to": who, "prompt": "p", "schedule": null, "state": "active", "solo": "s" }),
        ),
        ("runs", snapshot.clone()),
        ("solos", snapshot),
        ("steward_dispatches", serde_json::from_value::<janus_model::who::Who>(team).map(|w| json!(w)).unwrap()),
        ("employee_tidy", json!({ "merge": { "from": [id, "lei-jun"], "into": id } })),
        ("employee_tidy", json!({ "archive": { "who": id } })),
        ("run.created", json!({ "kind": "chat", "employee": { "id": id, "name": "张小龙" } })),
        ("loop.created", json!({ "by": who, "to": who })),
        (
            "employees.proposed",
            json!({ "employees": [{ "name": name, "duty": "d", "changes": id }, { "name": "律师", "duty": "d" }] }),
        ),
        (
            "employees.created",
            json!({ "proposal": 2, "employees": [{ "id": "lawyer", "name": "律师" }], "updated": [{ "id": id, "name": "张小龙" }] }),
        ),
        ("message.sent", json!({ "text": "@张小龙 看一下", "ids": [THEN] })),
    ]
}

fn write(conn: &Connection, rows: &[(&str, Value)]) {
    conn.execute("DELETE FROM configs WHERE kind IN ('preset', 'project', 'loop')", []).unwrap();
    for (seq, (at, v)) in rows.iter().enumerate() {
        let (seq, data) = (seq as i64, v.to_string());
        match *at {
            "preset" | "project" | "project_clone" | "loop" => conn.execute(
                "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, 0)",
                params![at, v["id"].as_str().unwrap_or("c"), data],
            ),
            "runs" => conn.execute(
                "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES ('r', 'g', '/w', ?1, 'delivered', 0)",
                [data],
            ),
            "solos" => conn.execute(
                "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES ('s', 'chat', '', '/w', ?1, 'idle', 0)",
                [data],
            ),
            // As the service writes it: the fields in the type's own order.
            "steward_dispatches" => conn.execute(
                "INSERT INTO steward_dispatches (id, said, via, said_at, words, goal, state, created_at, who)
                 VALUES ('d', 'm', 'app', 0, '', '', 'dispatched', 0, ?1)",
                [dispatch_text(v)],
            ),
            "employee_tidy" => conn.execute(
                "INSERT INTO employee_tidy (change, why, chat, created_at) VALUES (?1, '', 's', 0)",
                [data],
            ),
            kind => conn.execute(
                "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner) VALUES ('s', ?1, 0, ?2, 'user', '', ?3, 'solo')",
                params![seq, kind, data],
            ),
        }
        .unwrap();
    }
}

/// What was written, as this version keeps it: a project's work goes to an Agent, the one of the person's last chat,
/// and the project hub does what each Loop is for.
fn upgraded(rows: Vec<(&str, Value)>) -> Vec<Value> {
    let agent = json!({ "agent": "claude" });
    let kept = |(at, mut v): (&str, Value)| {
        match at {
            "project" => v["who"] = agent.clone(),
            "project_clone" => v["project"]["who"] = agent.clone(),
            "loop" => {
                let def = v.as_object_mut().unwrap();
                def.remove("by");
                def.remove("to");
            }
            _ => {}
        }
        v
    };
    rows.into_iter().map(kept).collect()
}

fn dispatch_text(who: &Value) -> String {
    serde_json::to_string(&serde_json::from_value::<janus_model::who::Who>(who.clone()).unwrap()).unwrap()
}

/// What `write` wrote, read back in the same order.
fn read(conn: &Connection) -> Vec<Value> {
    let all = |sql: &str| -> Vec<Value> {
        conn.prepare(sql)
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|d| serde_json::from_str(&d.unwrap()).unwrap())
            .collect()
    };
    let mut out = vec![];
    for kind in ["preset", "project", "project_clone", "loop"] {
        out.extend(all(&format!("SELECT data FROM configs WHERE kind = '{kind}'")));
    }
    out.extend(all("SELECT snapshot FROM runs WHERE id = 'r'"));
    out.extend(all("SELECT snapshot FROM solos WHERE id = 's'"));
    out.extend(all("SELECT who FROM steward_dispatches"));
    out.extend(all("SELECT change FROM employee_tidy ORDER BY n"));
    out.extend(all("SELECT data FROM events WHERE record_id = 's' ORDER BY seq"));
    out
}

fn there(conn: &Connection, id: &str) -> bool {
    conn.query_row("SELECT 1 FROM configs WHERE kind = 'employee' AND id = ?1", [id], |_| Ok(())).is_ok()
}

/// Version 143: 张小龙 becomes 马化腾 under the id `ma-huateng`, everywhere the default is named;
/// a member's own id and what was said keep the old one.
#[test]
fn zhang_xiaolong_becomes_ma_huateng() {
    let (path, conn) = at_142("ma-huateng", "张小龙");
    write(&conn, &everywhere(THEN, "张小龙"));
    drop(conn);
    open_db(&path).unwrap();

    let conn = Connection::open(&path).unwrap();
    assert!(!there(&conn, THEN));
    let e = config(&conn, "employee", NOW);
    assert_eq!((&e["id"], &e["seed"]["id"], &e["name"]), (&json!(NOW), &json!(NOW), &json!("马化腾")));
    assert_eq!(
        (&e["avatar"], &e["seed"]["avatar"]),
        (&json!("shipped"), &json!("shipped")),
        "still the one it was given"
    );
    let expected = upgraded(everywhere(NOW, "马化腾"));
    for (was, now) in expected.iter().zip(read(&conn)) {
        assert_eq!(*was, now);
    }
    let text: String = conn.query_row("SELECT who FROM steward_dispatches", [], |r| r.get(0)).unwrap();
    assert_eq!(text, dispatch_text(&expected[6]), "found by its whole text, as the service writes it");
    let versions: Vec<(String, String)> = conn
        .prepare("SELECT employee_id, data ->> '$.name' FROM employee_revisions WHERE employee_id IN (?1, ?2)")
        .unwrap()
        .query_map([THEN, NOW], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(versions, [(NOW.to_string(), "马化腾".to_string())]);
    let pictures = home_of(&path).join("data/employees");
    assert!(!pictures.join(THEN).exists() && pictures.join(NOW).join("avatar.png").exists());
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// A name the person chose stays, under the new id; a version from before they chose it takes the
/// default's name now.
#[test]
fn a_product_manager_the_person_renamed_keeps_the_name() {
    let (path, conn) = at_142("ma-huateng-renamed", "我的产品");
    conn.execute(
        "INSERT INTO employee_revisions SELECT employee_id, 2, json_set(data, '$.name', '我的产品'), editor, reason, 1
         FROM employee_revisions WHERE employee_id = ?1",
        [THEN],
    )
    .unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let e = config(&conn, "employee", NOW);
    assert_eq!((&e["name"], &e["seed"]["id"]), (&json!("我的产品"), &json!(NOW)));
    let names: Vec<String> = conn
        .prepare("SELECT data ->> '$.name' FROM employee_revisions WHERE employee_id = ?1 ORDER BY version")
        .unwrap()
        .query_map([NOW], |r| r.get(0))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(names, ["马化腾", "我的产品"]);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// The new id is someone else's, or the one under the old id is not the default: all stays as it was.
#[test]
fn a_taken_id_leaves_the_product_manager_where_it_was() {
    for mine in [NOW, THEN] {
        let (path, conn) = at_142(&format!("ma-huateng-taken-{mine}"), "张小龙");
        if mine == NOW {
            let own = janus_library::testkit::test_employee(NOW, json!({ "name": "我自己的" }));
            conn.execute(
                "INSERT INTO configs (kind, id, data, updated_at) VALUES ('employee', ?1, ?2, 0)",
                params![NOW, own.to_string()],
            )
            .unwrap();
        } else {
            conn.execute("UPDATE configs SET data = json_remove(data, '$.seed') WHERE id = ?1", [THEN]).unwrap();
        }
        write(&conn, &everywhere(THEN, "张小龙"));
        drop(conn);
        open_db(&path).unwrap();
        let conn = Connection::open(&path).unwrap();
        assert_eq!(config(&conn, "employee", THEN)["name"], "张小龙", "{mine}");
        assert_eq!(there(&conn, NOW), mine == NOW);
        let expected = upgraded(everywhere(THEN, "张小龙"));
        assert_eq!(read(&conn), expected, "{mine}");
        assert!(home_of(&path).join("data/employees").join(THEN).join("avatar.png").exists());
        assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    }
}

/// Version 144: a default nobody named goes by its default's name in either language, in the
/// versions called so too; one the person named, and one of their own, do not.
#[test]
fn defaults_nobody_named_go_by_their_names() {
    let path = old_database("default-names");
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 143);
    for table in ["configs", "employee_revisions"] {
        conn.execute(&format!("UPDATE {table} SET data = json_remove(data, '$.defaultName')"), []).unwrap();
    }
    // 接口人 came later.
    conn.execute_batch(
        "DELETE FROM configs WHERE kind = 'employee' AND id = 'liaison';
         DELETE FROM employee_revisions WHERE employee_id = 'liaison';",
    )
    .unwrap();
    conn.execute(
        "UPDATE configs SET data = json_set(data, '$.name', '我的质量') WHERE kind = 'employee' AND id = 'lei-jun'",
        [],
    )
    .unwrap();
    let own = janus_library::testkit::test_employee("own", json!({ "name": "张一鸣" }));
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('employee', 'own', ?1, 0)",
        [own.to_string()],
    )
    .unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let marked = |id: &str| config(&conn, "employee", id)["defaultName"] == true;
    let default = ["zhang-yiming", "li-yanhong", NOW, "qiu-bojun", "friend", "recruiter"];
    assert!(default.iter().all(|id| marked(id)), "still called what they came as");
    assert!(!marked("lei-jun") && !marked("own"));
    let versions: Vec<String> = conn
        .prepare("SELECT employee_id FROM employee_revisions WHERE data ->> '$.defaultName' ORDER BY employee_id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .flatten()
        .collect();
    let mut all = [&default[..], &["lei-jun", "project-hub"]].concat();
    all.sort();
    assert_eq!(versions, all, "each first version, called by the default's name then");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Version 144: a change to a default still waiting in a chat in English names it as it is called
/// there now, so saving it names nobody. What was settled, someone the person named and a chat in
/// Chinese stay.
#[test]
fn an_open_change_to_a_default_does_not_name_it() {
    for (language, called) in [("en", "Yiming"), ("zh", "张一鸣")] {
        let path = old_database(&format!("default-names-open-{language}"));
        open_db(&path).unwrap();
        let conn = Connection::open(&path).unwrap();
        rewind(&conn, 143);
        for table in ["configs", "employee_revisions"] {
            conn.execute(&format!("UPDATE {table} SET data = json_remove(data, '$.defaultName')"), []).unwrap();
        }
        conn.execute("UPDATE configs SET data = json_set(data, '$.name', '老雷') WHERE id = 'lei-jun'", []).unwrap();
        let change = |id: &str, name: &str| json!({ "name": name, "duty": "d", "prompt": "p", "changes": id });
        let new = json!({ "name": "张一鸣", "duty": "d", "prompt": "p" });
        let rows = |name: &str| {
            let open = json!({ "employees": [change("zhang-yiming", name), change("lei-jun", "雷军"), new] });
            vec![
                ("solos", json!({ "language": language, "members": [] })),
                ("employees.proposed", json!({ "employees": [change("zhang-yiming", "张一鸣")] })),
                ("employees.created", json!({ "proposal": 1 })),
                ("employees.proposed", open),
            ]
        };
        write(&conn, &rows("张一鸣"));
        drop(conn);
        open_db(&path).unwrap();
        let conn = Connection::open(&path).unwrap();
        let expected: Vec<Value> = rows(called).into_iter().map(|(_, v)| v).collect();
        assert_eq!(read(&conn), expected, "{language}");
    }
}

/// Version 145: nobody keeps a color or a text for their avatar: not the employees and their
/// versions, the members of a task or a chat, nor what a chat proposed and the call that did. All
/// else stays, the numbers of the versions with it: one that changed only the color says so.
#[test]
fn employees_leave_their_color_and_initials_behind() {
    let path = old_database("no-color");
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 144);
    let looks = json!({ "color": "#5452e8", "initials": "一鸣" });
    let with = |v: Value| -> Value {
        let mut v = v;
        v.as_object_mut().unwrap().extend(looks.as_object().unwrap().clone());
        v
    };
    for table in ["configs WHERE kind = 'employee'", "employee_revisions WHERE 1"] {
        let (table, of) = table.split_once(' ').unwrap();
        conn.execute(
            &format!("UPDATE {table} SET data = json_set(data, '$.color', '#5452e8', '$.initials', '一鸣') {of}"),
            [],
        )
        .unwrap();
    }
    conn.execute(
        "INSERT INTO employee_revisions SELECT employee_id, 2, json_set(data, '$.color', '#11845a'), editor, reason, 1
         FROM employee_revisions WHERE employee_id = 'lei-jun'",
        [],
    )
    .unwrap();
    let someone = |id: &str, employee: &str, version: Option<i64>| {
        json!({
            "id": id, "name": id, "duty": "", "agent": "claude", "agentName": "Claude Code", "lead": id == "lead",
            "model": "", "effort": "", "session": {}, "permission": "", "kind": "claude", "prompt": "",
            "employeePrompt": "", "resources": [], "employee": employee, "employeeVersion": version,
        })
    };
    let (member, agent) = (someone("lead", "lei-jun", Some(2)), someone("codex", "", None));
    let rows = |look: &dyn Fn(Value) -> Value| -> Vec<(&'static str, Value)> {
        let snapshot =
            json!({ "goal": "把 color 和 initials 去掉", "members": [look(member.clone()), look(agent.clone())] });
        let proposed = json!([look(json!({ "name": "律师", "duty": "d", "prompt": "p", "lead": false }))]);
        vec![
            ("runs", snapshot.clone()),
            ("solos", snapshot),
            ("employees.proposed", json!({ "employees": proposed })),
            ("tool.completed", json!({ "tool": "janus.propose_employees", "args": { "employees": proposed } })),
            // Another tool's own words are its own.
            ("tool.started", json!({ "tool": "draw", "args": { "employees": [{ "color": "#fff" }] } })),
        ]
    };
    write(&conn, &rows(&with));
    drop(conn);
    open_db(&path).unwrap();

    let conn = Connection::open(&path).unwrap();
    let expected: Vec<Value> = rows(&|v| v).into_iter().map(|(_, v)| v).collect();
    assert_eq!(read(&conn), expected);
    for table in ["configs WHERE kind = 'employee'", "employee_revisions WHERE 1"] {
        let left: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM {table} AND (data -> '$.color' OR data -> '$.initials') IS NOT NULL"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(left, 0, "{table}");
    }
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    drop(conn);

    let library = janus_library::testkit::library(home_of(&path));
    let history = library.employee_history("lei-jun", janus_base::lang::Lang::Zh).unwrap();
    let said: Vec<(i64, &str)> = history["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["version"].as_i64().unwrap(), v["changed"].as_str().unwrap()))
        .collect();
    assert_eq!(said, [(2, "只改了现在已经没有的设置"), (1, "最早的一版")]);
    let two = library.employee_revision("lei-jun", 2, janus_base::lang::Lang::Zh).unwrap().unwrap();
    assert_eq!(two["fields"], json!([]));
}
