//! Proactive judging: events from the apps judged, the batches judged while the person is idle
//! (with the stand-in sidecar's judge mode, `testdata/fake_pi.py`), the one tool, at most two
//! model requests, the grant, the person going first, restarts, the quiet hours and the digest.

use super::notifications::{self, Fake};
use super::seen::Seen;
use super::tests::ready;
use super::*;
use crate::db::{BatchState, Claim, Judged, LogEntry, Message, MessageKind, Outcome, Refused, Snapshot};
use crate::lang::Lang;
use crate::steward::tests::typed;
use std::path::PathBuf;
use std::sync::Arc;

const SLACK: &str = "com.tinyspeck.slackmacgap";
const WECHAT: &str = "com.tencent.xinWeChat";
const MAIL: &str = "com.apple.mail";
const MINUTE: i64 = 60 * 1000;

/// An app set up with no quiet hours and a notifications source: Slack judged, Messages only
/// collected, Mail judged. Its time zone puts now between noon and one: the tests move events
/// minutes into the past and count "today's", which must not cross midnight (run just after
/// midnight in the system's zone, the events landed in yesterday).
fn judging(name: &str) -> (Arc<App>, String, PathBuf) {
    let (app, d) = ready(name);
    app.save_time_zone(&json!({ "zone": noon_zone() })).unwrap();
    app.save_steward_settings(typed(json!({ "quietFrom": "00:00", "quietTo": "00:00" }))).unwrap();
    let db = d.join("usernoted/db");
    notifications::fake_db(&db, &[]);
    let v = app.add_steward_source(typed(json!({ "kind": "notifications" }))).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    let mut s = app.db.get::<Source>(&id).unwrap().unwrap();
    s.path = db.to_string_lossy().into_owned();
    app.db.put(&s, 0).unwrap();
    let apps = json!([
        { "app": SLACK, "tier": "judge" },
        { "app": WECHAT, "tier": "collect" },
        { "app": MAIL, "tier": "judge" },
    ]);
    app.update_steward_source(&id, typed(json!({ "apps": apps }))).unwrap();
    (app, id, db)
}

/// The fixed-offset zone where it is now between 12:00 and 13:00. `Etc/GMT-N` is N hours ahead
/// of UTC; the offsets needed, -11 to +12, all exist.
fn noon_zone() -> String {
    let hour = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::UTC).hour();
    match 12 - i32::from(hour) {
        0 => "Etc/GMT".into(),
        ahead if ahead > 0 => format!("Etc/GMT-{ahead}"),
        behind => format!("Etc/GMT+{}", -behind),
    }
}

/// Seconds since 1970, a second ahead: after any app entered its tier.
fn soon() -> f64 {
    crate::util::now_ms() as f64 / 1000.0 + 1.0
}

