//! End-to-end tests for the multi-agent collaboration improvements (`C-01`..`C-13`): event-driven
//! `wait` + live subtask pulse, multi-step loop detection, Lead edit
//! conflict/stale tracking, employee `clones` + concurrency cap, observational token budget, collaborator
//! split proposals, and abnormal-session usage capture. Rework is in `rework.rs`, what finds fault with
//! the work in `critique.rs`.

use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn wait_wakes_immediately_on_board_event_and_reports_live_pulse_on_timeout() {
    let h = harness("collab-wait", &[("lead", false), ("m1", true)], json!({ "T1": ["busy-tool"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 running tool", |e| {
        e.iter().any(|e| e.kind.as_str() == "tool.started" && e.subtask.as_deref() == Some("T1"))
    })
    .await;
    // A start alone does not end the wait: it comes back at the timeout, with the live pulse.
    let (first, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(first.contains("[开始] T1") && first.contains("子任务实时进展"), "{first}");

    // Short timeout while `busy-tool` is still in progress returns live pulse instead of blind silence.
    let (pulse, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(
        pulse.contains("子任务实时进展") && pulse.contains("T1") && pulse.contains("cargo test --workspace"),
        "{pulse}"
    );

    // A 120s wait wakes via `Notify` as soon as `T1` finishes (~1.5s), not after 120s.
    let began = tokio::time::Instant::now();
    let (woke, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(woke.contains("[完成] T1"), "{woke}");

    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A wait held long while a collaborator works ends as soon as the person writes to the lead,
/// or takes its session over: the agent reads a steered message, or gives its turn to the person,
/// only once the call returns.
#[tokio::test(flavor = "multi_thread")]
async fn a_long_wait_ends_when_the_person_writes_to_the_lead() {
    let h = harness("collab-wait-person", &[("lead", false), ("m1", true)], json!({ "T1": ["slow", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (runs, id) = (h.runs.clone(), run.clone());
    let began = tokio::time::Instant::now();
    let waiting = tokio::spawn(async move { tool(&runs, &id, "lead", "wait", json!({ "timeout_sec": 120 })).await });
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
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    // The lead's last call ended here.
    let ended = events(&h.runs, &run).last().unwrap().seq;
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().lead.called_at = ended;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "顺便把 README 也改了" }));
    wait_until(&h.runs, &run, "steered in", |evs| {
        evs.iter().any(|e| e.kind == "message.routed" && e.data.as_ref().is_some_and(|d| d["delivery"] == "steer"))
    })
    .await;
    let began = tokio::time::Instant::now();
    let (woke, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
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
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (runs, id) = (h.runs.clone(), run.clone());
    let began = tokio::time::Instant::now();
    let waiting = tokio::spawn(async move { tool(&runs, &id, "lead", "wait", json!({ "timeout_sec": 120 })).await });
    tokio::time::sleep(Duration::from_millis(300)).await;
    act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
    let (void, err) = waiting.await.unwrap();
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(err && void.contains("打断"), "{void}");
    let (later, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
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
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;

    let began = tokio::time::Instant::now();
    let (done, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(done.contains("[开始] T1") && done.contains("[完成] T1"), "the start comes with the finish: {done}");
    assert!(!done.contains("子任务实时进展"), "{done}");

    let began = tokio::time::Instant::now();
    let (asked, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(began.elapsed() < Duration::from_secs(10), "took {:?}", began.elapsed());
    assert!(asked.contains("[提问] T2"), "{asked}");
    answer_question(&h.runs, &run, "T2", "alpha").await;

    wait_until(&h.runs, &run, "T2 finished", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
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
    let team = h
        .runs
        .library
        .save_preset(&janus_base::testkit::input(json!({
            "id": WS_TEAM, "name": "ws", "lead": { "employee": "lead" }, "seats": [
                { "employee": "lead" },
                { "employee": "dev", "clones": 2 },
                { "employee": "qa", "clones": 1 }
            ]
        })))
        .unwrap();
    assert_eq!(team.seats[1].clones, 2);

    let run = start(
        &h,
        json!([
            subtask("T1", "dev-1", json!({ "owns": ["m1.rs"] })),
            subtask("T2", "dev-2", json!({ "owns": ["m2.rs"] })),
            subtask("T3", "qa", json!({ "owns": ["m3.rs"] }))
        ]),
    )
    .await;
    wait_until(&h.runs, &run, "two slots running", |e| {
        subtask_event(e, "tool.started", "T1") && subtask_event(e, "tool.started", "T2")
    })
    .await;
    wait_until(&h.runs, &run, "all three finish", |e| {
        subtask_event(e, "subtask.succeeded", "T1")
            && subtask_event(e, "subtask.succeeded", "T2")
            && subtask_event(e, "subtask.succeeded", "T3")
    })
    .await;
    // While `T1` and `T2` occupy both concurrency slots, `T3` stays `Pending`: it starts only after
    // one of them handed in its result. Read from the log, not from a moment of it, so a slow
    // machine where `T1` is done before `T2` starts cannot fail it.
    let evs = events(&h.runs, &run);
    let seq = |kind: &str, subtask: &str| {
        evs.iter().find(|e| e.kind == kind && e.subtask.as_deref() == Some(subtask)).map(|e| e.seq).unwrap()
    };
    let freed = seq("result.submitted", "T1").min(seq("result.submitted", "T2"));
    assert!(seq("attempt.started", "T3") > freed, "T3 must wait for a concurrency slot to free up");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;

    let stats = h.runs.library.employee_stats().unwrap();
    assert_eq!(stats["employees"]["dev"]["subtasks"], 2, "{stats}");
    assert_eq!(stats["employees"]["dev"]["succeeded"], 2, "{stats}");
    assert_eq!(stats["employees"]["qa"]["subtasks"], 1, "{stats}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_collaborator_asks_for_a_split_in_its_question() {
    let h = harness(
        "collab-split",
        &[("lead", false), ("m1", true), ("m2", false)],
        json!({ "T1": ["ask", "mute", "ok"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({ "owns": ["src"] }))])).await;
    wait_until(&h.runs, &run, "T1 asks", |e| subtask_event(e, "question.asked", "T1")).await;

    // That it is better split goes in the question.
    let split = "要拆成「实现解析器」和「实现代码生成」吗？\n已完成 AST 定义";
    let (text, err) = tool(&h.runs, &run, "T1", "ask", json!({ "question": split })).await;
    assert!(!err && text.contains("负责人"), "{text}");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[提问] T1") && board.contains("  > 用哪个名字？"), "{board}");

    // Told something that is no answer, its next turn hands in the other question: that one takes the first one's place.
    let (text, err) = tool(&h.runs, &run, "lead", "send", json!({ "to": "T1", "text": "先说说进展" })).await;
    assert!(!err && text.contains("不算回答"), "{text}");
    wait_until(&h.runs, &run, "asked again", |e| {
        data_of(e, "question.asked").len() == 2 && has(e, "decision.withdrawn")
    })
    .await;
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("  > 要拆成「实现解析器」和「实现代码生成」吗？\n  > 已完成 AST 定义"), "{board}");
    answer_question(&h.runs, &run, "T1", "先完成基础部分").await;
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Before the lead hands out a subtask it may do the work itself; once one is on the board it only
/// manages. Janus does not stop an edit (the agent's own permission mode decides) but reports each
/// file the lead edits after delegating once, on the board. The
/// board no longer suggests the lead take over a failed subtask. Each round counts on its own: after
/// a delivery the lead may work alone again until it hands out more.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_only_manages_once_it_delegates() {
    let h = harness(
        "lead-manages",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["fail", "work-fail"], "T2": ["hold:t2"], "unknown": ["hold:round-go"] }),
    );
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    for _ in 0..100 {
        if h.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let r = h.runs.run(&run).unwrap();
    let edit = |paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|p| p.to_string()).collect();
        let seq = h
            .runs
            .sessions
            .emit(&r, ev(EventKind::ToolCall, Actor::Lead, "Edit").data(json!({ "tool": "edit", "paths": paths })));
        h.runs.record_lead_edits(&r, &paths, seq);
    };
    edit(&["small.rs"]);
    assert!(!has(&events(&h.runs, &run), "lead.edited"), "before delegating the lead may do the work itself");

    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T1", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    edit(&["small.rs", "api.rs"]);
    edit(&["api.rs", "/tmp/lead-notes.md"]);
    let edited: Vec<Value> =
        events(&h.runs, &run).into_iter().filter(|e| e.kind.as_str() == "lead.edited").filter_map(|e| e.data).collect();
    assert_eq!(edited, vec![json!({ "paths": ["small.rs", "api.rs"] })], "each file once, after delegating");

    wait_until(&h.runs, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[负责人改了文件]") && board.contains("small.rs、api.rs"), "{board}");
    assert!(board.contains("[失败] T1") && !board.contains("自己做"), "{board}");

    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let d = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    // A file outside the working directory is not part of the work, but the delivery says so.
    let note = d["merge"]["note"].as_str().unwrap_or_default();
    assert!(note.contains("/tmp/lead-notes.md"), "{d}");

    // The next round: on its own the lead works alone; once it hands out more, it manages again.
    let edited = || events(&h.runs, &run).into_iter().filter(|e| e.kind.as_str() == "lead.edited").count();
    edit(&["small.rs"]);
    assert_eq!(edited(), 1, "a round that hands out nothing is the lead's own");
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    edit(&["small.rs"]);
    let last = events(&h.runs, &run).into_iter().rfind(|e| e.kind.as_str() == "lead.edited").unwrap();
    assert_eq!((edited(), last.data.unwrap()), (2, json!({ "paths": ["small.rs"] })), "reported again this round");
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person may step into a collaborator's session directly. The lead runs the board, so each
/// step reaches it as "[用户介入]" with its next wait; it does not wake the lead by itself.
#[tokio::test(flavor = "multi_thread")]
async fn the_lead_hears_when_the_person_steps_into_a_collaborators_session() {
    let h = harness("user-steps-in", &[("lead", false), ("m1", true)], json!({ "T1": ["slow", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;

    act(&h, &run, json!({ "type": "takeOver", "subtask": "T1" }));
    wait_until(&h.runs, &run, "taken over", |e| has(e, "session.taken_over")).await;
    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "先别动 README" }));
    let started = std::time::Instant::now();
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 2 })).await;
    assert!(started.elapsed() >= Duration::from_millis(1500), "the person's steps alone do not wake the lead");
    assert!(board.contains("[用户介入] T1「T1」· 用户接管了 m1 的会话"), "{board}");
    assert!(board.contains("[用户介入] T1「T1」· 用户对 m1 说：先别动 README"), "{board}");
    assert!(board.contains("以用户的意思为准，不要改回去"), "{board}");

    act(&h, &run, json!({ "type": "finish", "subtask": "T1" }));
    wait_until(&h.runs, &run, "T1 ended by the person", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("用户让 m1 以当前结果结束这个子任务"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Ending a subtask with the result so far while the person holds its session (no turn running)
/// is on record too, so the lead reads it like any other step the person takes.
#[tokio::test(flavor = "multi_thread")]
async fn ending_a_held_session_is_on_record_for_the_lead() {
    let h = harness("user-finishes-held", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    act(&h, &run, json!({ "type": "interrupt", "subtask": "T1" }));
    wait_until(&h.runs, &run, "held by the person", |e| {
        e.iter().any(|e| {
            e.kind.as_str() == "member.status" && e.subtask.as_deref() == Some("T1") && e.text.contains("人工接管")
        })
    })
    .await;
    act(&h, &run, json!({ "type": "finish", "subtask": "T1" }));
    wait_until(&h.runs, &run, "T1 ended", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let finished = events(&h.runs, &run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "session.interrupted" && e.data.as_ref().is_some_and(|d| d["finish"] == true))
        .count();
    assert_eq!(finished, 1, "the person's finish is recorded once");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("用户打断了 m1 这一轮") && board.contains("用户让 m1 以当前结果结束这个子任务"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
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
    wait_until(&h.runs, &run, "T1 asked", |e| subtask_event(e, "question.asked", "T1")).await;

    act(&h, &run, json!({ "type": "message", "subtask": "T1", "text": "用方案 B" }));
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.runs, &run);
    assert_eq!(answered_in_session(&evs, "T1")["answer"], "用方案 B");
    assert!(evs.iter().any(|e| e.kind.as_str() == "message.routed"
        && e.subtask.as_deref() == Some("T1")
        && e.data.as_ref().is_some_and(|d| d["delivery"] == "prompt")));
    let reminded =
        |e: &Event| e.kind.as_str() == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "fix");
    assert!(!evs.iter().any(reminded), "the message itself was the next prompt, not a reminder");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[用户已回答] T1「T1」· m1 的提问由用户直接回答了：用方案 B"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Ending the subtask while its question is open answers the question with that, and the subtask
/// is done with what it has, without another turn. The agent handed nothing in, so the result says
/// the person ended it (TA-04).
#[tokio::test(flavor = "multi_thread")]
async fn finishing_a_subtask_answers_its_open_question() {
    let h = harness("finish-open-question", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 asked", |e| subtask_event(e, "question.asked", "T1")).await;

    act(&h, &run, json!({ "type": "finish", "subtask": "T1" }));
    wait_until(&h.runs, &run, "T1 ended", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.runs, &run);
    let submitted = evs.iter().find(|e| subtask_event(std::slice::from_ref(e), "result.submitted", "T1")).unwrap();
    let said = submitted.data.as_ref().unwrap()["summary"].as_str().unwrap();
    assert!(said.contains("用户在会话里直接结束了这个子任务，Agent 没有交结果"), "{said}");
    assert_eq!(answered_in_session(&evs, "T1")["answer"], "（直接以当前结果完成）");
    assert!(evs.iter().any(|e| e.kind.as_str() == "session.interrupted"
        && e.subtask.as_deref() == Some("T1")
        && e.data.as_ref().is_some_and(|d| d["finish"] == true)));
    assert_eq!(evs.iter().filter(|e| subtask_event(std::slice::from_ref(e), "attempt.started", "T1")).count(), 1);
    assert!(!h.calls().contains("T1 ok"), "no turn after the finish: {}", h.calls());
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the lead says without answering is a turn of its own; once it ended, the record says the collaborator
/// still waits for the answer. After the answer nothing says so any more.
#[tokio::test(flavor = "multi_thread")]
async fn a_turn_that_is_no_answer_ends_waiting_for_it_again() {
    let h = harness("told-open-question", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "mute", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 asked", |e| subtask_event(e, "question.asked", "T1")).await;
    let waits = |evs: &[Event]| -> Vec<i64> {
        let still = |e: &&Event| e.data.as_ref().is_some_and(|d| d["note"] == "still_asking");
        evs.iter().filter(|e| e.kind.as_str() == "member.status").filter(still).map(|e| e.seq).collect()
    };
    let (text, err) = tool(&h.runs, &run, "lead", "send", json!({ "to": "T1", "text": "文件名带月份" })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "it waits again", |e| !waits(e).is_empty()).await;
    let evs = events(&h.runs, &run);
    let routed = evs.iter().rfind(|e| subtask_event(std::slice::from_ref(e), "message.routed", "T1")).unwrap();
    assert!(waits(&evs)[0] > routed.seq);
    assert!(!subtask_event(&evs, "question.answered", "T1"), "the question stays open");
    answer_question(&h.runs, &run, "T1", "用方案A").await;
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert_eq!(waits(&events(&h.runs, &run)).len(), 1);
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Switching one of the session's options while its question waits for the lead switches it and
/// leaves the question open: it is no takeover, and the lead's answer still goes in.
#[tokio::test(flavor = "multi_thread")]
async fn switching_an_option_leaves_the_question_open() {
    let h = harness("control-open-question", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 asked", |e| subtask_event(e, "question.asked", "T1")).await;
    act(
        &h,
        &run,
        json!({ "type": "control", "subtask": "T1", "member": "", "id": "mode", "value": "full", "via": "config" }),
    );
    wait_until(&h.runs, &run, "the option switched", |e| {
        e.iter().any(|e| e.kind.as_str() == "session.control" && e.data.as_ref().unwrap()["by"] == "user")
    })
    .await;
    assert!(h.calls().contains("set mode \"full\""), "{}", h.calls());
    let evs = events(&h.runs, &run);
    assert!(!subtask_event(&evs, "session.taken_over", "T1"), "not a takeover");
    assert!(!subtask_event(&evs, "question.answered", "T1"), "the question stays open");
    answer_question(&h.runs, &run, "T1", "用方案A").await;
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Taking the session over while its question is open answers the question with that; the agent
/// waits for the person, and goes on when they hand it back.
#[tokio::test(flavor = "multi_thread")]
async fn taking_over_a_session_answers_its_open_question() {
    let h = harness("takeover-open-question", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 asked", |e| subtask_event(e, "question.asked", "T1")).await;

    act(&h, &run, json!({ "type": "takeOver", "subtask": "T1" }));
    // The takeover is written first, then the question it answers.
    wait_until(&h.runs, &run, "taken over, its question answered", |e| {
        subtask_event(e, "session.taken_over", "T1") && subtask_event(e, "question.answered", "T1")
    })
    .await;
    let evs = events(&h.runs, &run);
    assert_eq!(answered_in_session(&evs, "T1")["answer"], "（转为人工接管，在会话中继续）");
    let taken = evs.iter().find(|e| subtask_event(std::slice::from_ref(e), "session.taken_over", "T1")).unwrap();
    assert_eq!(taken.text, "接管 m1 的会话");
    assert!(!subtask_event(&evs, "subtask.succeeded", "T1"), "the agent waits for the person");

    act(&h, &run, json!({ "type": "handBack", "subtask": "T1" }));
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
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
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    let tools = mcp_as(&h.runs, &run, &SessionKey::Lead, "tools/list", json!({})).await;
    let orchestrate = tools["tools"].as_array().unwrap().iter().find(|t| t["name"] == "orchestrate").unwrap();
    assert!(orchestrate["description"].as_str().unwrap().contains("同时最多进行 1 个子任务"), "{orchestrate}");
    let (pulse, err) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!err, "{pulse}");
    // The starts held since the board was written come with it; the pulse follows them.
    assert!(
        pulse.contains("另有 1 个子任务依赖已满足、在排队：同时最多进行 1 个子任务")
            && pulse.contains("另有 1 个子任务在等上游完成"),
        "{pulse}"
    );
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    wait_until(&h.runs, &run, "all done", |e| subtask_event(e, "subtask.succeeded", "T3")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
