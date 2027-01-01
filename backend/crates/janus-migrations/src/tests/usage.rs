//! The upgrade of how the tokens a session used are on record (177).

use super::*;

fn read(model: &str, input: i64, output: i64) -> Value {
    json!({ "model": model, "inputTokens": input, "outputTokens": output, "totalTokens": input + output, "thoughtTokens": null })
}

/// Version 177: each reading of an agent's own records, a running total, says what was used since the one
/// before, where it was taken and in which turn. What the same session's prompts said of their tokens goes,
/// their context and cost stay; a session without readings is left as it was.
#[test]
fn running_totals_become_what_was_used() {
    let records = |sid: &str, ended: bool, rows: Value| json!({ "source": "records", "session": sid, "turnEnded": ended, "models": rows });
    let response = json!({ "inputTokens": 4000, "totalTokens": 5000, "models": [read("opus", 1, 1)] });
    // Type, actor, whom for, subtask, attempt, data before and data now (`None`: the same).
    type Row<'a> = (&'a str, &'a str, Option<&'a str>, &'a str, i64, Value, Option<Value>);
    let rows: Vec<Row<'_>> = vec![
        ("attempt.started", "janus", Some("m1"), "T1", 1, json!({ "session": "warm" }), None),
        (
            "session.usage",
            "m1",
            None,
            "T1",
            1,
            records("warm", false, json!([read("opus", 200, 200)])),
            Some(json!({ "session": "warm", "models": [read("opus", 200, 200)] })),
        ),
        // It names no session: it is of the one the attempt is in.
        ("session.usage", "m1", None, "T1", 1, response.clone(), Some(json!({}))),
        (
            "session.usage",
            "m1",
            None,
            "T1",
            1,
            json!({ "totalTokens": 9, "used": 7, "size": 200, "cost": { "amount": 1, "currency": "USD" } }),
            Some(json!({ "used": 7, "size": 200, "cost": { "amount": 1, "currency": "USD" } })),
        ),
        (
            "session.usage",
            "m1",
            None,
            "T1",
            1,
            records("warm", true, json!([read("opus", 300, 250)])),
            Some(json!({ "session": "warm", "models": [read("opus", 100, 50)], "sameTurn": true })),
        ),
        // The next attempt goes on in the session, and the record was written anew in it.
        ("attempt.started", "janus", Some("m1"), "T1", 2, json!({ "session": "warm" }), None),
        (
            "session.usage",
            "m1",
            None,
            "T1",
            2,
            records("warm", false, json!([read("opus", 300, 250), read("haiku", 50, 50)])),
            Some(json!({ "session": "warm", "models": [read("haiku", 50, 50)] })),
        ),
        (
            "session.usage",
            "m1",
            None,
            "T1",
            2,
            records("warm", true, json!([read("opus", 30, 10), read("haiku", 50, 50)])),
            Some(json!({ "session": "warm", "models": [read("opus", 30, 10)], "sameTurn": true })),
        ),
        // A turn that used nothing.
        (
            "session.usage",
            "m1",
            None,
            "T1",
            2,
            records("warm", true, json!([read("opus", 30, 10), read("haiku", 50, 50)])),
            Some(json!({ "session": "warm", "models": [] })),
        ),
        ("attempt.started", "janus", Some("m2"), "T2", 1, json!({ "session": "plain" }), None),
        ("session.usage", "m2", None, "T2", 1, response, None),
    ];
    let path = temp_path("usage-readings");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 176);
    for (seq, (kind, actor, to, subtask, attempt, data, _)) in rows.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (owner, record_id, seq, ts, type, actor, to_member, subtask, attempt, text, data)
               VALUES ('run', 'r-1', ?1, 0, ?2, ?3, ?4, ?5, ?6, '', ?7)",
            params![seq as i64 + 1, kind, actor, to, subtask, attempt, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (seq, (.., data, want)) in rows.iter().enumerate() {
        let now: String =
            conn.query_row("SELECT data FROM events WHERE seq = ?1", [seq as i64 + 1], |r| r.get(0)).unwrap();
        let want = want.as_ref().unwrap_or(data);
        let now: Value = serde_json::from_str(&now).unwrap();
        for (i, row) in want["models"].as_array().into_iter().flatten().enumerate() {
            for (key, value) in row.as_object().unwrap() {
                assert_eq!(&now["models"][i][key], value, "{} {key}", seq + 1);
            }
        }
        let bare = |v: &Value| {
            let mut v = v.clone();
            let n = v["models"].as_array().map(Vec::len);
            v.as_object_mut().unwrap().remove("models");
            (v, n)
        };
        assert_eq!(bare(&now), bare(want), "{}", seq + 1);
    }
}
