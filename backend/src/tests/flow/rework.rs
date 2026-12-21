//! Rework and verification: a verifier's targeted evidence and verdict, a fix in the original
//! session and the recheck, continuing a session (and falling back when it cannot be), the plan
//! boundary on recovery, a rework across a restart and what it names downstream.

use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn session_continuation_falls_back_cleanly_on_high_context_or_no_load() {
    let h = harness(
        "collab-continue-fallback",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["high-ctx"], "T2": ["unmet", "unmet", "ok"] }),
    );
    let run = start(
        &h,
        json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "continues": "T1", "max_attempts": 1 }))]),
    )
    .await;
    wait_until(&h.app, &run, "T2 failed verification", |e| subtask_event(e, "subtask.failed", "T2")).await;

    let evs = events(&h.app, &run);
    let t1_sid = evs
        .iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
        .and_then(|e| e.data.as_ref()?["session"].as_str().map(str::to_owned))
        .unwrap();
    let t2_a1 = evs
        .iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T2") && e.attempt == Some(1))
        .and_then(|e| e.data.clone())
        .unwrap();
    assert_ne!(t2_a1["session"].as_str(), Some(t1_sid.as_str()), "80% context skips session/load");
    assert_eq!(t2_a1["continuation"]["fallback"], "context_over_75pct", "{t2_a1}");
    // The lead learns T2 started without T1's context.
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("没能回到 T1 原来的会话（上下文已经超过 75%）"), "{board}");

    // A new subtask continuing T1's session, now known to be 80% full: refused when it is
    // submitted, as retry refuses it, not quietly started in a new session.
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("T3", "m1", json!({ "continues": "T1" }))] }),
    )
    .await;
    assert!(err && text.contains("T1 的会话上下文已用了 80%") && text.contains("去掉 continues"), "{text}");
    assert!(!subtask_event(&events(&h.app, &run), "subtask.assigned", "T3"));

    // Back into T1's own session, 80% full: refused on the spot, so the lead writes what a new
    // session needs to know instead of believing the old context is there.
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "continue" })).await;
    assert!(err && text.contains("上下文已用了 80%") && text.contains("session=\"new\""), "{text}");
    assert!(subtask_event(&events(&h.app, &run), "subtask.succeeded", "T1"));
    assert!(
        !events(&h.app, &run)
            .iter()
            .any(|e| e.kind.as_str() == "subtask.reopened" && e.subtask.as_deref() == Some("T1"))
    );

    // Disable `loadSession` and ask `retry` for `session: "continue"`: falls back cleanly to `session/new`.
    std::fs::write(h.dir.join("fake/no-load"), "").unwrap();
    let (_, err) = tool(
        &h.app,
        &run,
        "lead",
        "retry",
        json!({ "subtask": "T2", "description": "换个做法", "session": "continue" }),
    )
    .await;
    assert!(!err);
    wait_until(&h.app, &run, "T2 succeeded on retry", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let t2_a2 = events(&h.app, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T2") && e.attempt == Some(2))
        .and_then(|e| e.data)
        .unwrap();
    assert_eq!(t2_a2["continuation"]["fallback"], "unsupported", "{t2_a2}");

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
