//! Upgrades of the default digital employees: their ids, names, groups and what only they do.

use super::*;

/// Digital employees are listed by group: the default ones join the group they ship in, the
/// person's own start in none.
#[test]
fn default_roles_join_their_groups() {
    let path = old_database("groups");
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (id, group) in [("zhang-yiming", "产品研发"), ("lei-jun", "产品研发"), ("rmwm60uas", ""), ("recruiter", "对话")]
    {
        assert_eq!(config(&conn, "employee", id)["group"], group, "{id}");
    }
    assert_eq!(config(&conn, "employee", "recruiter")["seed"]["id"], "recruiter", "招聘顾问 arrives as a default role");
}

/// Version 162: 接口人, 项目主控 since version 173, arrives and begins its history; the person's digital employees, teams and projects stay as they were.
#[test]
fn the_liaison_joins_the_defaults() {
    let path = old_database("liaison");
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 160);
    conn.execute_batch(
        "DELETE FROM configs WHERE id = 'liaison';
         DELETE FROM employee_revisions WHERE employee_id = 'liaison';
         UPDATE configs SET data = json_remove(data, '$.canDispatch') WHERE kind = 'employee';
         UPDATE employee_revisions SET data = json_remove(data, '$.canDispatch');
         UPDATE configs SET data = json_set(data, '$.prompt', '我改过的') WHERE id = 'lei-jun';
         INSERT INTO runs (id, goal, workdir, snapshot, status, created_at)
           VALUES ('r', 'g', '/w', '{\"members\":[{\"id\":\"lead\"}]}', 'delivered', 0);",
    )
    .unwrap();
    // Rewinding takes the order of projects away, and version 175 makes it again.
    let others = |conn: &Connection| -> Vec<(String, String)> {
        conn.prepare(
            "SELECT kind || id, json_remove(data, '$.canDispatch', '$.proposeEmployees') FROM configs WHERE id NOT IN ('liaison', 'project-hub') AND kind != 'project_order' ORDER BY 1",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .flatten()
        .collect()
    };
    let before = others(&conn);
    drop(conn);
    open_db(&path).unwrap();

    let conn = Connection::open(&path).unwrap();
    let hub = config(&conn, "employee", "project-hub");
    assert_eq!(
        (&hub["seed"]["id"], &hub["group"], &hub["name"]),
        (&json!("project-hub"), &json!("对话"), &json!("项目主控"))
    );
    assert_eq!(others(&conn), before);
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(count("SELECT COUNT(*) FROM employee_revisions WHERE employee_id = 'project-hub' AND version = 1"), 1);
    assert_eq!(count("SELECT COUNT(*) FROM runs WHERE id = 'r' AND chat_id IS NULL"), 1);
}

/// Version 162: a digital employee the person has under the id is theirs.
#[test]
fn a_taken_liaison_stays_the_persons() {
    let path = old_database("liaison-taken");
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 160);
    conn.execute(
        "UPDATE configs SET data = json_remove(json_set(data, '$.name', '我的接口'), '$.canDispatch', '$.seed') WHERE id = 'liaison'",
        [],
    )
    .unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let mine = config(&Connection::open(&path).unwrap(), "employee", "liaison");
    assert_eq!((&mine["name"], &mine["seed"]), (&json!("我的接口"), &serde_json::Value::Null));
}