/// Notifications come in and are collected; then everything waits as long as a batch's first
/// event and the quiet conversation need.
async fn arrive(app: &Arc<App>, db: &std::path::Path, rows: &[Fake<'_>]) {
    notifications::fake_db(db, rows);
    app.collect_steward(&[SourceKind::Notifications]).await.unwrap();
    app.db.age_for_test(5 * MINUTE).unwrap();
}

/// Each event's title and where it is, as its rows say.
fn seen(app: &App) -> Vec<(String, String)> {
    app.db
        .seen_events(0)
        .unwrap()
        .iter()
        .map(|e| (e.title.clone().unwrap_or_default(), format!("{:?}", Seen::of(e, now_ms())).to_lowercase()))
        .collect()
}

fn state(app: &App, what: &str) -> String {
    seen(app).into_iter().find(|(w, _)| w == what).map(|(_, s)| s).unwrap_or_else(|| panic!("{what} not seen"))
}

fn tells(app: &App) -> Vec<Message> {
    app.db.messages(0).unwrap().into_iter().filter(|m| m.kind == MessageKind::Tell).collect()
}

fn last_start(app: &App) -> Value {
    serde_json::from_str(&std::fs::read_to_string(app.cfg.layout.steward_tmp().join("start.json")).unwrap()).unwrap()
}

#[tokio::test]
async fn only_new_notifications_of_judged_apps_become_events_once_each() {
    let (app, _, db) = judging("judge-events");
    let at = soon();
    notifications::fake_db(&db, &[Fake::new(SLACK, "旧的", "入档以前送达", at - 3600.0)]);
    arrive(
        &app,
        &db,
        &[Fake::new(SLACK, "王总", "急：报价今天要", at), Fake::new(WECHAT, "妈妈", "周末回家吃饭吗", at + 1.0)],
    )
    .await;
    let s = seen(&app);
    assert_eq!(s, [("王总".to_string(), "queued".to_string())], "only Slack's, only after it was judged: {s:?}");
    app.collect_steward(&[SourceKind::Notifications]).await.unwrap();
    assert_eq!(seen(&app).len(), 1, "read again, the same version is no second event");
}

/// What came while the source was paused or proactive judging was off is collected, not judged;
/// a notification is judged once whatever versions of it come; what was delivered in the quiet
/// hours is held even when it is read after them, and expires by when it was delivered.
#[tokio::test]
async fn only_what_came_while_judging_was_on_is_judged_once_by_when_it_came() {
    let (app, id, db) = judging("judge-resume");
    let ago = |ms: i64| (crate::util::now_ms() - ms) as f64 / 1000.0;
    // Delivered in the quiet hours an hour and a half ago, read now that they are over (the
    // first reading goes back to the start): held, and it expires six hours after it came, not
    // after it was read.
    let mut s = app.db.get::<Source>(&id).unwrap().unwrap();
    s.judge_from(0);
    app.db.put(&s, 0).unwrap();
    let mut settings = app.steward_settings().unwrap();
    settings.consented_at = Some(0);
    app.db.put(&settings, 0).unwrap();
    let c = app.clock();
    let hhmm = |ms: i64| c.format(crate::util::now_ms() - ms, "%H:%M");
    app.save_steward_settings(typed(json!({ "quietFrom": hhmm(120 * MINUTE), "quietTo": hhmm(60 * MINUTE) }))).unwrap();
    notifications::fake_db(&db, &[Fake::new(SLACK, "夜里", "随便", ago(90 * MINUTE))]);
    app.collect_steward(&[SourceKind::Notifications]).await.unwrap();
    assert_eq!(state(&app, "夜里"), "held");
    let e = app.db.seen_events(0).unwrap().into_iter().find(|e| e.title.as_deref() == Some("夜里")).unwrap();
    assert!((e.expires_at - (crate::util::now_ms() - 90 * MINUTE + 6 * 60 * MINUTE)).abs() < 2000);
    app.save_steward_settings(typed(json!({ "quietFrom": "00:00", "quietTo": "00:00" }))).unwrap();

    app.update_steward_source(&id, typed(json!({ "enabled": false }))).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    notifications::fake_db(&db, &[Fake::new(SLACK, "暂停时", "随便", ago(10))]);
    app.update_steward_source(&id, typed(json!({ "enabled": true }))).unwrap();
    app.collect_steward(&[SourceKind::Notifications]).await.unwrap();
    app.save_steward_settings(typed(json!({ "proactive": false }))).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    notifications::fake_db(&db, &[Fake::new(SLACK, "关着时", "随便", ago(10))]);
    app.save_steward_settings(typed(json!({ "proactive": true }))).unwrap();
    app.collect_steward(&[SourceKind::Notifications]).await.unwrap();
    let titles: Vec<String> = seen(&app).into_iter().map(|(t, _)| t).collect();
    assert_eq!(titles, ["夜里"], "what came while paused or off is not judged");

    // A later version of a notification judged already is not a second event.
    let at = soon();
    notifications::fake_db(&db, &[Fake { uuid: Some(&[5]), ..Fake::new(SLACK, "王总", "报价", at) }]);
    app.collect_steward(&[SourceKind::Notifications]).await.unwrap();
    notifications::fake_db(&db, &[Fake { uuid: Some(&[5]), ..Fake::new(SLACK, "王总", "报价（改过）", at + 1.0) }]);
    app.collect_steward(&[SourceKind::Notifications]).await.unwrap();
    assert_eq!(seen(&app).len(), 2, "{:?}", seen(&app));
}

#[tokio::test]
async fn a_batch_is_judged_while_the_person_is_idle_one_decision_each_with_its_one_tool() {
    let (app, _, db) = judging("judge-batch");
    let at = soon();
    arrive(
        &app,
        &db,
        &[
            Fake::new(SLACK, "王总", "急：报价今天就要", at),
            Fake::new(SLACK, "群公告", "周五团建", at + 1.0),
            Fake::new(MAIL, "广告", "双十二大促", at + 2.0),
        ],
    )
    .await;
    // Talking to it holds judging off.
    app.db
        .add_message(&Message {
            id: "u1".into(),
            kind: MessageKind::User,
            text: "在吗".into(),
            at: crate::util::now_ms(),
            via: crate::db::Via::App,
            images: vec![],
            looked: vec![],
        })
        .unwrap();
    app.steward_judge_tick().await.unwrap();
    assert_eq!(state(&app, "王总"), "queued", "the conversation is not quiet yet");
    app.db.age_for_test(5 * MINUTE).unwrap();
    app.steward_typing();
    app.steward_judge_tick().await.unwrap();
    assert_eq!(state(&app, "王总"), "queued", "the person is writing");
    *app.steward.typing_at.lock().unwrap() = None;

    app.steward_judge_tick().await.unwrap();
    let start = last_start(&app);
    let tools: Vec<&str> = start["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(tools, ["submit_decisions"]);
    assert_eq!(start["admit"], true);
    assert!(start["history"].as_array().unwrap().is_empty(), "nothing of the conversation goes along");
    let told = tells(&app);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].text, "有件急事要你看\n看一眼");
    assert_eq!(
        (state(&app, "王总"), state(&app, "群公告"), state(&app, "广告")),
        ("told".into(), "skipped".into(), "skipped".into())
    );
    let batch = app.db.batches_for_test().unwrap().remove(0);
    assert_eq!(app.db.batch_state(&batch).unwrap(), (BatchState::Committed, vec![Outcome::Committed]));
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let tell = view["messages"].as_array().unwrap().iter().find(|m| m["kind"] == "tell").unwrap();
    assert!(tell["parts"]["src"].as_str().unwrap().starts_with(SLACK), "{tell}");
    assert!(
        tell["parts"]["fact"].as_str().unwrap().contains("报价今天就要"),
        "Janus writes where it came from: {tell}"
    );
    assert_eq!(view["seen"]["today"][0]["n"], 3);
    assert_eq!(view["seen"]["today"][1]["n"], 1);
    assert_eq!(view["seen"]["today"][3]["n"], 2);
    assert_eq!(view["log"][0]["rows"][0]["kind"], "告诉你", "{}", view["log"]);
    app.steward_judge_tick().await.unwrap();
    assert_eq!(tells(&app).len(), 1, "nothing is judged twice");
}

