//! A lead that waits for its board in its own way:
//! `wait` tells a Codex lead to sleep, and a Claude Code lead whose goal is active to watch its
//! events file with Monitor and end its turn, instead of holding either; the board wakes them, with
//! a push or a line in the file, and nothing takes their rest for a stall or a goal that is done. A
//! lead at work is not pushed what only a resting one hears.

use super::*;
use crate::orchestrator::PUSH_SETTLE;
use janus_session::{Ctx, Holder};

/// The run's agent is Codex, which takes steering.
fn on_codex(h: &Harness) {
    let mut agent = h.runs.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["kind"] = json!("codex");
    h.runs.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    std::fs::write(h.dir.join("fake/steer"), "").unwrap();
}

/// Janus's pushes into the lead's session so far.
fn pushes(runs: &Arc<Runs>, run: &str) -> Vec<String> {
    events(runs, run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "session.prompt" && e.data.as_ref().is_some_and(|d| d["channel"] == "board"))
        .map(|e| e.data.unwrap()["prompt"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// Twelve hours, the longest Codex sleeps.
const HALF_DAY: u64 = 43_200_000;

/// The lead calls its `sleep` tool, as Codex's runtime reports it, and is asleep once this returns.
async fn lead_sleeps(h: &Harness, run: &str, ms: u64) {
    let title = if ms.is_multiple_of(1000) { format!("Sleep {}s", ms / 1000) } else { format!("Sleep {ms}ms") };
    lead_calls(h, run, json!({ "sleep": ms }), &title).await;
    // The call is on record a moment before Janus knows the lead to be asleep.
    let asleep = || h.runs.run(run).is_some_and(|r| r.lead_sleeps());
    assert!(ms < 1000 || settle(&h.runs, Duration::from_secs(60), asleep).await, "never asleep");
}

/// The lead makes `call`, titled `title`, which is out once this returns.
async fn lead_calls(h: &Harness, run: &str, call: Value, title: &str) {
    let started = |evs: &[Event]| evs.iter().filter(|e| e.kind.as_str() == "tool.started" && e.text == title).count();
    let before = started(&events(&h.runs, run));
    release(h, "lead-call", &call.to_string());
    wait_until(&h.runs, run, title, |e| started(e) > before).await;
}

/// The lead's sleep ended `how` ("steered", "by itself") for the `n`th time, and Janus heard so.
async fn lead_woke(h: &Harness, run: &str, how: &str, n: usize) {
    let slept =
        |evs: &[Event]| evs.iter().filter(|e| e.kind.as_str() == "tool.call" && e.text.starts_with("Sleep ")).count();
    wait_until(&h.runs, run, "the lead awake", |e| slept(e) >= n).await;
    let last = h.calls().lines().rfind(|l| l.starts_with("lead woke")).map(str::to_owned);
    assert_eq!(last.as_deref(), Some(&*format!("lead woke {how}")));
}

/// Whether the watchdog, looking at a lead quiet for an hour, reports it silent.
fn reported_silent(h: &Harness, run: &str) -> bool {
    let stalls = || events(&h.runs, run).iter().filter(|e| e.kind.as_str() == "lead.stalled").count();
    let before = stalls();
    let r = h.runs.run(run).unwrap();
    quiet_long(&r);
    h.runs.sessions.watchdog(&*r);
    stalls() > before
}

/// The run that stood still for an hour (2026-12-23): `wait` told the lead to sleep and the first
/// finish woke it; it looked at the board and wrote to the other collaborator, then slept again
/// without calling `wait`. The next finish wakes it all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_asleep_again_without_wait_is_woken() {
    let h = harness(
        "native-resleep",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["hold:t1-go"], "T2": ["hold:t2-go"] }),
    );
    on_codex(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.runs, &run, "both started", |e| {
        subtask_event(e, "attempt.started", "T1") && subtask_event(e, "attempt.started", "T2")
    })
    .await;
    let (told, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(told.contains("sleep 工具"), "{told}");
    lead_sleeps(&h, &run, HALF_DAY).await;
    release(&h, "t1-go", "");
    lead_woke(&h, &run, "steered", 1).await;
    assert!(pushes(&h.runs, &run).iter().any(|p| p.contains("[完成] T1")));

    for (name, args) in [("board", json!({})), ("reply", json!({ "subtask": "T2", "text": "做完就交结果" }))] {
        let (text, err) = tool(&h.runs, &run, "lead", name, args).await;
        assert!(!err, "{name}: {text}");
    }
    lead_sleeps(&h, &run, HALF_DAY).await;
    let silent = reported_silent(&h, &run);
    release(&h, "t2-go", "");
    wait_until(&h.runs, &run, "T2 finished", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    let woken =
        settle(&h.runs, Duration::from_secs(10), || pushes(&h.runs, &run).iter().any(|p| p.contains("[完成] T2")))
            .await;
    assert!(woken, "T2's finish was never pushed to the sleeping lead: {:?}", pushes(&h.runs, &run));
    lead_woke(&h, &run, "steered", 2).await;
    assert!(!silent, "it waited for T2");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask that finished while the lead was at work, which is not pushed it, wakes the lead as
/// soon as it sleeps. A long call that is not `sleep`, a shell's `sleep` too, is work: its silence
/// counts.
#[tokio::test(flavor = "multi_thread")]
async fn a_finish_before_a_codex_lead_sleeps_wakes_it() {
    let h = harness("native-window", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    on_codex(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let shell = json!({ "kind": "execute", "title": "sleep 600", "rawInput": { "command": "sleep 600", "cwd": "/" } });
    lead_calls(&h, &run, shell, "sleep 600").await;
    // Only the lead's own sleep is one: not a collaborator's, on the same agent.
    let slept = json!({ "kind": "other", "title": "Sleep 60s", "rawInput": { "durationMs": 60_000 } });
    let by = |subtask| Ctx { member: "m1", subtask, attempt: None, goal: None };
    let r = h.runs.run(&run).unwrap();
    assert!(r.sleeps_in(&by(None), &slept) && !r.sleeps_in(&by(Some("T1")), &slept));
    assert!(!crate::testkit::test_run(1).sleeps_in(&by(None), &slept), "Claude Code has no such tool");
    release(&h, "t1-go", "");
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(pushes(&h.runs, &run).is_empty(), "a lead at work is not interrupted: {:?}", pushes(&h.runs, &run));
    assert!(reported_silent(&h, &run), "a call that hangs is reported");
    release(&h, "lead-call-end", "");
    wait_until(&h.runs, &run, "the command ended", |_| h.calls().contains("lead call ended")).await;

    lead_sleeps(&h, &run, HALF_DAY).await;
    lead_woke(&h, &run, "steered", 1).await;
    assert_eq!(pushes(&h.runs, &run).iter().filter(|p| p.contains("[完成] T1")).count(), 1);
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A sleep that ran out leaves the lead at work: a finish is not pushed any more, and its silence
/// counts.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_whose_sleep_ran_out_is_at_work() {
    let h = harness("native-ranout", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    on_codex(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (told, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(told.contains("sleep 工具"), "{told}");
    lead_sleeps(&h, &run, 1000).await;
    lead_woke(&h, &run, "by itself", 1).await;
    // Sleeping the same time again and again is waiting, not going in circles.
    for n in 2..=6 {
        lead_sleeps(&h, &run, 300).await;
        lead_woke(&h, &run, "by itself", n).await;
    }
    assert!(!has(&events(&h.runs, &run), "lead.stalled"), "{:?}", events(&h.runs, &run).last());
    assert!(reported_silent(&h, &run), "an awake lead is watched");
    release(&h, "t1-go", "");
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(pushes(&h.runs, &run).is_empty(), "{:?}", pushes(&h.runs, &run));
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 5 })).await;
    assert!(board.contains("[完成] T1"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A push the agent turns down leaves the lead asleep: its silence counts though another subtask
/// goes on, instead of the run standing still unseen.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_a_push_did_not_wake_is_reported() {
    let h = harness(
        "native-refused",
        &[("lead", false), ("m1", true), ("m2", true)],
        json!({ "T1": ["hold:t1-go"], "T2": ["hold:t2-go"] }),
    );
    on_codex(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({})), subtask("T2", "m2", json!({}))])).await;
    wait_until(&h.runs, &run, "both started", |e| {
        subtask_event(e, "attempt.started", "T1") && subtask_event(e, "attempt.started", "T2")
    })
    .await;
    lead_sleeps(&h, &run, 300).await;
    lead_woke(&h, &run, "by itself", 1).await;
    std::fs::write(h.dir.join("fake/steer-refuse"), "").unwrap();
    lead_sleeps(&h, &run, HALF_DAY).await;
    assert!(!reported_silent(&h, &run), "it waits for both");
    release(&h, "t1-go", "");
    wait_until(&h.runs, &run, "the push turned down", |e| {
        e.iter().any(|e| e.kind.as_str() == "message.routed" && e.data.as_ref().unwrap()["delivery"] == "queued")
    })
    .await;
    assert!(pushes(&h.runs, &run).iter().any(|p| p.contains("[完成] T1")));
    assert!(reported_silent(&h, &run), "the push did not wake it");
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Codex lead that sleeps on a question only it can answer waits for nothing: it is asked, and
/// its silence counts.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_asleep_on_a_question_to_it_is_asked() {
    let h = harness_with("native-asked", &[("lead", false), ("m1", true)], json!({ "T1": ["ask"] }), |c| {
        c.sessions.goal_settle = Duration::from_secs(2)
    });
    on_codex(&h);
    std::fs::write(h.dir.join("fake/goal-sticky"), "").unwrap();
    std::fs::write(h.dir.join("fake/goal-answers.json"), json!(["这就回答。"]).to_string()).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    lead_sleeps(&h, &run, HALF_DAY).await;
    lead_woke(&h, &run, "steered", 1).await;
    assert!(pushes(&h.runs, &run).iter().any(|p| p.contains("[提问] T1")), "{:?}", pushes(&h.runs, &run));
    lead_sleeps(&h, &run, HALF_DAY).await;
    assert!(reported_silent(&h, &run), "T1 waits for it");
    lead_woke(&h, &run, "steered", 2).await;
    wait_until(&h.runs, &run, "the ask", |_| h.calls().contains("goal check")).await;
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Codex lead that sleeps until the person answers its question is let sleep, neither asked nor
/// reported, and the answer wakes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_asleep_until_the_person_answers_is_left_alone() {
    let h = harness_with("native-person", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }), |c| {
        c.sessions.goal_settle = Duration::from_secs(1)
    });
    on_codex(&h);
    std::fs::write(h.dir.join("fake/goal-sticky"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let asks = json!({ "question": "部署到哪个环境？", "why": "只有用户能定" });
    let (text, err) = tool(&h.runs, &run, "lead", "ask_user", asks).await;
    assert!(!err, "{text}");
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 5 })).await;
    assert!(board.contains("[完成] T1"), "{board}");
    lead_sleeps(&h, &run, HALF_DAY).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(!h.calls().contains("goal check") && !h.calls().contains("lead woke"), "{}", h.calls());
    assert!(!reported_silent(&h, &run), "it waits for the person");
    let evs = events(&h.runs, &run);
    let key =
        evs.iter().find(|e| e.kind.as_str() == "question.escalated").unwrap().data.as_ref().unwrap()["key"].clone();
    act(&h, &run, json!({ "type": "answer", "key": key, "subtask": "", "answer": "测试" }));
    lead_woke(&h, &run, "steered", 1).await;
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Codex lead asleep with nothing on its board to wake it does not sleep its hours out: Janus
/// asks it about its goal, which wakes it, and until then its silence counts.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_asleep_with_nothing_to_wait_for_is_asked() {
    let h = harness_with("native-vain", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }), |c| {
        c.sessions.goal_settle = Duration::from_secs(2)
    });
    on_codex(&h);
    std::fs::write(h.dir.join("fake/goal-sticky"), "").unwrap();
    std::fs::write(h.dir.join("fake/goal-answers.json"), json!(["还要再核对一下。"]).to_string()).unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 5 })).await;
    assert!(board.contains("[完成] T1"), "{board}");
    lead_sleeps(&h, &run, HALF_DAY).await;
    assert!(reported_silent(&h, &run), "nothing will wake it");
    lead_woke(&h, &run, "steered", 1).await;
    wait_until(&h.runs, &run, "the ask", |_| h.calls().contains("goal check")).await;
    assert!(pushes(&h.runs, &run).is_empty(), "{:?}", pushes(&h.runs, &run));
    act(&h, &run, json!({ "type": "cancel" }));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Codex lead's `wait` returns at once and tells it to sleep; asleep, it is not reported
