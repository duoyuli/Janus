//! Field steps over rows they cannot read: the upgrade goes on, the row stays as it was.

use super::*;

fn database() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(BASELINE).unwrap();
    conn
}

/// A setup object that is not a JSON object is left alone, and the others of its kind change.
#[test]
fn a_config_that_is_not_an_object_is_left_alone() {
    let mut conn = database();
    for (id, data) in [("good", r#"{"name":"a"}"#), ("list", "[1,2]"), ("text", "not json")] {
        conn.execute("INSERT INTO configs (kind, id, data, updated_at) VALUES ('role', ?1, ?2, 0)", params![id, data])
            .unwrap();
    }
    let tx = conn.transaction().unwrap();
    let changed = edit(&tx, Target::Config("role"), |o| o.insert("seen".into(), Value::Bool(true)).is_none()).unwrap();
    let data = |id: &str| -> String {
        tx.query_row("SELECT data FROM configs WHERE id = ?1", params![id], |r| r.get(0)).unwrap()
    };
    assert_eq!(changed, 1);
    assert_eq!(data("good"), r#"{"name":"a","seen":true}"#);
    assert_eq!((data("list").as_str(), data("text").as_str()), ("[1,2]", "not json"));
}

/// A run whose snapshot is not JSON is left alone, and the members of the others change.
#[test]
fn a_run_snapshot_that_is_not_json_is_left_alone() {
    let mut conn = database();
    for (id, config) in [("r1", r#"{"team":[{"id":"lead"}]}"#), ("r2", "{broken")] {
        conn.execute(
            "INSERT INTO runs (id, goal, cwd, config, status, created_at) VALUES (?1, '', '/', ?2, 'delivered', 0)",
            params![id, config],
        )
        .unwrap();
    }
    let tx = conn.transaction().unwrap();
    let changed = edit(&tx, Target::RunMember, |o| o.insert("seen".into(), Value::Bool(true)).is_none()).unwrap();
    let config = |id: &str| -> String {
        tx.query_row("SELECT config FROM runs WHERE id = ?1", params![id], |r| r.get(0)).unwrap()
    };
    assert_eq!(changed, 1);
    assert_eq!(config("r1"), r#"{"team":[{"id":"lead","seen":true}]}"#);
    assert_eq!(config("r2"), "{broken");
}
