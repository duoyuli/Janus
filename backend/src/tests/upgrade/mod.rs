//! The data upgrades (`janus_migrations`) read with today's code: an upgraded database holds only
//! what the service registers (`app::data_shape::problems`), and its rows read as the features'
//! types. The upgrades' tests that need nothing above the database are the migrations' own.

use crate::app::data_shape::problems;
use janus_base::layout::Layout;
use janus_migrations::testkit::*;
use janus_migrations::*;
use janus_model::testkit::default_employees;
use janus_store::ConfigKind;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

mod agents;
mod default_employees;
mod employees;
mod loops;
mod project_hub;
mod projects;
mod runs;
mod steward;
mod steward_v62;
mod teams;

/// What 2026.11.18 wrote reaches the latest shape: the role label is gone from roles and run
/// members, default roles know their origin, the custom command agent is gone, everything else
/// is as it was.
#[test]
fn old_data_upgrades_with_a_backup_and_ends_in_the_latest_shape() {
    let path = old_database("old");
    let before = Connection::open(&path).unwrap();
    let workspace_before: String =
        before.query_row("SELECT data FROM configs WHERE kind = 'workspace'", [], |r| r.get(0)).unwrap();
    // A past run whose members ran on a custom command agent.
    before
        .execute("UPDATE runs SET config = replace(config, '\"kind\": \"claude\"', '\"kind\": \"custom\"') WHERE id = 'run-old'", [])
        .unwrap();
    drop(before);

    let (_db, report) = open_db(&path).unwrap();
    assert_eq!((report.from, report.to), (0, latest()));
    let backup = report.backup.expect("a backup before upgrading");
    assert!(backup.exists() && backup.file_name().unwrap().to_string_lossy().starts_with("janus-v0-"));
    let applied: Vec<_> = report.applied.iter().map(|a| a.0).collect();
    assert!(applied.is_sorted_by(|a, b| a < b) && applied[0] == 1 && applied[applied.len() - 1] == latest());

    let conn = Connection::open(&path).unwrap();
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new(), "every object has the latest shape");
    let custom: String = conn
        .query_row("SELECT id FROM configs WHERE kind = 'employee' AND data LIKE '%测试员%'", [], |r| r.get(0))
        .unwrap();
    let custom = config(&conn, "employee", &custom);
    assert!(custom.get("role").is_none() && custom.get("seed").is_none() && custom["prompt"] == "只写测试");
    // Version 9: the custom command agent is gone, and the role bound to it is unbound.
    assert_eq!(custom["agent"], "", "the role is left without an agent");
    let agents: Vec<String> = conn
        .prepare("SELECT id FROM configs WHERE kind = 'agent'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(agents, ["claude"], "only the Claude Code agent is left");
    // Version 17 renames the default roles it names, version 82 a collaborator's `slots` to
    // `clones`, version 85 its `brief` to `sharedContext`, version 86 each member's `role` to
    // `employee`, version 88 its kind to `team`, version 102 adds `aboutYou` and version 117
    // `readCommits`; version 132 makes its folder a project and its members a preset, and version 165
    // gives its work to the Agent its lead runs on.
    let mut expected: Value = serde_json::from_str(&workspace_before).unwrap();
    for (i, m) in expected["members"].as_array_mut().unwrap().iter_mut().enumerate() {
        let m = m.as_object_mut().unwrap();
        let then = m.remove("role").expect("the old data names each member's role");
        let now = ["zhang-yiming", "qiu-bojun", "lei-jun"].get(i).map_or(then, |now| json!(now));
        m.insert("employee".into(), now);
    }
    let tester = expected["members"][3].as_object_mut().unwrap();
    let clones = tester.remove("slots").expect("the old data gives its tester two slots");
    tester.insert("clones".into(), clones);
    let id = expected["id"].as_str().unwrap();
    let preset = format!("p-{id}");
    assert_eq!(
        config(&conn, "project", id),
        json!({
            "id": id, "name": expected["name"], "path": expected["path"], "who": { "agent": "claude" },
            "sharedContext": expected["brief"], "aboutYou": true, "readCommits": true,
        })
    );
    assert_eq!(
        config(&conn, "preset", &preset),
        json!({
            "id": preset, "name": expected["name"], "lead": { "employee": "zhang-yiming" }, "seats": expected["members"],
        })
    );
    let snapshot: Value = serde_json::from_str(
        &conn.query_row("SELECT snapshot FROM runs WHERE id = 'run-old'", [], |r| r.get::<_, String>(0)).unwrap(),
    )
    .unwrap();
    for m in snapshot["members"].as_array().unwrap() {
        assert!(m.get("role").is_none() && m.get("model_label").is_none() && m["employee"].is_string(), "{m}");
        assert_eq!(m["kind"], "claude", "a member that ran on a custom command reads as Claude Code: {m}");
    }
    let members: Vec<janus_session::Member> = serde_json::from_value(snapshot["members"].clone())
        .unwrap_or_else(|e| panic!("the past run's team reads: {e}"));
    assert!(!members.is_empty() && members.iter().all(|m| m.employee_version.is_none()), "made before versions");
    // Version 120: every employee begins its history with what it is now, kept by the upgrade.
    let versions: Vec<(String, i64, String)> = conn
        .prepare("SELECT employee_id, version, editor FROM employee_revisions ORDER BY employee_id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    let employees: i64 =
        conn.query_row("SELECT count(*) FROM configs WHERE kind = 'employee'", [], |r| r.get(0)).unwrap();
    assert_eq!(versions.len() as i64, employees);
    assert!(versions.iter().all(|(_, v, by)| *v == 1 && by == r#"{"kind":"migration"}"#), "{versions:?}");
    for id in ["zhang-yiming", "li-yanhong", "ma-huateng", "qiu-bojun", "lei-jun", "friend", "recruiter"] {
        assert_eq!(config(&conn, "employee", id)["seed"]["id"], id, "{id} knows its origin");
    }
    drop(conn);

    // Opening again changes nothing and takes no second backup; a table a migration dropped
    // (the run leases) does not come back with the baseline.
    let (_db, again) = open_db(&path).unwrap();
    assert!(again.applied.is_empty() && again.backup.is_none());
    assert_eq!(std::fs::read_dir(backup.parent().unwrap()).unwrap().count(), 1);
    let leases: i64 = Connection::open(&path)
        .unwrap()
        .query_row("SELECT count(*) FROM sqlite_master WHERE name = 'leases'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(leases, 0);
}

/// The registered shapes and the tables match `testdata/data_shape.json`. A change to either is a
/// change of stored data: add a migration, then refresh the file with `just data-shape`.
#[test]
fn the_data_shape_matches_its_snapshot() {
    let recorded: Value = serde_json::from_str(include_str!("../../../testdata/data_shape.json")).unwrap();
    let now = crate::app::data_shape::snapshot().unwrap();
    if recorded == now {
        return;
    }
    if recorded["dataVersion"] == now["dataVersion"] {
        panic!(
            "存储的数据结构变了，但没有新的迁移。在 backend/crates/janus-migrations/src/lib.rs 的 MIGRATIONS 末尾加一条迁移，让旧数据变成新的结构，再运行 just data-shape 更新 testdata/data_shape.json。"
        );
    }
    panic!("有新的迁移：运行 just data-shape 更新 testdata/data_shape.json。");
}

#[test]
fn the_preview_leaves_the_database_alone() {
    let path = old_database("dry-run");
    let text = dry_run(&path, default_employees(), problems).unwrap();
    assert!(text.contains(&format!("数据版本 0 → {}", latest())) && text.contains("所有数据都符合"), "{text}");
    let conn = Connection::open(&path).unwrap();
    assert_eq!(conn.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0)).unwrap(), 0);
    assert!(!home_of(&path).join("backups").exists());
}
