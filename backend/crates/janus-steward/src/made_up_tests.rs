//! When the steward's timed work comes: made up for once when it was missed or came to nothing,
//! not moved by a restart, and what the page says of it.

use crate::Steward;
use crate::store::StewardDb;
use crate::testkit::typed;
use crate::tests::{folder, ready, say};
use janus_base::lang::Lang;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

/// A brief that failed (no network in the morning) is not asked for again every minute, nor after
/// each answer that goes well, but once when Janus is opened again that day; failed then too, it
/// waits for tomorrow, however often Janus is opened. The page says which. The person writing one
/// by hand is never held back.
#[tokio::test]
async fn a_brief_that_failed_is_made_up_for_once_when_janus_opens() {
    let (app, _d) = ready("brief-again");
    crate::brief_news_tests::open_follow_up(&app, "due", janus_base::util::now_ms() + 3_600_000);
    let brief_at = |at: &str| app.save_steward_settings(typed(json!({ "briefAt": at }))).unwrap();
    let written = || app.k.db.brief_before(i64::MAX).unwrap().is_some();
    let asked = || app.k.db.last_tried(crate::store::activity::Timed::Brief).unwrap();
    let fix = |l| app.steward_view(l, None).unwrap()["failure"]["fix"].as_str().unwrap().to_string();
    // The runtime cannot start, as without a network: the brief comes to nothing.
    let sidecar =
        app.k.cfg.layout.steward_sidecar().join(crate::sidecar::version(&app.k.assets.sidecar)).join("sidecar.mjs");
    let runs = std::fs::read(&sidecar).unwrap();
    std::fs::write(&sidecar, "raise SystemExit(1)").unwrap();
    brief_at("00:00");
    app.k.opened();
    let failing = || async {
        app.steward_tick_done().await.unwrap();
        janus_base::testkit::until("the brief's try is over", || !app.state.briefing.is_up()).await;
    };
    // Janus was open at its time.
    janus_kernel::testkit::time_passes(&app.k, 2 * 24 * 3600 * 1000);
    failing().await;
    let first = asked().unwrap();
    assert!(!first.made_up && !written());
    assert!(fix(Lang::Zh).contains("下次打开 Janus") && fix(Lang::Zh).contains("补写一次"), "{}", fix(Lang::Zh));
    assert!(fix(Lang::En).contains("once more the next time you open Janus"), "{}", fix(Lang::En));
    failing().await;
    assert_eq!(asked().unwrap(), first, "not every minute");

    restart(&app);
    failing().await;
    let second = asked().unwrap();
    assert!(second.made_up && second.at > first.at && !written(), "once more: {second:?}");
    assert!(fix(Lang::Zh).contains("明天 00:00 照常写"), "{}", fix(Lang::Zh));
    for _ in 0..3 {
        restart(&app);
        failing().await;
    }
    assert_eq!(asked().unwrap(), second, "and no more, however often Janus opens");

    // By hand it is written all the same, and it is today's.
    std::fs::write(&sidecar, &runs).unwrap();
    say(&app, "好了吗").await;
    failing().await;
    assert!(!written(), "an answer does not start it");
    app.steward_brief().await.unwrap();
    assert!(written());
}

/// What the page says after a failure is what will happen: a brief already written today is not
/// written once more, whatever failed since, nor one that is turned off.
#[tokio::test]
async fn a_failure_promises_another_try_only_when_there_is_one() {
    use crate::store::activity::Timed;
    let (app, _d) = ready("brief-promise");
    app.save_steward_settings(typed(json!({ "briefOn": true, "briefAt": "00:00" }))).unwrap();
    let midnight = app.k.clock().today().0;
    let once_more = |what| app.once_more(what, &app.steward_settings().unwrap()).unwrap();
    let on_time = |what| {
        let t = janus_kernel::when::Try { slot: midnight, at: midnight + 1, made_up: false };
        app.k.db.note_tried(what, &t).unwrap();
    };
    on_time(Timed::Brief);
    assert!(once_more(Timed::Brief), "it came to nothing");
    app.save_steward_settings(typed(json!({ "briefOn": false }))).unwrap();
    assert!(!once_more(Timed::Brief), "turned off");
    app.save_steward_settings(typed(json!({ "briefOn": true, "briefAt": "00:00" }))).unwrap();
    say(&app, "你好").await;
    app.steward_brief().await.unwrap();
    assert!(!once_more(Timed::Brief), "written today");

    on_time(Timed::Organize);
    assert!(once_more(Timed::Organize));
    app.steward_organize_now().unwrap();
    app.steward_tick_done().await.unwrap();
    assert!(!once_more(Timed::Organize), "a later look went well");
}

