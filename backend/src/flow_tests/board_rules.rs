//! What the board accepts and how it keeps order: orchestrations checked one at a time, a
//! dependency named twice, collaborator input sizes, a lead's reply kept for its own subtask, and the
//! pause before a failed attempt is tried again (`docs/review/20261120-agent_team_collaboration.md`).

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_model::run::status::SubtaskStatus;

/// Two orchestrations submitted at once with the same subtask id: one goes on the board, the other is
/// refused, and the board never holds the id twice (AT-05). A dependency written twice is one
/// dependency, not a cycle (AT-06).
#[tokio::test(flavor = "multi_thread")]
async fn orchestrations_are_checked_one_at_a_time() {
    let h = harness("orch-race", &[("lead", false), ("m1", true), ("m2", true)], json!({}));
    let run = start(&h, json!([subtask("T0", "m1", json!({}))])).await;
    let one = json!({ "subtasks": [subtask("T1", "m1", json!({}))] });
    let other = json!({ "subtasks": [subtask("T1", "m2", json!({}))] });
    let (a, b) =
        tokio::join!(tool(&h.app, &run, "lead", "orchestrate", one), tool(&h.app, &run, "lead", "orchestrate", other));
    assert!(a.1 != b.1, "exactly one is refused: {a:?} {b:?}");
    let ids: Vec<String> =
        h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().subtasks.iter().map(|t| t.def.id.clone()).collect();
    assert_eq!(ids.iter().filter(|id| *id == "T1").count(), 1, "{ids:?}");

    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("T2", "m1", json!({ "deps": ["T0", "T0", "T1"] }))] }),
    )
    .await;
    assert!(!err, "{text}");
    let deps = h
        .app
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
    let (text, err) = tool(&h.app, &run, "T1", "board_post", json!({ "text": "长".repeat(8001) })).await;
    assert!(err && text.contains("8000"), "{text}");
    let (text, err) = tool(&h.app, &run, "T1", "board_post", json!({ "text": "长".repeat(8000) })).await;
    assert!(!err, "{text}");
    let subtasks: Vec<Value> = (0..9).map(|i| json!({ "title": format!("部分 {i}") })).collect();
    let split = json!({ "text": "要拆吗", "split": { "reason": "太大", "subtasks": subtasks } });
    let (text, err) = tool(&h.app, &run, "T1", "ask", split).await;
    assert!(err && text.contains('8'), "{text}");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What submit takes: each check is named by the criterion it answers, which the agent does not
