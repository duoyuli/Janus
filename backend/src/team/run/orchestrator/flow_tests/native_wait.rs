//! A lead that waits for its board in its own way (docs/decisions/20261219-lead_waits_natively.md):
//! `wait` tells a Codex lead to sleep instead of holding it, the board wakes it with a push, and
//! nothing takes its sleep for a stall; a lead at work is not pushed what only a resting one hears.

use super::*;

/// The run's agent is Codex, which takes steering.
fn on_codex(h: &Harness) {
    let mut agent = h.app.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["kind"] = json!("codex");
    h.app.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
}

/// Janus's pushes into the lead's session so far.
fn pushes(app: &Arc<App>, run: &str) -> Vec<String> {
    events(app, run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "board"))
        .map(|e| e.data.unwrap()["prompt"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// The lead's quiet spell began long ago, as the watchdog sees it.
fn quiet_long(run: &Run) {
    run.hub.with_watch(&SessionKey::Lead, 0, |w| w.last_ms = now_ms() - 3_600_000);
}

/// A Codex lead's `wait` returns at once and tells it to sleep; asleep, it is not reported
/// silent, and a subtask that finishes is pushed to wake it. Once awake it is reported as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_sleeps_until_the_board_wakes_it() {
    let h = harness("native-sleep", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    on_codex(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;

    let began = tokio::time::Instant::now();
    let (told, err) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(!err && began.elapsed() < Duration::from_secs(5), "{told} after {:?}", began.elapsed());
    assert!(told.contains("sleep 工具") && told.contains("子任务"), "{told}");

    let r = h.app.run(&run).unwrap();
    quiet_long(&r);
    h.app.watchdog(&*r);
    assert!(!has(&events(&h.app, &run), "lead.stalled"), "a sleeping lead is not silent");

    release(&h, "t1-go", "");
    wait_until(&h.app, &run, "the finish pushed", |_| pushes(&h.app, &run).iter().any(|p| p.contains("[完成] T1")))
        .await;
    assert!(h.calls().contains("steer [Janus 看板推送]"), "{}", h.calls());
    let (after, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!after.contains("[完成] T1"), "a pushed entry does not come again: {after}");

    // Woken, the lead's silence counts again.
    quiet_long(&r);
    h.app.watchdog(&*r);
    assert!(has(&events(&h.app, &run), "lead.stalled"), "an awake lead is watched");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Codex lead told to sleep that calls `wait` again is held, as any lead is, and the finish
/// ends that wait rather than being pushed.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_that_waits_again_is_held() {
    let h = harness("native-again", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    on_codex(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (told, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(told.contains("sleep 工具"), "{told}");

    let (app, id) = (h.app.clone(), run.clone());
    let began = tokio::time::Instant::now();
    let held = tokio::spawn(async move { tool(&app, &id, "lead", "wait", json!({ "timeout_sec": 120 })).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!held.is_finished(), "held, not told again at once");
    release(&h, "t1-go", "");
    let (woke, _) = held.await.unwrap();
    assert!(began.elapsed() < Duration::from_secs(15), "took {:?}", began.elapsed());
    assert!(woke.contains("[完成] T1") && !woke.contains("sleep 工具"), "{woke}");
    assert!(pushes(&h.app, &run).iter().all(|p| !p.contains("[完成] T1")), "the wait brought it");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead at work, not told to rest, is not pushed a finished subtask: it would only be
/// interrupted. It reads it on its next `wait`.
#[tokio::test(flavor = "multi_thread")]
async fn a_working_lead_is_not_pushed_a_finished_subtask() {
    let h = harness("native-working", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    on_codex(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(pushes(&h.app, &run).is_empty(), "{:?}", pushes(&h.app, &run));
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 5 })).await;
    assert!(board.contains("[完成] T1") && !board.contains("sleep 工具"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
