//! Rework: continuing a session (and falling back when it cannot be), sending a subtask back into
//! its own, a rework across a restart and what it names downstream. What a critique sends back is in
//! `critique`.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::RecordKind;

/// A subtask that continues another works in its session, with what its other upstream subtasks hand on:
/// their results go in its prompt whole. Someone else cannot continue it.
#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_continues_the_session_of_the_one_it_names() {
    let h = harness(
        "collab-continue",
        &[("lead", false), ("m1", true), ("m2", false)],
        json!({ "T1": ["ok"], "T2": ["interface"], "T3": ["ok"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 and T2 done", |e| {
        subtask_event(e, "subtask.succeeded", "T1") && subtask_event(e, "subtask.succeeded", "T2")
    })
    .await;
    let bad = json!({ "subtasks": [subtask("BAD", "m2", json!({ "continues": "T1" }))] });
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", bad).await;
    assert!(err && text.contains("同一个协作者"), "{text}");
    let t3 = subtask("T3", "m1", json!({ "continues": "T1", "deps": ["T2"], "accept": ["空输入返回错误"] }));
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [t3] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T3 done", |e| subtask_event(e, "subtask.succeeded", "T3")).await;

    let evs = events(&h.runs, &run);
    let (t1, t3) = (started(&evs, "T1", 1), started(&evs, "T3", 1));
    assert_eq!(t3["session"], t1["session"], "T3 is in T1's session");
    assert_eq!(t3["continuation"]["loaded"], true, "{t3}");
    let prompt = t3["prompt"].as_str().unwrap();
    assert!(prompt.starts_with("你在子任务 T1 的原会话中继续工作") && prompt.contains("空输入返回错误"), "{prompt}");
    assert!(prompt.contains("接口签名：parse(input: &str)"), "{prompt}");
    assert!(h.calls().contains(&format!("load {}", t1["session"].as_str().unwrap())), "{}", h.calls());
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What attempt `n` of `id` started with (`attempt.started` data).
fn started(evs: &[Event], id: &str, n: i64) -> Value {
    evs.iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some(id) && e.attempt == Some(n))
        .and_then(|e| e.data.clone())
        .unwrap_or_else(|| panic!("{id} attempt {n} did not start"))
}

/// The lead sends a subtask back to its own session with a note: no new subtask, the note arrives
/// verbatim, and the lead must name the session.
#[tokio::test(flavor = "multi_thread")]
async fn rework_goes_back_into_the_original_session() {
    let h = harness("collab-rework", &[("lead", false), ("m1", true)], json!({ "T1": ["ok", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({ "accept": ["parse 接口完整"] }))])).await;
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    for one in [json!({ "id": "T1" }), json!({ "id": "T1", "session": "keep" })] {
        let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({ "redo": [one] })).await;
        assert!(err && text.contains("session"), "{text}");
    }
    let one = json!({ "id": "T1", "session": "continue", "note": "空输入按 ParseError 处理" });
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({ "redo": [one] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T1 done again", |e| {
        e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count() == 2
    })
    .await;
    let evs = events(&h.runs, &run);
    let (a, b) = (started(&evs, "T1", 1), started(&evs, "T1", 2));
    assert_eq!(b["session"], a["session"], "the rework is in T1's own session");
    assert_eq!(b["continuation"], json!({ "from": "T1", "session": a["session"], "loaded": true }));
    assert_eq!(b["reopen"], json!({ "reason": "lead.retry", "session": "continue" }));
    let prompt = b["prompt"].as_str().unwrap();
    assert!(prompt.starts_with("负责人让你在原来的会话中接着做子任务 T1"), "{prompt}");
    assert!(prompt.contains("空输入按 ParseError 处理"), "{prompt}");
    assert!(!prompt.contains("你是 Janus 项目中的"), "the session already has the subtask: {prompt}");
    assert_eq!(count(&evs, "orchestration.accepted"), 1, "no new subtask for the rework");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Sending a finished subtask back does not leave what already took its old result unnoticed: a
/// running downstream subtask is told its upstream is being reworked, and the lead's reply names
/// both it and the downstream subtask that already finished on the old result. Neither is redone
/// or stopped: that stays the lead's call.
#[tokio::test(flavor = "multi_thread")]
async fn a_rework_names_the_subtasks_built_on_the_old_result() {
    let h = harness(
        "collab-rework-takers",
        &[("lead", false), ("m1", true), ("m2", true), ("m3", true)],
        json!({ "T1": ["ok", "ok"], "T2": ["ok"], "T3": ["slow", "ok"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({})),
            subtask("T2", "m2", json!({ "deps": ["T1"] })),
            subtask("T3", "m3", json!({ "deps": ["T1"] }))
        ]),
    )
    .await;
    wait_until(&h.runs, &run, "T2 done, T3 running", |e| {
        subtask_event(e, "subtask.succeeded", "T2") && subtask_event(e, "attempt.started", "T3")
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "continue", "note": "再做一次" }] }),
    )
    .await;
    assert!(!err, "{text}");
    assert!(text.contains("T3 正在基于 T1 的旧结果执行"), "{text}");
    assert!(text.contains("T2 已经基于 T1 的旧结果完成"), "{text}");
    wait_until(&h.runs, &run, "T1 reworked and T3 done", |e| {
        subtask_event(e, "subtask.succeeded", "T3")
            && e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count()
                == 2
    })
    .await;
    let evs = events(&h.runs, &run);
    let told: Vec<&Value> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "user.message" && e.subtask.as_deref() == Some("T3"))
        .filter_map(|e| e.data.as_ref())
        .collect();
    assert_eq!(told.len(), 1, "the running downstream subtask is told");
    assert!(told[0]["text"].as_str().unwrap().contains("上游子任务 T1 正在返工"));
    assert_eq!(told[0]["upstream"], json!({ "subtask": "T1", "change": "reworked" }));
    assert!(
        !evs.iter().any(|e| e.kind.as_str() == "subtask.reopened" && e.subtask.as_deref() == Some("T2")),
        "the finished downstream subtask is not redone without the lead"
    );
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead asks to continue the session of a subtask that never opened one (cancelled before it
/// started): the reply says a new session opens, and the attempt records why it is a new one.
#[tokio::test(flavor = "multi_thread")]
async fn continuing_a_subtask_that_never_had_a_session_says_so() {
    let h = harness("collab-no-session", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"], "T2": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    for id in ["T2", "T1"] {
        let (text, err) = tool(&h.runs, &run, "lead", "stop", json!({ "id": id, "reason": "先停下" })).await;
        assert!(!err, "{text}");
    }
    wait_until(&h.runs, &run, "T1 stopped", |e| subtask_event(e, "subtask.skipped_by_decision", "T1")).await;
    assert!(!subtask_event(&events(&h.runs, &run), "attempt.started", "T2"), "T2 never started");
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T2", "session": "continue", "note": "再做一次" }] }),
    )
    .await;
    assert!(!err && text.contains("它之前没有开过会话，所以在新会话里开始"), "{text}");
    wait_until(&h.runs, &run, "T2 done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let started = events(&h.runs, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T2"))
        .and_then(|e| e.data)
        .unwrap();
    assert_eq!(
        started["continuation"],
        json!({ "from": "T2", "loaded": false, "fallback": "no_session" }),
        "{started}"
    );
    assert!(started["prompt"].as_str().unwrap().contains("你的子任务 T2"), "a new session gets the whole subtask");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Sending a finished subtask back is checked as handing out one is: a subtask handed out after it
