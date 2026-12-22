//! What a subtask hands in (docs/domains/20261031-run_lifecycle.md#structured_result): a paragraph, and
//! what is not resolved, which goes on the run's list of issues. The subtask is done either way.

use super::*;

/// What an executor says it did not get done needs a basis, or it is not taken. With one it is on
/// the list of issues, found by whoever did the work, and the subtask is done: its result goes
/// whole to the lead and to the subtask that builds on it, before and after a restart.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_not_resolved_goes_on_the_list_and_the_subtask_is_done() {
    let h = harness(
        "results",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["no-basis", "unresolved"], "T2": ["hold:t2-go"], "C1": ["still"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({ "deps": ["T1"] }))])).await;
    wait_until(&h.runs, &run, "T2 at work", |e| subtask_event(e, "attempt.started", "T2")).await;
    let evs = events(&h.runs, &run);
    let refused = evs
        .iter()
        .filter(|e| e.kind.as_str() == "tool.completed" && e.subtask.as_deref() == Some("T1"))
        .filter_map(|e| e.data.as_ref())
        .find(|d| d["tool"] == "janus.submit" && d["status"] == "failed")
        .expect("a problem without a basis is refused");
    assert!(refused["output"].as_str().unwrap().contains("basis"), "{refused}");
    let of = |kind: &str| -> Vec<Value> {
        evs.iter()
            .filter(|e| e.kind.as_str() == kind && e.subtask.as_deref() == Some("T1"))
            .filter_map(|e| e.data.clone())
            .collect()
    };
    let submitted = of("result.submitted");
    assert_eq!(submitted.len(), 1, "a refused result is not on record");
    assert_eq!(submitted[0]["unresolved"], json!([{ "what": "导出的表头没做", "basis": "跑了一遍，还是空的" }]));
    assert_eq!(of("subtask.succeeded")[0]["issues"], json!(["I1"]));
    assert!(of("attempt.failed").is_empty() && of("subtask.failed").is_empty());
    let raised = evs.iter().find(|e| e.kind.as_str() == "issue.raised").unwrap();
    assert_eq!(raised.actor, "m1", "found by whoever did the work");
    let d = raised.data.as_ref().unwrap();
    assert_eq!((d["id"].as_str(), d["subtask"].as_str(), d["critique"].is_null()), (Some("I1"), Some("T1"), true));

    let t2 = evs.iter().find(|e| subtask_event(std::slice::from_ref(e), "attempt.started", "T2")).unwrap();
    let prompt = t2.data.as_ref().unwrap()["prompt"].as_str().unwrap();
    assert!(prompt.contains("T1 没有全部做到"), "{prompt}");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    for want in ["[完成] T1", "T1 没有全部做到", "I1", "导出的表头没做"] {
        assert!(board.contains(want), "{want}: {board}");
    }

    stop_runs(&h.runs).await;
    let runs = served_runs(&h.dir, |_| {});
    runs.recover().unwrap();
    runs.sessions.recover().unwrap();
    runs.resume_run(&run).await.unwrap();
    let (detail, _) = tool(&runs, &run, "lead", "board", json!({ "subtask": "T1" })).await;
    assert!(detail.contains("结果：T1 没有全部做到"), "{detail}");

    // The lead leaves it, saying why: it is delivered as it was put, with the reason.
    let args = json!({ "decline": [{ "issue": "I1", "reason": "表头以后再加" }] });
    let (text, err) = tool(&runs, &run, "lead", "issues", args).await;
    assert!(!err, "{text}");
    std::fs::write(h.dir.join("fake/t2-go"), "").unwrap();
    finish_lead(&h);
    wait_delivered(&runs, &run).await;
    let d = events(&runs, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    let issue = &d["issues"][0];
    assert_eq!(
        (issue["what"].as_str(), issue["by"].as_str(), issue["declined"].as_str()),
        (Some("导出的表头没做"), Some("m1"), Some("表头以后再加"))
    );
    assert_eq!(d["notDone"], json!([]), "nothing failed");
    for gone in ["acceptance", "evidence", "risks", "leadEdits"] {
        assert!(d[gone].is_null(), "{gone}: {d}");
    }
    let stats = runs.library.employee_stats().unwrap();
    assert_eq!(stats["employees"]["m1"]["firstTry"], 1, "done in one attempt: {stats}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
