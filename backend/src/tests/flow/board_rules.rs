//! What the board accepts and how it keeps order: orchestrations checked one at a time, a
//! dependency named twice, collaborator input sizes, a lead's reply kept for its own subtask, and the
//! pause before a failed attempt is tried again.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_model::run::status::SubtaskStatus;

/// The attempts of `id` that started, each with its data.
fn started(evs: &[Event], id: &str) -> Vec<Value> {
    evs.iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some(id))
        .map(|e| e.data.clone().unwrap())
        .collect()
}

/// An automatic retry that breaks off again before the agent did anything does not fail its
/// subtask nor count as an attempt: Janus pauses the run and tells the person why. Once they
/// continue it, the subtask goes back into the session it broke off from and finishes.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_without_progress_pauses_the_run() {
    let h =
        harness_with("retry-stuck", &[("lead", false), ("m1", true)], json!({ "T1": ["fail", "fail", "ok"] }), |c| {
            c.runs.retry_after = Duration::from_millis(300)
        });
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    // The pause is said before the failure it is for.
    wait_until(&h.app, &run, "the run paused", |e| has(e, "run.paused") && after_failures(e, "T1").len() == 2).await;
    let evs = events(&h.app, &run);
    assert_eq!(after_failures(&evs, "T1"), ["retry", "paused"]);
    assert!(!has(&evs, "subtask.failed"), "the subtask does not fail");
    let paused = evs.iter().find(|e| e.kind.as_str() == "run.paused").unwrap();
    assert_eq!((paused.actor.as_str(), paused.to.as_deref()), ("janus", Some("user")));
    let d = paused.data.as_ref().unwrap();
    assert_eq!((d["subtask"].as_str(), d["member"].as_str()), (Some("T1"), Some("m1")));
    assert!(d["error"].as_str().unwrap().contains("scripted failure"), "{d}");
    {
        let r = h.app.runs.run(&run).unwrap();
        let st = r.hub.st.lock().unwrap();
        assert!(st.paused());
        let t = st.subtasks.iter().find(|t| t.def.id == "T1").unwrap();
        assert_eq!((t.status(), t.attempts - t.retry_base), (SubtaskStatus::Pending, 1), "not counted");
    }
    // The person hears why, with 「继续」; nothing starts meanwhile.
    let inbox = h.app.holding.inbox(Lang::Zh, now_ms()).unwrap();
    let entry = inbox.pending.iter().find(|e| e.run == run && e.kind.as_str() == "run_paused").unwrap();
    assert!(entry.title.contains("重试时还是断了") && entry.title.contains("T1"), "{}", entry.title);
    // The lists say so too, and do not count it as at work (D1).
    let listed = h.app.holding.listed(vec![h.app.k.db.record(&run).unwrap().unwrap()], Lang::Zh).unwrap();
    assert_eq!((listed[0].label.text.as_str(), listed[0].at_work), ("已暂停", false));
    let working = |h: &Harness| h.app.holding.sidebar(Lang::Zh).unwrap().projects[0].working;
    assert_eq!(working(&h), 0, "the sidebar does not count it as at work in its project");
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(started(&events(&h.app, &run), "T1").len(), 2, "paused: no attempt starts");
    act(&h, &run, json!({ "type": "resume" }));
    let listed = h.app.holding.listed(vec![h.app.k.db.record(&run).unwrap().unwrap()], Lang::Zh).unwrap();
    assert_eq!((listed[0].label.text.as_str(), listed[0].at_work, working(&h)), ("干活中", true, 1));
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let opened = started(&events(&h.app, &run), "T1");
    assert_eq!(opened.len(), 3);
    assert_eq!(opened[2]["session"], opened[0]["session"], "back into the session that broke off");
    let prompt = opened[2]["prompt"].as_str().unwrap();
    assert!(prompt.contains("上一次尝试因为"), "told why: {prompt}");
    assert!(!h.app.holding.inbox(Lang::Zh, now_ms()).unwrap().pending.iter().any(|e| e.kind.as_str() == "run_paused"));
    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Two sessions that break off again pause the run once (A7, D9): the second only adds its