/// Version 164: who proposes digital employees and who dispatches work is who they are. Whoever else the
/// person had let loses it, those two have it though switched off, in every version and every record
/// already there, and a record says which of those that always stay its member is.
#[test]
fn what_only_the_fixed_ones_do_leaves_everyone_else() {
    let path = old_database("abilities");
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 163);
    let may = |id: &str, proposes: bool, dispatches: bool| {
        for (table, of) in [("configs", "kind = 'employee' AND id"), ("employee_revisions", "employee_id")] {
            let set = format!(
                "UPDATE {table} SET data = json_set(data, '$.proposeEmployees', json(?2), '$.canDispatch', json(?3)) WHERE {of} = ?1"
            );
            assert!(conn.execute(&set, [id, &proposes.to_string(), &dispatches.to_string()]).unwrap() > 0, "{id}");
        }
    };
    // Switched on for others, off for the two.
    may("lei-jun", true, true);
    may("rmwm60uas", false, true);
    may("recruiter", false, true);
    may("liaison", true, false);
    // A version whose switch is all it changed.
    conn.execute(
        "INSERT INTO employee_revisions (employee_id, version, data, editor, reason, created_at)
           SELECT 'lei-jun', 99, json_set(data, '$.canDispatch', json('false')), editor, reason, created_at
           FROM employee_revisions WHERE employee_id = 'lei-jun' LIMIT 1",
        [],
    )
    .unwrap();
    // The person's own under the id of a default that they deleted; one deleted with nobody in its place.
    conn.execute_batch(
        "UPDATE configs SET data = json_remove(data, '$.seed') WHERE kind = 'employee' AND id = 'friend';
         DELETE FROM configs WHERE kind = 'employee' AND id = 'zhang-yiming';",
    )
    .unwrap();
    let member = |employee: &str, proposes: bool, dispatches: bool| json!({ "id": "lead", "name": "n", "employee": employee, "proposeEmployees": proposes, "canDispatch": dispatches });
    let was = [
        ("liaison", false, false, Some("liaison")),
        ("recruiter", false, true, Some("recruiter")),
        ("lei-jun", true, true, None),
        ("rmwm60uas", false, true, None),
        ("friend", false, true, None),
        ("zhang-yiming", true, true, None),
        ("", true, true, None),
    ];
    let snapshot = json!({ "project": { "id": "p" }, "members": was.map(|(e, p, d, _)| member(e, p, d)) }).to_string();
    conn.execute(
        "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES ('r', 'g', '/w', ?1, 'delivered', 0)",
        [&snapshot],
    )
    .unwrap();
    for (id, snapshot) in [("c", snapshot.as_str()), ("queued", "{}"), ("torn", "{\"members\"")] {
        conn.execute(
            "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES (?1, 'chat', '', '/w', ?2, 'running', 0)",
            [id, snapshot],
        )
        .unwrap();
    }
    let versions = |conn: &Connection| -> i64 {
        conn.query_row("SELECT COUNT(*) FROM employee_revisions", [], |r| r.get(0)).unwrap()
    };
    let kept = versions(&conn);
    drop(conn);
    open_db(&path).unwrap();

    let conn = Connection::open(&path).unwrap();
    let left: i64 = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM configs WHERE data LIKE '%proposeEmployees%' OR data LIKE '%canDispatch%')
               + (SELECT COUNT(*) FROM employee_revisions WHERE data LIKE '%proposeEmployees%' OR data LIKE '%canDispatch%')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!((left, versions(&conn)), (0, kept), "no version goes: records name them by number");
    let now = was.map(|(employee, _, _, fixed)| {
        // 接口人 is 项目主控 since version 173.
        let renamed = |id| if id == "liaison" { "project-hub" } else { id };
        let (employee, fixed) = (renamed(employee), fixed.map(renamed));
        let mut m = json!({ "id": "lead", "name": "n", "employee": employee });
        if let Some(fixed) = fixed {
            m["fixed"] = json!(fixed);
        }
        m
    });
    for (table, id) in [("runs", "r"), ("solos", "c")] {
        let snapshot: String =
            conn.query_row(&format!("SELECT snapshot FROM {table} WHERE id = ?1"), [id], |r| r.get(0)).unwrap();
        let snapshot: serde_json::Value = serde_json::from_str(&snapshot).unwrap();
        assert_eq!(snapshot, json!({ "project": { "id": "p" }, "members": now }), "{table}");
    }
    // Again: nothing left to do.
    let mut conn = conn;
    let tx = conn.transaction().unwrap();
    assert_eq!(crate::steps::employees::abilities_go_with_who_they_are(&tx).unwrap(), 0);
    tx.commit().unwrap();

    // A chat with one deleted since is with it still.
    conn.execute("DELETE FROM configs WHERE kind = 'employee' AND id = 'liaison'", []).unwrap();
    conn.execute(
        "UPDATE solos SET snapshot = ?1 WHERE id = 'c'",
        [json!({ "members": [member("liaison", false, true)] }).to_string()],
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    crate::steps::employees::abilities_go_with_who_they_are(&tx).unwrap();
    tx.commit().unwrap();
    let fixed: String =
        conn.query_row("SELECT snapshot ->> '$.members[0].fixed' FROM solos WHERE id = 'c'", [], |r| r.get(0)).unwrap();
    assert_eq!(fixed, "liaison");
}

