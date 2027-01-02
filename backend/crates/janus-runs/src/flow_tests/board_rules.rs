//! What the board accepts and how it keeps order: orchestrations checked one at a time, a
//! dependency named twice, collaborator input sizes, a lead's reply kept for its own subtask, and the
//! pause before a failed attempt is tried again.

use super::*;
use janus_base::lang::Lang;

/// Two orchestrations submitted at once with the same subtask id: one goes on the board, the other is
/// refused, and the board never holds the id twice (AT-05). A dependency written twice is one
/// dependency, not a cycle (AT-06).
#[tokio::test(flavor = "multi_thread")]
async fn orchestrations_are_checked_one_at_a_time() {
    let h = harness("orch-race", &[("lead", false), ("m1", true), ("m2", true)], json!({}));
    let run = start(&h, json!([subtask("T0", "m1", json!({}))])).await;
    let one = json!({ "subtasks": [subtask("T1", "m1", json!({}))] });
    let other = json!({ "subtasks": [subtask("T1", "m2", json!({}))] });
    let (a, b) = tokio::join!(
        tool(&h.runs, &run, "lead", "orchestrate", one),
        tool(&h.runs, &run, "lead", "orchestrate", other)
    );
    assert!(a.1 != b.1, "exactly one is refused: {a:?} {b:?}");
    let ids: Vec<String> =
        h.runs.run(&run).unwrap().hub.st.lock().unwrap().subtasks.iter().map(|t| t.def.id.clone()).collect();
    assert_eq!(ids.iter().filter(|id| *id == "T1").count(), 1, "{ids:?}");

    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("T2", "m1", json!({ "deps": ["T0", "T0", "T1"] }))] }),
    )
    .await;
    assert!(!err, "{text}");
    let deps = h
        .runs
        .run(&run)
        .unwrap()
        .hub
        .st
        .lock()
        .unwrap()
        .subtasks
        .iter()
        .find(|t| t.def.id == "T2")
        .unwrap()
        .def
        .deps
        .clone();
    assert_eq!(deps, vec!["T0", "T1"]);
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A collaborator cannot put more on the board in one call than a report needs (AT-17).
#[tokio::test(flavor = "multi_thread")]
async fn collaborator_input_has_limits() {
    let h = harness("board-limits", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    let (text, err) = tool(&h.runs, &run, "T1", "board_post", json!({ "text": "长".repeat(8001) })).await;
    assert!(err && text.contains("8000"), "{text}");
    let (text, err) = tool(&h.runs, &run, "T1", "board_post", json!({ "text": "长".repeat(8000) })).await;
    assert!(!err, "{text}");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What submit takes: a paragraph within the limit, and only what the tool names.
#[tokio::test(flavor = "multi_thread")]
async fn submit_takes_a_paragraph_within_the_limit() {
    let h = harness("submit-form", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    for (args, says) in [
        (json!({}), "summary"),
        (json!({ "summary": "长".repeat(2001) }), "2000"),
        (json!({ "summary": "好", "unresolved": [{ "what": "没测" }] }), "basis"),
    ] {
        let (text, err) = tool(&h.runs, &run, "T1", "submit", args).await;
        assert!(err && text.contains(says), "{says}: {text}");
    }
    std::fs::write(h.dir.join("fake/t1-go"), "").unwrap();
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// One thing is handed in per turn: a result after a question replaces the question, and a
/// question after a result is refused instead of silently dropping it (TA-12).
#[tokio::test(flavor = "multi_thread")]
async fn a_question_cannot_replace_a_result_handed_in_the_same_turn() {
    let h = harness("submit-ask", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (text, err) = tool(&h.runs, &run, "T1", "ask", json!({ "question": "用哪个名字？" })).await;
    assert!(!err, "{text}");
    let result = json!({ "summary": "做完了" });
    let (text, err) = tool(&h.runs, &run, "T1", "submit", result).await;
    assert!(!err && text.contains("之前的提问不再转给负责人"), "{text}");
    let (text, err) = tool(&h.runs, &run, "T1", "ask", json!({ "question": "还是想问一下" })).await;
    assert!(err && text.contains("已经交了结果"), "{text}");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert!(!events(&h.runs, &run).iter().any(|e| e.kind.as_str() == "question.escalated"));
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's reply to a subtask that has not started waits for that subtask: the collaborator's other
/// subtask, started first, does not get it (AT-12).
#[tokio::test(flavor = "multi_thread")]
async fn a_reply_for_a_subtask_waits_for_that_subtask() {
    let h = harness("note-subtask", &[("lead", false), ("m1", true), ("m2", true)], json!({ "T1": ["hold:go"] }));
    let run = start(&h, json!([subtask("T1", "m2", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))])).await;
    let (text, err) = tool(&h.runs, &run, "lead", "send", json!({ "to": "T2", "text": "用 alpha 命名" })).await;
    assert!(!err && text.contains("开始做它时收到"), "{text}");
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T3", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T3 done", |e| subtask_event(e, "subtask.succeeded", "T3")).await;
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    wait_until(&h.runs, &run, "T2 done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    // What went into each subtask's sessions: the attempt's opening prompt and later prompts.
    let prompt_of = |subtask: &str| -> String {
        events(&h.runs, &run)
            .iter()
            .filter(|e| {
                matches!(e.kind.as_str(), "attempt.started" | "session.prompt") && e.subtask.as_deref() == Some(subtask)
            })
            .map(|e| e.data.as_ref().map(|d| d.to_string()).unwrap_or_default())
            .collect()
    };
    assert!(!prompt_of("T3").contains("用 alpha 命名"));
    // Headed as the lead's, not as the person's to be given priority (TA-22).
    let t2 = prompt_of("T2");
    assert!(t2.contains("负责人的留言") && t2.contains("用 alpha 命名") && !t2.contains("用户补充的信息"), "{t2}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent that ends its turns without a result, even after the reminder, goes to the lead at
/// once: carrying on in the same session would end the same way (TA-23).
#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_without_a_result_goes_to_the_lead_without_another_attempt() {
    let h = harness("no-result", &[("lead", false), ("m1", true)], json!({ "T1": ["mute"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let evs = events(&h.runs, &run);
    let mine = |e: &Event, kind: &str| e.kind == kind && e.subtask.as_deref() == Some("T1");
    let count = |kind: &str| evs.iter().filter(|e| mine(e, kind)).count();
    assert_eq!((count("attempt.started"), count("subtask.retry_scheduled")), (1, 0));
    let failed = evs.iter().find(|e| mine(e, "subtask.failed")).unwrap();
    assert_eq!(failed.data.as_ref().unwrap()["reason"], "no_result");
    let reminded = evs.iter().any(|e| {
        mine(e, "session.prompt") && e.data.as_ref().unwrap()["prompt"].as_str().unwrap().contains("还没有交结果")
    });
    assert!(reminded, "reminded once before it fails");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An attempt that keeps asking goes to the lead after four answered questions, with the count it
/// asked in the attempt, not "rounds in a row" (TA-12, TA-36).
#[tokio::test(flavor = "multi_thread")]
async fn an_attempt_that_keeps_asking_goes_to_the_lead() {
    let h = harness("keeps-asking", &[("lead", false), ("m1", true)], json!({ "T1": ["ask"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    for i in 1..=4 {
        wait_until(&h.runs, &run, "a question", |e| {
            e.iter().filter(|e| e.kind.as_str() == "question.asked" && e.subtask.as_deref() == Some("T1")).count() == i
        })
        .await;
        answer_question(&h.runs, &run, "T1", "alpha").await;
    }
    wait_until(&h.runs, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let evs = events(&h.runs, &run);
    let failed =
        evs.iter().find(|e| e.kind.as_str() == "subtask.failed" && e.subtask.as_deref() == Some("T1")).unwrap();
    let d = failed.data.as_ref().unwrap();
    assert_eq!(d["reason"], "no_result");
    assert!(d["error"].as_str().unwrap().contains("已经提问 5 次"), "{d}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A failed attempt is recorded the moment it fails and tried again after a pause (AT-10), in the
/// session it broke off from: the agent is told why it stopped and goes on from there instead of
/// being given the subtask again.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_attempt_is_retried_after_a_pause() {
    let h = harness_with("retry-pause", &[("lead", false), ("m1", true)], json!({ "T1": ["fail", "ok"] }), |c| {
        c.runs.retry_after = Duration::from_millis(1500)
    });
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.runs, &run);
    let ts = |kind: &str| -> Vec<i64> {
        evs.iter().filter(|e| e.kind.as_str() == kind && e.subtask.as_deref() == Some("T1")).map(|e| e.ts).collect()
    };
    let (started, failed) = (ts("attempt.started"), ts("attempt.failed"));
    assert!(started.len() == 2 && started[1] - started[0] >= 1400, "attempts started at {started:?}");
    // The failure is on record at once, not after the pause; the next attempt waits for it.
    assert_eq!(failed.len(), 1);
    assert!(started[1] - failed[0] >= 1400, "the retry waits after the failure: {failed:?} {started:?}");
    let scheduled = evs.iter().find(|e| e.kind.as_str() == "subtask.retry_scheduled").unwrap();
    let at = scheduled.data.as_ref().unwrap()["retryAt"].as_i64().unwrap();
    assert!(at - scheduled.ts >= 1400 && started[1] >= at - 50, "retry at {at}, started {started:?}");
    let opened: Vec<&Value> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
        .map(|e| e.data.as_ref().unwrap())
        .collect();
    assert_eq!(opened[1]["session"], opened[0]["session"], "the retry goes back into the session that broke off");
    assert_eq!(opened[1]["resumed"], true);
    let prompt = opened[1]["prompt"].as_str().unwrap();
    assert!(prompt.contains("上一次尝试因为") && prompt.contains("scripted failure"), "it is told why: {prompt}");
    assert!(!prompt.contains("验收标准"), "the subtask is not given again: {prompt}");
    let sid = opened[0]["session"].as_str().unwrap();
    assert!(h.calls().contains(&format!("load {sid}")));
    let scheduled = evs.iter().find(|e| e.kind.as_str() == "subtask.retry_scheduled").unwrap();
    assert!(scheduled.data.as_ref().unwrap()["strategy"].as_str().unwrap().starts_with("回到原来的会话"));
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// While a failed attempt waits for its retry its subtask is pending, so the lead's cancel takes it
/// and no retry starts afterwards (AT-10).
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_during_the_retry_pause_holds() {
    let h = harness_with("retry-cancel", &[("lead", false), ("m1", true)], json!({ "T1": ["fail", "ok"] }), |c| {
        c.runs.retry_after = Duration::from_millis(2500)
    });
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 failed once", |e| subtask_event(e, "subtask.retry_scheduled", "T1")).await;
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[尝试失败] T1"), "the lead reads the failure during the pause: {board}");
    assert!(board.contains("自动重试，不用处理"), "and that Janus retries it by itself: {board}");
    let (text, err) = tool(&h.runs, &run, "lead", "stop", json!({ "id": "T1", "reason": "换个做法" })).await;
    assert!(!err, "{text}");
    tokio::time::sleep(Duration::from_millis(3500)).await;
    let evs = events(&h.runs, &run);
    let started = evs.iter().filter(|e| e.kind.as_str() == "attempt.started").count();
    assert_eq!(started, 1, "no retry after the cancel");
    assert!(subtask_event(&evs, "subtask.skipped_by_decision", "T1"), "cancelled by the lead");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A restart while a failed attempt waits for its retry: the subtask goes back into the session that
/// broke off, told why, as it would have without the restart.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_during_the_retry_pause_goes_back_into_the_session() {
    let h = harness_with("retry-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["fail", "ok"] }), |c| {
        c.runs.retry_after = Duration::from_secs(600)
    });
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 failed once", |e| subtask_event(e, "subtask.retry_scheduled", "T1")).await;
    stop_runs(&h.runs).await;
    let runs2 = served_runs(&h.dir, |_| {});
    runs2.recover().unwrap();
    runs2.sessions.recover().unwrap();
    runs2.resume_run(&run).await.unwrap();
    wait_until(&runs2, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let opened: Vec<Value> = events(&runs2, &run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
        .map(|e| e.data.unwrap())
        .collect();
    assert_eq!(opened.len(), 2);
    assert_eq!(opened[1]["session"], opened[0]["session"], "back into the session that broke off");
    let prompt = opened[1]["prompt"].as_str().unwrap();
    assert!(prompt.contains("上一次尝试因为") && prompt.contains("scripted failure"), "told why: {prompt}");
    finish_lead(&h);
    wait_until(&runs2, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A retry that made progress before it broke off counts as before: the subtask fails once its
/// attempts are used up and the lead decides; the run is not paused. Thinking and a plan count: the
/// model answered, so the cause is no quota or credential.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_with_progress_still_counts() {
    // A tool call, or words not yet shown, right before the failed reply: both are kept.
    for (name, retry) in [
        ("retry-worked", "work-fail"),
        ("retry-said", "say-fail"),
        ("retry-thought", "think-fail"),
        ("retry-planned", "plan-fail"),
    ] {
        let h = harness_with(name, &[("lead", false), ("m1", true)], json!({ "T1": ["fail", retry] }), |c| {
            c.runs.retry_after = Duration::from_millis(300)
        });
        let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
        wait_until(&h.runs, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
        let evs = events(&h.runs, &run);
        assert_eq!(after_failures(&evs, "T1"), ["retry", "failed"], "{retry}");
        assert!(!has(&evs, "run.paused"), "{retry}");
        finish_lead(&h);
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// A revision of an upstream result reaches a subtask that took it but is between attempts: no
/// session to steer, so its next attempt, back in its old session, finds it with its notes (TA-23).
#[tokio::test(flavor = "multi_thread")]
async fn an_upstream_revision_reaches_a_subtask_between_attempts() {
    let h = harness_with(
        "amend-between",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["ok"], "T2": ["fail", "ok"] }),
        |c| c.runs.retry_after = Duration::from_millis(3000),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.runs, &run, "T2 failed once", |e| {
        e.iter().any(|e| e.kind.as_str() == "attempt.failed" && e.subtask.as_deref() == Some("T2"))
    })
    .await;
    let (text, err) = tool(&h.runs, &run, "lead", "amend", json!({ "subtask": "T1", "text": "接口改叫 v2" })).await;
    assert!(!err && text.contains("下次尝试"), "{text}");
    wait_until(&h.runs, &run, "T2 done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let evs = events(&h.runs, &run);
    let second = evs
        .iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T2"))
        .nth(1)
        .map(|e| e.data.as_ref().unwrap()["prompt"].as_str().unwrap().to_string())
        .unwrap();
    assert!(second.contains("上一次尝试因为") && second.contains("接口改叫 v2"), "{second}");
    let told = evs.iter().filter_map(|e| e.data.as_ref()).find(|d| d["upstream"].is_object()).unwrap();
    assert_eq!(told["upstream"], json!({ "subtask": "T1", "change": "amended" }));
    let delivered = |e: &&Event| e.kind.as_str() == "message.delivered";
    let ids: Vec<&Value> = evs.iter().filter(delivered).map(|e| &e.data.as_ref().unwrap()["ids"]).collect();
    assert_eq!(ids, [&json!([told["id"]])], "by itself, for the line of its own it has");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A push that cannot reach the lead's session (it ended in between) does not count as read:
/// the entries come with the next `wait` (AT-03).
#[tokio::test(flavor = "multi_thread")]
async fn a_push_that_does_not_arrive_stays_unread() {
    let h = harness("push-lost", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go"] }));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let r = h.runs.run(&run).unwrap();
    let ready = || {
        let st = r.hub.st.lock().unwrap();
        st.sessions.get(&SessionKey::Lead).is_some_and(|s| s.steerable()) && st.main.sid().is_some()
    };
    for _ in 0..100 {
        if ready() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(ready(), "the lead's session is open and takes steering");
    // The session's own sender is kept, so only this push finds the channel closed.
    let (gone, _) = tokio::sync::mpsc::unbounded_channel();
    let _open =
        std::mem::replace(&mut r.hub.st.lock().unwrap().sessions.get_mut(&SessionKey::Lead).unwrap().steer, gone);
    // Something the lead has to act on: a stall of T1.
    h.runs.sessions.emit(
        &r,
        ev(EventKind::SubtaskStalled, Actor::Janus, "T1 可能卡住了").subtask("T1").data(json!({ "idleMs": 61_000 })),
    );
    let before = r.hub.st.lock().unwrap().lead.cursor;
    h.runs.push_board(&r);
    assert_eq!(r.hub.st.lock().unwrap().lead.cursor, before, "nothing counts as read");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[停滞]"), "{board}");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead cancels a subtask waiting for its automatic retry and sends it back with its own choice:
/// the next attempt follows the lead (a new session, its note), not the session the failure broke
/// off from (TA-03).
#[tokio::test(flavor = "multi_thread")]
async fn the_leads_retry_wins_over_a_pending_automatic_one() {
    let h = harness("retry-lead-wins", &[("lead", false), ("m1", true)], json!({ "T1": ["holdfail:g1", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    act(&h, &run, json!({ "type": "pause" }));
    std::fs::write(h.dir.join("fake/g1"), "").unwrap();
    wait_until(&h.runs, &run, "the automatic retry", |e| subtask_event(e, "subtask.retry_scheduled", "T1")).await;
    let (text, err) = tool(&h.runs, &run, "lead", "stop", json!({ "id": "T1", "reason": "换个做法" })).await;
    assert!(!err, "{text}");
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "new", "note": "按新的思路做" }] }),
    )
    .await;
    assert!(!err, "{text}");
    act(&h, &run, json!({ "type": "resume" }));
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let opened: Vec<Value> = events(&h.runs, &run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
        .map(|e| e.data.unwrap())
        .collect();
    let last = opened.last().unwrap();
    assert_ne!(last["session"], opened[0]["session"], "a new session, as the lead asked");
    assert!(last["prompt"].as_str().unwrap().contains("按新的思路做"), "{last}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Two `wait` calls at once (an agent's parallel tool calls): while either is in progress the
/// board is not pushed into the lead's session, and only one of them hands over what is new, the
/// other reading on from where it left off, so no message reaches the lead twice (review C10).
#[tokio::test(flavor = "multi_thread")]
async fn parallel_waits_hand_over_each_message_once() {
    let h = harness("parallel-waits", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    let live = h.runs.run(&run).unwrap();
    let waits = || live.hub.st.lock().unwrap().lead.waits;
    let slow = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 3 }));
    let fast = async {
        let said = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
        (said, waits())
    };
    let ((b, b_err), ((a, a_err), during)) = tokio::join!(slow, fast);
    assert!(!a_err && !b_err, "{a}\n{b}");
    assert_eq!(during, 1, "the slower wait is still in progress, so nothing is pushed meanwhile");
    assert_eq!(format!("{a}\n{b}").matches("[开始] T1").count(), 1, "{a}\n---\n{b}");
    assert_eq!(waits(), 0, "both waits are over");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A `wait` left over from a lead session that broke off (its request not dropped yet) takes
/// nothing once another session is the lead's: what came in stays for the reopened session, which
/// reads on from where the lead left off.
#[tokio::test(flavor = "multi_thread")]
async fn a_wait_from_a_session_gone_takes_nothing() {
    let h = harness("wait-session-gone", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    let r = h.runs.run(&run).unwrap();
    let conns = || {
        let st = r.hub.st.lock().unwrap();
        let conn = |k: &SessionKey| st.sessions.get(k).map(|s| s.conn.clone());
        conn(&SessionKey::Lead).zip(conn(&SessionKey::subtask("T1")))
    };
    let mut both = None;
    for _ in 0..100 {
        both = conns();
        if both.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (lead, other) = both.expect("the lead's and T1's sessions are open");
    // Everything so far is read, so the stall below is the only news.
    let (_, err) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!err);
    let stale = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 5 }));
    let reopen = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        // Another connection is the lead's now, as when its session is opened again.
        r.hub.st.lock().unwrap().sessions.get_mut(&SessionKey::Lead).unwrap().conn = other;
        h.runs.sessions.emit(
            &r,
            ev(EventKind::SubtaskStalled, Actor::Janus, "T1 可能卡住了")
                .subtask("T1")
                .data(json!({ "idleMs": 61_000 })),
        );
    };
    let ((said, err), ()) = tokio::join!(stale, reopen);
    assert!(err && !said.contains("[停滞]"), "{said}");
    r.hub.st.lock().unwrap().sessions.get_mut(&SessionKey::Lead).unwrap().conn = lead;
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[停滞]"), "the stall waits for the session that is the lead's: {board}");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A field `orchestrate` does not name refuses the whole orchestration, wherever it is, saying which
/// subtask it is in and which fields there are, along with everything else wrong; no subtask starts.
/// The schema agents are given names the same fields and closes both levels.
#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_field_refuses_the_orchestration() {
    let h = harness("orch-fields", &[("lead", false), ("m1", true), ("m2", true)], json!({}));
    let run = start(&h, json!([subtask("T0", "m1", json!({}))])).await;
    let args = json!({
        "subtasks": [
            subtask("T1", "m1", json!({})),
            subtask("T2", "m2", json!({ "dependsOn": ["T1"], "accept": [] })),
            { "title": "无名", "description": "d", "member": "m1", "accept": ["a"], "after": null }
        ],
        "note": "先做 T1"
    });
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", args).await;
    let fields = "`id`、`title`、`description`、`member`、`deps`、`accept`、`owns`、`critique`、`continues`";
    assert!(err, "{text}");
    for want in [
        "- 整份编排：不认识的字段 `note`，可用的字段：`subtasks`、`redo`\n",
        &format!("- 子任务 T2：不认识的字段 `dependsOn`，可用的字段：{fields}\n"),
        "- 子任务 T2：缺少 accept\n",
        &format!("- 第 3 个子任务：不认识的字段 `after`，可用的字段：{fields}\n"),
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({ "tasks": [] })).await;
    assert!(err && text.contains("不认识的字段 `tasks`"), "{text}");
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({})).await;
    assert!(err && text.contains("subtasks") && text.contains("redo"), "{text}");
    let evs = events(&h.runs, &run);
    assert_eq!(count(&evs, "orchestration.accepted"), 1, "only the one that started the run");
    assert_eq!(count(&evs, "orchestration.rejected"), 3);
    assert_eq!(h.runs.run(&run).unwrap().hub.st.lock().unwrap().subtasks.len(), 1, "nothing went on the board");
    assert!(evs.iter().all(|e| e.subtask.as_deref().is_none_or(|t| t == "T0")), "no subtask of it started");

    let tools = mcp_as(&h.runs, &run, &SessionKey::Lead, "tools/list", json!({})).await;
    let schema =
        &tools["tools"].as_array().unwrap().iter().find(|t| t["name"] == "orchestrate").unwrap()["inputSchema"];
    let item = &schema["properties"]["subtasks"]["items"];
    assert_eq!((&schema["additionalProperties"], &item["additionalProperties"]), (&json!(false), &json!(false)));
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A field written as something else than its schema says refuses the orchestration too, saying how to write it: a
/// dependency given as a string is not none.
#[tokio::test(flavor = "multi_thread")]
async fn a_field_of_the_wrong_type_refuses_the_orchestration() {
    let h = harness("orch-types", &[("lead", false), ("m1", true), ("m2", true)], json!({}));
    let run = start(&h, json!([subtask("T0", "m1", json!({}))])).await;
    let args = json!({
        "subtasks": [
            subtask("T1", "m1", json!({ "deps": null, "owns": "src/a.rs" })),
            subtask("T2", "m2", json!({ "deps": "T1", "accept": "能跑", "critique": "true", "continues": ["T1"] })),
            subtask("T3", "m2", json!({ "deps": [1] })),
        ],
        "redo": [{ "id": "T0", "session": "new", "note": "重来", "accept": "能跑" }]
    });
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", args).await;
    assert!(err, "{text}");
    let array = "要写成字符串数组，例如 [\"…\"]";
    for want in [
        &format!("- 子任务 T1：owns {array}\n"),
        &format!("- 子任务 T2：deps {array}\n"),
        &format!("- 子任务 T2：accept {array}\n"),
        "- 子任务 T2：critique 要写成 true 或 false\n",
        "- 子任务 T2：continues 要写成字符串\n",
        &format!("- 子任务 T3：deps {array}"),
        &format!("- redo T0：accept {array}"),
    ] {
        assert!(text.contains(want), "{want}: {text}");
    }
    assert!(!text.contains("T1：deps") && !text.contains("缺少 accept"), "{text}");
    assert_eq!(h.runs.run(&run).unwrap().hub.st.lock().unwrap().subtasks.len(), 1, "nothing went on the board");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What `orchestrate` answers names each subtask's assignee and the dependencies in effect: those
/// `continues` adds are among them, and a subtask with none says so. In the run's
/// language.
#[tokio::test(flavor = "multi_thread")]
async fn an_accepted_orchestration_says_what_each_subtask_waits_for() {
    let subtasks = || {
        json!({ "subtasks": [
            subtask("T1", "m1", json!({})),
            subtask("T2", "m2", json!({ "deps": ["T1", "T0"] })),
            subtask("T4", "m1", json!({ "critique": true, "deps": ["T2"] })),
            subtask("T3", "m1", json!({ "continues": "T1", "deps": ["T2"] }))
        ] })
    };
    for (lang, name, want) in [
        (
            Lang::Zh,
            "orch-says-zh",
            "编排已写入看板：T1→m1（没有依赖）；T2→m2（依赖 T1、T0）；T4→m1（依赖 T2）；T3→m1（依赖 T2、T1）。",
        ),
        (
            Lang::En,
            "orch-says-en",
            "The orchestration is on the board: T1→m1 (no dependencies); T2→m2 (depends on T1, T0); T4→m1 (depends on T2); T3→m1 (depends on T2, T1).",
        ),
    ] {
        let h = harness(name, &[("lead", false), ("m1", true), ("m2", true)], json!({}));
        h.runs.k.save_language(&json!({ "language": lang.pick("zh", "en") })).unwrap();
        let run = start(&h, json!([subtask("T0", "m1", json!({}))])).await;
        let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", subtasks()).await;
        assert!(!err, "{text}");
        assert_eq!(text, want);
        finish_lead(&h);
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}
