//! Flow tests of the word before delivery (docs/domains/20261031-run_lifecycle.md#delivery_conditions):
//! a round that leaves failures alone is told to the lead once, whatever it then does; a clean round
//! is delivered without it. What a critique leaves is in `critique`.

use super::*;

fn held(evs: &[Event]) -> Vec<&Event> {
    evs.iter().filter(|e| e.kind.as_str() == "run.delivery_held").collect()
}

/// The lead ends its goal with a failed subtask on the board: it is told once, and when it ends
/// again the round is delivered with it as a risk, its reply to the word as the report.
#[tokio::test]
async fn failures_left_alone_are_told_to_the_lead_once() {
    let h = harness("unresolved-told", &[("lead", false), ("m1", true)], json!({ "T1": ["fail", "work-fail"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 failed, T2 done", |e| {
        subtask_event(e, "subtask.failed", "T1") && subtask_event(e, "subtask.succeeded", "T2")
    })
    .await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;

    let evs = events(&h.runs, &run);
    let told = held(&evs);
    assert_eq!(told.len(), 1, "told once: {told:?}");
    assert_eq!(told[0].data.as_ref().unwrap()["subtasks"], json!(["T1"]));
    let delivered = evs.iter().position(|e| e.kind.as_str() == "run.delivered").unwrap();
    assert!(evs.iter().position(|e| e.kind.as_str() == "run.delivery_held").unwrap() < delivered);
    // Only the facts: what failed, and what delivering does.
    let word = evs
        .iter()
        .find(|e| e.kind.as_str() == "user.message" && e.text.starts_with("[Janus] 交付前核对"))
        .and_then(|e| e.data.as_ref()?["text"].as_str().map(str::to_owned))
        .unwrap_or_default();
    assert!(word.contains("T1「T1」：失败了"), "{word}");
    assert!(word.contains("作为风险列在交付里") && !word.contains("janus.retry"), "{word}");
    assert_eq!(h.calls().lines().filter(|l| *l == "delivery check").count(), 1, "{}", h.calls());

    // The reply to it is the report; what is still unresolved is a risk.
    let d = evs[delivered].data.clone().unwrap();
    assert!(d["headline"].as_str().unwrap().contains("核对过了"), "{d}");
    let risks = d["risks"].to_string();
    assert!(risks.contains("T1：失败，没有交付结果"), "{risks}");
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Told about a failure, the lead sends it back: the delivery waits for the rework, and the
/// round is delivered once it succeeds, without telling the lead again.
#[tokio::test]
async fn a_lead_told_before_delivery_can_send_the_work_back() {
    let h = harness("unresolved-retry", &[("lead", false), ("m1", true)], json!({ "T1": ["fail", "work-fail", "ok"] }));
    std::fs::write(h.dir.join("fake/check-hold"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    finish_lead(&h);
    wait_logged(&h, "delivery check").await;
    // The scheduler does not deliver ahead of the lead's answer.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!has(&events(&h.runs, &run), "run.delivered"), "the delivery waits for the lead");

    let (text, err) = tool(&h.runs, &run, "lead", "retry", json!({ "subtask": "T1", "session": "new" })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T1 reworked", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    release(&h, "check-go", "## 结论\nT1 返工后完成。");
    wait_delivered(&h.runs, &run).await;

    let evs = events(&h.runs, &run);
    assert_eq!(held(&evs).len(), 1);
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert!(d["headline"].as_str().unwrap().contains("返工后完成"), "{d}");
    assert!(!d["risks"].to_string().contains("T1："), "{d}");
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Told before Janus restarts, the lead is not told again: that it was is on record.
#[tokio::test]
async fn a_restart_does_not_tell_the_lead_again() {
    let h = harness("unresolved-restart", &[("lead", false), ("m1", true)], json!({ "T1": ["fail", "work-fail"] }));
    std::fs::write(h.dir.join("fake/check-hold"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 failed", |e| subtask_event(e, "subtask.failed", "T1")).await;
    finish_lead(&h);
    wait_logged(&h, "delivery check").await;

    stop_runs(&h.runs).await;
    let runs2 = served_runs(&h.dir, |_| {});
    runs2.recover().unwrap();
    runs2.sessions.recover().unwrap();
    runs2.resume_run(&run).await.unwrap();
    wait_delivered(&runs2, &run).await;
    let evs = events(&runs2, &run);
    assert_eq!(held(&evs).len(), 1, "told once across the restart");
    assert_eq!(h.calls().lines().filter(|l| *l == "delivery check").count(), 1, "{}", h.calls());
    assert!(
        evs.iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap().data.as_ref().unwrap()["risks"]
            .to_string()
            .contains("T1：失败")
    );
    runs2.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A round with nothing failed is delivered as soon as the lead ends: no word, no
/// extra turn.
#[tokio::test]
async fn a_clean_round_is_delivered_without_a_word() {
    let h = harness("unresolved-clean", &[("lead", false), ("m1", true)], json!({}));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    assert!(held(&events(&h.runs, &run)).is_empty());
    assert!(!h.calls().contains("delivery check"), "{}", h.calls());
    h.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Once the lead redoes what was left unfinished, its next delivery brings the result back at
/// once; a run that leaves nothing unfinished is merged on delivery as before.
#[tokio::test(flavor = "multi_thread")]
async fn work_redone_after_a_held_delivery_is_merged_on_the_next() {
    let h = harness(
        "unresolved-redone",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail", "write:more.md"], "unknown": ["hold:round-go"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    wait_status(&h.runs, &run, "delivered").await;
    let first = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    assert_eq!(merge_of(&first).0, "held", "{first}");

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "把 T2 重做" }));
    wait_until(&h.runs, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "把 T2 重做")
        })
    })
    .await;
    let (text, err) = tool(&h.runs, &run, "lead", "retry", json!({ "subtask": "T2", "session": "new" })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2 redone", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    wait_until(&h.runs, &run, "delivered again", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.runs, &run, "delivered").await;
    let evs = events(&h.runs, &run);
    let again = evs.iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert_eq!(merge_of(&again).0, "merged", "{again}");
    assert!(has(&evs, "run.merged"));
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n");
    assert_eq!(std::fs::read_to_string(h.repo.join("more.md")).unwrap(), "T2\n");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a held delivery the lead does more work in a later round, leaving the earlier failure
/// as it is: before that round is delivered the lead hears what is still unresolved since the
/// result was last brought back, the earlier failure too, and that the result stays off the
/// branch, so its report does not say it was merged.
#[tokio::test(flavor = "multi_thread")]
async fn a_later_round_hears_what_still_holds_the_result() {
    let h = harness(
        "unresolved-later",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail"], "T3": ["write:extra.md"], "unknown": ["hold:round-go"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    wait_status(&h.runs, &run, "delivered").await;

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再加一个 T3" }));
    wait_until(&h.runs, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再加一个 T3")
        })
    })
    .await;
    let (text, err) =
        tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T3", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T3 done", |e| subtask_event(e, "subtask.succeeded", "T3")).await;
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    wait_until(&h.runs, &run, "delivered again", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    let evs = events(&h.runs, &run);
    let checks: Vec<String> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "user.message" && e.text.starts_with("[Janus] 交付前核对"))
        .filter_map(|e| e.data.as_ref()?["text"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(checks.len(), 2, "{checks:?}");
    assert!(checks[1].contains("T2") && checks[1].contains("不会放进用户的分支"), "{}", checks[1]);
    let again = evs.iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert_eq!(merge_of(&again).0, "held", "{again}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a held delivery the lead accepts the failed subtask's result: what waited on it runs then
/// (nothing else would start it), and the next delivery brings the result back.
#[tokio::test(flavor = "multi_thread")]
async fn accepting_a_failed_result_after_delivery_runs_what_waited_on_it() {
    let h = harness(
        "unresolved-accept-late",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T0": ["write:t0.md"], "T1": ["unmet"], "T2": ["write:t2.md"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T0", "m2", json!({})),
            subtask("T1", "m1", json!({ "accept": ["页面能打开"] })),
            subtask("T2", "m1", json!({ "deps": ["T1"] })),
        ]),
    )
    .await;
    wait_until(&h.runs, &run, "T0 done and T1 failed", |e| {
        subtask_event(e, "subtask.succeeded", "T0") && subtask_event(e, "subtask.failed", "T1")
    })
    .await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let first = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    assert_eq!(merge_of(&first).0, "held", "{first}");

    let (text, err) = tool(
        &h.runs,
        &run,
        "lead",
        "amend",
        json!({ "subtask": "T1", "text": "我打开过页面，可以用", "accept": true }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2 after the accept", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    wait_until(&h.runs, &run, "delivered again", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.runs, &run, "delivered").await;
    let again = events(&h.runs, &run).into_iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    assert_eq!(merge_of(&again).0, "merged", "{again}");
    assert_eq!(std::fs::read_to_string(h.repo.join("t2.md")).unwrap(), "T2\n");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask the lead cancels, saying why, is no longer unfinished work: the lead is not told of it
/// before delivery and the delivery brings the result back, but it lists the subtask with the
/// reason. Without a reason it is not cancelled.
#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_cancelled_with_a_reason_is_listed_and_holds_nothing() {
    let h = harness(
        "unresolved-cancelled",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["hold:t2-go"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 done, T2 at work", |e| {
        subtask_event(e, "subtask.succeeded", "T1") && subtask_event(e, "attempt.started", "T2")
    })
    .await;
    let (text, err) = tool(&h.runs, &run, "lead", "cancel", json!({ "subtasks": ["T2"] })).await;
    assert!(err && text.contains("reason"), "{text}");
    let (text, err) =
        tool(&h.runs, &run, "lead", "cancel", json!({ "subtasks": ["T2"], "reason": "用户不要这一页了" })).await;
    assert!(!err && text.contains("已取消：T2"), "{text}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let evs = events(&h.runs, &run);
    assert!(held(&evs).is_empty(), "nothing unresolved to tell");
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert_eq!(merge_of(&d).0, "merged", "{d}");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n");
    let risks = d["risks"].to_string();
    assert!(risks.contains("T2：被负责人取消") && risks.contains("理由：用户不要这一页了"), "{risks}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person accepts a held delivery and bringing it back stops on something in the way: the
/// lead is handed it, and its turn's delivery tries the merge again rather than holding the result
/// once more, the person having accepted it already.
#[tokio::test(flavor = "multi_thread")]
async fn an_accepted_held_result_is_not_held_again_after_the_lead_deals_with_the_merge() {
    let h = harness(
        "unresolved-accept-stop",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let first = events(&h.runs, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    assert_eq!(merge_of(&first).0, "held", "{first}");
    for _ in 0..100 {
        if h.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().main.in_turn()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // A file of the person's own, not committed, is in the way of the run's new notes.md.
    std::fs::write(h.repo.join("notes.md"), "mine\n").unwrap();
    assert!(request_action(&h.runs, &run, &req(json!({ "type": "accept" }))).await.is_ok(), "handed to the lead");
    assert!(!has(&events(&h.runs, &run), "run.accepted"));
    wait_until(&h.runs, &run, "delivered again", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.runs, &run, "delivered").await;
    let again = events(&h.runs, &run).into_iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    let (state, note) = merge_of(&again);
    assert!(state == "conflict" && !note.contains("看过后验收"), "tried again, not held: {again}");

    // The person clears it and accepts: the result is on the branch.
    std::fs::remove_file(h.repo.join("notes.md")).unwrap();
    for _ in 0..100 {
        if h.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().main.in_turn()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    act(&h, &run, json!({ "type": "accept" }));
    assert_eq!(status(&h.runs, &run), "accepted");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n");
    // Brought back by the acceptance: the stops handed over before no longer count, so later
    // work that leaves something unfinished is held again, and a new stop goes to the lead.
    assert!(!h.runs.accepted_unmerged(&run) && h.runs.merge_stop(&run).is_none());
    let _ = std::fs::remove_dir_all(&h.dir);
}