/// With no address of its own a judgment goes to the provider's, as a wake does: the sidecar has no
/// default of its own.
#[tokio::test]
async fn a_judgment_with_no_address_goes_to_the_provider_s_own() {
    let (app, _, db) = judging("judge-no-address");
    app.save_steward_settings(typed(json!({ "baseUrl": "" }))).unwrap();
    arrive(&app, &db, &[Fake::new(SLACK, "王总", "急：报价今天就要", soon())]).await;
    app.db.age_for_test(5 * MINUTE).unwrap();
    app.steward_judge_tick().await.unwrap();
    assert_eq!(last_start(&app)["baseUrl"], "https://api.openai.com/v1");
}

#[tokio::test]
async fn another_tool_is_refused_and_a_correction_makes_two_requests_at_most() {
    let (app, _, db) = judging("judge-tools");
    let at = soon();
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "急 调别的工具", at)]).await;
    app.steward_judge_tick().await.unwrap();
    assert_eq!(state(&app, "甲"), "told", "the other tool was refused, the decisions kept");

    arrive(&app, &db, &[Fake::new(SLACK, "乙", "先交错", at + 5.0)]).await;
    app.steward_judge_tick().await.unwrap();
    assert_eq!(state(&app, "乙"), "skipped", "corrected once");
    let batch = app.db.batches_for_test().unwrap().pop().unwrap();
    assert_eq!(app.db.batch_state(&batch).unwrap().0, BatchState::Committed);

    arrive(&app, &db, &[Fake::new(SLACK, "丙", "一直错", at + 9.0)]).await;
    for _ in 0..3 {
        app.steward_judge_tick().await.unwrap();
    }
    let batch = app.db.batches_for_test().unwrap().pop().unwrap();
    assert_eq!(
        app.db.batch_state(&batch).unwrap(),
        (BatchState::Failed, vec![Outcome::Failed, Outcome::Failed, Outcome::Failed]),
        "three attempts, then given up"
    );
    assert!(app.steward.failure.lock().unwrap().contains_key(&work::Job::Judge));
    // The failed event goes to the next digest.
    let failure = app.steward.failure.lock().unwrap().get(&work::Job::Judge).cloned().unwrap().why;
    assert!(failure.contains("两次都不合规") && failure.contains("empty"), "{failure}");
    app.steward_judge_tick().await.unwrap();
    assert_eq!(state(&app, "丙"), "digested");
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let digest = view["messages"].as_array().unwrap().iter().find(|m| m["kind"] == "digest").unwrap().clone();
    assert_eq!(digest["parts"]["items"][0]["why"], "没处理成", "{digest}");
}

#[tokio::test]
async fn each_attempt_asks_before_every_request_and_is_refused_a_third() {
    let (app, _, db) = judging("judge-admit");
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "随便", soon())]).await;
    let snap = snapshot(&app);
    let claim = app.db.claim(&snap, crate::util::now_ms(), app.cfg.steward_first_wait).unwrap().unwrap();
    let now = crate::util::now_ms();
    assert_eq!(app.db.admit(&claim.attempt, now).unwrap(), Ok(()));
    assert_eq!(app.db.admit(&claim.attempt, now).unwrap(), Ok(()));
    assert!(app.db.admit(&claim.attempt, now).unwrap().is_err(), "two requests at most");
    assert_eq!(app.db.attempt_requests(&claim.attempt).unwrap(), 2);
}

