//! Flow tests of acceptance evidence: evidence methods on the board, in `janus.board` and in the
//! delivery, after a restart, and an illegal method failing the result check
//! (docs/interfaces/20261031-events.md#evidence_methods).

use super::*;

/// Every criterion records how it was checked. The board message, `janus.board` and the
/// delivery keep all checks, all evidence and the independent verification, and a restart
/// reads the same values back from the event log.
#[tokio::test(flavor = "multi_thread")]
async fn evidence_methods_are_summarised_and_survive_a_restart() {
    let h = harness("evidence", &[("lead", false), ("m1", true), ("m2", true)], json!({ "T1": ["methods"] }));
    let accept = json!(["结果一写清楚", "结果二写清楚", "结果三写清楚", "结果四写清楚", "结果五写清楚"]);
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({ "accept": accept })),
            subtask("V1", "m2", json!({ "verifies": "T1", "accept": ["独立核对 T1"] }))
        ]),
    )
    .await;
    wait_until(&h.runs, &run, "V1", |e| subtask_event(e, "subtask.succeeded", "V1")).await;
    let evs = events(&h.runs, &run);
    let submitted =
        evs.iter().find(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some("T1")).unwrap();
    let names: Vec<&str> = submitted.data.as_ref().unwrap()["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["method"].as_str())
        .collect();
    assert_eq!(
        names,
        ["test", "command", "inspection", "reasoning", "unverified"],
        "every method reaches the event log"
    );

    // The board message: totals, method counts, the reminders and the independent verification.
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[完成] T1"), "{board}");
    assert!(board.contains("验收标准：5 条，通过 5 条"), "{board}");
    assert!(board.contains("证据方法：测试 1 条、命令 1 条、检查 1 条、推理判断 1 条、未核实 1 条"), "{board}");
    assert!(
        board.contains("提醒（不影响是否通过）") && board.contains("推理判断") && board.contains("未核实"),
        "{board}"
    );
    assert!(board.contains("独立验证：V1 判定「通过」"), "{board}");

    // `janus.board` on T1: each criterion with its method, and the verifier's own result apart.
    let (detail, _) = tool(&h.runs, &run, "lead", "board", json!({ "subtask": "T1" })).await;
    assert!(
        detail.contains("✓ [测试]")
            && detail.contains("✓ [检查]")
            && detail.contains("✓ [推理判断]")
            && detail.contains("✓ [未核实]"),
        "{detail}"
    );
    assert!(detail.contains("独立验证 V1：已完成"), "{detail}");

    // The process goes away; the board is rebuilt from the event log.
    stop_runs(&h.runs).await;
    let runs2 = served_runs(&h.dir, |_| {});
    runs2.recover().unwrap();
    runs2.sessions.recover().unwrap();
    runs2.resume_run(&run).await.unwrap();
    let (detail, _) = tool(&runs2, &run, "lead", "board", json!({ "subtask": "T1" })).await;
    for method in ["[测试]", "[命令]", "[检查]", "[推理判断]", "[未核实]"] {
        assert!(detail.contains(method), "{method} survives a restart: {detail}");
    }
    assert!(detail.contains("证据方法：测试 1 条、命令 1 条、检查 1 条、推理判断 1 条、未核实 1 条"), "{detail}");

    finish_lead(&h);
    wait_delivered(&runs2, &run).await;
    let d = events(&runs2, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    let t1 = d["acceptance"].as_array().unwrap().iter().find(|a| a["subtask"] == "T1").unwrap().clone();
    assert_eq!((t1["criteria"].as_u64(), t1["passed"].as_u64()), (Some(5), Some(5)), "{t1}");
    assert_eq!(t1["methods"].as_array().unwrap().len(), 5, "{t1}");
    assert_eq!(t1["checks"].as_array().unwrap().len(), 5, "every check is kept: {t1}");
    assert_eq!(t1["verifications"][0]["subtask"], "V1");
    assert_eq!(t1["verifications"][0]["passed"], true);
    // All three pieces of subtask-level evidence, not only the first.
    let texts: Vec<&str> = d["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["subtask"] == "T1")
        .filter_map(|e| e["text"].as_str())
        .collect();
    assert_eq!(texts.len(), 3, "{texts:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An illegal evidence method is refused by name and never turned into an allowed one; the
/// fix round reports no method at all, which is 「未说明」 and does not fail the subtask.
#[tokio::test(flavor = "multi_thread")]
async fn an_illegal_evidence_method_is_refused_when_handed_in() {
    let h = harness("badmethod", &[("lead", false), ("m1", true)], json!({ "T1": ["badmethod", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.runs, &run);
    // The hand-in with a method that does not exist is refused at once, with what is wrong.
    let refused = evs
        .iter()
        .filter(|e| e.kind.as_str() == "tool.completed" && e.subtask.as_deref() == Some("T1"))
        .filter_map(|e| e.data.as_ref())
        .find(|d| d["tool"] == "janus.submit" && d["status"] == "failed")
        .unwrap();
    assert!(refused["output"].as_str().unwrap().contains("证据方法「vibes」不是允许值"), "{refused}");
    assert!(
        !evs.iter().any(|e| e.kind.as_str() == "result.submitted"
            && e.data.as_ref().is_some_and(|d| d["checks"][0]["method"] == "vibes")),
        "a refused result is not on record"
    );
    // Its turn ended without a result: it is reminded once, and hands in a good one.
    assert!(evs.iter().any(|e| {
        e.kind.as_str() == "session.prompt"
            && e.subtask.as_deref() == Some("T1")
            && e.data
                .as_ref()
                .is_some_and(|d| d["channel"] == "fix" && d["prompt"].as_str().unwrap_or("").contains("还没有交结果"))
    }));
    let done = evs
        .iter()
        .rev()
        .find(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1"))
        .unwrap();
    assert_eq!(
        done.data.as_ref().unwrap()["acceptance"]["unspecified"],
        1,
        "no method is 「未说明」, not a failure: {:?}",
        done.data
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A verification hears whether the files are still those the verified subtask handed its result in
/// on: the same files give its checks the same results, so it reruns only what its verdict needs.
/// Files changed in between are named, and the lead reads on the board which it was.
#[tokio::test(flavor = "multi_thread")]
async fn a_verification_knows_whether_the_files_changed_since_the_result() {
    let h = harness(
        "evidence-files",
        &[("lead", false), ("m1", true), ("m2", true), ("m3", true)],
        json!({ "T1": ["write:a.txt"], "T2": ["write:b.txt"], "V1": ["approve"], "V2": ["approve"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({})),
            subtask("V1", "m2", json!({ "verifies": "T1" })),
            subtask("T2", "m1", json!({ "deps": ["V1"] })),
            subtask("V2", "m3", json!({ "verifies": "T1", "deps": ["T2"] }))
        ]),
    )
    .await;
    wait_until(&h.runs, &run, "both verified", |e| {
        subtask_event(e, "subtask.succeeded", "V1") && subtask_event(e, "subtask.succeeded", "V2")
    })
    .await;
    let evs = events(&h.runs, &run);
    let prompt = |subtask: &str| {
        evs.iter()
            .find(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some(subtask))
            .and_then(|e| e.data.as_ref()?["prompt"].as_str().map(str::to_owned))
            .unwrap()
    };
    let submitted =
        evs.iter().find(|e| e.kind.as_str() == "result.submitted" && e.subtask.as_deref() == Some("T1")).unwrap();
    assert!(
        submitted.data.as_ref().unwrap()["files"]["files"]["a.txt"].is_string(),
        "the files T1 handed in are on record"
    );
    assert!(prompt("V1").contains("和 T1 提交结果时完全相同"), "{}", prompt("V1"));
    let v2 = prompt("V2");
    assert!(v2.contains("T1 提交结果之后又有变化") && v2.contains("b.txt"), "{v2}");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("核对时的文件和 T1 提交结果时相同"), "{board}");
    assert!(board.contains("核对时的文件和 T1 提交结果时不同（改了 b.txt）"), "{board}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Why a result did not pass its acceptance check reaches the lead with the failure, stays on the
/// subtask's detail across a restart, and is gone once the lead sends the subtask back.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_check_is_told_kept_and_cleared_by_a_retry() {
    let h = harness("check-kept", &[("lead", false), ("m1", true)], json!({ "T1": ["unmet", "unmet", "hold:t1"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    let failed = events(&h.runs, &run)
        .into_iter()
        .rfind(|e| subtask_event(std::slice::from_ref(e), "subtask.failed", "T1"))
        .unwrap();
    let d = failed.data.unwrap();
    assert_eq!(d["reason"], "verification", "{d}");
    let gap = d["failures"][0].as_str().unwrap().to_string();
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(board.contains("[没通过验收] T1") && board.contains(&format!("- {gap}")), "{board}");

    stop_runs(&h.runs).await;
    let runs = served_runs(&h.dir, |_| {});
    runs.recover().unwrap();
    runs.sessions.recover().unwrap();
    runs.resume_run(&run).await.unwrap();
    let (detail, _) = tool(&runs, &run, "lead", "board", json!({ "subtask": "T1" })).await;
    assert!(detail.contains("最近一次没通过验收核对") && detail.contains(&format!("- {gap}")), "{detail}");

    let (text, err) = tool(&runs, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new" })).await;
    assert!(!err, "{text}");
    wait_until(&runs, &run, "T1 again", |e| {
        e.iter().filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1")).count() >= 2
    })
    .await;
    let (detail, _) = tool(&runs, &run, "lead", "board", json!({ "subtask": "T1" })).await;
    assert!(!detail.contains("最近一次没通过验收核对"), "sent back, the old check is not this result's: {detail}");
    runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}
