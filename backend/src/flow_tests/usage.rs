//! Flow tests of the usage ledger over real runs against the scripted agent
//! (docs/interfaces/20261213-usage.md#usage_accounting).

use super::*;
use janus_kernel::records::RecordsDb;

/// The usage ledger over a real run. T1's agent reports tokens with a subagent in its quota rows, a
/// cost and three context snapshots; T2's reports context only; T3's reports two turns that grow,
/// which add up. All of it comes from the events, so the board, a subtask's detail, the delivery and
/// a replay after a restart say the same numbers.
#[tokio::test(flavor = "multi_thread")]
async fn usage_ledger_covers_a_run_and_survives_a_restart() {
    let h = harness(
        "usage-ledger",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["usage"], "T2": ["usage-quiet"], "T3": ["usage-turns"] }),
    );
    let run = start(
        &h,
        json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({})), subtask("T3", "m1", json!({}))]),
    )
    .await;
    // T3 ends its first turn with a question; the answered turn reports its own tokens.
    wait_until(&h.app, &run, "T3 asks", |e| subtask_event(e, "question.asked", "T3")).await;
    let asked = events(&h.app, &run)
        .into_iter()
        .find(|e| e.kind.as_str() == "question.asked" && e.subtask.as_deref() == Some("T3"))
        .unwrap();
    act(&h, &run, json!({ "type": "answer", "key": asked.data.unwrap()["key"], "subtask": "T3", "answer": "alpha" }));
    wait_until(&h.app, &run, "all done", |e| e.iter().filter(|e| e.kind.as_str() == "subtask.succeeded").count() == 3)
        .await;

    // The lead reads each finished subtask's time and how full its session got.
    let (board, _) = tool(&h.app, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    let t1 = board.split("[完成] T1").nth(1).expect("T1 on the board");
    // The context is a number and its share of the window, written as the session card writes it.
    assert!(t1.contains("\n  用时：") && t1.contains("会话上下文 61K / 200K（30%）"), "{board}");
    // T3's agent never reported its context: the line says nothing about it rather than a wrong number.
    let t3 = board.split("[完成] T3").nth(1).expect("T3 on the board").split("\n- ").next().unwrap();
    assert!(t3.contains("\n  用时：") && !t3.contains("上下文"), "{board}");

    use janus_agents::usage::Completeness;
    let l = janus_agents::usage::ledger(&events(&h.app, &run));
    // The quota rows replace the main-loop usage: 1500 for the main model and 500 for a subagent.
    let t1 = l.subtask("T1").unwrap();
    assert_eq!(
        (t1.tokens.total, t1.tokens.input, t1.tokens.output, t1.tokens.cached_read),
        (Some(2000), Some(1400), Some(400), Some(200)),
        "{t1:?}"
    );
    assert_eq!(t1.completeness, Completeness::Complete);
    assert_eq!(
        (t1.context.used, t1.context.peak, t1.context.size, t1.context.reports),
        (Some(61000), Some(61000), Some(200000), 3),
        "snapshots are never added to the tokens"
    );
    assert_eq!((t1.cost.lines.len(), t1.cost.lines[0].currency.as_str(), t1.cost.lines[0].amount), (1, "USD", 0.25));
    // A session that only reports context has no token usage: 「未上报」, not 0.
    let t2 = l.subtask("T2").unwrap();
    assert_eq!((t2.tokens.total, t2.completeness, t2.context.used), (None, Completeness::Missing, Some(18000)));
    // Two turns that grow, 1000 then 2500: each is the work of its own prompt.
    assert_eq!((l.subtask("T3").unwrap().tokens.total, l.subtask("T3").unwrap().turns), (Some(3500), 2));
    // The lead reported nothing, so the run is partial; no cost is invented.
    assert_eq!((l.run.tokens.total, l.run.completeness), (Some(5500), Completeness::Partial));
    assert!(l.run.missing_sessions >= 1, "the lead reported no tokens: {:?}", l.run);
    assert_eq!(l.run.cost.lines.iter().map(|c| c.amount).collect::<Vec<_>>(), [0.25]);

    // The board's overview shows who the members are, not what they spent; a subtask's detail carries the
    // numbers and answers when usage is missing.
    let (text, err) = tool(&h.app, &run, "lead", "board", json!({})).await;
    assert!(!err && !text.contains("tokens") && !text.contains("用量"), "{text}");
    let (text, err) = tool(&h.app, &run, "lead", "board", json!({ "subtask": "T1" })).await;
    assert!(
        !err && text.contains("2,000 tokens")
            && text.contains("0.25 USD")
            && text.contains("最近一次会话的上下文 61,000 / 200,000"),
        "{text}"
    );
    let (text, err) = tool(&h.app, &run, "lead", "board", json!({ "subtask": "T2" })).await;
    assert!(!err && text.contains("未上报") && !text.contains("0 tokens"), "{text}");

    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let evs = events(&h.app, &run);

    // The same events, read back by a new process, give the same ledger.
    let last = evs.last().unwrap().seq;
    let before = janus_agents::usage::ledger(&evs);
    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.runs.recover().unwrap();
    let replayed: Vec<Event> = app2.k.db.events(&run, 0).unwrap().into_iter().filter(|e| e.seq <= last).collect();
    assert_eq!(
        serde_json::to_value(&before).unwrap(),
        serde_json::to_value(janus_agents::usage::ledger(&replayed)).unwrap(),
        "replay and restart give the same numbers"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A cancelled run: the attempt that was running is marked cancelled — Janus writes no attempt
/// event for it — while what the other sessions already reported stays counted, and the ledger
/// still answers.
#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_run_marks_the_running_attempt_and_keeps_reported_usage() {
    let h = harness("usage-cancel", &[("lead", false), ("m1", true)], json!({ "T1": ["usage"], "T2": ["slow"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 done", |e| {
        e.iter().any(|e| e.kind.as_str() == "subtask.succeeded" && e.subtask.as_deref() == Some("T1"))
    })
    .await;
    wait_until(&h.app, &run, "T2 running", |e| {
        e.iter().any(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T2"))
    })
    .await;
    act(&h, &run, json!({ "type": "cancel" }));
    wait_until(&h.app, &run, "cancel", |e| has(e, "run.cancelled")).await;
    let l = janus_agents::usage::ledger(&events(&h.app, &run));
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