#[tokio::test]
async fn an_event_expiring_under_a_judgment_voids_it_without_a_failure() {
    let (app, _, db) = judging("judge-expire");
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "随便", soon())]).await;
    let claim = app.db.claim(&snapshot(&app), crate::util::now_ms(), app.cfg.steward_first_wait).unwrap().unwrap();
    let later = crate::util::now_ms() + 6 * 3600 * 1000;
    assert!(app.db.admit(&claim.attempt, later).unwrap().is_err(), "no request for an expired event");
    assert_eq!(app.db.batch_state(&claim.batch).unwrap(), (BatchState::Voided, vec![Outcome::Voided]));
}

fn snapshot(app: &App) -> Snapshot {
    Snapshot { grant: app.db.grant().unwrap(), api: "openai".into(), base_url: String::new(), model: "m-1".into() }
}

fn commit(app: &App, claim: &Claim, request: &str) -> Result<Value, Refused> {
    let judged = crate::db::JudgedLog { batch: claim.batch.clone(), count: 0, told: vec![], skipped: 0 };
    let log = LogEntry::new(crate::db::LogData::Judged(judged), None, 0);
    let skips: Vec<String> = claim.events.iter().map(|e| e.event.clone()).collect();
    app.db.commit_decisions(&claim.attempt, request, &[], &skips, &log, crate::util::now_ms()).unwrap()
}

#[tokio::test]
async fn withdrawing_consent_or_a_lower_tier_stops_what_was_claimed_before() {
    let (app, id, db) = judging("judge-grant");
    let at = soon();
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "随便", at), Fake::new(MAIL, "丁", "随便", at + 1.0)]).await;
    let claim = app.db.claim(&snapshot(&app), crate::util::now_ms(), app.cfg.steward_first_wait).unwrap().unwrap();
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    assert!(
        app.db.admit(&claim.attempt, crate::util::now_ms()).unwrap().is_err(),
        "no request after the consent is withdrawn"
    );
    assert!(matches!(commit(&app, &claim, "r"), Err(Refused::Stale(_))), "nor a commit");
    assert_eq!(app.db.batch_state(&claim.batch).unwrap(), (BatchState::Voided, vec![Outcome::Voided]));
    assert_eq!(state(&app, "甲"), "revoked", "withdrawing the consent revokes what waits");
    app.steward_judge_tick().await.unwrap();
    assert!(tells(&app).is_empty() && app.db.open_attempt_for_test().unwrap().is_none(), "not ready, nothing runs");

    // Back on, only what comes after is judged; then Slack goes down to collect only, and Mail is
    // turned off.
    app.steward_consent(typed(json!({ "agree": true }))).unwrap();
    assert!(
        app.db.claim(&snapshot(&app), crate::util::now_ms(), app.cfg.steward_first_wait).unwrap().is_none(),
        "the old ones stay revoked"
    );
    // Delivered after the apps entered their tiers and the consent was given again, before the
    // tiers change below.
    let consented = app.steward_settings().unwrap().consented_at.unwrap();
    let since = app.db.get::<Source>(&id).unwrap().unwrap().apps.iter().map(|a| a.since).max().unwrap().max(consented);
    std::thread::sleep(std::time::Duration::from_millis(20));
    let at = since as f64 / 1000.0 + 0.01;
    arrive(&app, &db, &[Fake::new(SLACK, "乙", "随便", at), Fake::new(MAIL, "丙", "随便", at)]).await;
    let claim = app.db.claim(&snapshot(&app), crate::util::now_ms(), app.cfg.steward_first_wait).unwrap().unwrap();
    app.update_steward_source(&id, typed(json!({ "app": { "app": SLACK, "tier": "collect" } }))).unwrap();
    assert!(app.db.admit(&claim.attempt, crate::util::now_ms()).unwrap().is_err());
    assert_eq!(state(&app, "乙"), "revoked", "a lower tier revokes what waits");
    assert_eq!(state(&app, "丙"), "queued", "another app's events stay");
    app.update_steward_source(&id, typed(json!({ "app": { "app": MAIL, "tier": "off" } }))).unwrap();
    assert_eq!(state(&app, "丙"), "revoked", "so does turning the app off");
    let tiers: Vec<(String, Tier)> =
        app.db.get::<Source>(&id).unwrap().unwrap().apps.iter().map(|a| (a.app.clone(), a.tier)).collect();
    assert_eq!(
        tiers,
        [(SLACK.into(), Tier::Collect), (WECHAT.into(), Tier::Collect)],
        "one app's tier changed, the others' kept"
    );
    assert!(
        app.db.claim(&snapshot(&app), crate::util::now_ms(), app.cfg.steward_first_wait).unwrap().is_none(),
        "nothing left to judge"
    );

    // A key saved and proactive judging turned off raise the grant too.
    let g = app.db.grant().unwrap();
    app.save_steward_settings(typed(json!({ "key": "sk-other" }))).unwrap();
    app.save_steward_settings(typed(json!({ "proactive": false }))).unwrap();
    app.save_steward_settings(typed(json!({ "briefAt": "09:00" }))).unwrap();
    assert_eq!(app.db.grant().unwrap(), g + 2, "the brief's time is not a grant");
    app.forget_steward().unwrap();
    assert_eq!(app.db.grant().unwrap(), g + 4, "forgetting withdraws the consent, then removes all: two more");
}

