//! A lead that waits for its board in its own way (docs/decisions/20261219-lead_waits_natively.md):
//! `wait` tells a Codex lead to sleep, and a Claude Code lead whose goal is active to watch its
//! events file with Monitor and end its turn, instead of holding either; the board wakes them, with
//! a push or a line in the file, and nothing takes their rest for a stall or a goal that is done. A
//! lead at work is not pushed what only a resting one hears.

use super::*;
use janus_session::watch::CallsOut;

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

    r.hub.with_watch(&SessionKey::Lead, 0, |w| w.calls_out = CallsOut::Work);
    quiet_long(&r);
    h.app.sessions.watchdog(&*r);
    assert!(has(&events(&h.app, &run), "lead.stalled"), "a call that hangs under the Monitor is reported");
    r.hub.with_watch(&SessionKey::Lead, 0, |w| w.calls_out = CallsOut::Nothing);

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
