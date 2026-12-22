//! Version 137: independent verifications and result checks become what the critiques write.

use super::*;
use janus_model::record::LogOwner;
use janus_model::run::issues::{Issues, Standing};
use serde_json::Value;

type Event = (&'static str, &'static str, Option<&'static str>, Option<i64>, Value);

/// A log in a database at version 136, upgraded: every event left, with its seq.
fn upgraded(name: &str, events: &[Event]) -> (Connection, Vec<janus_model::record::log::Event>) {
    let path = temp_path(name);
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 136);
    for (i, (kind, actor, subtask, attempt, data)) in events.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (record_id, seq, ts, type, actor, subtask, attempt, text, data, owner)
             VALUES ('r', ?1, 0, ?2, ?3, ?4, ?5, '', ?6, 'run')",
            params![i as i64 + 1, kind, actor, subtask, attempt, data.to_string()],
        )
        .unwrap();
    }
    drop(conn);
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    let after = conn
        .prepare("SELECT seq, type, actor, subtask, attempt, text, data FROM events ORDER BY seq")
        .unwrap()
        .query_map([], |r| {
            Ok(janus_model::record::log::Event {
                record_id: "r".into(),
                owner: LogOwner::Run,
                seq: r.get(0)?,
                ts: 0,
                kind: r.get(1)?,
                actor: r.get(2)?,
                to: None,
                subtask: r.get(3)?,
                attempt: r.get(4)?,
                text: r.get(5)?,
                data: r.get::<_, Option<String>>(6)?.and_then(|d| serde_json::from_str(&d).ok()),
            })
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    (conn, after)
}

/// What a verification that hands `verdict` in at attempt `n` left in the log.
fn verified(n: i64, verdict: &str, summary: &str, checks: Value) -> Vec<Event> {
    let result = json!({ "summary": summary, "checks": checks, "verdict": verdict });
    let v = Some("V1");
    vec![
        ("result.submitted", "m2", v, Some(n), result.clone()),
        ("verification.started", "janus", v, Some(n), json!({ "attemptId": "a" })),
        ("verification.passed", "janus", v, Some(n), json!({ "attemptId": "a" })),
        ("subtask.succeeded", "janus", v, Some(n), result),
    ]
}

/// A rejected verification raised an issue about the subtask it verified; the one that approved
/// the reworked result resolved it. What each judged stays in its summary, the events keep their
/// places, and the table nobody read is gone.
#[test]
fn a_verdict_becomes_the_state_of_an_issue() {
    let defs = json!({ "subtasks": [
        { "id": "T1", "member": "m1" },
        { "id": "V1", "member": "m2", "verifies": "T1", "deps": ["T1"] },
    ], "total": 2, "plannedSeq": 0 });
    let unmet = json!([{ "criterion": "能登录", "passed": false, "evidence": "点了没反应" }]);
    let row = |passed: bool| {
        json!({ "acceptance": [{ "subtask": "T1", "unverified": false, "verifications": [{ "subtask": "V1", "passed": passed }] }],
                "risks": [{ "subtask": "T1", "text": "T1：独立验证 V1 判定为「需要修改」，结论没有得到确认" }] })
    };
    let mut events: Vec<Event> = vec![("orchestration.accepted", "lead", None, None, defs)];
    events.extend(verified(1, "rejected", "登录不了", unmet));
    events.push(("subtask.blocked", "janus", Some("T2"), None, json!({ "dependency": "V1", "verdict": "rejected" })));
    events.push(("run.delivered", "janus", None, None, row(false)));
    events.push((
        "subtask.reopened",
        "lead",
        Some("T1"),
        None,
        json!({ "reason": "lead.retry", "session": "continue", "from": "V1", "note": "先看表单" }),
    ));
    events.push((
        "subtask.reopened",
        "janus",
        Some("V1"),
        None,
        json!({ "reason": "target.reworked", "target": "T1" }),
    ));
    events.push((
        "attempt.started",
        "m1",
        Some("T1"),
        Some(2),
        json!({ "reopen": { "reason": "lead.retry", "session": "continue", "from": "V1" } }),
    ));
    events.push((
        "attempt.started",
        "m2",
        Some("V1"),
        Some(2),
        json!({ "reopen": { "reason": "target.reworked", "target": "T1" } }),
    ));
    events.extend(verified(2, "approved", "能登录了", json!([])));
    events.push(("run.delivered", "janus", None, None, row(true)));
    let (conn, after) = upgraded("verdicts", &events);
    let data = |seq: i64| after.iter().find(|e| e.seq == seq).and_then(|e| e.data.clone()).unwrap();

    assert_eq!(
        data(1),
        json!({ "subtasks": [
            { "id": "T1", "member": "m1" },
            { "id": "V1", "member": "m2", "deps": ["T1"], "critique": { "round": 1, "target": "T1" } },
        ], "total": 2 })
    );
    let raised = after.iter().find(|e| e.seq == 4).unwrap();
    assert_eq!((raised.kind.as_str(), raised.actor.as_str(), raised.subtask.as_deref()), ("issue.raised", "m2", None));
    assert_eq!(
        data(4),
        json!({ "id": "I1", "what": "登录不了", "basis": "能登录：点了没反应", "subtask": "T1", "critique": "V1" })
    );
    assert_eq!(data(5)["summary"], "判定：需要修改。登录不了");
    assert!(data(2).get("verdict").is_none() && data(5).get("verdict").is_none());
    assert_eq!(data(6), json!({ "dependency": "V1" }));
    let delivered = data(7);
    assert_eq!(delivered["acceptance"], json!([{ "subtask": "T1" }]));
    assert_eq!((&delivered["issues"][0]["id"], &delivered["issues"][0]["by"]), (&json!("I1"), &json!("m2")));
    assert_eq!(delivered["risks"], row(false)["risks"], "what it said stays as it said it");
    assert_eq!(data(8), json!({ "reason": "lead.retry", "session": "continue", "note": "按 V1 的意见做。先看表单" }));
    assert_eq!(data(9), json!({ "reason": "upstream.retry", "upstream": "T1" }));
    assert_eq!(data(10), json!({ "reopen": { "reason": "lead.retry", "session": "continue" } }));
    assert_eq!(data(11), json!({ "reopen": { "reason": "upstream.retry", "upstream": "T1" } }));
    assert_eq!(data(15)["summary"], "判定：通过。能登录了");
    assert_eq!(data(16)["issues"], json!([]), "it was confirmed by then");
    assert!(!after.iter().any(|e| e.kind.as_str().starts_with("verification.")), "{after:?}");

    let issues = Issues::of(&after);
    assert_eq!(issues.all().len(), 1);
    assert_eq!((issues.all()[0].standing(), issues.all()[0].resolved.as_deref()), (Standing::Resolved, Some("V1")));
    let table: i64 =
        conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'verifications'", [], |r| r.get(0)).unwrap();
    assert_eq!(table, 0);
}

/// One that rejects the work again found something else, or the same again: what it said before is
/// over, and what it says now is open. With no unmet criterion and no evidence, its result is what
/// the issue rests on.
#[test]
fn a_verdict_against_the_work_again_replaces_the_one_before() {
    let defs =
        json!({ "subtasks": [{ "id": "T1", "member": "m1" }, { "id": "V1", "member": "m2", "verifies": "T1" }] });
    let mut events: Vec<Event> = vec![("orchestration.accepted", "lead", None, None, defs)];
    events.extend(verified(1, "rejected", "登录不了", json!([])));
    events.extend(verified(2, "inconclusive", "", json!([])));
    let (_, after) = upgraded("verdicts-again", &events);
    let issues = Issues::of(&after);
    let all: Vec<_> = issues.all().iter().map(|i| (i.id.as_str(), i.what.as_str(), i.standing())).collect();
    assert_eq!(all, [("I1", "登录不了", Standing::Resolved), ("I2", "V1 没有确认 T1 的结果", Standing::Open)]);
    assert_eq!(issues.all()[1].basis, "见 V1 的结果");
    let last = after.last().unwrap().data.clone().unwrap();
    assert_eq!(last["summary"], "判定：证据不足");
}

/// A result check is no event of its own: what failed it is with the attempt it failed. A subtask
/// that is no verification raised nothing, and a log from today is left as it is.
#[test]
fn a_failed_result_check_is_said_where_the_attempt_failed() {
    let t1 = Some("T1");
    let failures = json!(["「能登录」没有证据"]);
    let checked = [
        ("orchestration.accepted", "lead", None, None, json!({ "subtasks": [{ "id": "T1", "member": "m1" }] })),
        ("verification.started", "janus", t1, Some(1), json!({ "attemptId": "a" })),
        ("verification.failed", "janus", t1, Some(1), json!({ "attemptId": "a", "failures": failures })),
        ("attempt.failed", "janus", t1, Some(1), json!({ "error": "没有通过验收核对", "class": "acceptance" })),
        ("verification.started", "janus", t1, Some(2), json!({ "attemptId": "b" })),
        ("verification.passed", "janus", t1, Some(2), json!({ "attemptId": "b" })),
        ("subtask.succeeded", "janus", t1, Some(2), json!({ "summary": "好了" })),
    ];
    let (_, after) = upgraded("result-checks", &checked);
    let left: Vec<_> = after.iter().map(|e| (e.seq, e.kind.as_str())).collect();
    assert_eq!(left, [(1, "orchestration.accepted"), (4, "attempt.failed"), (7, "subtask.succeeded")]);
    assert_eq!(
        after[1].data.as_ref().unwrap(),
        &json!({ "error": "没有通过验收核对", "class": "acceptance", "failures": failures })
    );
    assert!(Issues::of(&after).all().is_empty());

    let today = [
        (
            "critique.opened",
            "janus",
            None,
            None,
            json!({ "subtasks": [{ "id": "C1", "critique": { "round": 1 } }], "outcome": "f" }),
        ),
        ("issue.raised", "m2", None, None, json!({ "id": "I1", "what": "错", "basis": "看", "critique": "C1" })),
        (
            "run.delivered",
            "janus",
            None,
            None,
            json!({ "acceptance": [{ "subtask": "T1" }], "issues": [{ "id": "I1" }] }),
        ),
    ];
    let (_, after) = upgraded("today", &today);
    let same: Vec<_> = after.iter().map(|e| e.data.clone().unwrap()).collect();
    assert_eq!(same, today.map(|e| e.4));
}