/// repeat; a handoff over the limit and a verification without a verdict go back. A result with
/// no evidence of its own keeps none: Janus does not stand in for it (TA-18).
#[tokio::test(flavor = "multi_thread")]
async fn submit_names_checks_by_criterion_and_refuses_what_it_cannot_use() {
    let h = harness(
        "submit-form",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["hold:t1-go"], "V1": ["hold:v1-go"], "T2": ["ok"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({ "accept": ["页面能打开"] })),
            subtask("V1", "m2", json!({ "verifies": "T1", "accept": ["核对 T1"] })),
            subtask("T2", "m1", json!({}))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let checks = json!([{ "passed": true, "evidence": "打开了", "method": "inspection" }]);
    let long = json!({ "summary": "做完了", "checks": checks, "handoff": "长".repeat(1201) });
    let (text, err) = tool(&h.app, &run, "T1", "submit", long).await;
    assert!(err && text.contains("handoff") && text.contains("1200"), "{text}");
    std::fs::write(h.dir.join("fake/t1-go"), "").unwrap();
    wait_until(&h.app, &run, "V1 started", |e| subtask_event(e, "attempt.started", "V1")).await;
    let (text, err) = tool(&h.app, &run, "V1", "submit", json!({ "summary": "看过了", "checks": checks })).await;
    assert!(err && text.contains("verdict"), "{text}");
    std::fs::write(h.dir.join("fake/v1-go"), "").unwrap();
    wait_until(&h.app, &run, "V1 and T2 done", |e| {
        subtask_event(e, "subtask.succeeded", "V1") && subtask_event(e, "subtask.succeeded", "T2")
    })
    .await;
    let evs = events(&h.app, &run);
    let t2 = evs.iter().find(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some("T2")).unwrap();
    assert_eq!(t2.data.as_ref().unwrap()["evidence"], json!([]));
    let criterion = |subtask: &str| {
        let e = evs
            .iter()
            .find(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some(subtask))
            .unwrap();
        e.data.as_ref().unwrap()["checks"][0]["criterion"].as_str().unwrap_or_default().to_string()
    };
    assert_eq!((criterion("T1"), criterion("V1")), ("页面能打开".to_string(), "核对 T1".to_string()));
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// One thing is handed in per turn: a result after a question replaces the question, and a
/// question after a result is refused instead of silently dropping it (TA-12).
#[tokio::test(flavor = "multi_thread")]
async fn a_question_cannot_replace_a_result_handed_in_the_same_turn() {
    let h = harness("submit-ask", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (text, err) = tool(&h.app, &run, "T1", "ask", json!({ "text": "用哪个名字？" })).await;
    assert!(!err, "{text}");
    let checks = json!([{ "passed": true, "evidence": "看过了", "method": "inspection" }]);
    let result = json!({ "summary": "做完了", "checks": checks });
    let (text, err) = tool(&h.app, &run, "T1", "submit", result).await;
    assert!(!err && text.contains("之前的提问不再转给负责人"), "{text}");
    let (text, err) = tool(&h.app, &run, "T1", "ask", json!({ "text": "还是想问一下" })).await;
    assert!(err && text.contains("已经交了结果"), "{text}");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert!(!events(&h.app, &run).iter().any(|e| e.kind.as_str() == "question.escalated"));
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's reply to a subtask that has not started waits for that subtask: the collaborator's other
/// subtask, started first, does not get it (AT-12).
#[tokio::test(flavor = "multi_thread")]
async fn a_reply_for_a_subtask_waits_for_that_subtask() {
    let h = harness("note-subtask", &[("lead", false), ("m1", true), ("m2", true)], json!({ "T1": ["hold:go"] }));
    let run = start(&h, json!([subtask("T1", "m2", json!({})), subtask("T2", "m1", json!({ "deps": ["T1"] }))])).await;
    let (text, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T2", "text": "用 alpha 命名" })).await;
    assert!(!err && text.contains("下一次开始工作"), "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T3", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T3 done", |e| subtask_event(e, "subtask.succeeded", "T3")).await;
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    wait_until(&h.app, &run, "T2 done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    // What went into each subtask's sessions: the attempt's opening prompt and later prompts.
    let prompt_of = |subtask: &str| -> String {
        events(&h.app, &run)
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
    wait_until(&h.app, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let evs = events(&h.app, &run);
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
        wait_until(&h.app, &run, "a question", |e| {
            e.iter().filter(|e| e.kind.as_str() == "question.asked" && e.subtask.as_deref() == Some("T1")).count() == i
        })
        .await;
        let (text, err) = tool(&h.app, &run, "lead", "reply", json!({ "subtask": "T1", "text": "alpha" })).await;
        assert!(!err, "{text}");
    }
    wait_until(&h.app, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let evs = events(&h.app, &run);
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
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.app, &run);
    let ts = |kind: &str| -> Vec<i64> {
        evs.iter().filter(|e| e.kind.as_str() == kind && e.subtask.as_deref() == Some("T1")).map(|e| e.ts).collect()
    };
    let (started, prompted, failed) = (ts("attempt.started"), ts("session.prompt"), ts("attempt.failed"));
    assert!(started.len() == 2 && started[1] - started[0] >= 1400, "attempts started at {started:?}");
    // The failure is on record at once, not after the pause; the next attempt waits for it.
    assert!(failed.len() == 1 && failed[0] - prompted[0] < 1000, "failed at {failed:?}, prompted at {prompted:?}");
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
    wait_until(&h.app, &run, "T1 failed once", |e| subtask_event(e, "subtask.retry_scheduled", "T1")).await;
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[尝试失败] T1"), "the lead reads the failure during the pause: {board}");
    assert!(board.contains("自动重试，不用处理"), "and that Janus retries it by itself: {board}");
    let (text, err) = tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": ["T1"], "reason": "换个做法" })).await;
    assert!(!err, "{text}");
    tokio::time::sleep(Duration::from_millis(3500)).await;
    let evs = events(&h.app, &run);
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
    wait_until(&h.app, &run, "T1 failed once", |e| subtask_event(e, "subtask.retry_scheduled", "T1")).await;
    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    app2.runs.resume_run(&run).await.unwrap();
    wait_until(&app2, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let opened: Vec<Value> = events(&app2, &run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
        .map(|e| e.data.unwrap())
        .collect();
    assert_eq!(opened.len(), 2);
    assert_eq!(opened[1]["session"], opened[0]["session"], "back into the session that broke off");
    let prompt = opened[1]["prompt"].as_str().unwrap();
    assert!(prompt.contains("上一次尝试因为") && prompt.contains("scripted failure"), "told why: {prompt}");
    finish_lead(&h);
    wait_until(&app2, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The attempts of `id` that started, each with its data.
fn started(evs: &[Event], id: &str) -> Vec<Value> {
    evs.iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some(id))
        .map(|e| e.data.clone().unwrap())
        .collect()
}

/// What followed each failed attempt of `id` (`attempt.failed` `data.next`).
fn after_failures(evs: &[Event], id: &str) -> Vec<String> {
    evs.iter()
        .filter(|e| e.kind.as_str() == "attempt.failed" && e.subtask.as_deref() == Some(id))
        .map(|e| e.data.as_ref().unwrap()["next"].as_str().unwrap().to_string())
        .collect()
}

/// An automatic retry that breaks off again before the agent did anything does not fail its
/// subtask nor count as an attempt: Janus pauses the run and tells the person why. Once they
/// continue it, the subtask goes back into the session it broke off from and finishes.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_without_progress_pauses_the_run() {
    let h =
        harness_with("retry-stuck", &[("lead", false), ("m1", true)], json!({ "T1": ["fail", "fail", "ok"] }), |c| {
            c.runs.retry_after = Duration::from_millis(300)
        });
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "the run paused", |e| has(e, "run.paused")).await;
    let evs = events(&h.app, &run);
    assert_eq!(after_failures(&evs, "T1"), ["retry", "paused"]);
    assert!(!has(&evs, "subtask.failed"), "the subtask does not fail");
    let paused = evs.iter().find(|e| e.kind.as_str() == "run.paused").unwrap();
    assert_eq!((paused.actor.as_str(), paused.to.as_deref()), ("janus", Some("user")));
    let d = paused.data.as_ref().unwrap();
    assert_eq!((d["subtask"].as_str(), d["member"].as_str()), (Some("T1"), Some("m1")));
    assert!(d["error"].as_str().unwrap().contains("scripted failure"), "{d}");
    {
        let r = h.app.runs.run(&run).unwrap();
        let st = r.hub.st.lock().unwrap();
        assert!(st.paused());
        let t = st.subtasks.iter().find(|t| t.def.id == "T1").unwrap();
        assert_eq!((t.status(), t.attempts - t.retry_base), (SubtaskStatus::Pending, 1), "not counted");
    }
    // The person hears why, with 「继续」; nothing starts meanwhile.
    let inbox = h.app.inbox(Lang::Zh, now_ms()).unwrap();
    let entry = inbox.pending.iter().find(|e| e.run == run && e.kind.as_str() == "run_paused").unwrap();
    assert!(entry.title.contains("重试时还是断了") && entry.title.contains("T1"), "{}", entry.title);
    // The lists say so too, and do not count it as at work (D1).
    let listed = h.app.listed(vec![h.app.k.db.record(&run).unwrap().unwrap()], Lang::Zh).unwrap();
    assert_eq!((listed[0].label.text.as_str(), listed[0].at_work), ("已暂停", false));
    assert!(h.app.working_teams().unwrap().is_empty(), "the sidebar does not mark its team at work");
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(started(&events(&h.app, &run), "T1").len(), 2, "paused: no attempt starts");
    act(&h, &run, json!({ "type": "resume" }));
    let listed = h.app.listed(vec![h.app.k.db.record(&run).unwrap().unwrap()], Lang::Zh).unwrap();
    assert_eq!((listed[0].label.text.as_str(), listed[0].at_work), ("干活中", true));
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let opened = started(&events(&h.app, &run), "T1");
    assert_eq!(opened.len(), 3);
    assert_eq!(opened[2]["session"], opened[0]["session"], "back into the session that broke off");
    let prompt = opened[2]["prompt"].as_str().unwrap();
    assert!(prompt.contains("上一次尝试因为"), "told why: {prompt}");
    assert!(!h.app.inbox(Lang::Zh, now_ms()).unwrap().pending.iter().any(|e| e.kind.as_str() == "run_paused"));
    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Two sessions that break off again pause the run once (A7, D9): the second only adds its
/// failure, and the run's page and inbox name both, each with why. One continue sends both back.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_session_breaking_off_adds_to_the_pause() {
    let h = harness_with(
        "retry-stuck-two",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["fail", "holdfail:t1-go", "ok"], "T2": ["fail", "holdfail:t2-go", "ok"] }),
        |c| c.runs.retry_after = Duration::from_millis(300),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.app, &run, "both retries at work", |e| started(e, "T1").len() == 2 && started(e, "T2").len() == 2)
        .await;
    std::fs::write(h.dir.join("fake/t1-go"), "").unwrap();
    wait_until(&h.app, &run, "the run paused", |e| has(e, "run.paused")).await;
    std::fs::write(h.dir.join("fake/t2-go"), "").unwrap();
    wait_until(&h.app, &run, "T2 broke off too", |e| after_failures(e, "T2").len() == 2).await;
    let evs = events(&h.app, &run);
    assert_eq!(after_failures(&evs, "T2"), ["retry", "paused"]);
    assert_eq!(evs.iter().filter(|e| e.kind.as_str() == "run.paused").count(), 1, "paused once");
    let inbox = h.app.inbox(Lang::Zh, now_ms()).unwrap();
    let entries: Vec<_> = inbox.pending.iter().filter(|e| e.run == run && e.kind.as_str() == "run_paused").collect();
    assert_eq!(entries.len(), 1, "one entry for the pause");
    assert!(entries[0].title.contains("2 个会话"), "{}", entries[0].title);
    let view = h.app.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
    let note = view.pause_note.as_ref().expect("a pause note");
    assert!(note.fix.contains("T1") && note.fix.contains("T2"), "each session with why: {}", note.fix);
    let fact = view.board.pending.iter().find(|o| o.kind == janus_model::pending::PendingKind::RunPaused).unwrap();
    assert_eq!(fact.subtasks, ["T1", "T2"]);
    act(&h, &run, json!({ "type": "resume" }));
    for t in ["T1", "T2"] {
        wait_until(&h.app, &run, "done", |e| subtask_event(e, "subtask.succeeded", t)).await;
    }
    assert!(!h.app.inbox(Lang::Zh, now_ms()).unwrap().pending.iter().any(|e| e.kind.as_str() == "run_paused"));
    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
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
        wait_until(&h.app, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
        let evs = events(&h.app, &run);
        assert_eq!(after_failures(&evs, "T1"), ["retry", "failed"], "{retry}");
        assert!(!has(&evs, "run.paused"), "{retry}");
        finish_lead(&h);
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// A restart while Janus has paused the run: it waits for the person, who still sees why Janus
/// paused it (D8), and continuing it sends the subtask back into its session with the attempt that
/// paused it still not counted.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_keeps_the_pause_and_the_uncounted_attempt() {
    let h = harness_with(
        "retry-stuck-restart",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["fail", "fail", "ok"] }),
        |c| c.runs.retry_after = Duration::from_millis(300),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "the run paused", |e| has(e, "run.paused")).await;
    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    let interrupted = events(&app2, &run).into_iter().rfind(|e| e.kind.as_str() == "run.interrupted").unwrap();
    let d = interrupted.data.unwrap();
    assert_eq!(d["after"], "janus_paused", "it waits for the person");
    assert_eq!((d["causes"][0]["subtask"].as_str(), d["causes"][0]["member"].as_str()), (Some("T1"), Some("m1")));
    // Why, on the run's page and in the inbox; not as if the person had paused it.
    let view = app2.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
    let note = view.pause_note.as_ref().expect("a pause note after the restart");
    assert!(note.title.contains("T1") && note.fix.contains("从中断处继续"), "{note:?}");
    let inbox = app2.inbox(Lang::Zh, now_ms()).unwrap();
    let entry = inbox.pending.iter().find(|e| e.run == run && e.kind.as_str() == "interrupted").unwrap();
    assert!(entry.text.contains("Janus 暂停了任务") && entry.text.contains("T1"), "{}", entry.text);
    assert!(!entry.text.contains("你暂停"), "{}", entry.text);
    let r = app2.runs.resume_run(&run).await.unwrap();
    {
        let st = r.hub.st.lock().unwrap();
        let t = st.subtasks.iter().find(|t| t.def.id == "T1").unwrap();
        assert_eq!(t.attempts - t.retry_base, 1, "the attempt that paused the run is still not counted");
    }
    wait_until(&app2, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let opened = started(&events(&app2, &run), "T1");
    assert_eq!(opened[2]["session"], opened[0]["session"], "back into the session that broke off");
    assert!(opened[2]["prompt"].as_str().unwrap().contains("上一次尝试因为"), "{}", opened[2]);
    finish_lead(&h);
    wait_until(&app2, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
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
    wait_until(&h.app, &run, "T2 failed once", |e| {
        e.iter().any(|e| e.kind.as_str() == "attempt.failed" && e.subtask.as_deref() == Some("T2"))
    })
    .await;
    let (text, err) = tool(&h.app, &run, "lead", "amend", json!({ "subtask": "T1", "text": "接口改叫 v2" })).await;
    assert!(!err && text.contains("下次尝试"), "{text}");
    wait_until(&h.app, &run, "T2 done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let evs = events(&h.app, &run);
    let second = evs
        .iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T2"))
        .nth(1)
        .map(|e| e.data.as_ref().unwrap()["prompt"].as_str().unwrap().to_string())
        .unwrap();
    assert!(second.contains("上一次尝试因为") && second.contains("接口改叫 v2"), "{second}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A retry does not go back into a session that broke off nearly full: it starts a new one with
/// the whole subtask and the reason the last attempt failed, and says why on record.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_starts_afresh_when_the_broken_session_was_full() {
    let h = harness("retry-full", &[("lead", false), ("m1", true)], json!({ "T1": ["high-ctx-fail", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.app, &run);
    let opened: Vec<&Value> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
        .map(|e| e.data.as_ref().unwrap())
        .collect();
    assert_ne!(opened[1]["session"], opened[0]["session"]);
    assert_eq!(opened[1]["continuation"]["fallback"], "context_over_75pct");
    let prompt = opened[1]["prompt"].as_str().unwrap();
    assert!(prompt.contains("scripted failure"), "the new session hears why the last attempt failed: {prompt}");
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
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let r = h.app.runs.run(&run).unwrap();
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
    h.app.sessions.emit(
        &r,
        ev(EventKind::SubtaskStalled, Actor::Janus, "T1 可能卡住了").subtask("T1").data(json!({ "idleMs": 61_000 })),
    );
    let before = r.hub.st.lock().unwrap().lead.cursor;
    h.app.runs.push_board(&r);
    assert_eq!(r.hub.st.lock().unwrap().lead.cursor, before, "nothing counts as read");
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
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
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    act(&h, &run, json!({ "type": "pause" }));
    std::fs::write(h.dir.join("fake/g1"), "").unwrap();
    wait_until(&h.app, &run, "the automatic retry", |e| subtask_event(e, "subtask.retry_scheduled", "T1")).await;
    let (text, err) = tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": ["T1"], "reason": "换个做法" })).await;
    assert!(!err, "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new", "note": "按新的思路做" })).await;
    assert!(!err, "{text}");
    act(&h, &run, json!({ "type": "resume" }));
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let opened: Vec<Value> = events(&h.app, &run)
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
    wait_until(&h.app, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    holding_lead(&h, &run);
    let live = h.app.runs.run(&run).unwrap();
    let waits = || live.hub.st.lock().unwrap().lead.waits;
    let slow = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 3 }));
    let fast = async {
        let said = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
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
    wait_until(&h.app, &run, "T1 at work", |e| subtask_event(e, "attempt.started", "T1")).await;
    let r = h.app.runs.run(&run).unwrap();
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
    let (_, err) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!err);
    let stale = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 5 }));
    let reopen = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        // Another connection is the lead's now, as when its session is opened again.
        r.hub.st.lock().unwrap().sessions.get_mut(&SessionKey::Lead).unwrap().conn = other;
        h.app.sessions.emit(
            &r,
            ev(EventKind::SubtaskStalled, Actor::Janus, "T1 可能卡住了")
                .subtask("T1")
                .data(json!({ "idleMs": 61_000 })),
        );
    };
    let ((said, err), ()) = tokio::join!(stale, reopen);
    assert!(err && !said.contains("[停滞]"), "{said}");
    r.hub.st.lock().unwrap().sessions.get_mut(&SessionKey::Lead).unwrap().conn = lead;
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[停滞]"), "the stall waits for the session that is the lead's: {board}");
    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}
