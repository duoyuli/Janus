//! The lead's goal session end to end: orchestrating through the board, resuming with it,
//! questions it leaves behind, board pushes into its turn, and a goal that does not settle or a
//! lead that falls silent.

use super::*;

/// The lead can end its goal while a collaborator still waits on a question; nobody reads
/// the board any more, so the question goes to the person and the run still finishes.
#[tokio::test(flavor = "multi_thread")]
async fn questions_left_by_the_lead_go_to_the_person() {
    let h = harness("goal-left", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    let run = h.runs.enqueue(ws_goal("定个名字")).await.unwrap();
    for _ in 0..100 {
        if h.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().mcp_token.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [{ "id": "T1", "title": "定名", "description": "定个名字", "member": "m1", "accept": ["给出一个名字"] }] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "question", |e| has(e, "question.asked")).await;
    assert!(!has(&events(&h.runs, &run), "question.escalated"), "the lead answers while it is there");

    release(&h, "lead-go", "目标已完成");
    wait_until(&h.runs, &run, "escalation", |e| has(e, "question.escalated")).await;
    let evs = events(&h.runs, &run);
    assert!(!has(&evs, "run.delivered"), "the run waits for the answer");
    let key = evs.iter().find(|e| e.kind.as_str() == "question.asked").unwrap().data.as_ref().unwrap()["key"].clone();
    act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "T1", "answer": "beta" }));
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert_eq!(evs.iter().filter(|e| e.kind.as_str() == "question.escalated").count(), 1);
    assert!(
        evs.iter().any(|e| e.kind.as_str() == "result.submitted" && e.text.contains("beta")),
        "the answer reached T1"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Goal mode survives a restart: the board's subtasks come back as they were, and the lead's own
/// session is loaded again, so it keeps everything it did. It is not given the goal again; it is
/// told where the board stands now (a subtask it had sent back and that was at work when Janus
/// stopped) and gets the message the person left meanwhile. Then it builds on the board it found.
#[tokio::test(flavor = "multi_thread")]
async fn goal_mode_resumes_the_leads_own_session() {
    let h = harness("goal-resume", &[("lead", false), ("m1", true)], json!({ "T1": ["ok", "hold:t1-go"] }));
    // Left over from earlier work: not this run's change.
    std::fs::write(h.repo.join("leftover.txt"), "old\n").unwrap();
    let run = h.runs.enqueue(ws_goal("两步完成")).await.unwrap();
    let calls = h.dir.join("fake/calls.log");
    let logged = |needle: &'static str| {
        let calls = calls.clone();
        async move {
            for _ in 0..100 {
                let log = std::fs::read_to_string(&calls).unwrap_or_default();
                if let Some(line) = log.lines().find(|l| l.contains(needle)) {
                    return line.to_string();
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            panic!("not logged: {needle}");
        }
    };
    logged("goal 两步完成").await;
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [{ "id": "T1", "title": "第一步", "description": "做第一步", "member": "m1", "accept": ["第一步完成"] }] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    assert!(
        !events(&h.runs, &run).iter().any(|e| e.kind.as_str() == "output.created" && e.text.contains("T1-a1.diff")),
        "T1 changed nothing"
    );
    let lead_sid = events(&h.runs, &run)
        .iter()
        .find_map(|e| (e.actor == "lead").then(|| e.data.as_ref()?["session"].as_str().map(str::to_owned)).flatten())
        .unwrap();
    // The lead sends T1 back, and the person leaves it a message while it works.
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "new", "note": "按新要求再做一遍" }] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T1 again", |e| {
        e.iter()
            .any(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1") && e.attempt == Some(2))
    })
    .await;
    // At work: stopped before it read the prompt, its agent would not know the session's subtask.
    wait_logged(&h, "T1 hold:t1-go").await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "先别急着交付" }));

    // The process goes away while the lead and T1 are still working.
    stop_runs(&h.runs).await;
    let runs2 = served_runs(&h.dir, |_| {});
    runs2.recover().unwrap();
    runs2.sessions.recover().unwrap();
    runs2.resume_run(&run).await.unwrap();
    let evs = events(&runs2, &run);
    let recovered = evs.iter().rev().find(|e| e.kind.as_str() == "run.recovered").unwrap();
    assert_eq!(recovered.data.as_ref().unwrap()["subtasks"][0]["status"], "pending");

    // Its own session, loaded with the layer it had: no new collaboration text, no second /goal.
    let resumed = logged("lead resumed").await;
    assert!(resumed.starts_with(&format!("lead resumed {lead_sid} ")), "{resumed}");
    for told in [
        "T1 (m1): 第一步",
        "你把它发回返工（session=new）；你的说明：按新要求再做一遍",
        "Janus 停下时它正在工作，会打开自己原来的会话接着做",
        "之前一次尝试的结果：T1 完成",
        "用户补充的信息",
        "先别急着交付",
    ] {
        assert!(resumed.contains(told), "{told}: {resumed}");
    }
    let log = h.calls();
    assert!(log.contains(&format!("load {lead_sid}")), "{log}");
    // Loaded with the very layer it opened with: nothing new is put in.
    let layer = |how: &str| {
        let head = format!("layer {how} {lead_sid} ");
        log.lines().find_map(|l| l.strip_prefix(head.as_str())).map(str::to_owned)
    };
    assert_eq!(layer("load"), layer("new"));
    assert!(!log.contains("collaboration ok resumed"), "{log}");
    assert_eq!(log.matches("goal 两步完成").count(), 1, "the goal is not set again: {log}");
    let evs = events(&runs2, &run);
    let restart = evs.iter().rposition(|e| e.kind.as_str() == "run.recovered").unwrap();
    let after = &evs[restart..];
    assert!(after.iter().any(|e| e.kind.as_str() == "session.prompt"
        && e.data.as_ref().is_some_and(|d| d["channel"] == "resume" && d["session"] == lead_sid.as_str())));
    assert!(!after.iter().any(|e| e.kind.as_str() == "session.prompt"
        && e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration" || d["channel"] == "goal")));
    assert!(after.iter().any(|e| e.kind.as_str() == "member.status" && e.text.contains("恢复了原来的会话")));

    // It builds on the board it found.
    std::fs::write(h.dir.join("fake/t1-go"), "").unwrap();
    wait_until(&runs2, &run, "T1 done again", |e| {
        e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count() == 2
    })
    .await;
    let (text, err) = tool(&runs2, &run, "lead", "orchestrate", json!({ "subtasks": [{ "id": "T2", "title": "第二步", "description": "做第二步", "member": "m1", "deps": ["T1"], "accept": ["第二步完成"] }] })).await;
    assert!(!err, "{text}");
    wait_until(&runs2, &run, "T2", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let (board, _) = tool(&runs2, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[完成] T2"), "only what is new: {board}");
    release(&h, "lead-go", "两步都完成了");
    wait_delivered(&runs2, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose agent takes steering hears about a collaborator's question while it works,
/// without calling `wait`: one board push steered into its turn, recorded in its session and
/// counted as seen. A message the person steers in is marked delivered once the agent says it
/// applied it.
#[tokio::test(flavor = "multi_thread")]
async fn board_events_are_pushed_into_a_steerable_lead() {
    let h = harness("push", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }));
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    for _ in 0..100 {
        let log = h.calls();
        if log.contains("steer [Janus 看板推送]") && log.contains("[提问] T1") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let log = h.calls();
    assert!(log.contains("steer [Janus 看板推送]") && log.contains("[提问] T1"), "{log}");
    let evs = events(&h.runs, &run);
    assert!(evs.iter().any(|e| e.kind.as_str() == "session.prompt"
        && e.to.as_deref() == Some("lead")
        && e.data.as_ref().is_some_and(|d| d["channel"] == "board")));
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!board.contains("[提问]"), "a pushed entry does not come again: {board}");

    // The person steers into the lead's turn: routed at once, delivered when applied.
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "先处理 T1 的提问" }));
    let id = events(&h.runs, &run).into_iter().rev().find(|e| e.kind.as_str() == "user.message").unwrap().data.unwrap()
        ["id"]
        .as_str()
        .unwrap()
        .to_string();
    let with = |e: &Event, kind: &str| {
        e.kind == kind
            && e.data.as_ref().is_some_and(|d| {
                d["id"] == id.as_str() || d["ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v == id.as_str()))
            })
    };
    wait_until(&h.runs, &run, "steered and applied", |e| {
        e.iter().any(|e| with(e, "message.routed") && e.data.as_ref().unwrap()["delivery"] == "steer")
            && e.iter().any(|e| with(e, "message.delivered") && e.data.as_ref().unwrap()["applied"] == true)
    })
    .await;

    answer_question(&h.runs, &run, "T1", "alpha").await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose goal never settles by itself (Claude Code whose own check does not run) is
/// asked once its session goes quiet; it confirms, Janus clears the goal, and the run delivers
/// with the lead's summary.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_that_never_settles_is_confirmed_with_the_lead() {
    let h = harness_with("goalsettle", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.goal_settle = Duration::from_secs(1)
    });
    std::fs::write(h.dir.join("fake/goal-sticky"), "").unwrap();
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_until(&h.runs, &run, "goal active", |e| {
        e.iter().any(|e| e.kind.as_str() == "goal.status" && e.data.as_ref().unwrap()["status"] == "active")
    })
    .await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let calls = h.calls();
    assert!(calls.contains("goal check") && calls.contains("goal clear"), "{calls}");
    let evs = events(&h.runs, &run);
    assert!(
        evs.iter().any(|e| e.kind.as_str() == "session.prompt" && e.data.as_ref().unwrap()["channel"] == "goal_check")
    );
    let delivered = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap();
    assert!(
        !delivered.data.as_ref().unwrap().to_string().contains("GOAL_DONE"),
        "the marker is not part of the summary: {}",
        delivered.data.as_ref().unwrap()
    );
    assert!(delivered.data.as_ref().unwrap()["summary"].as_str().unwrap().starts_with("目标已完成"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the person says while a request of the goal's waits goes in once that is answered, also when the lead's turn
/// ended meanwhile: not when the goal settles.
#[tokio::test(flavor = "multi_thread")]
async fn what_waited_for_an_answer_goes_in_while_the_goal_goes_on() {
    let h = harness_with("goal-answered", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.goal_settle = Duration::from_secs(600)
    });
    for file in ["goal-sticky", "goal-asks"] {
        std::fs::write(h.dir.join("fake").join(file), "").unwrap();
    }
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_until(&h.runs, &run, "asked", |e| has(e, "approval.requested")).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "先看测试" }));
    let routed = |e: &Event| e.kind == "message.routed" && e.data.as_ref().is_some_and(|d| d["delivery"] == "queued");
    wait_until(&h.runs, &run, "queued", |e| e.iter().any(routed)).await;
    finish_lead(&h);
    wait_until(&h.runs, &run, "its turn over", |e| has(e, "member.message")).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let asked = events(&h.runs, &run).into_iter().find(|e| e.kind == "approval.requested").unwrap();
    let key = asked.data.unwrap()["key"].clone();
    act(&h, &run, json!({ "type": "approve", "member": "lead", "key": key, "allow": true, "option": "a1" }));
    let went_in = || has(&events(&h.runs, &run), "message.delivered");
    assert!(settle(&h.runs, Duration::from_secs(10), went_in).await, "it waits for the goal to settle");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The harness of a lead whose goal never settles by itself, asked after a second of quiet and
