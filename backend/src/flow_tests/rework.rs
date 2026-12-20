//! Rework and verification: a verifier's targeted evidence and verdict, a fix in the original
//! session and the recheck, continuing a session (and falling back when it cannot be), the plan
//! boundary on recovery, a rework across a restart and what it names downstream.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::RecordKind;

#[tokio::test(flavor = "multi_thread")]
async fn verifier_receives_targeted_evidence_and_drives_warm_fix_and_reverify() {
    let h = harness(
        "collab-verify-continue",
        &[("lead", false), ("m1", true), ("m2", false)],
        json!({
            "T1": ["handoff"],
            "TD": ["ok"],
            "V1": ["reject"],
            "T2": ["ok"],
            "V2": ["approve"]
        }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({ "owns": ["api.rs"], "accept": ["parse 接口完整"] })),
            subtask("TD", "m1", json!({ "deps": ["T1"], "accept": ["调用端对接完成"] })),
            subtask("V1", "m2", json!({ "verifies": "T1", "accept": ["独立核验 parse 边界"] })),
            subtask("SHIP", "m1", json!({ "deps": ["V1"] }))
        ]),
    )
    .await;

    wait_until(&h.app, &run, "V1 and TD finished", |e| {
        subtask_event(e, "subtask.succeeded", "V1") && subtask_event(e, "subtask.succeeded", "TD")
    })
    .await;

    // Rule 1 negative auth check: collaborator's real MCP URL token cannot call lead tools or spoof `who="lead"`.
    let (t1_token, t1_seat) = client_mcp_cred(&h, "T1").await;
    assert_eq!(t1_seat, SessionKey::Subtask("T1".into()));
    let (denied, is_err) =
        call_with_cred(&h.app, &run, &t1_token, &t1_seat, "orchestrate", json!({ "subtasks": [] })).await.unwrap();
    assert!(is_err && denied.contains("没有这个工具"), "{denied}");
    assert!(
        call_with_cred(&h.app, &run, &t1_token, &SessionKey::Lead, "board", json!({})).await.is_err(),
        "forging who=lead with collaborator token must fail authentication"
    );

    let evs = events(&h.app, &run);
    let prompt_of = |id: &str| -> String {
        evs.iter()
            .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some(id))
            .and_then(|e| e.data.as_ref()?["prompt"].as_str().map(str::to_owned))
            .unwrap_or_default()
    };
    // C-03: Downstream `TD` gets structured `handoff` and full `risks` items.
    let td_prompt = prompt_of("TD");
    assert!(td_prompt.contains("交接说明：接口签名：parse(input: &str)"), "{td_prompt}");
    assert!(td_prompt.contains("上游风险：空字符串边界尚未压测"), "{td_prompt}");

    let v1_done =
        evs.iter().find(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("V1")).unwrap();
    let live = h.app.runs.run(&run).unwrap();
    let guidance = board_entry(&live, v1_done).unwrap();
    assert!(guidance.contains("受这个判定阻塞的下游：SHIP"), "{guidance}");
    let (note, invalid) = tool(&h.app, &run, "lead", "cancel", json!({"subtasks":["V1"],"reason":"过时"})).await;
    assert!(invalid && note.contains("原判定保留"), "{note}");
    let planned =
        evs.iter().find(|e| e.kind.as_str() == "orchestration.accepted").unwrap().data.as_ref().unwrap()["plannedSeq"]
            .as_i64()
            .unwrap();
    assert_eq!(live.hub.st.lock().unwrap().subtasks.iter().find(|t| t.def.id == "SHIP").unwrap().planned_seq, planned);
    let (cancelled, err) = tool(&h.app, &run, "lead", "cancel", json!({"subtasks":["SHIP"],"reason":"先修复"})).await;
    assert!(!err && cancelled.contains("已取消：SHIP"), "{cancelled}");
    assert!(subtask_event(&events(&h.app, &run), "subtask.skipped_by_decision", "SHIP"));
    // C-07: Verifier `V1` gets scoped diff output, edited files, weak-evidence reminders and risks.
    let v1_prompt = prompt_of("V1");
    assert!(v1_prompt.contains("它的改动（diff）：") && v1_prompt.contains("T1-a1.diff"), "{v1_prompt}");
    assert!(v1_prompt.contains("执行者实际改动的文件：api.rs"), "{v1_prompt}");
    assert!(v1_prompt.contains("执行者证据较弱的条目") && v1_prompt.contains("推理判断"), "{v1_prompt}");
    assert!(v1_prompt.contains("执行者上报的风险") && v1_prompt.contains("空字符串边界尚未压测"), "{v1_prompt}");

    // Negative validation on `continues`: wrong assignee or combining with `verifies` is rejected.
    let (bad1, err1) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("BAD1", "m2", json!({ "continues": "T1" }))] }),
    )
    .await;
    assert!(err1 && bad1.contains("同一个协作者"), "{bad1}");
    let (bad2, err2) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("BAD2", "m2", json!({ "verifies": "T1", "continues": "V1" }))] }),
    )
    .await;
    assert!(err2 && bad2.contains("验证子任务"), "{bad2}");

    // C-08: Warm fix `T2` continues `T1`'s ACP session, then `V2` approves `T2`.
    let (ok_text, err3) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [
            subtask("T2", "m1", json!({ "continues": "T1", "deps": ["V1", "TD"], "owns": ["api.rs"], "accept": ["空输入返回错误"] })),
            subtask("V2", "m2", json!({ "verifies": "T2", "accept": ["复测空输入通过"] }))
        ] }),
    )
    .await;
    assert!(!err3, "{ok_text}");
    wait_until(&h.app, &run, "V2 succeeded", |e| subtask_event(e, "subtask.succeeded", "V2")).await;

    let evs = events(&h.app, &run);
    let t1_sid = evs
        .iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
        .and_then(|e| e.data.as_ref()?["session"].as_str().map(str::to_owned))
        .unwrap();
    let t2_started = evs
        .iter()
        .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T2"))
        .and_then(|e| e.data.clone())
        .unwrap();
    assert_eq!(t2_started["session"].as_str(), Some(t1_sid.as_str()), "T2 reused T1's sessionId");
    assert_eq!(t2_started["continuation"]["loaded"], true, "{t2_started}");
    assert!(
        t2_started["prompt"].as_str().unwrap().starts_with("你在子任务 T1 的原会话中继续工作")
            && t2_started["prompt"].as_str().unwrap().contains("空输入返回错误"),
        "{}",
        t2_started["prompt"]
    );
    let handoff = evs
        .iter()
        .find(|e| {
            e.kind.as_str() == "context.handoff"
                && e.subtask.as_deref() == Some("T2")
                && e.data.as_ref().is_some_and(|d| d["from"] == "V1")
        })
        .unwrap()
        .data
        .as_ref()
        .unwrap();
    assert_eq!(handoff["verdict"], "rejected");
    assert_eq!(handoff["checks"][0]["passed"], false);
    let prompt = t2_started["prompt"].as_str().unwrap();
    assert!(prompt.contains("rejected") && prompt.contains(handoff["checks"][0]["evidence"].as_str().unwrap()));
    let calls = h.calls();
    assert!(calls.contains(&format!("load {t1_sid}")), "{calls}");

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let d = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    let t2_acc = d["acceptance"].as_array().unwrap().iter().find(|a| a["subtask"] == "T2").unwrap();
    assert_eq!(t2_acc["verifications"][0]["verdict"], "approved");
    assert_eq!(t2_acc["verifications"][0]["passed"], true);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Recover both event orders. A subtask planned before a rejection stays held even when its
