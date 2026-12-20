//! Flow tests of the word before delivery (docs/domains/20261031-run_lifecycle.md#delivery_conditions):
//! a round that leaves failures or rejections unresolved is told to the lead once, whatever it
//! then does; a clean round is delivered without it.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;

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
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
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
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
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
    app2.runs.recover().unwrap();
    app2.runs.resume_run(&run).await.unwrap();
    wait_delivered(&app2, &run).await;
    let evs = events(&app2, &run);
    assert_eq!(held(&evs).len(), 1, "told once across the restart");
    assert_eq!(h.calls().lines().filter(|l| *l == "delivery check").count(), 1, "{}", h.calls());
    assert!(
        evs.iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap().data.as_ref().unwrap()["risks"]
            .to_string()
            .contains("T1：失败")
    );
    app2.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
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
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The commit `repo`'s checked-out branch is at.
fn head(repo: &Path) -> String {
    let out = std::process::Command::new("git").args(["rev-parse", "HEAD"]).current_dir(repo).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn merge_of(d: &Value) -> (String, String) {
    (d["merge"]["state"].as_str().unwrap_or("").into(), d["merge"]["note"].as_str().unwrap_or("").into())
}

/// A delivery that leaves work unfinished is delivered, but its result stays in the run's worktree:
/// the person's branch and checkout do not move. A later turn of the lead that only answers a
/// question leaves that delivery as it is (no new delivery, nothing brought back); accepting
/// brings the result back.
#[tokio::test(flavor = "multi_thread")]
async fn unfinished_work_stays_off_the_branch_until_accepted() {
    let h = harness(
        "unresolved-held",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail"] }),
    );
    let tip = head(&h.repo);
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;

    let evs = events(&h.app, &run);
    let word = evs
        .iter()
        .find(|e| e.kind.as_str() == "user.message" && e.text.starts_with("[Janus] 交付前核对"))
        .and_then(|e| e.data.as_ref()?["text"].as_str().map(str::to_owned))
        .unwrap_or_default();
    assert!(word.contains("不会放进用户的分支") && !word.contains("照现在的样子合并"), "{word}");
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    let (state, note) = merge_of(&d);
    assert_eq!(state, "held", "{d}");
    assert!(note.contains("1 个子任务失败") && note.contains("没有放进") && note.contains("验收"), "{note}");
    assert!(!has(&evs, "run.merged"), "nothing merged");
    assert_eq!(head(&h.repo), tip, "the branch did not move");
    assert!(!h.repo.join("notes.md").exists(), "the checkout did not change");
    // Its row in the lists says so in amber, as its card does.
    let row = &h.app.listed(vec![h.app.k.db.record(&run).unwrap().unwrap()], Lang::Zh).unwrap()[0];
    assert_eq!((row.label.text.as_str(), row.label.tone), ("已交付 · 有没完成的", janus_base::pill::Tone::Amber));

    // A question answered: the files are as the delivery left them, so it stands as it was, with
    // its list to accept and its note; nothing is brought back.
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "T2 为什么失败了？" }));
    wait_until(&h.app, &run, "the answer", |e| {
        let asked = e.iter().rposition(|x| {
            x.kind.as_str() == "session.prompt"
                && x.data.as_ref().is_some_and(|d| d["prompt"].as_str().is_some_and(|p| p.contains("T2 为什么失败了")))
        });
        asked.is_some_and(|at| {
            e[at..].iter().any(|x| {
                x.kind.as_str() == "member.status"
                    && x.subtask.is_none()
                    && x.data.as_ref().is_some_and(|d| d["status"] == "waiting_for_input")
            })
        })
    })
    .await;
    assert_eq!(status(&h.app, &run), "delivered");
    let evs = events(&h.app, &run);
    assert_eq!(evs.iter().filter(|e| e.kind.as_str() == "run.delivered").count(), 1, "not delivered again");
    assert!(!has(&evs, "run.merged") && head(&h.repo) == tip && !h.repo.join("notes.md").exists());

    // Accepting brings it back.
    for _ in 0..100 {
        if h.app.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().main.in_turn()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    act(&h, &run, json!({ "type": "accept" }));
    assert_eq!(status(&h.app, &run), "accepted");
    let accepted = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.accepted").unwrap();
    assert!(accepted.text.contains("结果已合并到"), "{}", accepted.text);
    // What a Loop or the memory reads of the run says where the result is now.
    let told = h.app.ports.runs.last_delivery_text(&run).unwrap();
    assert!(told.contains("结果已合并到") && !told.contains("没有放进"), "{told}");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n", "on the branch now");
    assert_ne!(head(&h.repo), tip);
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
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;
    let first = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    assert_eq!(merge_of(&first).0, "held", "{first}");

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "把 T2 重做" }));
    wait_until(&h.app, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "把 T2 重做")
        })
    })
    .await;
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T2", "session": "new" })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T2 redone", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    wait_until(&h.app, &run, "delivered again", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.app, &run, "delivered").await;
    let evs = events(&h.app, &run);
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
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;

    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "再加一个 T3" }));
    wait_until(&h.app, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再加一个 T3")
        })
    })
    .await;
    let (text, err) =
        tool(&h.app, &run, "lead", "orchestrate", json!({ "subtasks": [subtask("T3", "m1", json!({}))] })).await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T3 done", |e| subtask_event(e, "subtask.succeeded", "T3")).await;
    std::fs::write(h.dir.join("fake/round-go"), "").unwrap();
    wait_until(&h.app, &run, "delivered again", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    let evs = events(&h.app, &run);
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

/// A verification handed out after a merge-back checks a subtask brought back before: its
/// rejection holds the work done since, though the subtask it checks was merged already.
#[tokio::test(flavor = "multi_thread")]
async fn a_rejection_of_merged_work_holds_what_came_after() {
    let h = harness(
        "unresolved-recheck",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["write:notes.md"], "V1": ["unmet"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    wait_status(&h.app, &run, "delivered").await;
    assert!(has(&events(&h.app, &run), "run.merged"), "a clean delivery is merged");
    let tip = head(&h.repo);

    // The lead's own edit after the delivery, then a verification of T1 that rejects it.
    let workdir = serde_json::to_value(h.app.k.db.record(&run).unwrap().unwrap()).unwrap()["workdir"]
        .as_str()
        .map(PathBuf::from)
        .unwrap();
    std::fs::write(workdir.join("lead.md"), "lead\n").unwrap();
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [subtask("V1", "m2", json!({ "verifies": "T1" }))] }),
    )
    .await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "delivered again", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.app, &run, "delivered").await;
    let again = events(&h.app, &run).into_iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    let (state, note) = merge_of(&again);
    assert!(state == "held" && note.contains("1 个验证没通过"), "{again}");
    assert_eq!(head(&h.repo), tip, "the branch did not move");
    assert!(!h.repo.join("lead.md").exists());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// After a held delivery the lead accepts the failed subtask's result: what waited on it, and the