/// Version 176: Grok leads nothing any more. A digital employee on a Grok Agent that was marked to lead
/// is not, archived or not, and its history says the upgrade did it; nobody else changes. Teams led by
/// one keep everyone as they were, and so do the records: one waiting, one under way, one delivered.
#[test]
fn nobody_on_grok_is_marked_to_lead() {
    let path = temp_path("grok-leads");
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 175);
    let put = |kind: &str, id: &str, data: &str| {
        conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, 7)", [kind, id, data])
            .unwrap();
    };
    for (id, kind) in [("gk", "grok"), ("cx", "codex"), ("oc", "opencode")] {
        put("agent", id, &json!({ "id": id, "kind": kind, "name": id }).to_string());
    }
    let person = |id: &str, agent: &str, lead: bool| {
        json!({ "id": id, "name": id, "duty": "带队", "prompt": "做完", "agent": agent, "model": "m", "lead": lead,
                "session": { "mode": "ask" }, "seed": { "id": id }, "archivedAt": if id == "gone" { json!(5) } else { json!(null) } })
    };
    let people = [
        person("boss", "gk", true),
        person("gone", "gk", true),
        person("hand", "gk", false),
        person("chief", "cx", true),
        person("loose", "", true),
        person("lost", "deleted", true),
    ];
    let content = |p: &Value| {
        let mut kept = p.clone();
        for k in ["id", "seed", "archivedAt"] {
            kept.as_object_mut().unwrap().remove(k);
        }
        kept
    };
    for p in &people {
        put("employee", p["id"].as_str().unwrap(), &p.to_string());
    }
    put("employee", "torn", "{\"agent\":\"gk\",\"lead\":true");
    // Saved twice already; `gone` has no history, as data someone wrote by hand may not.
    for version in [1, 2] {
        conn.execute(
            "INSERT INTO employee_revisions (employee_id, version, data, editor, reason, created_at)
               VALUES ('boss', ?1, ?2, '{\"kind\":\"user\"}', '', 1)",
            rusqlite::params![version, content(&people[0]).to_string()],
        )
        .unwrap();
    }
    for (id, lead) in [("by-employee", json!({ "employee": "boss" })), ("by-agent", json!({ "agent": "gk" }))] {
        let seats = json!([{ "who": lead, "clones": 1 }, { "who": { "employee": "chief" }, "clones": 2, "job": "写" }]);
        put("preset", id, &json!({ "id": id, "name": id, "lead": lead, "seats": seats }).to_string());
    }
    let team = json!({ "lead": { "employee": "boss" }, "seats": [{ "employee": "boss" }, { "agent": "cx" }] });
    let set_up = json!({ "who": team, "members": [{ "id": "lead", "name": "boss", "agent": "gk", "kind": "grok", "lead": true }] });
    for (id, status, snapshot) in [
        ("waiting", "queued", json!({ "who": team })),
        ("going", "running", set_up.clone()),
        ("done", "delivered", set_up),
    ] {
        conn.execute(
            "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES (?1, 'g', '/w', ?2, ?3, 0)",
            [id, &snapshot.to_string(), status],
        )
        .unwrap();
    }
    let rows = |sql: &str| -> Vec<(String, String)> {
        let mut rows = conn.prepare(sql).unwrap();
        rows.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    };
    let teams = || {
        let mut all = rows("SELECT id, data FROM configs WHERE kind = 'preset' ORDER BY id");
        all.extend(rows("SELECT id, status || snapshot FROM runs ORDER BY id"));
        all.extend(rows("SELECT id, data FROM configs WHERE id = 'torn'"));
        all
    };
    let before = teams();

    open_db(&path).unwrap();
    for p in &people {
        let id = p["id"].as_str().unwrap();
        let mut now = p.clone();
        if ["boss", "gone"].contains(&id) {
            now["lead"] = json!(false);
        }
        assert_eq!(config(&conn, "employee", id), now, "{id}");
    }
    assert_eq!(teams(), before, "a team and a record keep everyone they had");
    let history = || {
        rows("SELECT employee_id || ' ' || version || ' ' || editor, data FROM employee_revisions
               WHERE employee_id IN ('boss', 'gone', 'hand', 'chief', 'loose', 'lost', 'torn') ORDER BY employee_id, version")
    };
    let kept = history();
    assert_eq!(
        kept.iter().map(|(of, _)| of.as_str()).collect::<Vec<_>>(),
        [
            r#"boss 1 {"kind":"user"}"#,
            r#"boss 2 {"kind":"user"}"#,
            r#"boss 3 {"kind":"migration"}"#,
            r#"gone 1 {"kind":"migration"}"#
        ]
    );
    let read = |i: usize| serde_json::from_str::<Value>(&kept[i].1).unwrap();
    assert_eq!(read(1), content(&people[0]), "an earlier version says what it was");
    let mut boss = content(&people[0]);
    boss["lead"] = json!(false);
    assert_eq!(read(2), boss);

    crate::testkit::before_files(&conn);
    conn.pragma_update(None, "user_version", 175).unwrap();
    open_db(&path).unwrap();
    assert_eq!((history(), teams()), (kept, before), "run again, it changes nothing");
}
