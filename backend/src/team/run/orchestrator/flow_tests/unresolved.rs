//! Flow tests of the word before delivery (docs/domains/20261031-run_lifecycle.md#delivery_conditions):
//! a round that leaves failures or rejections unresolved is told to the lead once, whatever it
//! then does; a clean round is delivered without it.

use super::*;

fn held(evs: &[Event]) -> Vec<&Event> {
    evs.iter().filter(|e| e.kind.as_str() == "run.delivery_held").collect()
}

/// The lead ends its goal with a failed subtask and a rejecting verification on the board: it is
/// told both once, and when it ends again the round is delivered with them as risks, its reply
/// to the word as the report.
#[tokio::test]
async fn failures_left_alone_are_told_to_the_lead_once() {
    let h = harness(
        "unresolved-told",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["fail", "work-fail"], "V2": ["unmet"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({})),
            subtask("T2", "m1", json!({})),
            subtask("V2", "m2", json!({ "verifies": "T2" }))
        ]),
    )
    .await;
    wait_until(&h.app, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    wait_until(&h.app, &run, "V2 reviewed", |e| subtask_event(e, "subtask.succeeded", "V2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;

    let evs = events(&h.app, &run);
    let told = held(&evs);
    assert_eq!(told.len(), 1, "told once: {told:?}");
    assert_eq!(told[0].data.as_ref().unwrap()["subtasks"], json!(["T1", "V2"]));
    let delivered = evs.iter().position(|e| e.kind.as_str() == "run.delivered").unwrap();
    assert!(evs.iter().position(|e| e.kind.as_str() == "run.delivery_held").unwrap() < delivered);
    // Only the facts: what failed, what a verification said, and what delivering does.
    let word = evs
        .iter()
        .find(|e| e.kind.as_str() == "user.message" && e.text.starts_with("[Janus] 交付前核对"))
        .and_then(|e| e.data.as_ref()?["text"].as_str().map(str::to_owned))
        .unwrap_or_default();
    assert!(word.contains("T1「T1」：失败了"), "{word}");
    assert!(word.contains("V2：独立验证 T2「T2」，判定「需要修改」"), "{word}");
    assert!(word.contains("作为风险列在交付里") && !word.contains("janus.retry"), "{word}");
    assert_eq!(h.calls().lines().filter(|l| *l == "delivery check").count(), 1, "{}", h.calls());

    // The reply to it is the report; what is still unresolved is a risk.
    let d = evs[delivered].data.clone().unwrap();
    assert!(d["headline"].as_str().unwrap().contains("核对过了"), "{d}");
    let risks = d["risks"].to_string();
    assert!(risks.contains("T1：失败，没有交付结果") && risks.contains("独立验证 V2 判定为「需要修改」"), "{risks}");
    h.app.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Told about a failure, the lead sends it back: the delivery waits for the rework, and the
/// round is delivered once it succeeds, without telling the lead again.
#[tokio::test]
async fn a_lead_told_before_delivery_can_send_the_work_back() {
    let h = harness("unresolved-retry", &[("lead", false), ("m1", true)], json!({ "T1": ["fail", "work-fail", "ok"] }));
    std::fs::write(h.dir.join("fake/check-hold"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    finish_lead(&h);
    wait_logged(&h, "delivery check").await;
    // The scheduler does not deliver ahead of the lead's answer.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!has(&events(&h.app, &run), "run.delivered"), "the delivery waits for the lead");

    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T1 reworked", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    release(&h, "check-go", "## 结论\nT1 返工后完成。");
    wait_delivered(&h.app, &run).await;

    let evs = events(&h.app, &run);
    assert_eq!(held(&evs).len(), 1);
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert!(d["headline"].as_str().unwrap().contains("返工后完成"), "{d}");
    assert!(!d["risks"].to_string().contains("T1："), "{d}");
    h.app.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Told before Janus restarts, the lead is not told again: that it was is on record.
#[tokio::test]
async fn a_restart_does_not_tell_the_lead_again() {
    let h = harness("unresolved-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["fail", "work-fail"] }));
    std::fs::write(h.dir.join("fake/check-hold"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    finish_lead(&h);
    wait_logged(&h, "delivery check").await;

    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.recover().unwrap();
    app2.resume_run(&run).await.unwrap();
    wait_delivered(&app2, &run).await;
    let evs = events(&app2, &run);
    assert_eq!(held(&evs).len(), 1, "told once across the restart");
    assert_eq!(h.calls().lines().filter(|l| *l == "delivery check").count(), 1, "{}", h.calls());
    assert!(
        evs.iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap().data.as_ref().unwrap()["risks"]
            .to_string()
            .contains("T1：失败")
    );
    app2.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A round with nothing failed or rejected is delivered as soon as the lead ends: no word, no
/// extra turn.
#[tokio::test]
async fn a_clean_round_is_delivered_without_a_word() {
    let h = harness("unresolved-clean", &[("lead", false), ("m1", true)], json!({}));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    assert!(held(&events(&h.app, &run)).is_empty());
    assert!(!h.calls().contains("delivery check"), "{}", h.calls());
    h.app.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}
