//! Version 173: 接口人 is 项目主控, read with today's code. What it was doing goes on in
//! `tests::flow::project_hub_upgrade`.

use super::*;

const THEN: &str = "liaison";
const NOW: &str = "project-hub";

/// A database at version 172 whose 接口人 has `with` set over what it came as, two versions of it, its picture,
/// and rows that name it.
fn at_172(file: &str, with: Value) -> (std::path::PathBuf, Connection) {
    let path = old_database(file);
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 172);
    let first = config(&conn, "employee", THEN);
    assert_eq!((&first["name"], &first["defaultName"]), (&json!("接口人"), &json!(true)), "what it came as");
    let mut e = first.clone();
    for (k, v) in with.as_object().unwrap() {
        e[k] = v.clone();
    }
    conn.execute("UPDATE configs SET data = ?1 WHERE kind = 'employee' AND id = ?2", params![e.to_string(), THEN])
        .unwrap();
    conn.execute(
        "INSERT INTO employee_revisions SELECT employee_id, 2, ?1, editor, reason, 1 FROM employee_revisions WHERE employee_id = ?2",
        params![e.to_string(), THEN],
    )
    .unwrap();
    let picture = home_of(&path).join("data/employees").join(THEN).join("avatar.png");
    std::fs::create_dir_all(picture.parent().unwrap()).unwrap();
    std::fs::write(&picture, b"png").unwrap();
    (path, conn)
}

fn member(employee: &str, fixed: &str, name: &str) -> Value {
    json!({
        "id": "lead", "name": name, "duty": "", "agent": "claude", "agentName": "Claude Code", "lead": true,
        "model": "", "effort": "", "session": {}, "permission": "", "kind": "claude", "prompt": "",
        "employeePrompt": "", "resources": [], "employee": employee, "employeeVersion": 2, "fixed": fixed,
    })
}

/// What names it by its id, what says who it is, and what shows its name, with `id`, `fixed`, `to` and `name`.
fn rows(id: &str, fixed: &str, to: &str, name: &str) -> Vec<(&'static str, Value)> {
    let who = json!({ "employee": id });
    let first = json!({ "key": "k", "firstAsked": { "chat": "s", "name": name } });
    vec![
        (
            "snapshot",
            json!({ "project": { "id": "w", "name": "官网" }, "who": who, "members": [member(id, fixed, name)] }),
        ),
        ("who", who),
        ("activity", json!({ "to": to, "project": "官网", "goal": "g" })),
        ("run.created", json!({ "kind": "chat", "employee": { "id": id, "name": name } })),
        ("user.message", json!({ "id": "m", "text": "接口人说的：找 liaison", "by": "chat", "byName": name })),
        ("question.escalated", first.clone()),
        ("approval.requested", first),
        ("question.returned", json!({ "key": "k", "why": "unanswered", "name": name })),
        ("run.cancelled", json!({ "by": "chat", "byName": name })),
        ("employees.proposed", json!({ "employees": [{ "name": name, "duty": "d", "changes": id }] })),
    ]
}

/// Rows that are as they were: said in a chat, by someone else, or by a lead that goes by the same name.
fn others() -> Vec<(&'static str, Value)> {
    vec![
        ("user.message", json!({ "id": "m2", "text": "交给接口人" })),
        ("user.message", json!({ "id": "m3", "text": "t", "by": "lead", "byName": "接口人" })),
        ("question.returned", json!({ "key": "k", "why": "unanswered", "name": "接口人", "lead": true })),
        ("member.message", json!({ "text": "我是接口人（liaison）" })),
    ]
}