/// verification of it, run then (nothing else would start them), and the next delivery brings the
/// result back.
#[tokio::test(flavor = "multi_thread")]
async fn accepting_a_failed_result_after_delivery_runs_what_waited_on_it() {
    let h = harness(
        "unresolved-accept-late",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T0": ["write:t0.md"], "T1": ["unmet"], "T2": ["write:t2.md"], "V1": ["ok"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T0", "m2", json!({})),
            subtask("T1", "m1", json!({ "accept": ["页面能打开"] })),
            subtask("T2", "m1", json!({ "deps": ["T1"] })),
            subtask("V1", "m2", json!({ "verifies": "T1" })),
        ]),
    )
    .await;
    wait_until(&h.app, &run, "T0 done and T1 failed", |e| {
        subtask_event(e, "subtask.succeeded", "T0") && subtask_event(e, "subtask.failed", "T1")
    })
    .await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let first = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    assert_eq!(merge_of(&first).0, "held", "{first}");

    let (text, err) =
        tool(&h.app, &run, "lead", "amend", json!({ "subtask": "T1", "text": "我打开过页面，可以用", "accept": true }))
            .await;
    assert!(!err, "{text}");
    wait_until(&h.app, &run, "T2 and V1 after the accept", |e| {
        subtask_event(e, "subtask.succeeded", "T2") && subtask_event(e, "subtask.succeeded", "V1")
    })
    .await;
    wait_until(&h.app, &run, "delivered again", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.app, &run, "delivered").await;
    let again = events(&h.app, &run).into_iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    assert_eq!(merge_of(&again).0, "merged", "{again}");
    assert_eq!(std::fs::read_to_string(h.repo.join("t2.md")).unwrap(), "T2\n");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A verification the lead cancels, saying why, is no longer unfinished work: the lead is not told
