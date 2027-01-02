//! The Loops of earlier versions, read with today's code: version 134, when a chat could come from one, and
//! version 168, when the liaison came to do what each is for.

use super::*;
use janus_library::loops::LoopDef;
use janus_model::dispatch::HandedBack;

/// A member of a session as version 167 keeps it, called `name`.
fn member(name: &str) -> Value {
    json!({
        "id": "lead", "name": name, "duty": "", "agent": "claude", "agentName": "Claude Code", "lead": true, "model": "", "effort": "", "session": {}, "permission": "", "kind": "claude", "prompt": "",
        "employeePrompt": "", "resources": [], "employee": name, "employeeVersion": null,
    })
}

/// A Loop from before it said who watches (version 134) handed work out, and the liaison does now; its prompt
/// is as it was. A chat may name the Loop that opened it, one a key and project.
#[test]
fn a_loop_from_before_it_said_who_watches_still_hands_work_out() {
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
    let solo = |id: &str, kind: &str, who: &str| {
        let mut member = member(who);
        for (then, was) in [("color", json!("")), ("initials", json!("")), ("proposeEmployees", json!(false))] {
            member[then] = was;
        }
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
    for id in ["kept", "left", "teamed"] {
        let def = config(&conn, "loop", id);
        assert!(def.get("by").is_none() && def.get("to").is_none(), "{def}");
        assert_eq!(def["prompt"], "p");
    }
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

/// The three kinds of Loop version 167 had, one that handed what it found to a team, one to an Agent and one
/// that only told the person, are each the liaison's now. Their schedule, state, session, history and next
/// time to wake are as they were; the last says in its prompt that it only tells. What came back to them
/// reads as it does today, no later than what each Loop had heard. Run again, nothing changes.
#[test]
fn a_loop_goes_on_as_it_was_and_the_liaison_does_it() {
    let path = temp_path("loops-liaison");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 167);
    let team = json!({ "team": { "lead": { "employee": "pm" }, "seats": [{ "employee": "pm" }] } });
    let kinds = [
        ("team", json!({ "employee": "pm" }), team, "zh", Value::Null),
        ("agent", json!({ "employee": "friend" }), json!({ "agent": "codex" }), "zh", json!("liaison")),
        ("tells", json!({ "agent": "codex" }), Value::Null, "en", Value::Null),
    ];
    let log = |record: &str, owner: &str, seq: i64, kind: &str, actor: &str, data: Value| {
        conn.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner) VALUES (?1, ?2, ?3, ?4, ?5, '', ?6, ?7)",
            params![record, seq, seq * 10, kind, actor, data.to_string(), owner],
        )
        .unwrap();
    };
    for (id, by, to, lang, fixed) in &kinds {
        let solo = format!("s-{id}");
        let mut member = member("旧人");
        if !fixed.is_null() {
            member["fixed"] = fixed.clone();
        }
        let snapshot = json!({ "project": { "id": "w", "name": "w" }, "language": lang, "members": [member] });
        conn.execute(
            "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at) VALUES (?1, 'loop', '', '/w', ?2, 'running', 5)",
            params![solo, snapshot.to_string()],
        )
        .unwrap();
        let def = json!({
            "id": id, "project": "w", "name": "盯 CI", "prompt": "看看 CI\n", "schedule": { "cron": "0 9 * * *" },
            "state": if *id == "tells" { "paused" } else { "active" }, "solo": solo, "by": by, "to": to,
        });
        conn.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('loop', ?1, ?2, 0)",
            params![id, def.to_string()],
        )
        .unwrap();
        log(&solo, "solo", 1, "loop.woke", "janus", json!({ "n": 1, "reason": "timer" }));
        log(
            &solo,
            "solo",
            2,
            "loop.slept",
            "janus",
            json!({ "until": 7_200_000, "reason": "timer", "summary": "没事" }),
        );
        log(&solo, "solo", 3, "loop.scheduled", "janus", json!({ "at": 7_200_000 }));
    }
    // What the first two handed out: a run, which delivered and was told more later, and a chat, stopped.
    let at_work = json!({ "project": { "id": "w" }, "members": [member("小王")] }).to_string();
    conn.execute(
        "INSERT INTO runs (id, goal, title, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key)
         VALUES ('r1', '修好导出', '', '/w', ?1, 'delivered', 6, 'loop', 'team', 'ci:1')",
        [&at_work],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO solos (id, kind, title, workdir, snapshot, status, created_at, origin, loop_id, dispatch_key)
         VALUES ('c1', 'chat', '修 lint', '/w', ?1, 'cancelled', 6, 'loop', 'agent', 'ci:2')",
        [&at_work],
    )
    .unwrap();
    log("r1", "run", 1, "run.delivered", "lead", json!({ "summary": "好了" }));
    log("r1", "run", 9, "user.message", "janus", json!({ "id": "m", "by": "loop", "text": "再补一处" }));
    log("c1", "solo", 2, "run.cancelled", "user", json!({}));
    let end = |of: &str, id: &str, end: &str, text: &str| json!({ of: id, "key": "k", "end": end, "text": text });
    log("s-team", "solo", 4, "loop.dispatch_ended", "janus", end("run", "r1", "delivered", "好了"));
    log("s-agent", "solo", 4, "loop.dispatch_ended", "janus", end("chat", "c1", "stopped", ""));
    let history = |conn: &Connection| -> Vec<(String, i64, i64, String)> {
        conn.prepare(
            "SELECT record_id, seq, ts, type FROM events WHERE type != 'loop.handed_over' ORDER BY record_id, seq",
        )
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
    };
    let data = |conn: &Connection, record: &str, kind: &str| -> Vec<Value> {
        conn.prepare("SELECT data FROM events WHERE record_id = ?1 AND type = ?2 ORDER BY seq")
            .unwrap()
            .query_map([record, kind], |r| r.get::<_, String>(0))
            .unwrap()
            .map(|d| serde_json::from_str(&d.unwrap()).unwrap())
            .collect()
    };
    let before = history(&conn);
    drop(conn);

    let (_, report) = open_db(&path).unwrap();
    assert!(changed(&report).contains(&(168, 5)), "three Loops and two ends: {:?}", changed(&report));
    let conn = Connection::open(&path).unwrap();
    assert_eq!(history(&conn), before);
    assert_eq!(problems(&conn).unwrap(), Vec::<String>::new());
    let prompts =
        [("team", "看看 CI\n"), ("agent", "看看 CI\n"), ("tells", "看看 CI\n\nOnly tell me; do not hand work out.")];
    for (id, prompt) in prompts {
        let def = config(&conn, "loop", id);
        assert!(def.get("by").is_none() && def.get("to").is_none(), "{def}");
        let state = if id == "tells" { "paused" } else { "active" };
        assert_eq!((&def["prompt"], &def["state"], &def["name"]), (&json!(prompt), &json!(state), &json!("盯 CI")));
        let read: LoopDef = serde_json::from_value(def).unwrap();
        assert_eq!((read.schedule.unwrap().cron.as_str(), read.solo), ("0 9 * * *", format!("s-{id}")));
        assert_eq!(data(&conn, &format!("s-{id}"), "loop.scheduled"), [json!({ "at": 7_200_000 })], "the next time");
    }
    let back = |solo: &str| -> HandedBack {
        serde_json::from_value(data(&conn, solo, "loop.dispatch_ended").remove(0)).unwrap()
    };
    let (run, chat) = (serde_json::to_value(back("s-team")).unwrap(), serde_json::to_value(back("s-agent")).unwrap());
    assert_eq!(
        (&run["title"], &run["who"], &run["why"], &run["until"]),
        (&json!("修好导出"), &json!("小王"), &json!("done"), &json!(8))
    );
    assert_eq!((&chat["title"], &chat["why"], &chat["until"]), (&json!("修 lint"), &json!("stopped"), &json!(2)));
    // The one the liaison did already goes on in a new session; the others find someone else in theirs.
    let anew: Vec<usize> =
        kinds.iter().map(|(id, ..)| data(&conn, &format!("s-{id}"), "loop.handed_over").len()).collect();
    assert_eq!(anew, [0, 1, 0]);

    // Run again, on what it made: nothing is left to do.
    let all =
        |conn: &Connection| (history(conn), config(conn, "loop", "tells"), data(conn, "s-team", "loop.dispatch_ended"));
    let once = all(&conn);
    before_files(&conn);
    conn.pragma_update(None, "user_version", 167).unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    assert_eq!(all(&conn), once);
    assert_eq!(data(&conn, "s-agent", "loop.handed_over").len(), 1);
    let _ = std::fs::remove_dir_all(home_of(&path));
}