#[tokio::test]
async fn the_three_points_a_commit_and_the_person_can_meet() {
    let (app, _, db) = judging("judge-race");
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "随便", soon())]).await;

    // Before the commit: the person wrote first, the commit is refused, no failure counted.
    let claim = app.db.claim(&snapshot(&app), crate::util::now_ms(), app.cfg.steward_first_wait).unwrap().unwrap();
    let _first = app.steward_foreground().unwrap();
    assert!(matches!(commit(&app, &claim, "r1"), Err(Refused::Stale(_))));
    assert_eq!(app.db.batch_state(&claim.batch).unwrap(), (BatchState::Released, vec![Outcome::Preempted]));
    drop(_first);

    // During: the commit holds the database; the person's stop comes after and finds nothing.
    let claim = app.db.claim(&snapshot(&app), crate::util::now_ms(), app.cfg.steward_first_wait).unwrap().unwrap();
    assert_eq!(claim.batch, app.db.batches_for_test().unwrap()[0], "the retry is the same batch");
    let receipt = commit(&app, &claim, "r2").unwrap();
    assert_eq!(app.db.preempt(crate::util::now_ms()).unwrap(), None);

    // After, before the receipt is read: the same request again gets the same receipt; another
    // is a conflict.
    assert_eq!(commit(&app, &claim, "r2"), Ok(receipt));
    assert_eq!(commit(&app, &claim, "r3"), Err(Refused::Conflict));
    assert_eq!(
        app.db.batch_state(&claim.batch).unwrap(),
        (BatchState::Committed, vec![Outcome::Preempted, Outcome::Committed])
    );
}

#[tokio::test]
async fn the_person_writing_stops_a_judgment_under_way() {
    let (app, _, db) = judging("judge-preempt");
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "慢", soon())]).await;
    let ticking = {
        let app = app.clone();
        tokio::spawn(async move { app.steward_judge_tick().await })
    };
    for _ in 0..200 {
        if app.db.open_attempt_for_test().unwrap().is_some()
            && app.db.attempt_requests(&app.db.open_attempt_for_test().unwrap().unwrap()).unwrap() > 0
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let started = std::time::Instant::now();
    let first = app.steward_foreground().unwrap();
    ticking.await.unwrap().unwrap();
    assert!(started.elapsed() < std::time::Duration::from_secs(10), "stopped, not waited for");
    let batch = app.db.batches_for_test().unwrap().remove(0);
    assert_eq!(app.db.batch_state(&batch).unwrap(), (BatchState::Released, vec![Outcome::Preempted]));
    assert!(!app.steward.failure.lock().unwrap().contains_key(&work::Job::Judge), "not a failure");
    app.steward_judge_tick().await.unwrap();
    assert!(app.db.open_attempt_for_test().unwrap().is_none(), "none starts while the person waits");
    drop(first);
}

#[tokio::test]
async fn a_judgment_cut_off_by_a_restart_is_tried_again() {
    let (app, _, db) = judging("judge-restart");
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "急", soon())]).await;
    let claim = app.db.claim(&snapshot(&app), crate::util::now_ms(), app.cfg.steward_first_wait).unwrap().unwrap();
    app.steward_after_restart().unwrap();
    assert_eq!(app.db.batch_state(&claim.batch).unwrap(), (BatchState::Released, vec![Outcome::Interrupted]));
    app.steward_judge_tick().await.unwrap();
    assert_eq!(state(&app, "甲"), "told");
    assert_eq!(app.db.batches_for_test().unwrap(), [claim.batch]);
}

