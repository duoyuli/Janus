//! A Loop's times over a restart, a Mac that slept and a wake that came to nothing: a time that went
//! by is woken for once, one that failed or was cut off is made up for once as Janus is opened, and
//! what the person asked for, or paused, is not.

use super::*;
use crate::testkit::{cron, new_loop};
use janus_model::loops::WakeReason;
use janus_model::record::Actor;
use janus_model::record::log::ev;

const HOUR: i64 = 3_600_000;

/// The Loop's wakes on record: whether each made up for one, none for the person's.
fn wakes(solos: &Arc<Solos>, run: &str) -> Vec<Option<bool>> {
    let woke = events(solos, run).into_iter().filter(|e| e.kind.as_str() == "loop.woke");
    woke.map(|e| e.data.unwrap()["madeUp"].as_bool()).collect()
}

/// Janus is opened: no wake comes of it beside the `n` there are.
async fn stays_at(solos: &Arc<Solos>, run: &str, n: usize) {
    std::thread::sleep(Duration::from_millis(3));
    solos.k.opened();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(wakes(solos, run).len(), n, "{:?}", wakes(solos, run));
}

/// Janus killed and started again over the same data.
async fn restarted(h: &Harness, solos: &Arc<Solos>) -> Arc<Solos> {
    stop(solos).await;
    std::thread::sleep(Duration::from_millis(3));
    let solos = served_solos(&h.dir, |_| {});
    solos.recover().unwrap();
    solos.sessions.recover().unwrap();
    solos.start_loops().unwrap();
    solos
}

/// The next `n` wakes' agent exits in the middle.
async fn fails(h: &Harness, solos: &Arc<Solos>, run: &str, n: usize) {
    wait_until(solos, run, "it fails", |e| count(e, "loop.failed") == n).await;
    std::fs::write(h.dir.join("fake/loop-exit"), "").unwrap();
}

