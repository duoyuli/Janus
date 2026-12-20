//! A lead that waits for its board in its own way (docs/decisions/20261219-lead_waits_natively.md):
//! `wait` tells a Codex lead to sleep, and a Claude Code lead to watch its events file with
//! Monitor and end its turn, instead of holding either; the board wakes them, with a push or a line
//! in the file, and nothing takes their rest for a stall or a goal that is done. A lead at work is
//! not pushed what only a resting one hears.

use super::*;

/// The run's agent is Codex, which takes steering.
fn on_codex(h: &Harness) {
    let mut agent = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["kind"] = json!("codex");
    h.app.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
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

    let r = h.app.runs.run(&run).unwrap();
    quiet_long(&r);
    h.app.sessions.watchdog(&*r);
    assert!(!has(&events(&h.app, &run), "lead.stalled"), "a sleeping lead is not silent");

    release(&h, "t1-go", "");
    wait_until(&h.app, &run, "the finish pushed", |_| pushes(&h.app, &run).iter().any(|p| p.contains("[完成] T1")))
        .await;
    assert!(h.calls().contains("steer [Janus 看板推送]"), "{}", h.calls());
    let (after, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!after.contains("[完成] T1"), "a pushed entry does not come again: {after}");

    // Woken, the lead's silence counts again.
    quiet_long(&r);
    h.app.sessions.watchdog(&*r);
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

/// A Claude Code lead's `wait` tells it to watch its events file with Monitor from the next line
/// and end its turn. While the Monitor runs it is neither reported silent nor asked whether its
/// goal is done; a `wait` meanwhile says to just end the turn. A finished subtask is written to
/// the file, counted as read, and wakes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_monitors_its_events_file_until_the_board_wakes_it() {
    let h = harness_with("native-monitor", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }), |c| {
        c.sessions.goal_settle = Duration::from_secs(1)
    });
    std::fs::write(h.dir.join("fake/monitor"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;

    let began = tokio::time::Instant::now();
    let (told, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(began.elapsed() < Duration::from_secs(5), "took {:?}", began.elapsed());
    let cmd = told.split('`').nth(1).unwrap_or_default().to_string();
    assert!(cmd.starts_with("tail -n +1 -F '") && cmd.contains("lead-events"), "{told}");
    assert!(told.contains("Monitor") && told.contains("1800000"), "{told}");
    release(&h, "monitor-go", &cmd);
    let r = h.app.runs.run(&run).unwrap();
    for _ in 0..100 {
        if r.lead_monitors() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(r.lead_monitors(), "the Monitor call was seen: {}", h.calls());

    // Longer than the settle wait: a lead waiting for its board is not asked about its goal.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert!(!h.calls().contains("goal check"), "{}", h.calls());
    quiet_long(&r);
    h.app.sessions.watchdog(&*r);
    assert!(!has(&events(&h.app, &run), "lead.stalled"), "a monitoring lead is not silent");
    let (again, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(again.contains("Monitor 还在"), "{again}");

    release(&h, "t1-go", "");
    wait_until(&h.app, &run, "the finish written", |_| h.calls().contains("monitor woke [Janus 看板推送]")).await;
    assert!(pushes(&h.app, &run).iter().any(|p| p.contains("[完成] T1")), "recorded as a push");
    let file = std::fs::read_to_string(h.app.sessions.dirs(&r).lead_events()).unwrap();
    assert!(file.contains("[完成] T1"), "{file}");
    let (after, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!after.contains("[完成] T1"), "a written entry does not come again: {after}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    assert!(!h.calls().contains("goal check"), "{}", h.calls());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Monitor that only names some other file is not the lead watching its board.
#[tokio::test(flavor = "multi_thread")]
async fn a_monitor_on_another_file_is_not_a_wait() {
    let h = harness("native-other", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    std::fs::write(h.dir.join("fake/monitor"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let other = h.dir.join("other.log");
    std::fs::write(&other, "").unwrap();
    release(&h, "monitor-go", &format!("tail -n +1 -F '{}'", other.display()));
    wait_until(&h.app, &run, "the Monitor call", |_| h.calls().contains("monitor tail")).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!h.app.runs.run(&run).unwrap().lead_monitors());
    release(&h, "t1-go", "");
    wait_until(&h.app, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(pushes(&h.app, &run).is_empty(), "{:?}", pushes(&h.app, &run));
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 30 })).await;
    assert!(board.contains("[完成] T1"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The Monitor command `wait` gives a Claude Code lead, once its Monitor is seen watching.
async fn arm_monitor(h: &Harness, run: &str) -> Arc<Run> {
    let (told, _) = tool(&h.app, run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    let cmd = told.split('`').nth(1).unwrap_or_default().to_string();
    assert!(cmd.contains("lead-events"), "{told}");
    release(h, "monitor-go", &cmd);
    let r = h.app.runs.run(run).unwrap();
    for _ in 0..100 {
        if r.lead_monitors() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(r.lead_monitors(), "the Monitor call was seen: {}", h.calls());
    r
}

/// A subtask that finishes while a Claude Code lead sets its Monitor up (it loads the tool
/// first, so it is neither told to rest any more nor watching yet) is written to the file as soon
/// as the Monitor starts, instead of waiting for the Monitor to expire.
#[tokio::test(flavor = "multi_thread")]
async fn a_finish_while_the_monitor_is_set_up_reaches_the_file() {
    let h = harness("native-setup", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    std::fs::write(h.dir.join("fake/monitor"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (told, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    let cmd = told.split('`').nth(1).unwrap_or_default().to_string();
    assert!(cmd.contains("lead-events"), "{told}");

    // ToolSearch loading Monitor: a call that is not `wait`.
    let r = h.app.runs.run(&run).unwrap();
    r.tell_lead_rests(false);
    release(&h, "t1-go", "");
    wait_until(&h.app, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(pushes(&h.app, &run).is_empty(), "a lead at work is not pushed it: {:?}", pushes(&h.app, &run));

    release(&h, "monitor-go", &cmd);
    wait_until(&h.app, &run, "the finish written", |_| h.calls().contains("monitor woke [Janus 看板推送]")).await;
    let file = std::fs::read_to_string(h.app.sessions.dirs(&r).lead_events()).unwrap();
    assert!(file.contains("[完成] T1"), "{file}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Claude Code lead whose Monitor watches rests only while it has no call running: a call that
/// hangs is reported as any lead's silence. Once it stops the Monitor, pushes go into its
/// session again and `wait` says how to start another.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_at_work_or_without_its_monitor_does_not_rest() {
    let h = harness("native-stop", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    std::fs::write(h.dir.join("fake/monitor"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let r = arm_monitor(&h, &run).await;

    r.hub.with_watch(&SessionKey::Lead, 0, |w| w.in_call = true);
    quiet_long(&r);
    h.app.sessions.watchdog(&*r);
    assert!(has(&events(&h.app, &run), "lead.stalled"), "a call that hangs under the Monitor is reported");
    r.hub.with_watch(&SessionKey::Lead, 0, |w| w.in_call = false);

    std::fs::write(h.dir.join("fake/monitor-stop"), "").unwrap();
    wait_until(&h.app, &run, "the Monitor stopped", |_| h.calls().contains("monitor stopped")).await;
    for _ in 0..100 {
        if !r.lead_monitors() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!r.lead_monitors(), "TaskStop ends the Monitor's watch");
    let (again, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(again.contains("tail -n +") && !again.contains("Monitor 还在"), "{again}");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}