#[tokio::test]
async fn a_failed_judgment_does_not_hold_the_brief_back() {
    let (app, _, _) = judging("judge-brief");
    app.steward.failure.lock().unwrap().insert(work::Job::Judge, super::Failure { at: 0, why: "模型不可用".into() });
    app.save_steward_settings(typed(json!({ "briefAt": "00:00" }))).unwrap();
    app.steward_tick().await.unwrap();
    assert!(app.db.latest_brief().unwrap().is_some());
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert!(view["failure"].is_null(), "the page's failure is not the judgment's: {view}");
    assert!(view["seen"]["failure"].as_str().unwrap().contains("模型不可用"));
}

#[tokio::test]
async fn the_quiet_hours_hold_what_comes_and_a_digest_lists_it_after() {
    let (app, _, db) = judging("judge-quiet");
    let c = app.clock();
    let (_, minute) = c.today();
    let hhmm = |m: i64| format!("{:02}:{:02}", m.rem_euclid(1440) / 60, m.rem_euclid(60));
    app.save_steward_settings(typed(json!({ "quietFrom": hhmm(minute - 60), "quietTo": hhmm(minute + 60) }))).unwrap();
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "急 夜里的", soon())]).await;
    assert_eq!(state(&app, "甲"), "held", "held as it came, before any minute's judging");
    app.steward_judge_tick().await.unwrap();
    assert_eq!(state(&app, "甲"), "held", "nothing is judged in the quiet hours");
    assert!(app.db.messages(0).unwrap().iter().all(|m| m.kind != MessageKind::Digest), "no digest in the quiet hours");

    // The quiet hours end: the first idle minute lists what was held, once.
    app.save_steward_settings(typed(json!({ "quietFrom": hhmm(minute - 120), "quietTo": hhmm(minute - 60) }))).unwrap();
    app.steward_judge_tick().await.unwrap();
    assert_eq!(state(&app, "甲"), "digested");
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let digest = view["messages"].as_array().unwrap().iter().find(|m| m["kind"] == "digest").unwrap().clone();
    assert_eq!(digest["parts"]["items"][0]["what"], "甲", "{digest}");
    assert_eq!(digest["parts"]["items"][0]["app"], SLACK);
    assert_eq!(digest["parts"]["items"][0]["why"], "安静时段");
    assert!(digest["parts"]["more"].is_null());
    assert!(
        !digest["text"].as_str().unwrap().contains("夜里"),
        "the message holds no words of the notifications: {digest}"
    );
    app.steward_judge_tick().await.unwrap();
    let digests = app.db.messages(0).unwrap().into_iter().filter(|m| m.kind == MessageKind::Digest).count();
    assert_eq!(digests, 1);
}

#[tokio::test]
async fn clearing_the_conversation_keeps_what_was_decided_so_nothing_comes_again() {
    let (app, _, db) = judging("judge-clear");
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "急", soon())]).await;
    app.steward_judge_tick().await.unwrap();
    assert_eq!(tells(&app).len(), 1);
    app.clear_steward_messages().unwrap();
    assert!(tells(&app).is_empty());
    assert_eq!(state(&app, "甲"), "told", "its decision stays");
    app.steward_judge_tick().await.unwrap();
    assert!(tells(&app).is_empty(), "and it is not judged again");
}

#[tokio::test]
async fn a_removed_source_s_tell_says_so_and_no_words_of_them_stay() {
    let (app, id, db) = judging("judge-removed");
    let c = app.clock();
    let (_, minute) = c.today();
    let hhmm = |m: i64| format!("{:02}:{:02}", m.rem_euclid(1440) / 60, m.rem_euclid(60));
    let at = soon();
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "急 合同", at)]).await;
    app.steward_judge_tick().await.unwrap();
    // One held in the quiet hours, listed when they end.
    app.save_steward_settings(typed(json!({ "quietFrom": hhmm(minute - 60), "quietTo": hhmm(minute + 60) }))).unwrap();
    arrive(&app, &db, &[Fake::new(SLACK, "乙", "唯一的标记词", at + 1.0)]).await;
    app.save_steward_settings(typed(json!({ "quietFrom": hhmm(minute - 120), "quietTo": hhmm(minute - 60) }))).unwrap();
    app.steward_judge_tick().await.unwrap();
    assert_eq!(state(&app, "乙"), "digested");
    app.remove_steward_source(&id).unwrap();
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let tell = view["messages"].as_array().unwrap().iter().find(|m| m["kind"] == "tell").unwrap();
    assert_eq!(tell["parts"]["fact"], "来源已删除");
    let text = view.to_string();
    assert!(
        !text.contains("唯一的标记词") && !text.contains("合同"),
        "no words of a removed source's notifications: {text}"
    );
}

