//! Upgrades of the default digital employees: their ids, names, groups and who proposes employees.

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

/// Version 162: 接口人 arrives, may dispatch work and begins its history; nobody else may, and the
/// person's digital employees, teams and projects stay as they were.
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
    let others = |conn: &Connection| -> Vec<(String, String)> {
        conn.prepare(
            "SELECT kind || id, json_remove(data, '$.canDispatch') FROM configs WHERE id != 'liaison' ORDER BY 1",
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
    let liaison = config(&conn, "employee", "liaison");
    assert_eq!(
        (&liaison["canDispatch"], &liaison["group"], &liaison["name"]),
        (&json!(true), &json!("对话"), &json!("接口人"))
    );
    assert_eq!(others(&conn), before);
    assert_eq!(config(&conn, "employee", "lei-jun")["canDispatch"], false);
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
    assert_eq!(count("SELECT COUNT(*) FROM employee_revisions WHERE employee_id = 'liaison' AND version = 1"), 1);
    assert_eq!(count("SELECT COUNT(*) FROM employee_revisions WHERE data ->> '$.canDispatch' IS NULL"), 0);
    assert_eq!(
        count(
            "SELECT COUNT(*) FROM runs WHERE id = 'r' AND chat_id IS NULL AND snapshot ->> '$.members[0].canDispatch' = 0"
        ),
        1
    );
}

/// Version 162: a digital employee the person has under the id is theirs, and gets no more rights.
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
    assert_eq!(
        (&mine["name"], &mine["canDispatch"], &mine["seed"]),
        (&json!("我的接口"), &json!(false), &serde_json::Value::Null)
    );
}