/// Back online and Janus opened again: the day's brief comes, once.
#[tokio::test]
async fn a_brief_missed_or_failed_comes_when_janus_opens() {
    use crate::store::activity::Timed;
    let (app, _d) = ready("brief-back");
    crate::brief_news_tests::open_follow_up(&app, "due", janus_base::util::now_ms() + 3_600_000);
    app.save_steward_settings(typed(json!({ "briefOn": true, "briefAt": "00:00" }))).unwrap();
    let midnight = app.k.clock().today().0;
    // It was tried at its time and Janus was killed half way.
    let cut_off = janus_kernel::when::Try { slot: midnight, at: midnight + 1, made_up: false };
    app.k.db.note_tried(Timed::Brief, &cut_off).unwrap();
    for _ in 0..3 {
        restart(&app);
        app.steward_tick_done().await.unwrap();
        janus_base::testkit::until("the brief", || app.k.db.brief_before(i64::MAX).unwrap().is_some()).await;
    }
    assert_eq!(app.k.db.messages(0).unwrap().len(), 1, "once");
    // The consent withdrawn, nothing is made up for.
    app.k.db.note_tried(Timed::Brief, &cut_off).unwrap();
    let brief = app.k.db.brief_before(i64::MAX).unwrap().unwrap();
    app.k.db.conn().execute("DELETE FROM steward_activity WHERE kind = 'brief'", []).unwrap();
    app.k.db.drop_brief(&brief.id).unwrap();
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    restart(&app);
    app.steward_tick_done().await.unwrap();
    assert!(app.k.db.brief_before(i64::MAX).unwrap().is_none());
}

/// How many looks over what came in went well.
pub(crate) fn looks(app: &Steward) -> usize {
    use crate::store::activity::ActivityKind;
    app.k.db.activity_between(0, i64::MAX).unwrap().iter().filter(|e| e.kind() == ActivityKind::Organized).count()
}

/// An app with a folder holding one item, and no brief to write.
pub(crate) fn with_an_item(name: &str, text: &str) -> (Arc<Steward>, PathBuf) {
    let (app, d) = ready(name);
    let f = d.join("inbox");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("note.md"), text).unwrap();
    folder(&app, &f);
    app.save_steward_settings(typed(json!({ "briefOn": false }))).unwrap();
    (app, d)
}

/// `m` minutes go by: what the steward made and tried is that much older.
pub(crate) fn minutes_pass(app: &Steward, m: i64) {
    let ms = m * 60 * 1000;
    let made = "UPDATE steward_activity SET at = at - ?1 WHERE kind IN ('organized', 'nothing_new', 'brief_nothing', 'revisited', 'tried')";
    app.k.db.conn().execute(made, rusqlite::params![ms]).unwrap();
    let slots = "UPDATE steward_activity SET data = json_set(data, '$.slot', json_extract(data, '$.slot') - ?1) WHERE kind = 'tried'";
    app.k.db.conn().execute(slots, rusqlite::params![ms]).unwrap();
    janus_kernel::testkit::time_passes(&app.k, ms);
}

/// Janus starts again, as far as what is due goes: what is on record stays. A moment later, as a
/// real one is.
pub(crate) fn restart(app: &Steward) {
    std::thread::sleep(std::time::Duration::from_millis(3));
    app.k.opened();
}

/// When the next look is due, in whole minutes from now; none for at once.
fn next_in(app: &Steward) -> Option<i64> {
    let s = app.steward_settings().unwrap();
    app.next_look(&s).unwrap().map(|at| (at - janus_base::util::now_ms() + 30_000).div_euclid(60_000))
}

/// The minute's check and what it queued, done: whether it woke the model.
pub(crate) async fn tick_wakes(app: &Arc<Steward>) -> bool {
    let start = app.k.cfg.layout.steward_tmp().join("start.json");
    let _ = std::fs::remove_file(&start);
    app.steward_tick_done().await.unwrap();
    start.exists()
}

/// The next look has a time of its own, an interval after the last: a restart does not move it,
/// and the page says it. Missed while Janus was down, once or many times, it is made up for once.
#[tokio::test]
async fn a_restart_does_not_move_the_next_look_and_a_missed_one_is_made_up_for_once() {
    let (app, d) = with_an_item("look-restart", "值得记下的一条");
    app.save_steward_settings(typed(json!({ "organizeMinutes": 1440 }))).unwrap();
    assert!(tick_wakes(&app).await, "the first comes at once");
    let line = |app: &Arc<Steward>| {
        let view = app.steward_view(Lang::Zh, None).unwrap();
        view["wiki"]["status"]["line"].as_str().unwrap().to_string()
    };
    std::fs::write(d.join("inbox/new.md"), "周五前回复王总的报价").unwrap();
    minutes_pass(&app, 23 * 60);
    let before = line(&app);
    assert_eq!(next_in(&app), Some(60));
    for _ in 0..3 {
        restart(&app);
        assert!(!tick_wakes(&app).await, "not due yet");
        assert_eq!((next_in(&app), line(&app)), (Some(60), before.clone()), "and the restart did not move it");
    }

    // Down over the time, and over three of them: due at once, made once.
    for days in [1, 3] {
        std::fs::write(d.join(format!("inbox/{days}.md")), format!("停机 {days} 天里来的")).unwrap();
        minutes_pass(&app, days * 24 * 60 + 5);
        restart(&app);
        assert!(line(&app).ends_with("马上归纳"), "{}", line(&app));
        let had = looks(&app);
        assert!(tick_wakes(&app).await, "{days}: made up for");
        assert!(!tick_wakes(&app).await, "{days}: once");
        assert_eq!((looks(&app), next_in(&app)), (had + 1, Some(24 * 60)));
    }
}

