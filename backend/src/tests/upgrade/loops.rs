//! Version 134, when a Loop came to say who watches and who gets what it finds, read with today's
//! code.

use super::*;

/// A Loop goes on as it was: watched by the one its session was made with, also when the project has
/// another in charge since; by whoever is in charge now when that one is gone. What it finds goes to
/// whom the project's work goes to. A chat may name the Loop that opened it, one a key and project.
#[test]
fn a_loop_keeps_who_watched_it_and_hands_over_as_its_project_does() {
    let path = temp_path("loops-by");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 133);
    let put = |kind: &str, id: &str, data: Value| {
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES (?1, ?2, ?3, 0)",
            params![kind, id, data.to_string()],
        )
        .unwrap();
    };
    for id in ["pm", "dev"] {
        put("employee", id, janus_library::testkit::test_employee(id, json!({})));
    }
    let project = |id: &str, who: Value| json!({ "id": id, "name": id, "path": format!("/{id}"), "who": who, "sharedContext": "", "aboutYou": true, "readCommits": true });
    put(
        "preset",
        "p",
        json!({ "id": "p", "name": "研发", "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "dev" }] }),
    );
    put("project", "w", project("w", json!({ "preset": "p" })));
    let team =
        json!({ "team": { "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }, { "employee": "dev" }] } });
    put("project", "t", project("t", team.clone()));
    let solo = |id: &str, kind: &str, member: &str| {
        let member = json!({
            "id": "lead", "name": member, "duty": "", "agent": "claude", "agentName": "Claude Code", "lead": true, "color": "",
            "initials": "", "model": "", "effort": "", "session": {}, "permission": "", "kind": "claude", "prompt": "",
            "employeePrompt": "", "resources": [], "employee": member, "employeeVersion": null, "proposeEmployees": false,
        });
        let snapshot = json!({ "project": { "id": "w", "name": "w" }, "members": [member] });
        conn.execute(
            "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES (?1, ?2, '', '/w', ?3, 'running', 5)",
            params![id, kind, snapshot.to_string()],
        )
        .unwrap();
    };
    for (id, project, member) in [("kept", "w", "dev"), ("left", "w", "gone"), ("teamed", "t", "gone")] {
        solo(&format!("s-{id}"), "loop", member);
        put(
            "loop",
            id,
            json!({
                "id": id, "project": project, "name": "", "prompt": "p", "schedule": null, "state": "active", "solo": format!("s-{id}"),
            }),
        );
    }
    drop(conn);
    let (_, report) = open_db(&path).unwrap();
    assert!(changed(&report).contains(&(134, 3)), "three Loops");
    let conn = Connection::open(&path).unwrap();
    let of = |id: &str| {
        let def = config(&conn, "loop", id);
        (def["by"].clone(), def["to"].clone())
    };
    let (pm, preset) = (json!({ "employee": "pm" }), json!({ "preset": "p" }));
    assert_eq!(of("kept"), (json!({ "employee": "dev" }), preset.clone()));
    assert_eq!(of("left"), (pm.clone(), preset));
    assert_eq!(of("teamed"), (pm, team));
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());

    let chat = |id: &str, key: &str| {
        conn.execute(
            "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key)
             VALUES (?1, 'chat', '', '/w', '{\"project\":{\"id\":\"w\"}}', 'running', 5, 'loop', 'kept', ?2)",
            params![id, key],
        )
    };
    chat("c1", "k").unwrap();
    assert!(chat("c2", "k").is_err(), "one chat a key");
    chat("c3", "other").unwrap();
    let _ = std::fs::remove_dir_all(home_of(&path));
}