/// The clock looks again within a minute however far its next time is, as its wait stands still
/// while the Mac sleeps; the many times that went by meanwhile are one wake.
#[tokio::test(flavor = "multi_thread")]
async fn a_time_that_came_while_the_mac_slept_is_found_within_a_minute() {
    let h = harness("loop-slept", &[("lead", false), ("m1", false)], json!({}));
    let (id, _) = new_loop(&h.solos, "巡检", cron("0 * * * *"), false).await;
    let now = now_ms();
    let (due, wait) = h.solos.take_due(now);
    assert!(due.is_empty() && wait.unwrap() <= Duration::from_secs(60), "{wait:?}");
    let (due, _) = h.solos.take_due(now + 5 * HOUR);
    assert_eq!(due, [(id, WakeReason::Timer)]);
    assert!(h.solos.take_due(now + 9 * HOUR).0.is_empty(), "once, however many went by");
    let _ = std::fs::remove_dir_all(&h.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wake_that_failed_is_made_up_for_once_when_janus_is_opened() {
    let h = harness("loop-failed-once", &[("lead", false), ("m1", false)], json!({}));
    std::fs::write(h.dir.join("fake/loop-exit"), "").unwrap();
    let (id, run) = new_loop(&h.solos, "巡检", cron("0 0 1 1 *"), false).await;
    h.solos.wake_loop(&id, WakeReason::Timer).await.unwrap();
    fails(&h, &h.solos, &run, 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(wakes(&h.solos, &run), [Some(false)], "not again until Janus is opened");
    std::thread::sleep(Duration::from_millis(3));
    h.solos.k.opened();
    fails(&h, &h.solos, &run, 2).await;
    assert_eq!(wakes(&h.solos, &run), [Some(false), Some(true)]);
    stays_at(&h.solos, &run, 2).await;

    // The person's own wake that fails is theirs, and does not use up what Janus makes up for.
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    fails(&h, &h.solos, &run, 3).await;
    stays_at(&h.solos, &run, 3).await;
    h.solos.wake_loop(&id, WakeReason::Timer).await.unwrap();
    fails(&h, &h.solos, &run, 4).await;
    h.solos.wake_loop(&id, WakeReason::Manual).await.unwrap();
    wait_until(&h.solos, &run, "theirs fails too", |e| count(e, "loop.failed") == 5).await;
    std::thread::sleep(Duration::from_millis(3));
    h.solos.k.opened();
    wait_until(&h.solos, &run, "the timer's is made up for", |e| has(e, "loop.slept")).await;
    assert_eq!(wakes(&h.solos, &run)[4..], [None, Some(true)]);
    stays_at(&h.solos, &run, 6).await;

    // Paused after it failed, and gone on with since: that one is past.
    std::fs::write(h.dir.join("fake/loop-exit"), "").unwrap();
    h.solos.wake_loop(&id, WakeReason::Timer).await.unwrap();
    wait_until(&h.solos, &run, "it fails", |e| count(e, "loop.failed") == 6).await;
    h.solos.pause_loop(&id, true).await.unwrap();
    stays_at(&h.solos, &run, 7).await;
    h.solos.pause_loop(&id, false).await.unwrap();
    stays_at(&h.solos, &run, 7).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Killed just as a wake began, before its next time was on record: the time on record is the one
/// it was for, so only the rule of making up once is left to wake it.
#[tokio::test(flavor = "multi_thread")]
async fn a_time_a_wake_was_already_for_is_not_woken_for_again() {
    let h = harness("loop-time-used", &[("lead", false), ("m1", false)], json!({}));
    let (_, run) = new_loop(&h.solos, "巡检 [hold]", cron("0 0 1 1 *"), false).await;
    let at = now_ms() - HOUR;
    let note = |solos: &Solos, kind, data| {
        solos.sessions.record(&run, ev(kind, Actor::Janus, "").data(data)).unwrap();
    };
    let mut solos = h.solos.clone();
    let began = |made_up: bool| json!({ "reason": "timer", "n": 1, "due": at, "began": at, "madeUp": made_up });
    for (n, kind) in [EventKind::LoopWoke, EventKind::LoopFailed].into_iter().enumerate() {
        // It made up for one itself: that is all.
        note(&solos, EventKind::LoopScheduled, json!({ "until": at, "reason": "timer" }));
        note(&solos, kind, began(true));
        let before = wakes(&solos, &run).len();
        solos = restarted(&h, &solos).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(wakes(&solos, &run).len(), before, "{n}: not for the same time again");
        // On time: made up for, once.
        note(&solos, EventKind::LoopScheduled, json!({ "until": at, "reason": "timer" }));
        note(&solos, kind, began(false));
        let before = wakes(&solos, &run).len();
        solos = restarted(&h, &solos).await;
        wait_until(&solos, &run, "made up for", |_| wakes(&solos, &run).len() == before + 1).await;
        assert_eq!(wakes(&solos, &run).last(), Some(&Some(true)));
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A wake that began before Janus was opened and fails after is made up for; one the person took
/// in with theirs is made up for as Janus's own; and what came back while the Loop was paused does
/// not wake it at a restart, as it did not when it went on.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_makes_up_for_what_janus_began_and_nothing_else() {
    let h = harness("loop-began", &[("lead", false), ("m1", false)], json!({}));
    let (_, run) = new_loop(&h.solos, "巡检 [hold]", cron("0 0 1 1 *"), false).await;
    let note = |solos: &Solos, kind, data| {
        solos.sessions.record(&run, ev(kind, Actor::Janus, "").data(data)).unwrap();
    };
    let began = now_ms();
    std::thread::sleep(Duration::from_millis(3));
    let solos = restarted(&h, &h.solos).await;
    let id = solos.loop_of(&run).unwrap().id;
    // It fails now, having begun before that.
    note(&solos, EventKind::LoopFailed, json!({ "reason": "manual", "due": began, "began": began, "madeUp": false }));
    solos.loops_heard(janus_kernel::told::Happened::Opened);
    wait_until(&solos, &run, "made up for", |e| has(e, "loop.woke")).await;
    assert_eq!(wakes(&solos, &run), [Some(true)]);
    let woke = events(&solos, &run).into_iter().rfind(|e| e.kind.as_str() == "loop.woke").unwrap();
    assert_eq!(woke.data.unwrap()["reason"], "timer", "not the person's: it waits its turn");

    solos.pause_loop(&id, true).await.unwrap();
    note(
        &solos,
        EventKind::LoopDispatchEnded,
        json!({ "id": "r-gone", "title": "修好 lint", "who": "Fake", "why": "done", "until": 9, "said": "修好了" }),
    );
    solos.pause_loop(&id, false).await.unwrap();
    let solos = restarted(&h, &solos).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(wakes(&solos, &run).len(), 1, "what came while it was paused is told at its next wake");
    note(
        &solos,
        EventKind::LoopDispatchEnded,
        json!({ "id": "r-gone", "title": "修好 lint", "who": "Fake", "why": "done", "until": 9, "said": "修好了" }),
    );
    let solos = restarted(&h, &solos).await;
    wait_until(&solos, &run, "what came since wakes it", |_| wakes(&solos, &run).len() == 2).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A time a Loop asked for itself, before its schedule was all there is, gives way to the schedule at the
/// next start; without one, it wakes when it is called.
#[tokio::test(flavor = "multi_thread")]
async fn a_time_a_loop_once_asked_for_gives_way_to_its_schedule() {
    let h = harness("loop-asked-once", &[("lead", false), ("m1", false)], json!({}));
    let (timed, run) = new_loop(&h.solos, "巡检", cron("0 0 1 1 *"), false).await;
    let (called, other) = new_loop(&h.solos, "叫了才看", Value::Null, false).await;
    let next = |solos: &Solos, id: &str| {
        solos.loop_view(&solos.loop_def(id).unwrap()).unwrap()["status"]["nextWakeAt"].as_i64()
    };
    let scheduled = next(&h.solos, &timed).unwrap();
    for run in [&run, &other] {
        let asked = json!({ "until": now_ms() + HOUR, "reason": "self", "why": "等 CI 跑完" });
        h.solos.sessions.record(run, ev(EventKind::LoopScheduled, Actor::Janus, "").data(asked)).unwrap();
    }
    let solos = restarted(&h, &h.solos).await;
    assert_eq!((next(&solos, &timed), next(&solos, &called)), (Some(scheduled), None));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Killed in the middle of a wake, Janus makes up for it once at its next start; killed again, it
/// does not, though each start finds the last wake without an end.
#[tokio::test(flavor = "multi_thread")]
async fn a_wake_cut_off_by_a_restart_is_made_up_for_once() {
    let h = harness("loop-cut-off", &[("lead", false), ("m1", false)], json!({}));
    let (_, run) = new_loop(&h.solos, "巡检 [hold]", cron("0 0 1 1 *"), false).await;
    let due = json!({ "until": now_ms() - HOUR, "reason": "timer" });
    let solos = h.solos.clone();
    solos.sessions.record(&run, ev(EventKind::LoopScheduled, Actor::Janus, "排好下次开工").data(due)).unwrap();
    // The hour it missed, which it is not to be woken for again.
    let solos = restarted(&h, &solos).await;
    wait_until(&solos, &run, "it wakes for the time it missed", |e| has(e, "loop.woke")).await;
    assert_eq!(wakes(&solos, &run), [Some(true)]);
    let solos = restarted(&h, &solos).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(wakes(&solos, &run).len(), 1, "it made up for one itself");

    // On time, and cut off.
    let id = solos.loop_of(&run).unwrap().id;
    solos.wake_loop(&id, WakeReason::Timer).await.unwrap();
    wait_until(&solos, &run, "on time", |e| count(e, "loop.woke") == 2).await;
    let solos = restarted(&h, &solos).await;
    wait_until(&solos, &run, "made up for", |e| count(e, "loop.woke") == 3).await;
    assert_eq!(wakes(&solos, &run), [Some(true), Some(false), Some(true)]);
    let mut solos = restarted(&h, &solos).await;
    for _ in 0..2 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(wakes(&solos, &run).len(), 3, "once, however often Janus starts");
        solos = restarted(&h, &solos).await;
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}