/// answering the asks as `answers` says; `files` are the fake agent's other flags.
fn sticky(name: &str, script: Value, answers: Value, files: &[&str]) -> Harness {
    let h = harness_with(name, &[("lead", false), ("m1", true)], script, |c| {
        c.sessions.goal_settle = Duration::from_secs(1)
    });
    for f in ["goal-sticky"].iter().chain(files) {
        std::fs::write(h.dir.join("fake").join(f), "").unwrap();
    }
    std::fs::write(h.dir.join("fake/goal-answers.json"), answers.to_string()).unwrap();
    h
}

fn goal_checks(h: &Harness) -> usize {
    h.calls().lines().filter(|l| *l == "goal check").count()
}

fn delivered_headline(h: &Harness, run: &str) -> String {
    let evs = events(&h.runs, run);
    let d = evs.iter().find(|e| e.kind == "run.delivered").unwrap().data.clone().unwrap();
    assert!(!d.to_string().contains("GOAL_DONE"), "{d}");
    d["headline"].as_str().unwrap_or_default().to_string()
}

/// A lead that answers the ask with something else first and confirms in a turn of its own a while
/// later is done all the same: it is not asked again.
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmation_in_a_later_turn_of_its_own_ends_the_goal() {
    let answers = json!([{ "say": "我再核对一下。", "then": "核对过了。\n\nGOAL_DONE\n\n## 结论\n可以交付。" }]);
    let h = sticky("goalsettle-later", json!({}), answers, &[]);
    release(&h, "lead-go", "先说到这里。");
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_delivered(&h.runs, &run).await;
    assert_eq!(goal_checks(&h), 1, "{}", h.calls());
    assert_eq!(delivered_headline(&h, &run), "可以交付。");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead that confirms and then, before its turn ends, finds that it is not done after all is not taken at its first
/// word: it is asked again.
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmation_taken_back_in_the_same_turn_ends_nothing() {
    let answers = json!([
        { "say": "GOAL_DONE\n\n## 结论\n可以交付。", "more": "还有一个测试没过，我先改。" },
        "GOAL_DONE\n## 结论\n这次都过了。",
    ]);
    let h = sticky("goalsettle-back", json!({}), answers, &[]);
    release(&h, "lead-go", "先说到这里。");
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_delivered(&h.runs, &run).await;
    assert_eq!(goal_checks(&h), 2, "{}", h.calls());
    assert_eq!(delivered_headline(&h, &run), "这次都过了。");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Asked as often as it is in a row and getting nowhere, a lead is asked anew once the work it
/// handed out is over: the run does not wait for a restart or the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_is_asked_anew_once_its_board_comes_to_rest() {
    let not_yet = "还差 T1 的结果。";
    let answers = json!([not_yet, not_yet, not_yet, "GOAL_DONE\n## 结论\nT1 也好了。"]);
    let h = sticky("goalsettle-anew", json!({ "T1": ["hold:t1-go"] }), answers, &[]);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    release(&h, "lead-go", "派出去了。");
    wait_until(&h.runs, &run, "three asks", |_| goal_checks(&h) == 3).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(goal_checks(&h), 3, "no more while T1 is at work");
    release(&h, "t1-go", "");
    wait_delivered(&h.runs, &run).await;
    assert_eq!(goal_checks(&h), 4);
    assert_eq!(delivered_headline(&h, &run), "T1 也好了。");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead quiet in a turn that never comes back, with nothing at work on its board, is asked in
/// that turn; confirming there is enough. While a subtask is at work it is left alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_silent_in_its_turn_is_asked_in_it() {
    let answers = json!(["GOAL_DONE\n## 结论\n早就好了。"]);
    let h = sticky("goalsettle-inturn", json!({ "T1": ["hold:t1-go"] }), answers, &["steer"]);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(goal_checks(&h), 0, "T1 is at work");
    release(&h, "t1-go", "");
    wait_delivered(&h.runs, &run).await;
    assert_eq!(goal_checks(&h), 1, "{}", h.calls());
    assert_eq!(delivered_headline(&h, &run), "早就好了。");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The board is looked at when the lead would be asked, not only when its quiet began: work handed
/// out since then leaves it alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_quiet_since_before_its_board_went_to_work_is_not_asked() {
    let h = sticky("goalsettle-since", json!({ "T1": ["hold:t1-go"] }), json!(["GOAL_DONE"]), &["steer"]);
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_until(&h.runs, &run, "the goal under way", |e| has(e, "goal.status")).await;
    // Its quiet is being timed by now, and is long enough two seconds after it began.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let work = json!({ "subtasks": [subtask("T1", "m1", json!({}))] });
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", work).await;
    assert!(!err, "{text}");
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(goal_checks(&h), 0, "T1 is at work");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A prompt whose answer got lost, its session idle: Janus's ask goes in as a prompt of its own.
/// A lead that gets nowhere even then is reported to the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_turn_is_asked_with_a_prompt_and_then_reported() {
    let h = sticky("goalsettle-lost", json!({}), json!(["GOAL_DONE\n## 结论\n好了。"]), &["steer", "goal-hangs"]);
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_delivered(&h.runs, &run).await;
    assert_eq!(delivered_headline(&h, &run), "好了。");
    let _ = std::fs::remove_dir_all(&h.dir);

    let h = harness_with("goalsettle-stuck", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.goal_settle = Duration::from_millis(500);
        c.sessions.stall_after = Duration::from_secs(4);
    });
    for f in ["goal-hangs", "steer"] {
        std::fs::write(h.dir.join("fake").join(f), "").unwrap();
    }
    std::fs::write(h.dir.join("fake/goal-answers.json"), json!(["还差一点。"]).to_string()).unwrap();
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_until(&h.runs, &run, "told the person", |e| has(e, "lead.stalled")).await;
    assert_eq!(goal_checks(&h), 3, "Janus asked first: {}", h.calls());
    assert!(!has(&events(&h.runs, &run), "run.delivered"));
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A bare confirmation means the last report, not the word in between that everything is handed in.
#[tokio::test(flavor = "multi_thread")]
async fn a_bare_confirmation_goes_back_past_later_words_to_the_report() {
    let answers = json!([{ "say": "报告已经交了。", "then": "在等 Janus 挑错。" }, "GOAL_DONE"]);
    let h = sticky("goalsettle-past", json!({}), answers, &[]);
    release(&h, "lead-go", "## 结论\n报告在这里。");
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_delivered(&h.runs, &run).await;
    assert_eq!(delivered_headline(&h, &run), "报告在这里。");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead that shows no sign of work is reported to the person, once, and the report is
/// withdrawn when it moves again.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_lead_is_reported_to_the_person() {
    let h = harness_with("leadstall", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.stall_after = Duration::from_secs(1)
    });
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    let stalls = |e: &[Event], resolved: bool| {
        e.iter()
            .filter(|e| {
                e.kind.as_str() == "lead.stalled"
                    && e.to.as_deref() == Some("user")
                    && (e.data.as_ref().unwrap()["resolved"] == true) == resolved
            })
            .count()
    };
    wait_until(&h.runs, &run, "lead stall", |e| stalls(e, false) > 0).await;
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(stalls(&events(&h.runs, &run), false), 1, "one report per quiet spell");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    assert_eq!(stalls(&events(&h.runs, &run), true), 1, "withdrawn once the lead moves");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose agent dies in the middle of its goal goes back into its own session after a pause,
/// told what broke it off and where the board stands, and carries the goal to delivery.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_breaks_off_goes_back_into_its_session() {
    let h = harness_with("lead-reopen", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.runs.retry_after = Duration::from_millis(300)
    });
    std::fs::write(h.dir.join("fake/lead-exit"), "").unwrap();
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_until(&h.runs, &run, "the lead reopened", |e| has(e, "lead.failed")).await;
    for _ in 0..100 {
        if h.calls().contains("lead resumed") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let log = h.calls();
    let failed = events(&h.runs, &run).into_iter().find(|e| e.kind == "lead.failed").unwrap();
    assert_eq!(failed.data.as_ref().unwrap()["next"], "reopen");
    let sid = events(&h.runs, &run)
        .iter()
        .find_map(|e| (e.actor == "lead").then(|| e.data.as_ref()?["session"].as_str().map(str::to_owned)).flatten())
        .unwrap();
    assert!(log.contains(&format!("load {sid}")), "the lead's own session is loaded again: {log}");
    let resumed = log.lines().find(|l| l.starts_with("lead resumed")).unwrap();
    assert!(resumed.contains("你推进这个目标时会话中断了") && resumed.contains("协作者一直在工作"), "{resumed}");
    assert_eq!(log.matches("goal 测试").count(), 1, "the goal is not given again");
    finish_lead(&h);
    wait_until(&h.runs, &run, "delivered", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead that only thinks before breaking off again, the same way every time, is reopened a few
/// times and then the run pauses for the person, instead of reopening it forever.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_only_thinks_before_breaking_off_pauses_the_run() {
    let h = harness_with("lead-thinks-dies", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.runs.retry_after = Duration::from_millis(200)
    });
    std::fs::write(h.dir.join("fake/lead-thinks-dies"), "").unwrap();
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_until(&h.runs, &run, "the run paused", |e| has(e, "run.paused")).await;
    let evs = events(&h.runs, &run);
    let failed: Vec<&Event> = evs.iter().filter(|e| e.kind == "lead.failed").collect();
    let next: Vec<&str> = failed.iter().map(|e| e.data.as_ref().unwrap()["next"].as_str().unwrap()).collect();
    // Broken off on its goal, then three reopens that only thought.
    assert_eq!(next, ["reopen", "reopen", "reopen", "pause"]);
    assert!(failed[3].text.contains("连续 3 次只思考"), "{}", failed[3].text);
    assert!(evs.iter().filter(|e| e.kind == "member.thought" && e.actor == "lead").count() >= 4);
    assert_eq!(status(&h.runs, &run), "running");
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose agent turns `/goal` away is not reopened: the run fails and waits for the person.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_that_refuses_the_goal_stops() {
    let h = harness("lead-refuses", &[("lead", false), ("m1", true)], json!({}));
    std::fs::write(h.dir.join("fake/goal-refuse"), "").unwrap();
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_status(&h.runs, &run, "failed").await;
    let evs = events(&h.runs, &run);
    let failed = evs.iter().find(|e| e.kind == "lead.failed").unwrap();
    assert_eq!(failed.data.as_ref().unwrap()["next"], "stop");
    assert!(!has(&evs, "run.paused"));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A round after delivery is watched like the goal: a lead that goes quiet in it is reported to the
/// person even though no subtask runs (TA-09).
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_silent_in_a_round_after_delivery_is_reported() {
    let h = harness_with(
        "leadstall-round",
        &[("lead", false), ("m1", true)],
        json!({ "unknown": ["hold:round-go"] }),
        |c| c.sessions.stall_after = Duration::from_secs(1),
    );
    finish_lead(&h);
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_delivered(&h.runs, &run).await;
    let stalls = |e: &[Event]| {
        e.iter().filter(|e| e.kind.as_str() == "lead.stalled" && e.data.as_ref().unwrap()["resolved"] != true).count()
    };
    let before = stalls(&events(&h.runs, &run));
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再做一件事" }));
    wait_until(&h.runs, &run, "a stall in the round", |e| stalls(e) > before).await;
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose last reply already was its report confirms with the marker alone: the delivery
/// keeps that report, not the bare marker (TA-05).
#[tokio::test(flavor = "multi_thread")]
async fn a_bare_confirmation_keeps_the_report_before_it() {
    let h = harness_with("goalsettle-bare", &[("lead", false), ("m1", true)], json!({}), |c| {
        c.sessions.goal_settle = Duration::from_secs(1)
    });
    std::fs::write(h.dir.join("fake/goal-sticky"), "").unwrap();
    std::fs::write(h.dir.join("fake/goal-check-bare"), "").unwrap();
    release(&h, "lead-go", "## 结论\n目标已完成，报告在这里");
    let run = h.runs.enqueue(ws_goal("测试")).await.unwrap();
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert_eq!(d["headline"], "目标已完成，报告在这里", "{d}");
    assert!(!d.to_string().contains("GOAL_DONE"), "{d}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A collaborator's question that came in while the lead's session was away (broken off, the run
/// paused until the person continues it) still reaches the lead once it is back: the board is not
/// skipped to the latest event when it reopens.
#[tokio::test(flavor = "multi_thread")]
async fn a_reopened_lead_reads_what_came_in_while_it_was_away() {
    let h = harness_with("lead-away-question", &[("lead", false), ("m1", true)], json!({ "T1": ["ask", "ok"] }), |c| {
        c.runs.retry_after = Duration::from_millis(300)
    });
    std::fs::write(h.dir.join("fake/lead-dies"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 asked and the run paused", |e| {
        subtask_event(e, "question.asked", "T1") && has(e, "run.paused")
    })
    .await;
    std::fs::remove_file(h.dir.join("fake/lead-dies")).unwrap();
    act(&h, &run, json!({ "type": "resume" }));
    assert!(settle(&h.runs, Duration::from_secs(30), || h.calls().contains("lead resumed")).await, "{}", h.calls());
    let resumed = h.calls().lines().find(|l| l.starts_with("lead resumed")).unwrap().to_string();
    assert!(resumed.contains("下一次 wait"), "{resumed}");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[提问]") && board.contains("T1"), "the question waits for the lead: {board}");
    answer_question(&h.runs, &run, "T1", "用方案A").await;
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What came in after the lead last read the board, before Janus restarted, reaches it after the
/// restart: where it read to is kept with the run, and what it read before stays read.
#[tokio::test(flavor = "multi_thread")]
async fn a_restarted_lead_reads_from_where_it_left_the_board() {
    let h = harness_with(
        "lead-read-restart",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["ok"], "T2": ["fail", "work-fail"] }),
        |c| c.runs.retry_after = Duration::from_millis(300),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("T1"), "{board}");
    // Read up to here. T2 then fails for good, and Janus stops before the lead reads again.
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T2", "m2", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    stop_runs(&h.runs).await;
    let runs2 = served_runs(&h.dir, |_| {});
    runs2.recover().unwrap();
    runs2.sessions.recover().unwrap();
    runs2.resume_run(&run).await.unwrap();
    let (board, _) = tool(&runs2, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[失败]") && board.contains("T2"), "what came in before the restart: {board}");
    assert!(!board.contains("T1「"), "what the lead read before stays read: {board}");
    runs2.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A new goal set while the lead's session is away (the run paused after it broke off) goes to it
/// once it is back as its own `/goal`, alone: after the resume prompt in its own session, or as
/// the new session's goal. It is never words in the resume prompt or in the collaboration text.
#[tokio::test(flavor = "multi_thread")]
async fn a_goal_set_while_the_lead_is_away_goes_in_as_its_goal_command() {
    for load in [true, false] {
        let name = if load { "lead-away-goal-load" } else { "lead-away-goal-new" };
        let h = harness_with(name, &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }), |c| {
            c.runs.retry_after = Duration::from_millis(300)
        });
        if !load {
            std::fs::write(h.dir.join("fake/no-load"), "").unwrap();
        }
        std::fs::write(h.dir.join("fake/lead-dies"), "").unwrap();
        let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
        wait_until(&h.runs, &run, "the run paused", |e| has(e, "run.paused")).await;
        // The last goal replaces an earlier one.
        act(&h, &run, json!({ "type": "goal", "text": "先做乘法" }));
        act(&h, &run, json!({ "type": "goal", "text": "只加除法" }));
        std::fs::remove_file(h.dir.join("fake/lead-dies")).unwrap();
        act(&h, &run, json!({ "type": "resume" }));
        let given = settle(&h.runs, Duration::from_secs(30), || h.calls().lines().any(|l| l == "goal 只加除法")).await;
        let prompts: Vec<String> = events(&h.runs, &run)
            .iter()
            .filter(|e| e.kind.as_str() == "session.prompt" && e.to.as_deref() == Some("lead"))
            .map(|e| e.data.as_ref().unwrap()["prompt"].to_string())
            .collect();
        assert!(given, "the new goal as the agent's own /goal (load: {load}): {prompts:#?}");
        let log = h.calls();
        assert!(!log.lines().any(|l| l.starts_with("lead resumed") && l.contains("/goal")), "{log}");
        assert!(!log.contains("先做乘法"), "{log}");
        // Only the goal prompt itself carries it.
        for e in events(&h.runs, &run).iter().filter(|e| e.kind.as_str() == "session.prompt") {
            let d = e.data.as_ref().unwrap();
            if d["prompt"].as_str().unwrap_or_default().contains("/goal ") && d["channel"] != "goal" {
                panic!("a goal inside other words: {d}");
            }
            if d["prompt"].as_str().unwrap_or_default().contains("/goal 只加除法") {
                assert_eq!(d["channel"], "goal", "{d}");
            }
        }
        finish_lead(&h);
        wait_delivered(&h.runs, &run).await;
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// A lead that comes back in a new session after a restart pursues the goal the person set last,
/// not the one the run started with.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_session_pursues_the_goal_set_last() {
    let h = harness("lead-goal-new-session", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    assert!(settle(&h.runs, Duration::from_secs(30), || h.calls().contains("goal 测试")).await, "{}", h.calls());
    act(&h, &run, json!({ "type": "goal", "text": "只加除法" }));
    let given = || h.calls().lines().filter(|l| *l == "goal 只加除法").count();
    assert!(settle(&h.runs, Duration::from_secs(30), || given() == 1).await, "{}", h.calls());
    stop_runs(&h.runs).await;
    std::fs::write(h.dir.join("fake/no-load"), "").unwrap();
    let runs2 = served_runs(&h.dir, |_| {});
    runs2.recover().unwrap();
    runs2.sessions.recover().unwrap();
    runs2.resume_run(&run).await.unwrap();
    assert!(settle(&runs2, Duration::from_secs(30), || given() == 2).await, "{}", h.calls());
    runs2.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead whose agent does not go back into its session right now keeps it: the run pauses on what went
/// wrong, no new session opens, and continuing goes back into the one there was. One whose agent has it no
/// more goes on in a new session, and the person reads why.
#[tokio::test(flavor = "multi_thread")]
async fn a_lead_gives_up_its_session_only_when_it_is_gone() {
    let members = [("lead", false), ("m1", true)];
    let h = harness_with("lead-keeps-session", &members, json!({ "T1": ["ok"] }), |c| {
        c.runs.retry_after = Duration::from_millis(100)
    });
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let sessions = || -> Vec<String> {
        let evs = events(&h.runs, &run);
        let lead = evs.iter().filter(|e| e.actor == "lead" && e.subtask.is_none());
        lead.filter_map(|e| e.data.as_ref()?["session"].as_str().map(str::to_owned)).collect()
    };
    let first = sessions().pop().unwrap();
    let kill = async || {
        let live = h.runs.run(&run).unwrap();
        let conn = live.hub.st.lock().unwrap().sessions.get(&SessionKey::Lead).map(|s| s.conn.clone());
        conn.unwrap().kill().await;
    };
    let fail_load = h.dir.join("fake/fail-load");
    std::fs::write(&fail_load, json!({ "code": -32000, "message": "Authentication required" }).to_string()).unwrap();
    kill().await;
    wait_until(&h.runs, &run, "the run paused", |e| has(e, "run.paused")).await;
    let evs = events(&h.runs, &run);
    assert!(data_of(&evs, "lead.failed").iter().any(|d| d["error"].to_string().contains("Authentication")));
    assert!(sessions().iter().all(|s| *s == first) && !has(&evs, "session.replaced"), "{:?}", sessions());

    std::fs::remove_file(&fail_load).unwrap();
    act(&h, &run, json!({ "type": "resume" }));
    let back = format!("lead resumed {first}");
    assert!(settle(&h.runs, Duration::from_secs(30), || h.calls().contains(&back)).await, "{}", h.calls());

    std::fs::write(&fail_load, "").unwrap();
    kill().await;
    wait_until(&h.runs, &run, "paused again", |e| count(e, "run.paused") == 2).await;
    act(&h, &run, json!({ "type": "resume" }));
    wait_until(&h.runs, &run, "a new session", |e| has(e, "session.replaced")).await;
    let why = data_of(&events(&h.runs, &run), "session.replaced").pop().unwrap();
    assert_eq!((&why["why"], &why["earlier"]), (&json!("gone"), &json!(first)));
    assert!(sessions().last().is_some_and(|s| *s != first), "{:?}", sessions());
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