/// finished that owns the same files and is still at work makes the retry refused, saying how to
/// go on; once that one has ended the retry goes ahead.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_that_would_share_owned_files_with_open_work_is_refused() {
    let h = harness(
        "rework-owns",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["ok"], "U1": ["hold:u1-go"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({ "owns": ["src/a.rs"] }))])).await;
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("U1", "m2", json!({ "owns": ["src"] }))] }),
    )
    .await;
    assert!(!err, "a finished subtask's files are free: {text}");
    wait_until(&h.runs, &run, "U1 at work", |e| subtask_event(e, "attempt.started", "U1")).await;
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "new", "note": "再做一次" }] }),
    )
    .await;
    assert!(err && text.contains("U1") && text.contains("src/a.rs"), "{text}");
    assert!(!subtask_event(&events(&h.runs, &run), "subtask.reopened", "T1"));
    release(&h, "u1-go", "");
    wait_until(&h.runs, &run, "U1 done", |e| subtask_event(e, "subtask.succeeded", "U1")).await;
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "new", "note": "再做一次" }] }),
    )
    .await;
    assert!(!err, "{text}");
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's retry whose session never opened (the agent failed to start) is not lost: the next
/// attempt starts as the lead asked, in a new session with its note, instead of going back into the
/// session of the work it sent back.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_whose_session_never_opened_starts_as_the_lead_asked() {
    let h = harness_with("retry-open-fails", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }), |c| {
        c.runs.retry_after = Duration::from_millis(300)
    });
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let started = |evs: &[Event]| -> Vec<Value> {
        evs.iter()
            .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
            .map(|e| e.data.clone().unwrap())
            .collect()
    };
    let old = started(&events(&h.runs, &run))[0]["session"].as_str().unwrap().to_string();
    std::fs::write(h.dir.join("fake/new-fail"), "").unwrap();
    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "orchestrate",
        json!({ "redo": [{ "id": "T1", "session": "new", "note": "改用方案B" }] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T1 done again", |e| {
        e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count() == 2
    })
    .await;
    let evs = events(&h.runs, &run);
    assert!(subtask_event(&evs, "attempt.failed", "T1"), "the retry's first attempt failed to open its session");
    let again = started(&evs);
    let again = again.last().unwrap();
    assert_eq!(again["resumed"], false, "{again}");
    assert_eq!(again["reopen"]["reason"], "lead.retry", "{again}");
    assert!(again["prompt"].as_str().unwrap().contains("改用方案B"), "the lead's note goes in: {again}");
    assert!(!h.calls().contains(&format!("load {old}")), "not back into the session sent back: {}", h.calls());
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The same across a restart: a retry whose session never opened before Janus stopped starts as
/// the lead asked once the run goes on, not in the session of the work it sent back.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_whose_session_never_opened_survives_a_restart() {
    let h = harness("recover-retry-unopened", &[("lead", false), ("m1", true)], json!({}));
    let original = start(&h, json!([subtask("SEED", "m1", json!({}))])).await;
    finish_lead(&h);
    wait_until(&h.runs, &original, "seed delivered", |e| has(e, "run.delivered")).await;
    let row = serde_json::to_value(h.runs.k.db.record(&original).unwrap().unwrap()).unwrap();
    let id = "replay-retry-unopened";
    h.runs
        .k
        .db
        .insert_record(
            id,
            RecordKind::Goal,
            "返工没开起来",
            row["workdir"].as_str().unwrap(),
            &row["snapshot"],
            now_ms(),
        )
        .unwrap();
    let t1 = json!({"id":"T1","title":"T1","member":"m1","deps":[],"accept":["完成"]});
    let facts = [
        ("orchestration.accepted", None, json!({"subtasks":[t1]})),
        ("attempt.launch_requested", Some(1), json!({})),
        ("attempt.started", Some(1), json!({"session":"s-old"})),
        ("subtask.succeeded", Some(1), json!({"summary":"第一版"})),
        ("subtask.reopened", None, json!({"reason":"lead.retry","session":"new","note":"改用方案B"})),
        ("attempt.launch_requested", Some(2), json!({})),
        ("attempt.failed", Some(2), json!({"error":"Authentication required","next":"retry"})),
    ];
    for (i, (kind, attempt, data)) in facts.into_iter().enumerate() {
        let subtask = (kind != "orchestration.accepted").then_some("T1");
        h.runs
            .k.db
            .insert_event(&janus_agents::testkit::event_from_json(
                id,
                &json!({"seq":i+1,"ts":now_ms(),"type":kind,"subtask":subtask,"attempt":attempt,"actor":"janus","data":data}),
            ))
            .unwrap();
    }
    h.runs.recover().unwrap();
    h.runs.sessions.recover().unwrap();
    h.runs.resume_run(id).await.unwrap();
    wait_until(&h.runs, id, "T1 done again", |e| {
        e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count() == 2
    })
    .await;
    let evs = events(&h.runs, id);
    let again =
        evs.iter().rfind(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1")).unwrap();
    let d = again.data.as_ref().unwrap();
    assert_eq!((d["resumed"].as_bool(), d["reopen"]["reason"].as_str()), (Some(false), Some("lead.retry")), "{d}");
    assert!(d["prompt"].as_str().unwrap().contains("改用方案B"), "the lead's note goes in: {d}");
    assert!(!h.calls().contains("load s-old"), "{}", h.calls());
    h.runs.run(id).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask whose agent only fails to go back into the session it continues is tried again in that session,
/// never in a new one that knows nothing of it. Only once the agent has it no more does a new one go on, and
/// the board says why.
#[tokio::test(flavor = "multi_thread")]
async fn a_continued_session_is_given_up_only_when_it_is_gone() {
    let refusal = json!({ "code": -32000, "message": "Authentication required", "times": 1 }).to_string();
    for (name, how, gone) in [("collab-refused-once", refusal.as_str(), false), ("collab-gone", "", true)] {
        let members = [("lead", false), ("m1", true)];
        let h = harness_with(name, &members, json!({ "T1": ["ok"], "T2": ["ok"] }), |c| {
            c.runs.retry_after = Duration::from_millis(100)
        });
        let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
        wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
        std::fs::write(h.dir.join("fake/fail-load"), how).unwrap();
        let t2 = subtask("T2", "m1", json!({ "continues": "T1" }));
        let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [t2] })).await;
        assert!(!err, "{text}");
        wait_until(&h.runs, &run, "T2 done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
        let evs = events(&h.runs, &run);
        let (t1, t2) = (started(&evs, "T1", 1), started(&evs, "T2", if gone { 1 } else { 2 }));
        assert_eq!(t2["session"] == t1["session"], !gone, "{name}: {t2}");
        let how = json!({ "from": "T1", "session": t1["session"], "loaded": !gone });
        let mut how = how.as_object().unwrap().clone();
        if gone {
            how.insert("fallback".into(), json!("gone"));
        }
        assert_eq!(t2["continuation"], Value::Object(how), "{name}");
        assert_eq!(has(&evs, "attempt.failed"), !gone, "{name}");
        finish_lead(&h);
        wait_delivered(&h.runs, &run).await;
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}
