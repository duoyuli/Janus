//! End-to-end tests for the multi-agent collaboration improvements (`C-01`..`C-13`): event-driven
//! `wait` + live subtask pulse, structured `handoff`, multi-step loop detection, Lead edit
//! conflict/stale tracking, employee `clones` + concurrency cap, observational token budget, collaborator
//! split proposals, and abnormal-session usage capture. Verification and rework (verdicts,
//! targeted context, warm session continuation) are in `rework.rs`.

use super::*;
use janus_kernel::records::RecordsDb;

#[tokio::test(flavor = "multi_thread")]
async fn wait_wakes_immediately_on_board_event_and_reports_live_pulse_on_timeout() {
    let h = harness("collab-wait", &[("lead", false), ("m1", true)], json!({ "T1": ["busy-tool"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running tool", |e| {
        e.iter().any(|e| e.kind.as_str() == "tool.started" && e.subtask.as_deref() == Some("T1"))
    })
    .await;
    // A start alone does not end the wait: it comes back at the timeout, with the live pulse.
    let (first, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(first.contains("[开始] T1") && first.contains("子任务实时进展"), "{first}");

    // Short timeout while `busy-tool` is still in progress returns live pulse instead of blind silence.
    let (pulse, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(
        pulse.contains("子任务实时进展") && pulse.contains("T1") && pulse.contains("cargo test --workspace"),
        "{pulse}"
    );

    // A 120s wait wakes via `Notify` as soon as `T1` finishes (~1.5s), not after 120s.
    let began = tokio::time::Instant::now();
    let (woke, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(woke.contains("[完成] T1"), "{woke}");

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A wait held long while a collaborator works ends as soon as the person writes to the lead,
/// or takes its session over: the agent reads a steered message, or gives its turn to the person,
/// only once the call returns.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_wait_ends_when_the_person_writes_to_the_lead() {
    let h = harness("collab-wait-person", &[("lead", false), ("m1", true)], json!({ "T1": ["slow", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    holding_lead(&h, &run);
    let (app, id) = (h.app.clone(), run.clone());
    let began = tokio::time::Instant::now();
    let waiting = tokio::spawn(async move { tool(&app, &id, "lead", "wait", json!({ "timeout_sec": 120 })).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "顺便把 README 也改了" }));
    let (woke, _) = waiting.await.unwrap();
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(woke.contains("有发给你的消息"), "{woke}");
    assert!(!woke.contains("子任务实时进展"), "{woke}");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A message steered into the lead's turn after its last call ended, just before it calls
/// `wait`, reaches the agent only once that call returns: the wait ends at once for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_steered_in_before_the_wait_ends_it() {
    let h = harness("collab-wait-steered", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    holding_lead(&h, &run);
    // The lead's last call ended here.
    let ended = events(&h.app, &run).last().unwrap().seq;
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().lead.called_at = ended;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "顺便把 README 也改了" }));
    wait_until(&h.app, &run, "steered in", |evs| {
        evs.iter().any(|e| e.kind == "message.routed" && e.data.as_ref().is_some_and(|d| d["delivery"] == "steer"))
    })
    .await;
    let began = tokio::time::Instant::now();
    let (woke, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(began.elapsed() < Duration::from_secs(5), "took {:?}", began.elapsed());
    assert!(woke.contains("有发给你的消息"), "{woke}");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person stopping the lead's turn ends the `wait` it was in without taking the board's
/// entries: nobody would read them, so the next `wait` brings them.
#[tokio::test(flavor = "multi_thread")]
async fn interrupting_the_lead_voids_its_wait() {
    let h = harness("collab-wait-interrupt", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    holding_lead(&h, &run);
    let (app, id) = (h.app.clone(), run.clone());
    let began = tokio::time::Instant::now();
    let waiting = tokio::spawn(async move { tool(&app, &id, "lead", "wait", json!({ "timeout_sec": 120 })).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
    let (void, err) = waiting.await.unwrap();
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(err && void.contains("打断"), "{void}");
    let (later, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(later.contains("[开始] T1"), "the entries stayed unread: {later}");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Entries that only inform ride along with the next one the lead has to see: a start does not
/// cost the lead a turn of its own, a finished subtask or a question still ends the wait at once.
#[tokio::test(flavor = "multi_thread")]
async fn wait_holds_informational_entries_until_something_needs_the_lead() {
    let h = harness(
        "collab-wait-hold",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["busy-tool"], "T2": ["ask", "ok"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    holding_lead(&h, &run);

    let began = tokio::time::Instant::now();
    let (done, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(done.contains("[开始] T1") && done.contains("[完成] T1"), "the start comes with the finish: {done}");
    assert!(!done.contains("子任务实时进展"), "{done}");

    holding_lead(&h, &run);
    let began = tokio::time::Instant::now();
    let (asked, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(asked.contains("[提问] T2"), "{asked}");
    let (text, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T2", "text": "alpha" })).await;
    assert!(!err, "{text}");

    wait_until(&h.app, &run, "T2 finished", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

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
async fn employee_clones_and_concurrency_cap_schedule_parallel_work_safely() {
    // Cap concurrent attempts at 2 while 3 subtasks (`dev-1`, `dev-2`, `qa`) are ready at once.
    let h = harness_with(
        "collab-clones-cap",
        &[("lead", false), ("dev", true), ("qa", true)],
        json!({ "T1": ["busy-tool"], "T2": ["busy-tool"], "T3": ["ok"] }),
        |c| c.runs.max_concurrent_attempts = 2,
    );
    let ws = h
        .app
        .library
        .save_team(&janus_base::testkit::input(json!({
            "id": "ws",
            "name": "ws",
            "path": h.repo.canonicalize().unwrap(),
            "lead": "lead",
            "members": [
                { "employee": "lead" },
                { "employee": "dev", "clones": 2 },
                { "employee": "qa", "clones": 1 }
            ]
        })))
        .unwrap();
    assert_eq!(ws.members[1].clones, Some(2));

    let run = start(
        &h,
        json!([
            subtask("T1", "dev-1", json!({ "owns": ["m1.rs"] })),
            subtask("T2", "dev-2", json!({ "owns": ["m2.rs"] })),
            subtask("T3", "qa", json!({ "owns": ["m3.rs"] }))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "two slots running", |e| {
        subtask_event(e, "tool.started", "T1") && subtask_event(e, "tool.started", "T2")
    })
    .await;
    wait_until(&h.app, &run, "all three finish", |e| {
        subtask_event(e, "subtask.succeeded", "T1")
            && subtask_event(e, "subtask.succeeded", "T2")
            && subtask_event(e, "subtask.succeeded", "T3")
    })
    .await;
    // While `T1` and `T2` occupy both concurrency slots, `T3` stays `Pending`: it starts only after
    // one of them handed in its result. Read from the log, not from a moment of it, so a slow
    // machine where `T1` is done before `T2` starts cannot fail it.
    let evs = events(&h.app, &run);
    let seq = |kind: &str, subtask: &str| {
        evs.iter().find(|e| e.kind == kind && e.subtask.as_deref() == Some(subtask)).map(|e| e.seq).unwrap()
    };
    let freed = seq("result.submitted", "T1").min(seq("result.submitted", "T2"));
    assert!(seq("attempt.started", "T3") > freed, "T3 must wait for a concurrency slot to free up");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;

    let stats = h.app.library.employee_stats().unwrap();
    assert_eq!(stats["employees"]["dev"]["subtasks"], 2, "{stats}");
    assert_eq!(stats["employees"]["dev"]["succeeded"], 2, "{stats}");
    assert_eq!(stats["employees"]["qa"]["subtasks"], 1, "{stats}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// With the concurrency cap reached, a ready independent verification takes the next free slot
/// ahead of a subtask put on the board before it (issue #35): `V1` is written after `T2`, yet starts
/// first once `T1` is done.
#[tokio::test(flavor = "multi_thread")]
async fn a_ready_verification_starts_before_ordinary_subtasks_in_the_queue() {
    let h = harness_with(
        "verification-first",
        &[("lead", false), ("m1", true), ("m2", true), ("m3", true)],
        json!({ "T1": ["edit:a.rs"], "T2": ["ok"], "V1": ["approve"] }),
        |c| c.runs.max_concurrent_attempts = 1,
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({})),
            subtask("T2", "m3", json!({})),
            subtask("V1", "m2", json!({ "verifies": "T1" }))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "all done", |e| {
        ["T1", "T2", "V1"].iter().all(|t| subtask_event(e, "subtask.succeeded", t))
    })
    .await;
    let evs = events(&h.app, &run);
    let seq = |kind: &str, subtask: &str| {
        evs.iter().find(|e| e.kind == kind && e.subtask.as_deref() == Some(subtask)).map(|e| e.seq).unwrap()
    };
    assert!(seq("attempt.started", "T1") < seq("attempt.started", "V1"));
    assert!(
        seq("attempt.started", "V1") < seq("attempt.started", "T2"),
        "the ready verification goes ahead of T2, though T2 is first on the board"
    );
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
        .create_run(NewRun {
            goal: "受控预算".into(),
            team: "ws".into(),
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
    let note = |lang| h.app.record_view(&run, None, lang, janus_view::Layout::default()).unwrap().unwrap().token_note;
    assert_eq!(note(janus_base::lang::Lang::Zh).as_deref(), Some("Token 用量参考值：1,000"));
    assert_eq!(note(janus_base::lang::Lang::En).as_deref(), Some("Token usage reference: 1,000"));
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn collaborator_split_request_wakes_lead_and_refuses_verifiers() {
    let h = harness(
        "collab-split",
        &[("lead", false), ("m1", true), ("m2", false)],
        json!({ "T1": ["ask", "ok"], "V1": ["ask", "approve"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({ "owns": ["src"] })),
            subtask("V1", "m2", json!({ "verifies": "T1", "accept": ["核验通过"] }))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "T1 asks", |e| subtask_event(e, "question.asked", "T1")).await;

    let (t1_token, _) = client_mcp_cred(&h, "T1").await;
    // Negative path check on a split proposal (`ask` with `split`).
    let (bad_path, is_err) = call_with_cred(
        &h.app,
        &run,
        &t1_token,
        &SessionKey::Subtask("T1".into()),
        "ask",
        json!({ "text": "要拆吗", "split": { "reason": "太大", "subtasks": [{ "title": "越界", "owns": ["../outside"] }] } }),
    )
    .await
    .unwrap();
    assert!(is_err && bad_path.contains("不在工作目录内"), "{bad_path}");

    // Valid split proposal from `T1` emits `subtask.split_requested` and appears in `janus.wait`.
    let (ok_split, is_err) = call_with_cred(
        &h.app,
        &run,
        &t1_token,
        &SessionKey::Subtask("T1".into()),
        "ask",
        json!({ "text": "按这样拆可以吗", "split": {
            "reason": "涉及解析器与代码生成两个独立子系统",
            "completed": "已完成 AST 定义",
            "subtasks": [
                { "title": "实现解析器", "owns": ["src/parser.rs"], "accept": ["单测通过"] },
                { "title": "实现代码生成", "owns": ["src/codegen.rs"], "accept": ["单测通过"] }
            ]
        } }),
    )
    .await
    .unwrap();
    assert!(!is_err, "{ok_split}");

    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[请求拆分] T1") && board.contains("实现解析器"), "{board}");

    let (_, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T1", "text": "先完成基础部分" })).await;
    assert!(!err);
    wait_until(&h.app, &run, "V1 asks", |e| subtask_event(e, "question.asked", "V1")).await;

    // Rule 1 negative check: verifier `V1` proposing a split with its own credential is refused.
    let (v1_token, _) = client_mcp_cred(&h, "V1").await;
    let (refused, is_err) = call_with_cred(
        &h.app,
        &run,
        &v1_token,
        &SessionKey::Subtask("V1".into()),
        "ask",
        json!({ "text": "要拆吗", "split": { "reason": "想拆", "subtasks": [{ "title": "子项" }] } }),
    )
    .await
    .unwrap();
    assert!(is_err && refused.contains("验证子任务"), "{refused}");

    let (_, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "V1", "text": "继续核验" })).await;
    assert!(!err);
    wait_until(&h.app, &run, "V1 done", |e| subtask_event(e, "subtask.succeeded", "V1")).await;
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

/// Before the lead hands out a subtask it may do the work itself; once one is on the board it only
/// manages. Janus does not stop an edit (the agent's own permission mode decides) but reports each
/// file the lead edits after delegating once, on the board, and lists it as a delivery risk. The
/// board no longer suggests the lead take over a failed subtask. Each round counts on its own: after
/// a delivery the lead may work alone again until it hands out more.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_only_manages_once_it_delegates() {
    let h = harness(
        "lead-manages",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["fail", "work-fail"], "T2": ["hold:t2"], "unknown": ["hold:round-go"] }),
    );
    let run =
        h.app.runs.create_run(NewRun { goal: "测试".into(), team: "ws".into(), ..Default::default() }).await.unwrap();
    for _ in 0..100 {
        if h.app.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = h.app.runs.run(&run).unwrap();
    let edit = |paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        let seq = h
            .app
            .sessions
            .emit(&r, ev(EventKind::ToolCall, Actor::Lead, "Edit").data(json!({ "tool": "edit", "paths": paths })));
        h.app.runs.record_lead_edits(&r, &paths, seq);
    };
    edit(&["small.rs"]);
    assert!(!has(&events(&h.app, &run), "lead.edited"), "before delegating the lead may do the work itself");

    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T1", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    edit(&["small.rs", "api.rs"]);
    edit(&["api.rs", "/tmp/lead-notes.md"]);
    let edited: Vec<Value> =
        events(&h.app, &run).into_iter().filter(|e| e.kind.as_str() == "lead.edited").filter_map(|e| e.data).collect();
    assert_eq!(edited, vec![json!({ "paths": ["small.rs", "api.rs"] })], "each file once, after delegating");

    wait_until(&h.app, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[负责人改了文件]") && board.contains("small.rs、api.rs"), "{board}");
    assert!(board.contains("[失败] T1") && !board.contains("自己做"), "{board}");

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let d = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    assert_eq!(d["leadEdits"], json!(["api.rs", "small.rs"]), "what the lead changed itself goes on the delivery");
    // A file outside the working directory is not part of the work, but the delivery says so.
    let risks = d["risks"].to_string();
    assert!(risks.contains("负责人改了工作目录之外的文件：/tmp/lead-notes.md（不会随交付合并）"), "{risks}");

    // The next round: on its own the lead works alone; once it hands out more, it manages again.
    let edited = || events(&h.app, &run).into_iter().filter(|e| e.kind.as_str() == "lead.edited").count();
    edit(&["small.rs"]);
    assert_eq!(edited(), 1, "a round that hands out nothing is the lead's own");
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    edit(&["small.rs"]);
    let last = events(&h.app, &run).into_iter().rfind(|e| e.kind.as_str() == "lead.edited").unwrap();
    assert_eq!((edited(), last.data.unwrap()), (2, json!({ "paths": ["small.rs"] })), "reported again this round");
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The delivery says which finished subtasks changed files with no independent verification, as a
/// fact; it does not call them unconfirmed, since the lead may have checked them itself.
#[tokio::test(flavor = "multi_thread")]
async fn the_delivery_marks_changes_without_an_independent_verification() {
    let h = harness(
        "unverified-changes",
        &[("lead", false), ("m1", true), ("m2", true), ("m3", false)],
        json!({ "T1": ["edit:a.rs"], "T2": ["edit:b.rs"], "V2": ["approve"], "T3": ["ok"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({})),
            subtask("T2", "m2", json!({})),
            subtask("V2", "m3", json!({ "verifies": "T2" })),
            subtask("T3", "m1", json!({ "deps": ["T1"] }))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "all done", |e| {
        ["T1", "T2", "V2", "T3"].iter().all(|t| subtask_event(e, "subtask.succeeded", t))
    })
    .await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let d = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    let unverified = |id: &str| {
        d["acceptance"].as_array().unwrap().iter().find(|a| a["subtask"] == id).unwrap()["unverified"]
            .as_bool()
            .unwrap()
    };
    assert!(unverified("T1"), "changed a.rs and nobody verified it");
    assert!(!unverified("T2"), "V2 verified it");
    assert!(!unverified("V2"), "a verification is not itself verified");
    assert!(!unverified("T3"), "changed nothing");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person may step into a collaborator's session directly. The lead runs the board, so each
/// step reaches it as "[用户介入]" with its next wait; it does not wake the lead by itself.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_hears_when_the_person_steps_into_a_collaborators_session() {
    let h = harness("user-steps-in", &[("lead", false), ("m1", true)], json!({ "T1": ["slow", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;

    act(&h, &run, json!({ "type": "takeOver", "subtask": "T1" }));
    wait_until(&h.app, &run, "taken over", |e| has(e, "session.taken_over")).await;
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "先别动 README" }));
    let started = std::time::Instant::now();
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 2 })).await;
    assert!(started.elapsed() >= Duration::from_millis(1500), "the person's steps alone do not wake the lead");
    assert!(board.contains("[用户介入] T1「T1」· 用户接管了 m1 的会话"), "{board}");
    assert!(board.contains("[用户介入] T1「T1」· 用户对 m1 说：先别动 README"), "{board}");
    assert!(board.contains("以用户的意思为准，不要改回去"), "{board}");

    act(&h, &run, json!({ "type": "finish", "subtask": "T1" }));
    // Ended with an empty reply, the result fails its acceptance check: the lead decides next.
    wait_until(&h.app, &run, "T1 ended by the person", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("用户让 m1 以当前结果结束这个子任务"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Ending a subtask with the result so far while the person holds its session (no turn running)
/// is on record too, so the lead reads it like any other step the person takes.
#[tokio::test(flavor = "multi_thread")]
async fn ending_a_held_session_is_on_record_for_the_lead() {
    let h = harness("user-finishes-held", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    act(&h, &run, json!({ "type": "interrupt", "subtask": "T1" }));
    wait_until(&h.app, &run, "held by the person", |e| {
        e.iter().any(|e| {
            e.kind.as_str() == "member.status" && e.subtask.as_deref() == Some("T1") && e.text.contains("人工接管")
        })
    })
    .await;
    act(&h, &run, json!({ "type": "finish", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 ended", |e| {
        subtask_event(e, "subtask.failed", "T1") || subtask_event(e, "subtask.succeeded", "T1")
    })
    .await;
    let finished = events(&h.app, &run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "session.interrupted" && e.data.as_ref().is_some_and(|d| d["finish"] == true))
        .count();
    assert_eq!(finished, 1, "the person's finish is recorded once");
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("用户打断了 m1 这一轮") && board.contains("用户让 m1 以当前结果结束这个子任务"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The `question.answered` event of `subtask`'s question, which must exist.
fn answered_in_session(evs: &[Event], subtask: &str) -> Value {
    let e = evs.iter().find(|e| e.kind.as_str() == "question.answered" && e.subtask.as_deref() == Some(subtask));
    let d = e.and_then(|e| e.data.clone()).unwrap_or_else(|| panic!("{subtask}'s question was never answered"));
    assert_eq!(d["via"], "session", "{d}");
    d
}

/// A collaborator's question waits for the lead, but the person may answer it in the session
/// first: their message is the answer and the next prompt, and the lead hears it is settled.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_in_the_session_answers_the_collaborators_question() {
    let h = harness("answer-in-session", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 asked", |e| subtask_event(e, "question.asked", "T1")).await;

    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "用方案 B" }));
    wait_until(&h.app, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.app, &run);
    assert_eq!(answered_in_session(&evs, "T1")["answer"], "用方案 B");
    assert!(evs.iter().any(|e| e.kind.as_str() == "message.routed"
        && e.subtask.as_deref() == Some("T1")
        && e.data.as_ref().is_some_and(|d| d["delivery"] == "prompt")));
    let reminded =
        |e: &Event| e.kind.as_str() == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "fix");
    assert!(!evs.iter().any(reminded), "the message itself was the next prompt, not a reminder");
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[用户已回答] T1「T1」· m1 的提问由用户直接回答了：用方案 B"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Ending the subtask while its question is open answers the question with that, and the subtask
/// ends with what it has without another turn. The agent handed nothing in, so the lead is told
/// the person ended it (not that criteria went unchecked) and decides; it can accept it (TA-04).
#[tokio::test(flavor = "multi_thread")]
async fn finishing_a_subtask_answers_its_open_question() {
    let h = harness("finish-open-question", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 asked", |e| subtask_event(e, "question.asked", "T1")).await;

    act(&h, &run, json!({ "type": "finish", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 ended", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let evs = events(&h.app, &run);
    let failed = evs.iter().find(|e| subtask_event(std::slice::from_ref(e), "subtask.failed", "T1")).unwrap();
    let error = failed.data.as_ref().unwrap()["error"].as_str().unwrap();
    assert!(error.contains("Agent 没有交结果") && !error.contains("没有核对"), "{error}");
    let submitted = evs.iter().find(|e| subtask_event(std::slice::from_ref(e), "result.submitted", "T1")).unwrap();
    assert_eq!(submitted.data.as_ref().unwrap()["summary"], "你在会话中直接结束了这个子任务，Agent 没有交结果");
    let (text, err) =
        tool(&h.app, &run, "lead", "amend", json!({ "subtask": "T1", "text": "做到这里就够了", "accept": true })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 accepted", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert_eq!(answered_in_session(&evs, "T1")["answer"], "（直接以当前结果完成）");
    assert!(evs.iter().any(|e| e.kind.as_str() == "session.interrupted"
        && e.subtask.as_deref() == Some("T1")
        && e.data.as_ref().is_some_and(|d| d["finish"] == true)));
    assert_eq!(evs.iter().filter(|e| subtask_event(std::slice::from_ref(e), "attempt.started", "T1")).count(), 1);
    assert!(!h.calls().contains("T1 ok"), "no turn after the finish: {}", h.calls());
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Switching one of the session's options while its question waits for the lead switches it and
/// leaves the question open: it is no takeover, and the lead's answer still goes in.
#[tokio::test(flavor = "multi_thread")]
async fn switching_an_option_leaves_the_question_open() {
    let h = harness("control-open-question", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 asked", |e| subtask_event(e, "question.asked", "T1")).await;
    act(
        &h,
        &run,
        json!({ "type": "control", "subtask": "T1", "member": "", "id": "mode", "value": "full", "via": "config" }),
    );
    wait_until(&h.app, &run, "the option switched", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.control" && e.data.as_ref().unwrap()["by"] == "user")
    })
    .await;
    assert!(h.calls().contains("set mode \"full\""), "{}", h.calls());
    let evs = events(&h.app, &run);
    assert!(!subtask_event(&evs, "session.taken_over", "T1"), "not a takeover");
    assert!(!subtask_event(&evs, "question.answered", "T1"), "the question stays open");
    let (text, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T1", "text": "用方案A" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Taking the session over while its question is open answers the question with that; the agent
/// waits for the person, and goes on when they hand it back.
#[tokio::test(flavor = "multi_thread")]
async fn taking_over_a_session_answers_its_open_question() {
    let h = harness("takeover-open-question", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 asked", |e| subtask_event(e, "question.asked", "T1")).await;

    act(&h, &run, json!({ "type": "takeOver", "subtask": "T1" }));
    // The takeover is written first, then the question it answers.
    wait_until(&h.app, &run, "taken over, its question answered", |e| {
        subtask_event(e, "session.taken_over", "T1") && subtask_event(e, "question.answered", "T1")
    })
    .await;
    let evs = events(&h.app, &run);
    assert_eq!(answered_in_session(&evs, "T1")["answer"], "（转为人工接管，在会话中继续）");
    let taken = evs.iter().find(|e| subtask_event(std::slice::from_ref(e), "session.taken_over", "T1")).unwrap();
    assert_eq!(taken.text, "接管 m1 的会话");
    assert!(!subtask_event(&evs, "subtask.succeeded", "T1"), "the agent waits for the person");

    act(&h, &run, json!({ "type": "handBack", "subtask": "T1" }));
    wait_until(&h.app, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead knows the run's cap: `orchestrate` names it, and when `wait` times out it says which
/// subtasks are queued for a slot and which wait for an upstream subtask (review C4).
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_hears_the_cap_and_what_each_waiting_subtask_waits_for() {
    let h = harness_with(
        "cap-pulse",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["hold:go"], "T2": ["ok"], "T3": ["ok"] }),
        |c| c.runs.max_concurrent_attempts = 1,
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({})),
            subtask("T2", "m2", json!({})),
            subtask("T3", "m1", json!({ "deps": ["T1"] }))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    let tools = mcp_as(&h.app, &run, &SessionKey::Lead, "tools/list", json!({})).await;
    let orchestrate = tools["tools"].as_array().unwrap().iter().find(|t| t["name"] == "orchestrate").unwrap();
    assert!(orchestrate["description"].as_str().unwrap().contains("同时最多进行 1 个子任务"), "{orchestrate}");
    let (pulse, err) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!err, "{pulse}");
    // The starts held since the board was written come with it; the pulse follows them.
    assert!(
        pulse.contains("另有 1 个子任务依赖已满足、在排队：同时最多进行 1 个子任务")
            && pulse.contains("另有 1 个子任务在等上游完成"),
        "{pulse}"
    );
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    wait_until(&h.app, &run, "all done", |e| subtask_event(e, "subtask.succeeded", "T3")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
