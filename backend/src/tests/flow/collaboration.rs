//! End-to-end tests for the multi-agent collaboration improvements (`C-01`..`C-13`): event-driven
//! `wait` + live subtask pulse, structured `handoff`, multi-step loop detection, Lead edit
//! conflict/stale tracking, employee `clones` + concurrency cap, observational token budget, collaborator
//! split proposals, and abnormal-session usage capture. Verification and rework (verdicts,
//! targeted context, warm session continuation) are in `rework.rs`.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_library::employee::Employee;

/// Editing one file again and again, or editing and testing in turn, with a different diff or
/// output each time is work going on, not a loop.
#[tokio::test(flavor = "multi_thread")]
async fn steady_edits_of_one_file_are_not_reported_as_a_loop() {
    let h = harness("collab-steady-edits", &[("lead", false), ("m1", true)], json!({ "T1": ["progress"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.app, &run);
    assert!(evs.iter().filter(|e| e.kind.as_str() == "tool.call" && e.subtask.as_deref() == Some("T1")).count() >= 15);
    assert!(!evs.iter().any(|e| e.kind.as_str() == "subtask.stalled"), "no stall for steady work");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn alternating_tool_loops_and_lead_edit_conflicts_reach_the_board() {
    let h = harness(
        "collab-loop-lead-edits",
        &[("lead", true), ("m1", true), ("m2", true)],
        json!({ "T1": ["handoff"], "T2": ["loop2"], "T3": ["ask", "ok"], "T4": ["ok"], "T5": ["ok"] }),
    );
    let run = start(
        &h,
        json!([subtask("T1", "m1", json!({ "owns": ["api.rs"] })), subtask("T2", "m2", json!({ "owns": ["a.rs"] }))]),
    )
    .await;
    wait_until(&h.app, &run, "T1 and T2 finished", |e| {
        subtask_event(e, "subtask.succeeded", "T1") && subtask_event(e, "subtask.succeeded", "T2")
    })
    .await;

    // C-05: `T2` ran `Edit a.rs` / `cargo test` 4 times in alternation -> `period: 2` loop stall.
    let stalled = events(&h.app, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "subtask.stalled" && e.subtask.as_deref() == Some("T2"))
        .and_then(|e| e.data)
        .unwrap();
    assert_eq!((stalled["reason"].as_str(), stalled["period"].as_u64()), (Some("loop"), Some(2)), "{stalled}");

    // C-06: Start `T3` owning `owned.rs` (waiting on `ask`), then have the Lead edit `owned.rs`
    // (active subtask's file -> `byLead` conflict), `api.rs` (finished `T1`'s file -> `负责人 改` stale
    // note) and `later.rs` (owned by `T5`, which has not started: settling it first is no conflict).
    let (_, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [
            subtask("T3", "m1", json!({ "owns": ["owned.rs"] })),
            subtask("T5", "m2", json!({ "owns": ["later.rs"], "deps": ["T3"] }))] }),
    )
    .await;
    assert!(!err);
    wait_until(&h.app, &run, "T3 asks", |e| subtask_event(e, "question.asked", "T3")).await;

    let r = h.app.runs.run(&run).unwrap();
    let seq = h.app.sessions.emit(
        &r,
        ev(EventKind::ToolCall, Actor::Lead, "Edit owned.rs & api.rs")
            .data(json!({ "tool": "edit", "status": "completed", "paths": ["owned.rs", "api.rs", "later.rs"] })),
    );
    h.app.runs.record_lead_edits(&r, &["owned.rs".into(), "api.rs".into(), "later.rs".into()], seq);
    assert!(
        !events(&h.app, &run)
            .iter()
            .any(|e| e.kind.as_str() == "subtask.conflict" && e.subtask.as_deref() == Some("T5")),
        "a subtask that has not started is not in conflict with the lead's edit"
    );

    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("连续 4 轮重复同一组调用"), "{board}");
    assert!(board.contains("[冲突] T3") && board.contains("你改了它负责或正在改的"), "{board}");

    let (detail, _) = tool(&h.app, &run, "lead", "board", json!({ "subtask": "T3" })).await;
    assert!(detail.contains("负责人改了这个子任务的文件：owned.rs"), "{detail}");

    let (_, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T3", "text": "alpha" })).await;
    assert!(!err);
    wait_until(&h.app, &run, "T3 and T5 done", |e| {
        subtask_event(e, "subtask.succeeded", "T3") && subtask_event(e, "subtask.succeeded", "T5")
    })
    .await;

    let (_, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("T4", "m2", json!({ "deps": ["T1"] }))] }),
    )
    .await;
    assert!(!err);
    wait_until(&h.app, &run, "T4 done", |e| subtask_event(e, "subtask.succeeded", "T4")).await;
    let t4_prompt = events(&h.app, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T4"))
        .and_then(|e| e.data?["prompt"].as_str().map(str::to_owned))
        .unwrap();
    assert!(t4_prompt.contains("api.rs（负责人 改）"), "{t4_prompt}");

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn token_reference_keeps_usage_visible_and_downstream_work_running() {
    let h =
        harness("collab-token-budget", &[("lead", false), ("m1", true)], json!({ "T1": ["handoff"], "T2": ["ok"] }));
    let run = h
        .app
        .runs
        .enqueue(NewGoal {
            goal: "受控预算".into(),
            project: "ws".into(),
            token_reference: Some(1_000),
            ..Default::default()
        })
        .await
        .unwrap();
    for _ in 0..100 {
        if h.app.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let (_, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [
            subtask("T1", "m1", json!({ "owns": ["api.rs"] })),
            subtask("T2", "m1", json!({ "deps": ["T1"] }))
        ] }),
    )
    .await;
    assert!(!err);

    wait_until(&h.app, &run, "T2 finishes past the token reference", |e| subtask_event(e, "subtask.succeeded", "T2"))
        .await;
    let live = h.app.runs.run(&run).unwrap();
    assert!(h.app.runs.usage(&live).run.tokens.total.unwrap() >= 1_200);
    assert_eq!(
        serde_json::to_value(h.app.k.db.record(&run).unwrap().unwrap()).unwrap()["snapshot"]["tokenReference"],
        1_000
    );
    // The page says the reference in the reader's words; a run without one says nothing.
    let note =
        |lang| h.app.pages.record_view(&run, None, lang, janus_view::Layout::default()).unwrap().unwrap().token_note;
    assert_eq!(note(janus_base::lang::Lang::Zh).as_deref(), Some("Token 用量参考值：1,000"));
    assert_eq!(note(janus_base::lang::Lang::En).as_deref(), Some("Token usage reference: 1,000"));
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Tokens come from the agent's own records in its isolated config directory: a turn that crashes
/// still counts what it used, and a turn that also reports usage in its prompt response is not
/// counted twice.
#[tokio::test(flavor = "multi_thread")]
async fn tokens_come_from_the_agents_records_even_when_the_turn_crashes() {
    let h = harness(
        "collab-records",
        &[("lead", false), ("m1", true)],
        json!({ "T_CRASH": ["records-crash", "work-fail"], "T_OK": ["records"] }),
    );
    let run = start(&h, json!([subtask("T_CRASH", "m1", json!({})), subtask("T_OK", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T_CRASH failed, T_OK done", |e| {
        subtask_event(e, "subtask.failed", "T_CRASH") && subtask_event(e, "subtask.succeeded", "T_OK")
    })
    .await;
    let readings: Vec<Event> = events(&h.app, &run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "session.usage" && e.data.as_ref().is_some_and(|d| d["source"] == "records"))
        .collect();
    assert!(
        readings.iter().all(|e| e.data.as_ref().unwrap()["turnEnded"] == true),
        "turns this short end before the first poll: {readings:?}"
    );
    let ledger = h.app.runs.usage(&h.app.runs.run(&run).unwrap());
    // 300 + 80 + 100 for the main response's last line, 80 for the subagent's.
    assert_eq!(ledger.subtask("T_CRASH").unwrap().tokens.total, Some(560), "the crashed turn is counted");
    assert_eq!(ledger.subtask("T_OK").unwrap().tokens.total, Some(560), "the prompt response's 1500 is not added");
    let usage = ledger.subtask_usage("T_OK", &Default::default(), janus_base::lang::Lang::Zh);
    let models: Vec<(&str, Option<i64>, usize)> =
        usage[0].models.iter().map(|m| (m.model.as_str(), m.tokens.total, m.turns)).collect();
    assert_eq!(models, vec![("claude-main", Some(480), 1), ("claude-sub", Some(80), 1)]);
    assert_eq!(usage[0].turns, 1);

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The run's tracks, from a real run's events: who worked on what, and what cut it.
#[tokio::test(flavor = "multi_thread")]
async fn the_timeline_shows_who_worked_and_who_waited() {
    let h = harness(
        "collab-timeline",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["ask", "ok"], "T2": ["ok"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.app, &run, "T1 asks and T2 is done", |e| {
        subtask_event(e, "question.asked", "T1") && subtask_event(e, "subtask.succeeded", "T2")
    })
    .await;
    // The picture is the digital employee's as it is now, not a copy in the run.
    let mut m1 = h.app.k.db.get::<Employee>("m1").unwrap().unwrap();
    m1.avatar = "abc123".into();
    h.app.k.db.put(&m1, now_ms()).unwrap();
    let read = |until: Option<i64>| {
        let view = h.app.pages.record_view(&run, until, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
        json!(view.timeline)
    };
    let states = |t: &Value, member: &str| -> Vec<String> {
        let track = t["tracks"].as_array().unwrap().iter().find(|x| x["member"] == member).unwrap();
        let segments = track["segments"].as_array().unwrap().iter();
        segments
            .map(|s| {
                format!(
                    "{} {} {}",
                    s["title"].as_str().unwrap(),
                    s["state"].as_str().unwrap(),
                    s["pill"]["text"].as_str().unwrap()
                )
            })
            .collect()
    };
    let asked = read(None);
    assert_eq!(asked["tracks"][0]["member"], "lead", "{asked}");
    let m1 = asked["tracks"].as_array().unwrap().iter().find(|t| t["member"] == "m1").unwrap();
    assert_eq!((m1["person"]["avatar"].as_str(), m1["person"]["employee"].as_str()), (Some("abc123"), Some("m1")));
    assert!(m1["kind"].as_str().is_some_and(|k| !k.is_empty()), "{m1}");
    assert_eq!(states(&asked, "m1"), ["T1 done 做完", "T1 waiting 等负责人回答"], "{asked}");
    assert_eq!(states(&asked, "m2"), ["T2 done 做完"], "{asked}");
    assert_eq!(states(&asked, "lead").last().unwrap(), "规划 working 干活中", "{asked}");
    let at = events(&h.app, &run).last().unwrap().seq;

    let (_, err) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!err);
    let (_, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T1", "text": "alpha" })).await;
    assert!(!err);
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let done = read(None);
    assert_eq!(states(&done, "m1"), ["T1 done 做完", "T1 waiting 等负责人回答", "T1 done 做完"], "{done}");
    let lead = states(&done, "lead");
    assert_eq!((lead[0].as_str(), lead.last().unwrap().as_str()), ("规划 done 做完", "收尾 done 做完"), "{done}");
    assert_eq!(done["now"], Value::Null, "{done}");
    assert!(done["line"].as_str().unwrap().starts_with("3 个人一共做了"), "{done}");
    // Played back to where T1 asked, it is what it was then.
    let back = read(Some(at));
    for member in ["lead", "m1", "m2"] {
        assert_eq!(states(&back, member), states(&asked, member), "{member}: {back}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}
