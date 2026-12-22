//! Version 140: accepted runs are delivered ones the person has seen, and their acceptances are
//! merges they asked for.

use super::*;
use janus_model::record::events::EventKind;
use janus_model::run::merge::follow_up;
use janus_model::run::status::MergeState;
use serde_json::Value;

/// A database at version 138 with `runs` (id, snapshot, status) and their `events` (run, kind,
/// text, data), upgraded.
fn upgraded(name: &str, runs: &[(&str, Value, &str)], events: &[(&str, &str, &str, Value)]) -> Connection {
    let path = temp_path(name);
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 138);
    for (id, snapshot, status) in runs {
        conn.execute(
            "INSERT INTO runs (id, goal, workdir, snapshot, status, created_at) VALUES (?1, 'g', '/w', ?2, ?3, 0)",
            params![id, snapshot.to_string(), status],
        )
        .unwrap();
    }
    for (i, (run, kind, text, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, text, data, owner)
             VALUES (?1, ?2, 0, ?3, 'user', ?4, ?5, 'run')",
            params![run, i as i64 + 1, kind, text, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    drop(open_db(&path).unwrap());
    Connection::open(&path).unwrap()
}

fn event(conn: &Connection, seq: i64) -> (EventKind, String, Value) {
    let (kind, text, data): (String, String, String) = conn
        .query_row("SELECT type, text, data FROM events WHERE seq = ?1", [seq], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap();
    (EventKind::parse(&kind).unwrap(), text, serde_json::from_str(&data).unwrap())
}

fn status(conn: &Connection, run: &str) -> String {
    conn.query_row("SELECT status FROM runs WHERE id = ?1", [run], |r| r.get(0)).unwrap()
}

/// The acceptance of a held result says where it went and which issues the person let be; what is
/// raised later is not among them. The run is a delivered one whose delivery they have seen.
#[test]
fn an_acceptance_that_merged_is_a_merge_the_person_asked_for() {
    let held = json!({ "headline": "h", "merge": { "state": "held", "note": "没有放进 main：看过后验收就放进去" } });
    let merged = json!({ "repo": "/w", "branch": "main", "commit": "0123456789", "result": "0123456789", "onto": "b" });
    let conn = upgraded(
        "accepted-merged",
        &[("a", json!({}), "accepted"), ("b", json!({}), "delivered")],
        &[
            ("a", "issue.raised", "", json!({ "id": "I1", "what": "漏了单位" })),
            ("a", "issue.raised", "", json!({ "id": "I2", "what": "崩溃" })),
            ("a", "issue.resolved", "", json!({ "id": "I2" })),
            ("a", "run.delivered", "", held.clone()),
            ("a", "run.merge_handed_back", "", json!({ "at": "acceptance", "why": "有冲突" })),
            ("a", "run.accepted", "核对证据后验收通过，结果已合并到 main", merged),
            ("a", "decision.withdrawn", "", json!({ "key": "q1", "reason": "accepted" })),
            ("a", "issue.raised", "", json!({ "id": "I3", "what": "之后的" })),
            ("a", "loop.dispatch_ended", "派出的任务 b（k）accepted", json!({ "run": "b", "status": "accepted" })),
            ("b", "run.delivered", "", json!({ "headline": "没看过" })),
        ],
    );
    assert_eq!((status(&conn, "a").as_str(), status(&conn, "b").as_str()), ("delivered", "delivered"));
    let (kind, text, data) = event(&conn, 6);
    assert!(kind == EventKind::RunMerged && text.contains("结果已合并到 main"), "{kind:?} {text}");
    assert_eq!(
        data,
        json!({ "repo": "/w", "branch": "main", "commit": "0123456789", "result": "0123456789", "onto": "b",
                "acceptedIssues": ["I1"], "note": "结果已合并到 main（提交 01234567）。" })
    );
    // As it is read today: the delivery's result is on the branch and nothing in it waits.
    let mut delivery = held;
    follow_up(&mut delivery, kind, &data);
    assert_eq!(MergeState::of_delivery(&delivery), Some(MergeState::Merged));
    assert_eq!(delivery["merge"]["settled"], true);
    assert_eq!(event(&conn, 5).2, json!({ "why": "有冲突" }));
    assert_eq!(event(&conn, 7).2, json!({ "key": "q1" }));
    let ended = event(&conn, 9);
    assert_eq!((ended.1.as_str(), &ended.2["status"]), ("派出的任务 b（k）delivered", &json!("delivered")));

    let marks: Vec<(String, String, String)> = conn
        .prepare("SELECT key, run, state FROM inbox_marks")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(marks, [("a/delivered-1".into(), "a".into(), "ignored".into())], "b's is still to be seen");
}

/// Accepted twice: a delivery that had merged by itself keeps its own note, and the latest
/// delivery is the one marked as seen. A run in the person's folder merged nothing: they asked.
/// An English run's note is in English.
#[test]
fn an_acceptance_that_merged_nothing_new_says_what_was_let_be() {
    let result = |r: &str| json!({ "repo": "/w", "branch": "main", "commit": r, "result": r });
    let conn = upgraded(
        "accepted-again",
        &[("a", json!({}), "accepted"), ("f", json!({}), "accepted"), ("e", json!({ "language": "en" }), "accepted")],
        &[
            ("a", "run.merged", "", result("c1")),
            ("a", "run.delivered", "", json!({ "merge": { "state": "merged", "note": "n" } })),
            ("a", "run.accepted", "", json!({ "repo": "/w", "branch": "main", "commit": null, "result": "c1" })),
            ("a", "run.delivered", "", json!({ "merge": { "state": "merged", "note": "n2" } })),
            ("a", "run.accepted", "", result("c2")),
            ("f", "run.delivered", "", json!({ "headline": "h" })),
            ("f", "run.accepted", "核对证据后验收通过", json!({})),
            ("e", "run.delivered", "", json!({ "merge": { "state": "conflict", "note": "n" } })),
            ("e", "run.accepted", "", result("c3")),
        ],
    );
    let (kind, _, data) = event(&conn, 3);
    assert_eq!(kind, EventKind::RunMerged);
    assert!(data["note"].is_null() && data["acceptedIssues"] == json!([]) && data["commit"].is_null(), "{data}");
    let (kind, text, data) = event(&conn, 7);
    assert_eq!((kind, text.as_str()), (EventKind::RunMergeAsked, "核对证据后验收通过"));
    assert_eq!(data, json!({ "acceptedIssues": [] }));
    assert_eq!(event(&conn, 9).2["note"], "The result is merged into main (commit c3).");
    let seen: Vec<String> = conn
        .prepare("SELECT key FROM inbox_marks ORDER BY key")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(seen, ["a/delivered-2", "e/delivered-1", "f/delivered-1"]);
}