/// accepted event follows the rejection. A repair actually planned later must still run.
#[tokio::test(flavor = "multi_thread")]
async fn recovery_uses_the_recorded_plan_boundary_and_preserves_legacy_holds() {
    let h = harness("recover-plan-order", &[("lead", false), ("m1", true), ("m2", false)], json!({}));
    let original = start(&h, json!([subtask("SEED", "m1", json!({}))])).await;
    finish_lead(&h);
    wait_until(&h.app, &original, "seed delivered", |e| has(e, "run.delivered")).await;
    let row = serde_json::to_value(h.app.k.db.record(&original).unwrap().unwrap()).unwrap();
    let id = "replay-order";
    let mut config = row["snapshot"].clone();
    config["costLimitUsd"] = json!(4.0);
    h.app
        .k
        .db
        .insert_record(id, RecordKind::Goal, "恢复交错序列", row["workdir"].as_str().unwrap(), &config, now_ms())
        .unwrap();
    let def = |id, agent, deps: &[&str]| json!({"id":id,"title":id,"member":agent,"deps":deps,"accept":["完成"]});
    let mut verifier = def("V1", "m2", &["T1"]);
    verifier["verifies"] = json!("T1");
    let facts = [
        ("orchestration.accepted", None, json!({"subtasks":[def("T1","m1",&[]),verifier],"plannedSeq":0})),
        ("subtask.succeeded", Some("T1"), json!({"summary":"初版"})),
        ("subtask.succeeded", Some("V1"), json!({"summary":"独立核验","verdict":"rejected"})),
        ("orchestration.accepted", None, json!({"subtasks":[def("BEFORE","m1",&["V1"])],"plannedSeq":2})),
        ("orchestration.accepted", None, json!({"subtasks":[def("LEGACY","m1",&["V1"])]})),
        ("subtask.blocked", Some("LEGACY"), json!({"dependency":"V1","verdict":"rejected"})),
        ("orchestration.accepted", None, json!({"subtasks":[def("FIX","m1",&["V1"])],"plannedSeq":6})),
        ("session.usage", Some("T1"), json!({"session":"warm","cost":{"amount":2,"currency":"USD"}})),
        ("session.usage", Some("FIX"), json!({"session":"warm","cost":{"amount":3,"currency":"USD"}})),
    ];
    for (i, (kind, subtask, data)) in facts.into_iter().enumerate() {
        h.app
            .k
            .db
            .insert_event(&janus_agents::testkit::event_from_json(
                id,
                &json!({"seq":i+1,"ts":now_ms(),"type":kind,"subtask":subtask,"actor":"m1","data":data}),
            ))
            .unwrap();
    }
    h.app.runs.recover().unwrap();
    let live = h.app.runs.resume_run(id).await.unwrap();
    wait_until(&h.app, id, "repair completed", |e| subtask_event(e, "subtask.succeeded", "FIX")).await;
    {
        let st = live.hub.st.lock().unwrap();
        for id in ["BEFORE", "LEGACY"] {
            assert_eq!(st.subtasks.iter().find(|t| t.def.id == id).unwrap().status(), SubtaskStatus::Blocked);
        }
    }
    let log = events(&h.app, id);
    assert!(!subtask_event(&log, "attempt.started", "BEFORE") && !subtask_event(&log, "attempt.started", "LEGACY"));
    wait_until(&h.app, id, "recovered delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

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

/// The lead sends a subtask back to its own session on a verification's findings: no new subtask, the
/// findings arrive verbatim, and the verification checks the reworked result in its own session.
/// The lead must name the session, and `from` must be a verification that does not wait on the subtask.
#[tokio::test(flavor = "multi_thread")]
async fn rework_goes_back_into_the_original_session_and_is_rechecked() {
    let h = harness(
        "collab-rework",
        &[("lead", false), ("m1", true), ("m2", false)],
        json!({ "T1": ["ok", "ok"], "V1": ["reject", "approve"], "D1": ["ok"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({ "accept": ["parse 接口完整"] })),
            subtask("V1", "m2", json!({ "verifies": "T1", "accept": ["独立核验 parse 边界"] })),
            subtask("D1", "m1", json!({ "deps": ["V1"] }))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "V1 rejected T1, D1 held", |e| {
        subtask_event(e, "subtask.succeeded", "V1") && subtask_event(e, "subtask.blocked", "D1")
    })
    .await;
    let v1_done = events(&h.app, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("V1"));
    let guidance = board_entry(&h.app.runs.run(&run).unwrap(), &v1_done.unwrap()).unwrap();
    assert!(guidance.contains("janus.retry") && guidance.contains("from 填 V1"), "{guidance}");

    // The lead has to choose the session, and `from` has to be a verification with a verdict.
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "from": "V1" })).await;
    assert!(err && text.contains("session 必填"), "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "keep", "from": "V1" })).await;
    assert!(err && text.contains("session 必填"), "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "retry", json!({ "subtask": "V1", "session": "continue", "from": "T1" })).await;
    assert!(err && text.contains("独立验证子任务"), "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "retry", json!({ "subtask": "D1", "session": "continue", "from": "V1" })).await;
    assert!(err && text.contains("还没有结束"), "a blocked subtask is not reworked: {text}");

    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "retry",
        json!({ "subtask": "T1", "session": "continue", "from": "V1", "note": "空输入按 ParseError 处理" }),
    )
    .await;
    assert!(!err && text.contains("V1 重新验证"), "{text}");
    wait_until(&h.app, &run, "D1 ran after the re-check", |e| subtask_event(e, "subtask.succeeded", "D1")).await;

    let evs = events(&h.app, &run);
    let started = |id: &str, n: i64| -> Value {
        evs.iter()
            .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some(id) && e.attempt == Some(n))
            .and_then(|e| e.data.clone())
            .unwrap_or_else(|| panic!("{id} attempt {n} did not start"))
    };
    let (t1a, t1b) = (started("T1", 1), started("T1", 2));
    assert_eq!(t1b["session"], t1a["session"], "the rework is in T1's own session");
    assert_eq!(t1b["continuation"], json!({ "from": "T1", "session": t1a["session"], "loaded": true }));
    assert_eq!(t1b["reopen"], json!({ "reason": "lead.retry", "session": "continue", "from": "V1" }));
    let prompt = t1b["prompt"].as_str().unwrap();
    assert!(prompt.starts_with("负责人让你在原来的会话中接着做子任务 T1"), "{prompt}");
    assert!(
        prompt.contains("运行 cargo test 复现空输入崩溃") && prompt.contains("空输入按 ParseError 处理"),
        "the findings arrive verbatim, with the lead's note: {prompt}"
    );
    assert!(!prompt.contains("你是 Janus 团队中的"), "the session already has the subtask: {prompt}");
    assert!(
        evs.iter().any(|e| e.kind.as_str() == "context.handoff"
            && e.subtask.as_deref() == Some("T1")
            && e.attempt == Some(2)
            && e.data.as_ref().is_some_and(|d| d["from"] == "V1" && d["verdict"] == "rejected")),
        "the record says T1 used V1's findings"
    );
    let (v1a, v1b) = (started("V1", 1), started("V1", 2));
    assert_eq!(v1b["session"], v1a["session"], "the verifier re-checks in its own session");
    assert_eq!(v1b["reopen"], json!({ "reason": "target.reworked", "target": "T1" }));
    let recheck = v1b["prompt"].as_str().unwrap();
    assert!(
        recheck.starts_with("T1 已经返工")
            && recheck.contains("你上一轮的判定：需要修改（rejected）")
            && recheck.contains("运行 cargo test 复现空输入崩溃"),
        "{recheck}"
    );
    assert!(
        evs.iter().filter(|e| e.kind.as_str() == "orchestration.accepted").count() == 1,
        "no new subtasks for the rework"
    );
    let calls = h.calls();
    for sid in [&t1a["session"], &v1a["session"]] {
        assert!(calls.contains(&format!("load {}", sid.as_str().unwrap())), "{calls}");
    }

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let d = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    let t1 = d["acceptance"].as_array().unwrap().iter().find(|a| a["subtask"] == "T1").unwrap();
    assert_eq!(t1["verifications"][0]["verdict"], "approved", "{t1}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A rework recorded before a restart carries on: the subtask goes back into the session the lead
/// chose, the verification waits for the reworked subtask (even an upstream one it did not verify)
/// and checks it again.
#[tokio::test(flavor = "multi_thread")]
async fn a_rework_survives_a_restart() {
    let h = harness("recover-rework", &[("lead", false), ("m1", true), ("m2", false)], json!({}));
    let original = start(&h, json!([subtask("SEED", "m1", json!({}))])).await;
    finish_lead(&h);
    wait_until(&h.app, &original, "seed delivered", |e| has(e, "run.delivered")).await;
    let row = serde_json::to_value(h.app.k.db.record(&original).unwrap().unwrap()).unwrap();
    let id = "replay-rework";
    h.app
        .k
        .db
        .insert_record(id, RecordKind::Goal, "返工后重启", row["workdir"].as_str().unwrap(), &row["snapshot"], now_ms())
        .unwrap();
    let def = |id, agent, deps: &[&str]| json!({"id":id,"title":id,"member":agent,"deps":deps,"accept":["完成"]});
    let mut verifier = def("V1", "m2", &["T1"]);
    verifier["verifies"] = json!("T1");
    let facts = [
        (
            "orchestration.accepted",
            None,
            json!({"subtasks":[def("T0","m1",&[]),def("T1","m1",&["T0"]),verifier],"plannedSeq":0}),
        ),
        ("attempt.started", Some("T0"), json!({"session":"s-t0"})),
        ("subtask.succeeded", Some("T0"), json!({"summary":"接口"})),
        ("subtask.succeeded", Some("T1"), json!({"summary":"调用"})),
        ("subtask.succeeded", Some("V1"), json!({"summary":"接口不对","verdict":"rejected"})),
        ("subtask.reopened", Some("T0"), json!({"reason":"lead.retry","session":"continue","from":"V1"})),
        ("subtask.reopened", Some("V1"), json!({"reason":"target.reworked","target":"T0"})),
    ];
    for (i, (kind, subtask, data)) in facts.into_iter().enumerate() {
        h.app
            .k
            .db
            .insert_event(&janus_agents::testkit::event_from_json(
                id,
                &json!({"seq":i+1,"ts":now_ms(),"type":kind,"subtask":subtask,"actor":"m1","data":data}),
            ))
            .unwrap();
    }
    // The fake agent keeps what each session was told; T0's session was opened before the restart.
    std::fs::write(h.dir.join("fake/session-s-t0.json"), json!({ "subtask": "T0", "criteria": ["完成"] }).to_string())
        .unwrap();
    h.app.runs.recover().unwrap();
    h.app.runs.resume_run(id).await.unwrap();
    wait_until(&h.app, id, "V1 checked again", |e| {
        e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("V1")).count() == 2
    })
    .await;
    let log = events(&h.app, id);
    let at =
        |kind: &str, subtask: &str| log.iter().rposition(|e| e.kind == kind && e.subtask.as_deref() == Some(subtask));
    let t0 = log.iter().rfind(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T0")).unwrap();
    assert_eq!(t0.data.as_ref().unwrap()["reopen"]["from"], "V1", "{t0:?}");
    assert_eq!(t0.data.as_ref().unwrap()["continuation"]["session"], "s-t0", "{t0:?}");
    let v1 = log.iter().rfind(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("V1")).unwrap();
    assert_eq!(v1.data.as_ref().unwrap()["reopen"]["reason"], "target.reworked");
    assert!(at("attempt.started", "V1") > at("subtask.succeeded", "T0"), "V1 waited for the reworked T0");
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
    wait_until(&h.app, &run, "T2 done, T3 running", |e| {
        subtask_event(e, "subtask.succeeded", "T2") && subtask_event(e, "attempt.started", "T3")
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "continue" })).await;
    assert!(!err, "{text}");
    assert!(text.contains("T3 正在基于 T1 的旧结果执行"), "{text}");
    assert!(text.contains("T2 已经基于 T1 的旧结果完成"), "{text}");
    wait_until(&h.app, &run, "T1 reworked and T3 done", |e| {
        subtask_event(e, "subtask.succeeded", "T3")
            && e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count()
                == 2
    })
    .await;
    let evs = events(&h.app, &run);
    assert!(
        evs.iter().any(|e| e.kind.as_str() == "user.message"
            && e.subtask.as_deref() == Some("T3")
            && e.data.as_ref().is_some_and(|d| d["text"].as_str().unwrap_or("").contains("上游子任务 T1 正在返工"))),
        "the running downstream subtask is told"
    );
    assert!(
        !evs.iter().any(|e| e.kind.as_str() == "subtask.reopened" && e.subtask.as_deref() == Some("T2")),
        "the finished downstream subtask is not redone without the lead"
    );
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead asks to continue the session of a subtask that never opened one (cancelled before it
/// started): the reply says a new session opens, and the attempt records why it is a new one.
#[tokio::test(flavor = "multi_thread")]
async fn continuing_a_subtask_that_never_had_a_session_says_so() {
    let h = harness("collab-no-session", &[("lead", false), ("m1", true)], json!({ "T1": ["slow"], "T2": ["ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (text, err) =
        tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": ["T2", "T1"], "reason": "先停下" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 stopped", |e| subtask_event(e, "subtask.skipped_by_decision", "T1")).await;
    assert!(!subtask_event(&events(&h.app, &run), "attempt.started", "T2"), "T2 never started");
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T2", "session": "continue" })).await;
    assert!(!err && text.contains("T2 之前没有开过会话，会在新会话中重新执行"), "{text}");
    wait_until(&h.app, &run, "T2 done", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let started = events(&h.app, &run)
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
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A verification still running when the lead reworks its target concludes on the old result; it
/// is not taken for the new one: it checks again once the rework is done, and the delivery shows
/// the verdict of that second check (FL-04).
#[tokio::test(flavor = "multi_thread")]
async fn a_verification_of_an_old_result_checks_again_after_the_rework() {
    let h = harness(
        "collab-stale-verdict",
        &[("lead", false), ("m1", true), ("m2", false)],
        json!({ "T1": ["write:a.txt", "write:a.txt"], "V1": ["hold:v1-go:reject", "reject", "approve"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({ "owns": ["a.txt"] })),
            subtask("V1", "m2", json!({ "verifies": "T1", "accept": ["a.txt 正确"] }))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "V1 at work on the first result", |e| subtask_event(e, "attempt.started", "V1")).await;
    let (text, err) =
        tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new", "note": "再补一行" })).await;
    assert!(!err, "{text}");
    // V1 rejects what it saw, the first result, while T1 is being reworked (and again in the turn
    // the notice of the rework starts).
    std::fs::write(h.dir.join("fake/v1-go"), "").unwrap();
    wait_until(&h.app, &run, "V1 checks again after T1's rework", |evs| {
        let started =
            evs.iter().filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("V1")).count();
        started == 2 && subtask_event(evs, "subtask.succeeded", "V1")
    })
    .await;
    let evs = events(&h.app, &run);
    let t1_done =
        evs.iter().rfind(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).unwrap().seq;
    let v1_second = evs
        .iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("V1"))
        .nth(1)
        .unwrap()
        .seq;
    assert!(v1_second > t1_done, "the second check starts after the reworked result exists");
    assert!(
        evs.iter().any(|e| e.kind.as_str() == "subtask.reopened"
            && e.subtask.as_deref() == Some("V1")
            && e.data.as_ref().is_some_and(|d| d["reason"] == "target.reworked")),
        "the reopen is on record, so a restart rebuilds it"
    );
    // The lead reads each event as it was: the rejection with its rework hint, though V1 has been
    // reopened since, and then that V1 checks again.
    let live = h.app.runs.run(&run).unwrap();
    let rejected =
        evs.iter().find(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("V1")).unwrap();
    let entry = board_entry(&live, rejected).unwrap();
    assert!(
        entry.starts_with("- [验证未通过] V1") && entry.contains("判定「需要修改」") && entry.contains("from 填 V1"),
        "{entry}"
    );
    let reopened =
        evs.iter().find(|e| e.kind.as_str() == "subtask.reopened" && e.subtask.as_deref() == Some("V1")).unwrap();
    let entry = board_entry(&live, reopened).unwrap();
    assert!(entry.starts_with("- [重新验证] V1") && entry.contains("T1 的新结果上重新验证"), "{entry}");
    // T1's first result lists what was handed in then, not the rework's diff.
    let t1: Vec<_> =
        evs.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).collect();
    let (first, second) = (board_entry(&live, t1[0]).unwrap(), board_entry(&live, t1[1]).unwrap());
    assert!(second.contains("T1-a2.diff") && !first.contains("T1-a2.diff"), "{first}\n---\n{second}");
    // T1's change is in the working tree while V1 checks it; V1 changed nothing, so it keeps no
    // diff of T1's work as its own (review B6).
    assert!(
        !evs.iter()
            .any(|e| e.kind.as_str() == "output.created" && e.text.contains("V1-a") && e.text.ends_with(".diff")),
        "a verification without edits keeps no diff"
    );
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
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
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("U1", "m2", json!({ "owns": ["src"] }))] }),
    )
    .await;
    assert!(!err, "a finished subtask's files are free: {text}");
    wait_until(&h.app, &run, "U1 at work", |e| subtask_event(e, "attempt.started", "U1")).await;
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new" })).await;
    assert!(err && text.contains("U1") && text.contains("src/a.rs"), "{text}");
    assert!(!subtask_event(&events(&h.app, &run), "subtask.reopened", "T1"));
    release(&h, "u1-go", "");
    wait_until(&h.app, &run, "U1 done", |e| subtask_event(e, "subtask.succeeded", "U1")).await;
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new" })).await;
    assert!(!err, "{text}");
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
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
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let started = |evs: &[Event]| -> Vec<Value> {
        evs.iter()
            .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
            .map(|e| e.data.clone().unwrap())
            .collect()
    };
    let old = started(&events(&h.app, &run))[0]["session"].as_str().unwrap().to_string();
    std::fs::write(h.dir.join("fake/new-fail"), "").unwrap();
    let (text, err) =
        tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new", "note": "改用方案B" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 done again", |e| {
        e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count() == 2
    })
    .await;
    let evs = events(&h.app, &run);
    assert!(subtask_event(&evs, "attempt.failed", "T1"), "the retry's first attempt failed to open its session");
    let again = started(&evs);
    let again = again.last().unwrap();
    assert_eq!(again["resumed"], false, "{again}");
    assert_eq!(again["reopen"]["reason"], "lead.retry", "{again}");
    assert!(again["prompt"].as_str().unwrap().contains("改用方案B"), "the lead's note goes in: {again}");
    assert!(!h.calls().contains(&format!("load {old}")), "not back into the session sent back: {}", h.calls());
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The same across a restart: a retry whose session never opened before Janus stopped starts as
/// the lead asked once the run goes on, not in the session of the work it sent back.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_whose_session_never_opened_survives_a_restart() {
    let h = harness("recover-retry-unopened", &[("lead", false), ("m1", true)], json!({}));
    let original = start(&h, json!([subtask("SEED", "m1", json!({}))])).await;
    finish_lead(&h);
    wait_until(&h.app, &original, "seed delivered", |e| has(e, "run.delivered")).await;
    let row = serde_json::to_value(h.app.k.db.record(&original).unwrap().unwrap()).unwrap();
    let id = "replay-retry-unopened";
    h.app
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
        ("orchestration.accepted", None, json!({"subtasks":[t1],"plannedSeq":0})),
        ("attempt.launch_requested", Some(1), json!({})),
        ("attempt.started", Some(1), json!({"session":"s-old"})),
        ("subtask.succeeded", Some(1), json!({"summary":"第一版"})),
        ("subtask.reopened", None, json!({"reason":"lead.retry","session":"new","note":"改用方案B"})),
        ("attempt.launch_requested", Some(2), json!({})),
        ("attempt.failed", Some(2), json!({"error":"Authentication required","next":"retry"})),
    ];
    for (i, (kind, attempt, data)) in facts.into_iter().enumerate() {
        let subtask = (kind != "orchestration.accepted").then_some("T1");
        h.app
            .k.db
            .insert_event(&janus_agents::testkit::event_from_json(
                id,
                &json!({"seq":i+1,"ts":now_ms(),"type":kind,"subtask":subtask,"attempt":attempt,"actor":"janus","data":data}),
            ))
            .unwrap();
    }
    h.app.runs.recover().unwrap();
    h.app.runs.resume_run(id).await.unwrap();
    wait_until(&h.app, id, "T1 done again", |e| {
        e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1")).count() == 2
    })
    .await;
    let evs = events(&h.app, id);
    let again =
        evs.iter().rfind(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1")).unwrap();
    let d = again.data.as_ref().unwrap();
    assert_eq!((d["resumed"].as_bool(), d["reopen"]["reason"].as_str()), (Some(false), Some("lead.retry")), "{d}");
    assert!(d["prompt"].as_str().unwrap().contains("改用方案B"), "the lead's note goes in: {d}");
    assert!(!h.calls().contains("load s-old"), "{}", h.calls());
    h.app.runs.run(id).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}