#[tokio::test]
async fn a_judgment_uses_the_key_saved_with_the_settings_it_read() {
    let (app, _, _) = judging("judge-key");
    let (before, grant) = app.db.granted_settings().unwrap();
    assert!(app.steward_key(&before).is_ok());
    app.save_steward_settings(typed(json!({ "baseUrl": "https://other.example/v1", "key": "sk-new" }))).unwrap();
    assert!(app.steward_key(&before).is_err(), "settings read before do not get the key saved since");
    let (after, now) = app.db.granted_settings().unwrap();
    assert_eq!(
        (app.steward_key(&after).unwrap().as_str(), after.base_url.as_str()),
        ("sk-new", "https://other.example/v1")
    );
    assert!(now > grant);
    // A key without a version (version 65 gives every one a version) is not used, nor are
    // settings that name none.
    crate::agents::write_secrets(&app.cfg.layout.steward_key(), &json!({ "key": "sk-old" })).unwrap();
    let mut old = after.clone();
    old.key_version = String::new();
    assert!(app.steward_key(&old).is_err() && app.steward_key(&after).is_err());
}

#[tokio::test]
async fn a_receipt_keeps_no_words_of_the_decisions() {
    let (app, _, db) = judging("judge-receipt");
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "急", soon())]).await;
    app.steward_judge_tick().await.unwrap();
    let batch = app.db.batches_for_test().unwrap().remove(0);
    let receipt = app.db.receipt_for_test(&batch).unwrap().unwrap();
    assert!(!receipt.contains("有件急事要你看") && !receipt.contains("看一眼"), "{receipt}");
}

fn claim_of(ids: &[(&str, &str)]) -> Claim {
    Claim {
        batch: "b1".into(),
        attempt: "t1".into(),
        events: ids
            .iter()
            .map(|(e, v)| Judged {
                event: e.to_string(),
                evidence: v.to_string(),
                app: SLACK.into(),
                delivered_at: 0,
                title: String::new(),
                subtitle: String::new(),
                body: String::new(),
            })
            .collect(),
    }
}

#[test]
fn decisions_are_one_for_each_event_of_the_batch_within_their_lengths() {
    let c = claim_of(&[("e1", "v1"), ("e2", "v2")]);
    let ok = json!({ "batch": "b1", "tells": [{ "events": ["e1"], "title": "要你看", "evidence": ["v1"] }], "skips": [{ "event": "e2", "why": "low_value" }] });
    assert_eq!(judge::check_for_test(&ok, &c), Ok(2));
    let code = |v: Value| -> String {
        let e = judge::check_for_test(&v, &c).unwrap_err();
        serde_json::from_str::<Value>(&e).unwrap()["error"].as_str().unwrap().to_string()
    };
    let skip2 = json!([{ "event": "e2", "why": "low_value" }]);
    assert_eq!(code(json!({ "batch": "b2", "tells": [], "skips": [] })), "wrong_batch");
    assert_eq!(code(json!({ "batch": "b1", "tells": [], "skips": [] })), "empty");
    assert_eq!(code(json!({ "batch": "b1", "tells": [], "skips": skip2 })), "undecided");
    assert_eq!(
        code(
            json!({ "batch": "b1", "tells": [{ "events": ["e1", "e2"], "title": "x", "evidence": [] }], "skips": skip2 })
        ),
        "decided_twice"
    );
    assert_eq!(
        code(
            json!({ "batch": "b1", "tells": [{ "events": ["e1"], "title": "x", "evidence": ["v2"] }], "skips": skip2 })
        ),
        "evidence_not_in_group"
    );
    assert_eq!(
        code(
            json!({ "batch": "b1", "tells": [{ "events": ["e1"], "title": "长".repeat(41), "evidence": [] }], "skips": skip2 })
        ),
        "too_long"
    );
    assert_eq!(
        code(
            json!({ "batch": "b1", "tells": [], "skips": [{ "event": "e1", "why": "other" }, { "event": "e2", "why": "low_value" }] })
        ),
        "other_needs_note"
    );
    assert_eq!(
        code(
            json!({ "batch": "b1", "tells": [], "skips": [{ "event": "e1", "why": "by_rule" }, { "event": "e2", "why": "low_value" }] })
        ),
        "unknown_why",
        "rules come later"
    );
    assert_eq!(
        code(
            json!({ "batch": "b1", "tells": [], "skips": [{ "event": "e1", "why": "low_value" }, { "event": "e2", "why": "low_value" }, { "event": "e9", "why": "low_value" }] })
        ),
        "not_in_batch"
    );
    // The tool's shape exactly: no field it does not have, none of its own missing or mistyped.
    assert_eq!(code(json!({ "batch": "b1", "tells": [], "skips": skip2, "follow_ups": [] })), "bad_shape");
    assert_eq!(code(json!({ "batch": "b1", "skips": skip2 })), "bad_shape");
    assert_eq!(code(json!({ "batch": "b1", "tells": {}, "skips": skip2 })), "bad_shape");
    assert_eq!(
        code(
            json!({ "batch": "b1", "tells": [{ "events": ["e1"], "title": "x", "evidence": ["v1", "v1"] }], "skips": skip2 })
        ),
        "evidence_twice"
    );
    let long = "e".repeat(5000);
    assert_eq!(
        code(json!({ "batch": "b1", "tells": [], "skips": [{ "event": long, "why": "low_value" }] })),
        "too_long"
    );
    let many: Vec<Value> =
        (0..200).map(|i| json!({ "event": format!("{i}{}", "x".repeat(60)), "why": "low_value" })).collect();
    let e = judge::check_for_test(&json!({ "batch": "b1", "tells": [], "skips": many }), &c).unwrap_err();
    assert!(e.len() < 1200, "an error stays short: {} bytes", e.len());
}