/// failure, and the run's page and inbox name both, each with why. One continue sends both back.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_session_breaking_off_adds_to_the_pause() {
    let h = harness_with(
        "retry-stuck-two",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["fail", "holdfail:t1-go", "ok"], "T2": ["fail", "holdfail:t2-go", "ok"] }),
        |c| c.runs.retry_after = Duration::from_millis(300),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.app, &run, "both retries at work", |e| started(e, "T1").len() == 2 && started(e, "T2").len() == 2)
        .await;
    std::fs::write(h.dir.join("fake/t1-go"), "").unwrap();
    wait_until(&h.app, &run, "the run paused", |e| has(e, "run.paused")).await;
    std::fs::write(h.dir.join("fake/t2-go"), "").unwrap();
    wait_until(&h.app, &run, "T2 broke off too", |e| after_failures(e, "T2").len() == 2).await;
    let evs = events(&h.app, &run);
    assert_eq!(after_failures(&evs, "T2"), ["retry", "paused"]);
    assert_eq!(evs.iter().filter(|e| e.kind.as_str() == "run.paused").count(), 1, "paused once");
    let inbox = h.app.holding.inbox(Lang::Zh, now_ms()).unwrap();
    let entries: Vec<_> = inbox.pending.iter().filter(|e| e.run == run && e.kind.as_str() == "run_paused").collect();
    assert_eq!(entries.len(), 1, "one entry for the pause");
    assert!(entries[0].title.contains("2 个会话"), "{}", entries[0].title);
    let view = h.app.pages.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
    let note = view.pause_note.as_ref().expect("a pause note");
    assert!(note.fix.contains("T1") && note.fix.contains("T2"), "each session with why: {}", note.fix);
    let fact = view.board.pending.iter().find(|o| o.kind == janus_model::pending::PendingKind::RunPaused).unwrap();
    assert_eq!(fact.subtasks, ["T1", "T2"]);
    act(&h, &run, json!({ "type": "resume" }));
    for t in ["T1", "T2"] {
        wait_until(&h.app, &run, "done", |e| subtask_event(e, "subtask.succeeded", t)).await;
    }
    assert!(!h.app.holding.inbox(Lang::Zh, now_ms()).unwrap().pending.iter().any(|e| e.kind.as_str() == "run_paused"));
    finish_lead(&h);
    wait_until(&h.app, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A restart while Janus has paused the run: it waits for the person, who still sees why Janus
/// paused it (D8), and continuing it sends the subtask back into its session with the attempt that
/// paused it still not counted.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_keeps_the_pause_and_the_uncounted_attempt() {
    let h = harness_with(
        "retry-stuck-restart",
        &[("lead", false), ("m1", true)],
        json!({ "T1": ["fail", "fail", "ok"] }),
        |c| c.runs.retry_after = Duration::from_millis(300),
    );
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    // Written after `run.paused`, which it caused.
    wait_until(&h.app, &run, "the attempt that paused the run over", |e| {
        e.iter().filter(|e| e.kind == "attempt.failed").count() == 2
    })
    .await;
    stop(&h.app).await;
    let app2 = served_app(&h.dir, |_| {});
    app2.recover().unwrap();
    let interrupted = events(&app2, &run).into_iter().rfind(|e| e.kind.as_str() == "run.interrupted").unwrap();
    let d = interrupted.data.unwrap();
    assert_eq!(d["after"], "janus_paused", "it waits for the person");
    assert_eq!((d["causes"][0]["subtask"].as_str(), d["causes"][0]["member"].as_str()), (Some("T1"), Some("m1")));
    // Why, on the run's page and in the inbox; not as if the person had paused it.
    let view = app2.pages.record_view(&run, None, Lang::Zh, janus_view::Layout::default()).unwrap().unwrap();
    let note = view.pause_note.as_ref().expect("a pause note after the restart");
    assert!(note.title.contains("T1") && note.fix.contains("从中断处继续"), "{note:?}");
    let inbox = app2.holding.inbox(Lang::Zh, now_ms()).unwrap();
    let entry = inbox.pending.iter().find(|e| e.run == run && e.kind.as_str() == "interrupted").unwrap();
    assert!(entry.text.contains("Janus 暂停了任务") && entry.text.contains("T1"), "{}", entry.text);
    assert!(!entry.text.contains("你暂停"), "{}", entry.text);
    let r = app2.runs.resume_run(&run).await.unwrap();
    wait_until(&app2, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    {
        // Read once the third attempt is over: it may have started before a read right after resuming.
        let st = r.hub.st.lock().unwrap();
        let t = st.subtasks.iter().find(|t| t.def.id == "T1").unwrap();
        assert_eq!((t.attempts, t.retry_base), (3, 1), "the attempt that paused the run is still not counted");
    }
    let opened = started(&events(&app2, &run), "T1");
    assert_eq!(opened[2]["session"], opened[0]["session"], "back into the session that broke off");
    assert!(opened[2]["prompt"].as_str().unwrap().contains("上一次尝试因为"), "{}", opened[2]);
    finish_lead(&h);
    wait_until(&app2, &run, "delivery", |e| has(e, "run.delivered")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A retry does not go back into a session that broke off nearly full: it starts a new one with
/// the whole subtask and the reason the last attempt failed, and says why on record.
#[tokio::test(flavor = "multi_thread")]
async fn a_retry_starts_afresh_when_the_broken_session_was_full() {
    let h = harness("retry-full", &[("lead", false), ("m1", true)], json!({ "T1": ["high-ctx-fail", "ok"] }));
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 done", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let evs = events(&h.app, &run);
    let opened: Vec<&Value> = evs
        .iter()
        .filter(|e| e.kind.as_str() == "attempt.started" && e.subtask.as_deref() == Some("T1"))
        .map(|e| e.data.as_ref().unwrap())
        .collect();
    assert_ne!(opened[1]["session"], opened[0]["session"]);
    assert_eq!(opened[1]["continuation"]["fallback"], "context_over_75pct");
    let prompt = opened[1]["prompt"].as_str().unwrap();
    assert!(prompt.contains("scripted failure"), "the new session hears why the last attempt failed: {prompt}");
    finish_lead(&h);
    let _ = std::fs::remove_dir_all(&h.dir);
}
