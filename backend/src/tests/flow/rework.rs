//! Continuing a session, and starting a new one when it cannot be continued: a subtask that builds
//! on another's, and one whose issues come back to it.

use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn session_continuation_falls_back_cleanly_on_high_context_or_no_load() {
    let h = harness(
        "collab-continue-fallback",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["high-ctx"], "T2": ["fail", "work-fail", "ok"] }),
    );
    let run =
        start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({ "continues": "T1" }))])).await;
    wait_until(&h.app, &run, "T2 failed for good", |e| subtask_event(e, "subtask.failed", "T2")).await;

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
    // submitted, as doing it over there is, not quietly started in a new session.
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
    let (text, err) = tool(&h.app, &run, "lead", "send", json!({ "to": "T1", "text": "再补一节" })).await;
    assert!(err && text.contains("上下文已用了 80%") && text.contains("redo"), "{text}");
    let redo = json!({ "redo": [{ "id": "T1", "session": "continue", "note": "再补一节" }] });
    let (text, err) = tool(&h.app, &run, "lead", "orchestrate", redo).await;
    assert!(err && text.contains("上下文已用了 80%") && text.contains("new"), "{text}");
    assert!(subtask_event(&events(&h.app, &run), "subtask.succeeded", "T1"));
    assert!(
        !events(&h.app, &run)
            .iter()
            .any(|e| e.kind.as_str() == "subtask.reopened" && e.subtask.as_deref() == Some("T1"))
    );

    // Disable `loadSession` and redo it with `session: "continue"`: falls back cleanly to `session/new`.
    std::fs::write(h.dir.join("fake/no-load"), "").unwrap();
    let (_, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T2", "session": "continue", "note": "换个做法" }] }),
    )
    .await;
    assert!(!err);
    wait_until(&h.app, &run, "T2 succeeded when done over", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let t2_a3 = events(&h.app, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T2") && e.attempt == Some(3))
        .and_then(|e| e.data)
        .unwrap();
    assert_eq!(t2_a3["continuation"]["fallback"], "unsupported", "{t2_a3}");

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Issues go back into the session of whoever did the work, unless it is over 75% full: then a new
/// one starts, told the whole subtask as well as what is wrong.
#[tokio::test(flavor = "multi_thread")]
async fn issues_start_a_new_session_when_the_old_one_is_nearly_full() {
    let h = harness(
        "critique-full",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["high-ctx", "ok"], "C1": ["find:T1"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({ "critique": true }))])).await;
    let done =
        |e: &[Event]| e.iter().filter(|e| e.kind == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count();
    wait_until(&h.app, &run, "T1 is done again", |e| done(e) == 2).await;
    let evs = events(&h.app, &run);
    let attempt = |n: i64| {
        let of = |e: &&Event| e.kind == "attempt.started" && e.subtask.as_deref() == Some("T1") && e.attempt == Some(n);
        evs.iter().find(of).and_then(|e| e.data.clone()).unwrap()
    };
    let (first, second) = (attempt(1), attempt(2));
    assert_ne!(first["session"], second["session"]);
    assert_eq!(second["continuation"]["fallback"], "context_over_75pct", "{second}");
    assert_eq!(second["reopen"], json!({ "reason": "issues", "issues": ["I1"] }));
    let raised = evs.iter().find(|e| e.kind == "issue.raised").unwrap().data.clone().unwrap();
    let prompt = second["prompt"].as_str().unwrap();
    assert!(prompt.contains(raised["what"].as_str().unwrap()) && prompt.contains("验收标准："), "{prompt}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