/// Held past three days, an event is counted by the next digest, not listed; the rest are listed.
/// A month on, what judging kept of them goes.
#[tokio::test]
async fn a_digest_counts_what_was_held_too_long_and_old_judging_goes() {
    let (app, _, db) = judging("judge-stale");
    let (_, minute) = app.clock().today();
    let hhmm = |m: i64| format!("{:02}:{:02}", m.rem_euclid(1440) / 60, m.rem_euclid(60));
    app.save_steward_settings(typed(json!({ "quietFrom": hhmm(minute - 60), "quietTo": hhmm(minute + 60) }))).unwrap();
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "早就留下的", soon())]).await;
    app.db.age_for_test(4 * 24 * 60 * MINUTE).unwrap();
    arrive(&app, &db, &[Fake::new(SLACK, "乙", "刚留下的", soon() + 1.0)]).await;
    app.save_steward_settings(typed(json!({ "quietFrom": hhmm(minute - 120), "quietTo": hhmm(minute - 60) }))).unwrap();
    app.steward_judge_tick().await.unwrap();
    assert_eq!((state(&app, "甲"), state(&app, "乙")), ("stale".into(), "digested".into()));
    let digest = app.db.messages(0).unwrap().into_iter().find(|m| m.kind == MessageKind::Digest).unwrap();
    assert_eq!(digest.text, "留下的事：1 件，按时间列在下面；1 件留了 3 天以上，不再列出。");
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["seen"]["today"][2]["n"], 1, "today's: 乙 held, 甲 came days ago: {}", view["seen"]);

    // Only one notifications source: a second would tell each notification twice.
    let refused = app.add_steward_source(typed(json!({ "kind": "notifications" }))).unwrap_err().to_string();
    assert!(refused.contains("已经有一个"), "{refused}");

    assert_eq!(app.db.prune_judging(crate::util::now_ms()).unwrap(), 0, "nothing is a month old");
    assert_eq!(app.db.prune_judging(crate::util::now_ms() + 31 * 24 * 60 * MINUTE).unwrap(), 2);
    assert!(app.db.seen_events(0).unwrap().is_empty());
    assert!(app.db.digest_of(&digest.id).unwrap().is_none(), "its digest row went too");
}

/// A judgment that never got to the model (its sidecar did not start) is not the batch's failure,
/// and one is not let ask the model once the quiet hours begin.
#[tokio::test]
async fn not_getting_to_the_model_is_no_failure_and_the_quiet_hours_stop_requests() {
    let (app, _, db) = judging("judge-no-start");
    let broken = app.cfg.layout.steward_tmp().join("broken.py");
    std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
    std::fs::write(&broken, "import sys\nsys.exit(3)\n").unwrap();
    super::sidecar::stand_in(&app.cfg.layout, &broken);
    arrive(&app, &db, &[Fake::new(SLACK, "甲", "急", soon())]).await;
    app.steward_judge_tick().await.unwrap();
    let batch = app.db.batches_for_test().unwrap().pop().unwrap();
    assert_eq!(app.db.batch_state(&batch).unwrap(), (BatchState::Released, vec![Outcome::Interrupted]));

    let (_, minute) = app.clock().today();
    let hhmm = |m: i64| format!("{:02}:{:02}", m.rem_euclid(1440) / 60, m.rem_euclid(60));
    let claim = app.db.claim(&snapshot(&app), crate::util::now_ms(), app.cfg.steward_first_wait).unwrap().unwrap();
    assert!(app.judge_admit(&claim.attempt).is_ok());
    app.save_steward_settings(typed(json!({ "quietFrom": hhmm(minute - 60), "quietTo": hhmm(minute + 60) }))).unwrap();
    assert!(app.judge_admit(&claim.attempt).unwrap_err().contains("quiet"));
}