/// A look cut off half way is made again once Janus starts, once, however often it starts.
#[tokio::test]
async fn a_look_cut_off_is_made_again_after_a_restart() {
    let (app, d) = with_an_item("look-cut-off", "值得记下的一条");
    assert!(tick_wakes(&app).await);
    std::fs::write(d.join("inbox/new.md"), "周五前回复王总的报价").unwrap();
    minutes_pass(&app, 31);
    // It began, and Janus was killed before it ended; so was the one that made up for it.
    let s = app.steward_settings().unwrap();
    for once_more in [true, false] {
        let due = app.look_due(&s).unwrap().unwrap();
        app.k.db.note_tried(crate::store::activity::Timed::Organize, &due).unwrap();
        assert!(!tick_wakes(&app).await, "not again while Janus runs");
        restart(&app);
        assert_eq!(app.look_due(&s).unwrap().is_some(), once_more);
    }
    // Then at its next time.
    minutes_pass(&app, 31);
    assert!(tick_wakes(&app).await);
    assert_eq!(looks(&app), 2);
}

/// A look that found nothing was made all the same: the next is an interval after it, over a
/// restart too. The activity page does not list it, and only the newest is kept.
#[tokio::test]
async fn a_look_that_found_nothing_counts() {
    let (app, _d) = with_an_item("look-nothing", "值得记下的一条");
    assert!(tick_wakes(&app).await);
    let listed = |app: &Arc<Steward>| app.steward_view(Lang::Zh, None).unwrap()["activity"].to_string();
    let before = listed(&app);
    for _ in 0..3 {
        minutes_pass(&app, 31);
        restart(&app);
        assert!(!tick_wakes(&app).await, "nothing new, no model");
        restart(&app);
        assert_eq!(next_in(&app), Some(30));
    }
    let kinds = app.k.db.activity_between(0, i64::MAX).unwrap();
    let empty = kinds.iter().filter(|e| e.kind() == crate::store::activity::ActivityKind::NothingNew).count();
    assert_eq!((empty, looks(&app)), (1, 1));
    assert_eq!(listed(&app), before);
}

/// A look that failed is tried again an interval after it began, not each minute, or before that
/// once when Janus starts again. It is not one made, so the next still reads what it did not.
#[tokio::test]
async fn a_failed_look_is_tried_again_at_the_interval() {
    let (app, d) = with_an_item("look-failed", "值得记下的一条");
    assert!(tick_wakes(&app).await);
    // The stand-in fails a look with an item called this.
    let bad = d.join("inbox/归纳不了.md");
    std::fs::write(&bad, "周五前回复王总的报价").unwrap();
    minutes_pass(&app, 31);
    assert!(tick_wakes(&app).await, "it tried");
    assert_eq!(looks(&app), 1, "and failed");
    assert_eq!(next_in(&app), Some(30));
    minutes_pass(&app, 5);
    assert!(!tick_wakes(&app).await, "not each minute");
    restart(&app);
    assert!(tick_wakes(&app).await, "once more after a restart");
    assert!(!tick_wakes(&app).await);
    minutes_pass(&app, 31);
    std::fs::rename(&bad, d.join("inbox/归纳得了.md")).unwrap();
    assert!(tick_wakes(&app).await, "an interval later");
    assert_eq!(looks(&app), 2);
}

/// A changed interval counts from the last look, whoever asked for that one.
#[tokio::test]
async fn a_changed_interval_counts_from_the_last_look() {
    let (app, d) = with_an_item("look-interval", "值得记下的一条");
    app.steward_organize_now().unwrap();
    app.back_done().await;
    assert_eq!(next_in(&app), Some(30), "from the one the person asked for");
    minutes_pass(&app, 20);
    std::fs::write(d.join("inbox/new.md"), "周五前回复王总的报价").unwrap();
    for (minutes, left) in [(1440, 1420), (60, 40), (15, -5)] {
        app.save_steward_settings(typed(json!({ "organizeMinutes": minutes }))).unwrap();
        assert_eq!(next_in(&app), Some(left), "{minutes}");
        assert_eq!(tick_wakes(&app).await, left < 0, "{minutes}");
    }
}