fn write(conn: &Connection, rows: &[(&str, Value)]) {
    for (seq, (at, v)) in rows.iter().enumerate() {
        let (seq, data) = (seq as i64, v.to_string());
        match *at {
            "snapshot" => conn.execute(
                "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES ('s', 'chat', '', '/w', ?1, 'running', 0)",
                [data],
            ),
            "who" => conn.execute(
                "INSERT INTO steward_dispatches (id, said, via, said_at, words, goal, state, created_at, who)
                 VALUES ('d', 'm', 'app', 0, '', '', 'draft', 0, ?1)",
                [data],
            ),
            "activity" => conn.execute("INSERT INTO steward_activity (id, at, kind, data) VALUES ('a', 0, 'dispatched', ?1)", [data]),
            kind => conn.execute(
                "INSERT INTO events (owner, record_id, seq, ts, type, actor, text, data) VALUES ('solo', 's', ?1, 0, ?2, 'janus', '接口人', ?3)",
                params![seq, kind, data],
            ),
        }
        .unwrap();
    }
}

fn read(conn: &Connection) -> Vec<Value> {
    let all = |sql: &str| -> Vec<Value> {
        let mut found = conn.prepare(sql).unwrap();
        let cells = found.query_map([], |r| r.get::<_, String>(0)).unwrap();
        cells.map(|d| serde_json::from_str(&d.unwrap()).unwrap()).collect()
    };
    let mut out = all("SELECT snapshot FROM solos WHERE id = 's'");
    out.extend(all("SELECT who FROM steward_dispatches"));
    out.extend(all("SELECT data FROM steward_activity"));
    out.extend(all("SELECT data FROM events WHERE record_id = 's' ORDER BY seq"));
    out
}

fn values(rows: Vec<(&str, Value)>) -> Vec<Value> {
    rows.into_iter().map(|(_, v)| v).collect()
}

fn there(conn: &Connection, id: &str) -> bool {
    conn.query_row("SELECT 1 FROM configs WHERE kind = 'employee' AND id = ?1", [id], |_| Ok(())).is_ok()
}

fn versions(conn: &Connection, id: &str) -> Vec<String> {
    let sql = "SELECT data ->> '$.name' FROM employee_revisions WHERE employee_id = ?1 ORDER BY version";
    let mut found = conn.prepare(sql).unwrap();
    let names = found.query_map([id], |r| r.get(0)).unwrap();
    names.collect::<rusqlite::Result<_>>().unwrap()
}

/// Nobody named it: it goes by its new name and id everywhere. What was said and the text of the log stay, and
/// run again nothing is left to do. A snapshot that is not JSON holds nothing up.
#[test]
fn the_liaison_is_the_project_hub_everywhere() {
    let (path, conn) = at_172("hub", json!({ "prompt": "我改过的", "archivedAt": 7 }));
    write(&conn, &[rows(THEN, THEN, THEN, "接口人"), others()].concat());
    conn.execute(
        "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES ('torn', 'chat', '', '/w', '{\"liaison\"', 'running', 0)",
        [],
    )
    .unwrap();
    for (id, record, author) in [("m1", "s", "接口人"), ("m2", "elsewhere", "接口人")] {
        conn.execute(
            "INSERT INTO memories (id, project, kind, title, hook, body, who, author, record_id, created_at, updated_at)
             VALUES (?1, 'w', 'fact', 't', '', '', 'agent', ?2, ?3, 0, 0)",
            [id, author, record],
        )
        .unwrap();
    }
    drop(conn);
    open_db(&path).unwrap();

    let conn = Connection::open(&path).unwrap();
    let hub = config(&conn, "employee", NOW);
    assert_eq!((&hub["id"], &hub["seed"]["id"], &hub["name"]), (&json!(NOW), &json!(NOW), &json!("项目主控")));
    assert_eq!((&hub["prompt"], &hub["archivedAt"]), (&json!("我改过的"), &json!(7)), "the person's stay");
    assert!(!there(&conn, THEN));
    assert_eq!((versions(&conn, NOW), versions(&conn, THEN).len()), (vec!["项目主控".into(), "项目主控".into()], 0));
    let expected = values([rows(NOW, NOW, "project_hub", "项目主控"), others()].concat());
    assert_eq!(read(&conn), expected);
    let texts: i64 = conn.query_row("SELECT count(*) FROM events WHERE text != '接口人'", [], |r| r.get(0)).unwrap();
    assert_eq!(texts, 0, "the log says what it said");
    let mut found = conn.prepare("SELECT author FROM memories ORDER BY id").unwrap();
    let authors: Vec<String> = found.query_map([], |r| r.get(0)).unwrap().flatten().collect();
    assert_eq!(authors, ["项目主控", "接口人"], "only what it wrote in its own chat");
    drop(found);
    let pictures = home_of(&path).join("data/employees");
    assert!(!pictures.join(THEN).exists() && pictures.join(NOW).join("avatar.png").exists());
    let text: String = conn.query_row("SELECT who FROM steward_dispatches", [], |r| r.get(0)).unwrap();
    let who: janus_model::who::Who = serde_json::from_value(json!({ "employee": NOW })).unwrap();
    assert_eq!(text, serde_json::to_string(&who).unwrap(), "found by its whole text, as the service writes it");
    conn.execute("DELETE FROM solos WHERE id = 'torn'", []).unwrap();
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());

    conn.pragma_update(None, "user_version", 172).unwrap();
    drop(conn);
    let (_, again) = open_db(&path).unwrap();
    assert_eq!(changed(&again), [], "nothing is left to do");
}