/// of it before delivery, and the delivery brings the result back. Cancelling the subtask it checks
/// cancels it too, and holds nothing either.
#[tokio::test(flavor = "multi_thread")]
async fn a_verification_the_lead_cancels_does_not_hold_the_result() {
    let h = harness(
        "unresolved-cancel-check",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["write:notes.md"], "V1": ["hold:v1-go"], "T2": ["hold:t2-go"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({})),
            subtask("V1", "m2", json!({ "verifies": "T1" })),
            subtask("T2", "m1", json!({ "deps": ["T1"] })),
        ]),
    )
    .await;
    wait_until(&h.app, &run, "V1 and T2 at work", |e| {
        subtask_event(e, "attempt.started", "V1") && subtask_event(e, "attempt.started", "T2")
    })
    .await;
    let (text, err) =
        tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": ["V1"], "reason": "用户自己会核对" })).await;
    assert!(!err && text.contains("V1"), "{text}");
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "orchestrate",
        json!({ "subtasks": [
        subtask("T3", "m1", json!({})), subtask("V3", "m2", json!({ "verifies": "T3", "deps": ["T3"] }))
    ] }),
    )
    .await;
    assert!(!err, "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": ["T3", "T2"], "reason": "不做了" })).await;
    assert!(!err && text.contains("V3"), "{text}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let evs = events(&h.app, &run);
    assert!(held(&evs).is_empty(), "nothing unresolved to tell");
    let d = evs.iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.clone().unwrap();
    assert_eq!(merge_of(&d).0, "merged", "{d}");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Cancelling a rejecting verification that has concluded together with other subtasks: the others
/// are cancelled, and the reply says the verdict stands, as it does when it is cancelled alone.
#[tokio::test(flavor = "multi_thread")]
async fn cancelling_a_concluded_rejection_with_others_says_it_stands() {
    let h = harness(
        "unresolved-cancel-verdict",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["ok"], "V1": ["unmet"], "T5": ["hold:t5-go"] }),
    );
    let run = start(
        &h,
        json!([
            subtask("T1", "m1", json!({})),
            subtask("V1", "m2", json!({ "verifies": "T1" })),
            subtask("T5", "m1", json!({ "deps": ["T1"] })),
        ]),
    )
    .await;
    wait_until(&h.app, &run, "V1 rejected and T5 at work", |e| {
        subtask_event(e, "subtask.succeeded", "V1") && subtask_event(e, "attempt.started", "T5")
    })
    .await;
    let (text, err) = tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": ["V1"], "reason": "不需要" })).await;
    assert!(err && text.contains("V1") && text.contains("原判定保留"), "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "cancel", json!({ "subtasks": ["V1", "T5"], "reason": "不需要" })).await;
    assert!(!err && text.contains("已取消：T5") && text.contains("V1") && text.contains("原判定保留"), "{text}");
    h.app.runs.run(&run).unwrap().hub.st.lock().unwrap().status = RecordStatus::Cancelled;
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
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let first = events(&h.app, &run).into_iter().find(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    assert_eq!(merge_of(&first).0, "held", "{first}");
    for _ in 0..100 {
        if h.app.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().main.in_turn()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // A file of the person's own, not committed, is in the way of the run's new notes.md.
    std::fs::write(h.repo.join("notes.md"), "mine\n").unwrap();
    assert!(h.app.request_action(&run, &req(json!({ "type": "accept" }))).await.is_ok(), "handed to the lead");
    assert!(!has(&events(&h.app, &run), "run.accepted"));
    wait_until(&h.app, &run, "delivered again", |e| {
        e.iter().filter(|x| x.kind.as_str() == "run.delivered").count() == 2
    })
    .await;
    wait_status(&h.app, &run, "delivered").await;
    let again = events(&h.app, &run).into_iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap().data.unwrap();
    let (state, note) = merge_of(&again);
    assert!(state == "conflict" && !note.contains("看过后验收"), "tried again, not held: {again}");

    // The person clears it and accepts: the result is on the branch.
    std::fs::remove_file(h.repo.join("notes.md")).unwrap();
    for _ in 0..100 {
        if h.app.runs.run(&run).is_some_and(|r| !r.hub.st.lock().unwrap().main.in_turn()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    act(&h, &run, json!({ "type": "accept" }));
    assert_eq!(status(&h.app, &run), "accepted");
    assert_eq!(std::fs::read_to_string(h.repo.join("notes.md")).unwrap(), "T1\n");
    // Brought back by the acceptance: the stops handed over before no longer count, so later
    // work that leaves something unfinished is held again, and a new stop goes to the lead.
    assert!(!h.app.runs.accepted_unmerged(&run) && h.app.runs.merge_stop(&run).is_none());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run whose result was held off the branch can be stopped once it is at work again, and then
/// deleted: nothing of it is on the person's branch for stopping to leave behind. Once a delivery
/// brought it back, stopping is refused as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_held_run_at_work_again_can_be_stopped() {
    let h = harness(
        "unresolved-held-stop",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["write:notes.md"], "T2": ["fail", "work-fail", "hold:t2-go"] }),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T2 failed", |e| subtask_event(e, "subtask.failed", "T2")).await;
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let (text, err) = tool(&h.app, &run, "lead", "retry", json!({ "subtask": "T2", "session": "new" })).await;
    assert!(!err, "{text}");
    wait_status(&h.app, &run, "running").await;
    let r = h.app.runs.run(&run).unwrap();
    h.app.runs.action(&r, &action_of(json!({ "type": "cancel" }))).unwrap();
    assert_eq!(status(&h.app, &run), "cancelled");
    assert!(!h.repo.join("notes.md").exists(), "nothing reached the branch");
    let _ = std::fs::remove_dir_all(&h.dir);
}
