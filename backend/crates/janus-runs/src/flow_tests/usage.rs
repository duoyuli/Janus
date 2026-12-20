//! Flow tests of the usage ledger over real runs against the scripted agent
//! (docs/interfaces/20261213-usage.md#usage_accounting).

use super::*;

/// A cancelled run: the attempt that was running is marked cancelled — Janus writes no attempt
/// event for it — while what the other sessions already reported stays counted, and the ledger
/// still answers.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_run_marks_the_running_attempt_and_keeps_reported_usage() {
    let h = harness("usage-cancel", &[("lead", false), ("m1", true)], json!({ "T1": ["usage"], "T2": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 done", |e| {
        e.iter().any(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1"))
    })
    .await;
    wait_until(&h.runs, &run, "T2 running", |e| {
        e.iter().any(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T2"))
    })
    .await;
    act(&h, &run, json!({ "type": "cancel" }));
    wait_until(&h.runs, &run, "cancel", |e| has(e, "run.cancelled")).await;
    let l = janus_agents::usage::ledger(&events(&h.runs, &run));
    assert_eq!(l.subtask("T1").unwrap().tokens.total, Some(2000), "usage reported before the cancel stays");
    let t2 = l.attempts.iter().find(|a| a.subtask == "T2").unwrap();
    assert_eq!(t2.state, janus_agents::usage::AttemptState::Cancelled);
    assert_eq!(t2.note.as_deref(), Some("任务被取消"));
    assert!(t2.duration_ms.is_some_and(|ms| ms >= 0), "{:?}", t2);
    assert_eq!(t2.tokens.total, None, "the cancelled attempt reported nothing: {:?}", t2);
    assert!(
        l.subtask_lines("T2", &janus_agents::usage::Names::new(), janus_base::lang::Lang::Zh)
            .iter()
            .any(|x| x.contains("已取消")),
        "{:?}",
        l.subtask_lines("T2", &janus_agents::usage::Names::new(), janus_base::lang::Lang::Zh)
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}