/// silent, and a subtask that finishes is pushed to wake it. Once awake it is reported as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_sleeps_until_the_board_wakes_it() {
    let h = harness("native-sleep", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    on_codex(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;

    let began = tokio::time::Instant::now();
    let (told, err) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(!err && began.elapsed() < Duration::from_secs(5), "{told} after {:?}", began.elapsed());
    assert!(told.contains("sleep 工具") && told.contains("子任务"), "{told}");

    let r = h.runs.run(&run).unwrap();
    quiet_long(&r);
    h.runs.sessions.watchdog(&*r);
    assert!(!has(&events(&h.runs, &run), "lead.stalled"), "a sleeping lead is not silent");

    release(&h, "t1-go", "");
    // The push is on record before the agent has it.
    wait_until(&h.runs, &run, "the finish pushed", |_| {
        pushes(&h.runs, &run).iter().any(|p| p.contains("[完成] T1")) && h.calls().contains("steer [Janus 看板推送]")
    })
    .await;
    let (after, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!after.contains("[完成] T1"), "a pushed entry does not come again: {after}");

    // Woken, the lead's silence counts again.
    quiet_long(&r);
    h.runs.sessions.watchdog(&*r);
    assert!(has(&events(&h.runs, &run), "lead.stalled"), "an awake lead is watched");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Codex lead told to sleep that calls `wait` again is held, as any lead is, and the finish
/// ends that wait rather than being pushed.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_that_waits_again_is_held() {
    let h = harness("native-again", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    on_codex(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (told, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(told.contains("sleep 工具"), "{told}");

    let (runs, id) = (h.runs.clone(), run.clone());
    let began = tokio::time::Instant::now();
    let held = tokio::spawn(async move { tool(&runs, &id, "lead", "wait", json!({ "timeout_sec": 120 })).await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!held.is_finished(), "held, not told again at once");
    release(&h, "t1-go", "");
    let (woke, _) = held.await.unwrap();
    assert!(began.elapsed() < Duration::from_secs(15), "took {:?}", began.elapsed());
    assert!(woke.contains("[完成] T1") && !woke.contains("sleep 工具"), "{woke}");
    assert!(pushes(&h.runs, &run).iter().all(|p| !p.contains("[完成] T1")), "the wait brought it");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A lead at work, not told to rest, is not pushed a finished subtask: it would only be
/// interrupted. It reads it on its next `wait`.
#[tokio::test(flavor = "multi_thread")]
async fn a_working_lead_is_not_pushed_a_finished_subtask() {
    let h = harness("native-working", &[("lead", false), ("m1", true)], json!({ "T1": ["ok"] }));
    on_codex(&h);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(pushes(&h.runs, &run).is_empty(), "{:?}", pushes(&h.runs, &run));
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 5 })).await;
    assert!(board.contains("[完成] T1") && !board.contains("sleep 工具"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Claude Code lead's `wait` tells it to watch its events file with Monitor from the next line
/// and end its turn. While the Monitor runs it is neither reported silent nor asked whether its
/// goal is done; a `wait` meanwhile says to just end the turn. A finished subtask is written to
/// the file, counted as read, and wakes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_monitors_its_events_file_until_the_board_wakes_it() {
    // Longer than Janus waits before a push, as in a real Janus: the lead has that much less to wake in.
    let settle = PUSH_SETTLE + Duration::from_secs(3);
    let h = harness_with("native-monitor", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }), |c| {
        c.sessions.goal_settle = settle
    });
    std::fs::write(h.dir.join("fake/monitor"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;

    let began = tokio::time::Instant::now();
    let (told, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(began.elapsed() < Duration::from_secs(5), "took {:?}", began.elapsed());
    let cmd = told.split('`').nth(1).unwrap_or_default().to_string();
    assert!(cmd.starts_with("tail -n +1 -F '") && cmd.contains("lead-events"), "{told}");
    assert!(told.contains("Monitor") && told.contains("1800000"), "{told}");
    release(&h, "monitor-go", &cmd);
    let r = h.runs.run(&run).unwrap();
    for _ in 0..100 {
        if r.lead_monitors() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(r.lead_monitors(), "the Monitor call was seen: {}", h.calls());

    // Longer than the settle wait: a lead waiting for its board is not asked about its goal.
    tokio::time::sleep(settle + Duration::from_millis(1500)).await;
    assert!(!h.calls().contains("goal check"), "{}", h.calls());
    quiet_long(&r);
    h.runs.sessions.watchdog(&*r);
    assert!(!has(&events(&h.runs, &run), "lead.stalled"), "a monitoring lead is not silent");
    let (again, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(again.contains("Monitor 还在"), "{again}");

    release(&h, "t1-go", "");
    wait_until(&h.runs, &run, "the finish written", |_| h.calls().contains("monitor woke [Janus 看板推送]")).await;
    assert!(pushes(&h.runs, &run).iter().any(|p| p.contains("[完成] T1")), "recorded as a push");
    let file = std::fs::read_to_string(h.runs.sessions.dirs(&r).lead_events()).unwrap();
    assert!(file.contains("[完成] T1"), "{file}");
    let (after, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 1 })).await;
    assert!(!after.contains("[完成] T1"), "a written entry does not come again: {after}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    assert!(!h.calls().contains("goal check"), "{}", h.calls());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Monitor that only names some other file is not the lead watching its board.
#[tokio::test(flavor = "multi_thread")]
async fn a_monitor_on_another_file_is_not_a_wait() {
    let h = harness("native-other", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    std::fs::write(h.dir.join("fake/monitor"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let other = h.dir.join("other.log");
    std::fs::write(&other, "").unwrap();
    release(&h, "monitor-go", &format!("tail -n +1 -F '{}'", other.display()));
    wait_until(&h.runs, &run, "the Monitor call", |_| h.calls().contains("monitor tail")).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!h.runs.run(&run).unwrap().lead_monitors());
    release(&h, "t1-go", "");
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(pushes(&h.runs, &run).is_empty(), "{:?}", pushes(&h.runs, &run));
    let (board, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 30 })).await;
    assert!(board.contains("[完成] T1"), "{board}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask that finishes while a Claude Code lead sets its Monitor up (it loads the tool
/// first, so it is neither told to rest any more nor watching yet) is written to the file as soon
/// as the Monitor starts, instead of waiting for the Monitor to expire.
#[tokio::test(flavor = "multi_thread")]
async fn a_finish_while_the_monitor_is_set_up_reaches_the_file() {
    let h = harness("native-setup", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:t1-go"] }));
    std::fs::write(h.dir.join("fake/monitor"), "").unwrap();
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.runs, &run, "T1 started", |e| subtask_event(e, "attempt.started", "T1")).await;
    let (told, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    let cmd = told.split('`').nth(1).unwrap_or_default().to_string();
    assert!(cmd.contains("lead-events"), "{told}");

    // ToolSearch loading Monitor: a call that is not `wait`.
    let r = h.runs.run(&run).unwrap();
    r.tell_lead_rests(false);
    release(&h, "t1-go", "");
    wait_until(&h.runs, &run, "T1 finished", |e| subtask_event(e, "subtask.succeeded", "T1")).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(pushes(&h.runs, &run).is_empty(), "a lead at work is not pushed it: {:?}", pushes(&h.runs, &run));

    release(&h, "monitor-go", &cmd);
    wait_until(&h.runs, &run, "the finish written", |_| h.calls().contains("monitor woke [Janus 看板推送]")).await;
    let file = std::fs::read_to_string(h.runs.sessions.dirs(&r).lead_events()).unwrap();
    assert!(file.contains("[完成] T1"), "{file}");
    finish_lead(&h);
    wait_delivered(&h.runs, &run).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A round after delivery, no goal going on: the person asks for one more thing and the lead hands
/// out T2, which works until `t2-go`. The lead's turn lasts until `round-go`, which holds its reply.
async fn round_after_delivery(h: &Harness) -> String {
    round_with(h, subtask("T2", "m1", json!({}))).await
}

/// `round_after_delivery`, T2 being `t2`.
async fn round_with(h: &Harness, t2: Value) -> String {
    let run = delivered_run(h).await;
    act(h, &run, json!({ "type": "message", "member": "lead", "text": "再做一件事" }));
    wait_until(&h.runs, &run, "the follow-up prompt", |e| {
        e.iter().any(|x| {
            x.kind.as_str() == "session.prompt" && x.data.as_ref().is_some_and(|d| d["prompt"] == "再做一件事")
        })
    })
    .await;
    let (read, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 5 })).await;
    assert!(read.contains("[完成] T1"), "{read}");
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", json!({ "subtasks": [t2] })).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T2 started", |e| subtask_event(e, "attempt.started", "T2")).await;
    run
}

/// The lead read T2's result and replies: the round is delivered once, with that reply.
async fn round_reported(h: &Harness, run: &str) {
    release(h, "round-go", "T2 的结果看过了，都对");
    wait_until(&h.runs, run, "the round delivered", |_| deliveries(&h.runs, run) == 2).await;
    wait_status(&h.runs, run, "delivered").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(deliveries(&h.runs, run), 2, "delivered once");
    assert_eq!(last_summary(&h.runs, run), "T2 的结果看过了，都对");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What the run's last delivery says.
fn last_summary(runs: &Arc<Runs>, run: &str) -> String {
    let last = events(runs, run).into_iter().rfind(|e| e.kind.as_str() == "run.delivered").unwrap();
    last.data.unwrap()["summary"].as_str().unwrap_or_default().to_string()
}

/// After a delivery the lead works in a turn of its own with no goal going on, whose end is its
/// report: a Claude Code lead that does what `wait` says there still reads the subtask's result
/// before the round is delivered.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_reads_the_result_of_a_round_after_delivery() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
    let h = harness("native-round", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    let (runs, id) = (h.runs.clone(), run.clone());
    let mut wait = tokio::spawn(async move { tool(&runs, &id, "lead", "wait", json!({ "timeout_sec": 120 })).await.0 });
    let told = tokio::time::timeout(Duration::from_secs(3), &mut wait).await;
    if let Ok(told) = &told {
        // Told to watch its events file and end its turn, it does.
        let cmd = told.as_ref().unwrap().split('`').nth(1).unwrap_or_default();
        release(&h, "monitor-go", cmd);
        lead_idle(&h.runs, &run).await;
    }
    release(&h, "t2-go", "");
    wait_until(&h.runs, &run, "T2 finished", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(deliveries(&h.runs, &run), 1, "delivered before the lead read T2, as {:?}", last_summary(&h.runs, &run));
    assert!(told.is_err(), "held in its turn: {told:?}");
    let board = wait.await.unwrap();
    assert!(board.contains("[完成] T2") && !board.contains("Monitor"), "{board}");
    round_reported(&h, &run).await;
}

/// Whenever such a `wait` comes back with subtasks still open, on one's finish or at its limit, it
/// says how to wait for the others: during its goal the lead was told to end its turn instead.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_waits_for_every_result_of_a_round_after_delivery() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "T3": ["hold:t3-go"], "unknown": ["round:round-go"] });
    let h = harness("native-round-two", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    let subtasks = json!({ "subtasks": [subtask("T3", "m1", json!({}))] });
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", subtasks).await;
    assert!(!err, "{text}");
    let wait = async |secs: u64| tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": secs })).await.0;
    let again = "再次调用 wait";
    let nothing = wait(1).await;
    assert!(nothing.contains(again), "at its limit: {nothing}");
    release(&h, "t2-go", "");
    let first = wait(60).await;
    assert!(first.contains("[完成] T2") && first.contains(again), "T3 is still open: {first}");
    release(&h, "t3-go", "");
    let mut last = wait(60).await;
    while !last.contains("[完成] T3") {
        last = wait(60).await;
    }
    assert!(!last.contains(again), "nothing left to wait for: {last}");
    round_reported(&h, &run).await;
}

/// The lead's turn ends with `says` as its reply while a subtask goes on, on a Monitor of its own
/// (`monitor`) or on nothing that wakes it.
async fn ends_its_turn_early(h: &Harness, run: &str, says: &str, monitor: bool) {
    if monitor {
        let own = h.dir.join("own.log");
        std::fs::write(&own, "").unwrap();
        release(h, "monitor-go", &format!("tail -n +1 -F '{}'", own.display()));
        wait_until(&h.runs, run, "its own Monitor", |_| h.calls().contains("monitor tail")).await;
    } else {
        release(h, "round-go", says);
    }
    lead_idle(&h.runs, run).await;
    let _ = std::fs::remove_file(h.dir.join("fake/round-go"));
}

/// What woke the lead once the results of its round were in, each time.
fn results_told(runs: &Arc<Runs>, run: &str) -> Vec<String> {
    events(runs, run)
        .into_iter()
        .filter(|e| e.kind.as_str() == "session.prompt")
        .filter_map(|e| e.data.unwrap()["prompt"].as_str().map(str::to_string))
        .filter(|p| p.contains("都有了结果"))
        .collect()
}

fn deliveries(runs: &Arc<Runs>, run: &str) -> usize {
    events(runs, run).iter().filter(|e| e.kind.as_str() == "run.delivered").count()
}

/// Waits until the lead was woken `n` times by results, or its round was delivered without that.
async fn woken(h: &Harness, run: &str, n: usize) -> String {
    let over = |_: &[Event]| results_told(&h.runs, run).len() >= n || deliveries(&h.runs, run) > 1;
    wait_until(&h.runs, run, "the lead woken by the results", over).await;
    let told = results_told(&h.runs, run);
    assert_eq!(told.len(), n, "delivered as {:?}", last_summary(&h.runs, run));
    told.last().unwrap().clone()
}

/// A lead that ends such a turn without `wait`, on a Monitor of its own or on nothing, does not
/// deliver what it said before the result was in: the run waits for T2, the lead is woken with
/// what T2 came to, and what it says then is the report.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_that_ends_its_turn_early_is_woken_by_the_result() {
    for monitor in [true, false] {
        let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
        let h = harness(&format!("native-early-{monitor}"), &[("lead", false), ("m1", false)], script);
        let run = round_after_delivery(&h).await;
        ends_its_turn_early(&h, &run, "派出去了，等 T2", monitor).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(deliveries(&h.runs, &run), 1, "nothing is delivered while T2 is at work");
        assert!(results_told(&h.runs, &run).is_empty(), "nor is the lead asked");
        release(&h, "t2-go", "");
        let told = woken(&h, &run, 1).await;
        assert!(told.contains("[完成] T2"), "{told}");
        round_reported(&h, &run).await;
        assert_eq!(results_told(&h.runs, &run).len(), 1);
    }
}

/// Woken, the lead hands out more and ends its turn early again: it is woken for that too.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_is_woken_for_what_it_hands_out_next() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "T3": ["hold:t3-go"], "unknown": ["round:round-go"] });
    let h = harness("native-early-again", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    ends_its_turn_early(&h, &run, "等 T2", false).await;
    release(&h, "t2-go", "");
    woken(&h, &run, 1).await;
    let subtasks = json!({ "subtasks": [subtask("T3", "m1", json!({}))] });
    let (text, err) = tool(&h.runs, &run, "lead", "orchestrate", subtasks).await;
    assert!(!err, "{text}");
    wait_until(&h.runs, &run, "T3 started", |e| subtask_event(e, "attempt.started", "T3")).await;
    ends_its_turn_early(&h, &run, "等 T3", false).await;
    release(&h, "t3-go", "");
    let told = woken(&h, &run, 2).await;
    assert!(told.contains("[完成] T3") && !told.contains("[完成] T2"), "only what is new: {told}");
    round_reported(&h, &run).await;
}

/// A turn that ends with nothing open is its round's report as ever, although the lead never
/// looked at what T2 came to.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_leads_turn_with_nothing_open_delivers() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
    let h = harness("native-early-none", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    release(&h, "t2-go", "");
    wait_until(&h.runs, &run, "T2 finished", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    round_reported(&h, &run).await;
    assert!(results_told(&h.runs, &run).is_empty());
}

/// A subtask the lead asked to have critiqued is not over while someone looks at it, or while it is
/// fixed: a lead that read its result and ends its turn on "waiting for the critique" is woken once
/// that is over, whatever came of it, and only once.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_that_ends_its_turn_in_a_subtasks_critique_is_woken_after_it() {
    for found in ["", " find:T2"] {
        let script = json!({
            "T1": ["ok"], "T2": ["hold:t2-go"], "C1": [format!("hold:c1-go{found}")], "unknown": ["round:round-go"],
        });
        let name = format!("native-early-critique-{}", found.len());
        let h = harness(&name, &[("lead", false), ("m1", true), ("m2", true)], script);
        let run = round_with(&h, subtask("T2", "m1", json!({ "critique": true }))).await;
        release(&h, "t2-go", "");
        wait_until(&h.runs, &run, "C1 started", |e| subtask_event(e, "attempt.started", "C1")).await;
        let (read, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 5 })).await;
        assert!(read.contains("[完成] T2"), "{read}");
        ends_its_turn_early(&h, &run, "等 T2 的挑错", false).await;
        release(&h, "c1-go", "");
        woken(&h, &run, 1).await;
        let done = events(&h.runs, &run).iter().filter(|e| e.kind == "subtask.succeeded").count();
        assert_eq!(done, if found.is_empty() { 3 } else { 5 }, "T1, T2, C1, and T2 fixed and C2");
        round_reported(&h, &run).await;
        assert_eq!(results_told(&h.runs, &run).len(), 1);
    }
}

/// The person writes to the lead while the result comes in: that turn does not tell it of the
/// result, so it is woken once the turn is over.
#[tokio::test(flavor = "multi_thread")]
async fn a_result_that_comes_during_the_persons_word_still_wakes_a_claude_lead() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
    let h = harness("native-early-word", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    ends_its_turn_early(&h, &run, "等 T2", false).await;
    act(&h, &run, json!({ "type": "message", "member": "lead", "text": "进展怎么样" }));
    wait_until(&h.runs, &run, "the word", |e| {
        e.iter().any(|x| x.kind.as_str() == "session.prompt" && x.data.as_ref().unwrap()["prompt"] == "进展怎么样")
    })
    .await;
    release(&h, "t2-go", "");
    wait_until(&h.runs, &run, "T2 finished", |e| subtask_event(e, "subtask.succeeded", "T2")).await;
    // The turn that wakes it starts at once: it is held by a file of its own.
    std::fs::write(h.dir.join("fake/script.json"), json!({ "unknown": ["round:last-go"] }).to_string()).unwrap();
    release(&h, "round-go", "还在做");
    let told = woken(&h, &run, 1).await;
    assert!(told.contains("[完成] T2"), "{told}");
    release(&h, "last-go", "T2 看过了");
    wait_until(&h.runs, &run, "the round delivered", |_| deliveries(&h.runs, &run) == 2).await;
    assert_eq!(last_summary(&h.runs, &run), "T2 看过了");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask that fails after such a turn wakes the lead as well, told of it once with what is
/// left undone.
#[tokio::test(flavor = "multi_thread")]
async fn a_failure_wakes_a_claude_lead_that_ended_its_turn_early() {
    let script = json!({ "T1": ["ok"], "T2": ["holdfail:t2-go", "work-fail"], "unknown": ["round:round-go"] });
    let h = harness("native-early-fail", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    ends_its_turn_early(&h, &run, "等 T2", false).await;
    release(&h, "t2-go", "");
    let told = woken(&h, &run, 1).await;
    assert!(told.contains("[失败] T2") && told.contains("交付前核对"), "{told}");
    wait_until(&h.runs, &run, "the round delivered", |_| deliveries(&h.runs, &run) == 2).await;
    assert_eq!(results_told(&h.runs, &run).len(), 1);
    assert_ne!(last_summary(&h.runs, &run), "等 T2");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask that waits on the person keeps the round waiting, not the lead: once they answer it
/// goes on, and its result wakes the lead.
#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_waiting_on_the_person_holds_the_round_of_a_claude_lead() {
    let script = json!({ "T1": ["ok"], "T2": ["permission"], "unknown": ["round:round-go"] });
    let h = harness("native-early-asks", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    wait_until(&h.runs, &run, "T2 asks", |e| subtask_event(e, "approval.requested", "T2")).await;
    ends_its_turn_early(&h, &run, "等 T2", false).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!((deliveries(&h.runs, &run), results_told(&h.runs, &run).len()), (1, 0));
    let evs = events(&h.runs, &run);
    let asked = evs.iter().rfind(|e| e.kind.as_str() == "approval.requested").unwrap().data.clone().unwrap();
    let option = &asked["options"][0]["optionId"];
    let answer = json!({ "type": "approve", "subtask": "T2", "key": asked["key"], "allow": true, "option": option });
    act(&h, &run, answer);
    woken(&h, &run, 1).await;
    round_reported(&h, &run).await;
}

/// The person stops the lead while T2 is at work and lets it stand: the round is delivered once
/// T2 is done, asking the lead nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_the_person_stopped_is_not_woken() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
    let h = harness("native-early-stopped", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    act(&h, &run, json!({ "type": "interrupt", "member": "lead" }));
    wait_until(&h.runs, &run, "the person holds the lead", |e| {
        e.iter().any(|x| x.kind.as_str() == "member.status" && x.text.contains("人工接管中"))
    })
    .await;
    act(&h, &run, json!({ "type": "finish", "member": "lead" }));
    release(&h, "t2-go", "");
    wait_until(&h.runs, &run, "delivered", |_| deliveries(&h.runs, &run) == 2).await;
    assert!(results_told(&h.runs, &run).is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead's agent exits: its session is over once this returns. Opened again, the lead is held in
/// that turn until `back` says what it replies.
async fn lead_exits(h: &Harness, run: &str) {
    let _ = std::fs::remove_file(h.dir.join("fake/lead-go"));
    let live = h.runs.run(run).unwrap();
    let conn = live.hub.st.lock().unwrap().sessions[&SessionKey::Lead].conn.clone();
    conn.kill().await;
    assert!(settle(&h.runs, Duration::from_secs(10), || live.hub.st.lock().unwrap().main.sid().is_none()).await);
}

/// What the lead heard as its session was opened again, each time.
fn heard_back(h: &Harness) -> Vec<String> {
    h.calls().lines().filter(|l| l.starts_with("lead resumed ")).map(str::to_owned).collect()
}

/// Its session opened again, the lead hears what T2 came to and has the round delivered with what it says then.
async fn back(h: &Harness, run: &str) {
    wait_until(&h.runs, run, "the lead back", |_| !heard_back(h).is_empty() || deliveries(&h.runs, run) > 1).await;
    assert_eq!(deliveries(&h.runs, run), 1, "delivered as {:?}", last_summary(&h.runs, run));
    release(h, "lead-go", "T2 的结果看过了，都对");
    wait_until(&h.runs, run, "the round delivered", |_| deliveries(&h.runs, run) == 2).await;
    wait_status(&h.runs, run, "delivered").await;
    assert_eq!(last_summary(&h.runs, run), "T2 的结果看过了，都对");
}

/// The agent of a lead that ended its turn early exits while T2 is at work: the lead is opened again
/// once T2 is done, not before, and what it says to the result is the report. The run then leaves
/// memory with its lead, as any delivered one.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_gone_before_the_result_is_opened_again_for_it() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
    let h = harness("native-early-gone", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    ends_its_turn_early(&h, &run, "等 T2", false).await;
    lead_exits(&h, &run).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert!(heard_back(&h).is_empty(), "nothing for it yet");
    release(&h, "t2-go", "");
    back(&h, &run).await;
    let heard = heard_back(&h);
    assert!(heard.len() == 1 && heard[0].contains("[完成] T2"), "{heard:?}");
    lead_idle(&h.runs, &run).await;
    lead_exits(&h, &run).await;
    assert!(settle(&h.runs, Duration::from_secs(10), || h.runs.run(&run).is_none()).await, "left memory");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// It exits in the turn the result woke it for: it goes back to that turn, told once more where the
/// board stands.
#[tokio::test(flavor = "multi_thread")]
async fn a_claude_lead_cut_off_as_it_reads_the_result_goes_back_to_it() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
    let h = harness("native-early-cut", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    ends_its_turn_early(&h, &run, "等 T2", false).await;
    release(&h, "t2-go", "");
    woken(&h, &run, 1).await;
    lead_exits(&h, &run).await;
    back(&h, &run).await;
    let heard = heard_back(&h);
    assert!(heard.len() == 1 && heard[0].contains("T2"), "{heard:?}");
    assert_eq!(results_told(&h.runs, &run).len(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// When Janus restarts in such a round.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Restart {
    /// The lead's turn goes on, T2 is at work.
    InItsTurn,
    /// The lead ended its turn early, T2 is at work.
    WaitingForT2,
    /// The lead reads what T2 came to.
    Woken,
}

/// Janus, whose runs were stopped, started again on the same data.
fn restarted(h: &Harness) -> Harness {
    let runs = served_runs(&h.dir, |_| {});
    runs.recover().unwrap();
    runs.sessions.recover().unwrap();
    runs.continue_after_restart();
    Harness { runs, dir: h.dir.clone(), repo: h.repo.clone() }
}

/// Janus restarts: the lead goes on in its session, and the round is delivered with what it says
/// once T2's result is in, whenever that is.
#[tokio::test(flavor = "multi_thread")]
async fn a_round_of_a_claude_lead_goes_on_after_a_restart() {
    for at in [Restart::InItsTurn, Restart::WaitingForT2, Restart::Woken] {
        let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
        let h = harness(&format!("native-restart-{at:?}"), &[("lead", false), ("m1", false)], script);
        let run = round_after_delivery(&h).await;
        wait_logged(&h, "T2 hold:t2-go").await;
        if at != Restart::InItsTurn {
            ends_its_turn_early(&h, &run, "等 T2", false).await;
        }
        if at == Restart::Woken {
            release(&h, "t2-go", "");
            woken(&h, &run, 1).await;
        }
        let _ = std::fs::remove_file(h.dir.join("fake/lead-go"));
        stop_runs(&h.runs).await;
        let h = restarted(&h);
        if at != Restart::Woken {
            // Told to go on, the lead ends its turn before T2 is done once more.
            wait_until(&h.runs, &run, "the lead back", |_| !heard_back(&h).is_empty()).await;
            release(&h, "lead-go", "还在等 T2");
            lead_idle(&h.runs, &run).await;
            tokio::time::sleep(Duration::from_secs(1)).await;
            assert_eq!(deliveries(&h.runs, &run), 1, "{at:?}");
            release(&h, "t2-go", "");
            let told = woken(&h, &run, 1).await;
            assert!(told.contains("[完成] T2"), "{at:?}: {told}");
            round_reported(&h, &run).await;
            continue;
        }
        back(&h, &run).await;
        let _ = std::fs::remove_dir_all(&h.dir);
    }
}

/// Its session cannot be opened again after a restart: a new one takes up the goal, and the report it
/// ends with, T2's result in hand, is the round's, with nothing asked of the lead again.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_session_of_a_claude_lead_reports_the_round_after_a_restart() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
    let h = harness("native-restart-new", &[("lead", false), ("m1", false)], script);
    let run = round_after_delivery(&h).await;
    ends_its_turn_early(&h, &run, "等 T2", false).await;
    release(&h, "t2-go", "");
    woken(&h, &run, 1).await;
    let _ = std::fs::remove_file(h.dir.join("fake/lead-go"));
    stop_runs(&h.runs).await;
    std::fs::write(h.dir.join("fake/no-load"), "").unwrap();
    let h = restarted(&h);
    let reopened = |e: &[Event]| e.iter().any(|e| e.data.as_ref().is_some_and(|d| d["note"] == "goal_reopened"));
    wait_until(&h.runs, &run, "a new session", reopened).await;
    release(&h, "lead-go", "T2 的结果看过了，都对");
    wait_until(&h.runs, &run, "the round delivered", |_| deliveries(&h.runs, &run) == 2).await;
    // Counted as told: the brief of the new session repeats what the one before was sent.
    let evs = events(&h.runs, &run);
    let told = evs.iter().filter(|e| e.kind.as_str() == "user.message" && e.text.contains("都有了结果")).count();
    assert_eq!(told, 1);
    assert_eq!(last_summary(&h.runs, &run), "T2 的结果看过了，都对");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Another kind of lead that ends such a turn early is left as it was: its reply is the report,
/// delivered once T2 is done.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_that_ends_its_turn_early_is_not_woken() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
    let h = harness("native-early-codex", &[("lead", false), ("m1", false)], script);
    on_codex(&h);
    let run = round_after_delivery(&h).await;
    ends_its_turn_early(&h, &run, "等 T2", false).await;
    release(&h, "t2-go", "");
    wait_until(&h.runs, &run, "delivered", |_| deliveries(&h.runs, &run) == 2).await;
    assert!(results_told(&h.runs, &run).is_empty());
    assert_eq!(last_summary(&h.runs, &run), "等 T2");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A Codex lead in such a round sleeps without ending its turn, so it reads the result as in its
/// goal: the finish is pushed into the turn and wakes it.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_lead_is_woken_in_a_round_after_delivery() {
    let script = json!({ "T1": ["ok"], "T2": ["hold:t2-go"], "unknown": ["round:round-go"] });
    let h = harness("native-round-codex", &[("lead", false), ("m1", false)], script);
    on_codex(&h);
    let run = round_after_delivery(&h).await;
    let (told, _) = tool(&h.runs, &run, "lead", "wait", json!({ "timeout_sec": 120 })).await;
    assert!(told.contains("sleep 工具"), "{told}");
    lead_sleeps(&h, &run, HALF_DAY).await;
    assert!(!reported_silent(&h, &run), "it waits for T2");
    release(&h, "t2-go", "");
    lead_woke(&h, &run, "steered", 1).await;
    assert_eq!(pushes(&h.runs, &run).iter().filter(|p| p.contains("[完成] T2")).count(), 1);
    round_reported(&h, &run).await;
}
