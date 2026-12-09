//! Upgrades of workspaces: what their members store.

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
    for id in ["old", "new"] {
        assert_eq!(config(&conn, "workspace", id), workspace(id, "clones"), "workspace {id}");
        assert_eq!(run(&conn, id)["workspace"], workspace(id, "clones"), "run {id}");
    }
    assert_eq!(run(&conn, "named"), runs[2].1, "a workspace kept by name has no members to rename");
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let tx = conn.transaction().unwrap();
    let step = Step::Custom(steps::workspaces::workspace_members_have_clones);
    assert_eq!(apply(&tx, &step, None).unwrap(), 0, "a second run changes nothing");
}