/// The person named it: the name stays wherever it stands, under the new id. What they called it before is not
/// in the way of the version that came with the old name.
#[test]
fn a_name_the_person_gave_it_stays() {
    for name in ["小王", "接口人"] {
        let (path, conn) = at_172(&format!("hub-named-{name}"), json!({ "name": name, "defaultName": false }));
        write(&conn, &rows(THEN, THEN, THEN, name));
        drop(conn);
        open_db(&path).unwrap();
        let conn = Connection::open(&path).unwrap();
        let hub = config(&conn, "employee", NOW);
        assert_eq!((&hub["name"], &hub["seed"]["id"]), (&json!(name), &json!(NOW)));
        assert_eq!(versions(&conn, NOW), ["项目主控", name]);
        assert_eq!(read(&conn), values(rows(NOW, NOW, "project_hub", name)), "{name}");
        assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    }
}

/// Someone of the person's has the new id: it stays under the old one, and is the hub all the same.
#[test]
fn a_taken_id_leaves_it_under_the_old_one() {
    let (path, conn) = at_172("hub-taken", json!({}));
    let own = janus_library::testkit::test_employee(NOW, json!({ "name": "我的" }));
    conn.execute(
        "INSERT INTO configs (kind, id, data, updated_at) VALUES ('employee', ?1, ?2, 0)",
        params![NOW, own.to_string()],
    )
    .unwrap();
    write(&conn, &rows(THEN, THEN, THEN, "接口人"));
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(config(&conn, "employee", NOW), own, "theirs is as it was");
    let hub = config(&conn, "employee", THEN);
    assert_eq!((&hub["id"], &hub["seed"]["id"], &hub["name"]), (&json!(THEN), &json!(NOW), &json!("项目主控")));
    assert_eq!(read(&conn), values(rows(THEN, NOW, "project_hub", "项目主控")));
    assert!(home_of(&path).join("data/employees").join(THEN).join("avatar.png").exists());
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
}

/// Deleted before, it does not come back, and the chats it was in still say who it was.
#[test]
fn a_deleted_one_stays_deleted() {
    let (path, conn) = at_172("hub-deleted", json!({}));
    // Its versions go with it.
    conn.execute("DELETE FROM configs WHERE kind = 'employee' AND id = ?1", [THEN]).unwrap();
    conn.execute("DELETE FROM employee_revisions WHERE employee_id = ?1", [THEN]).unwrap();
    write(&conn, &rows(THEN, THEN, THEN, "接口人"));
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert!(!there(&conn, THEN) && !there(&conn, NOW));
    assert_eq!(read(&conn), values(rows(NOW, NOW, "project_hub", "项目主控")));
}
