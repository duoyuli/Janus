//! When a connector is collected next, over a restart: its interval counts from the last collection
//! on record, one missed or failed is made up for once, and no word of what went wrong is kept.

use super::connect_tests::{Servers, card, connect_gmail, over, ready, titles};
#[cfg(target_os = "macos")]
use super::connect_tests::{connect_on_this_mac, ready_on_this_mac};
use crate::Steward;
use crate::agent::work::CONNECTOR_SOURCES;
use crate::sources::Pace;
use crate::store::{Check, StewardDb};
use crate::testkit::{collection_ages, typed};
use janus_kernel::when::Try;
use serde_json::json;
use std::sync::Arc;

const MINUTE: i64 = 60_000;

fn check(app: &Steward, id: &str) -> Check {
    app.k.db.checks().unwrap()[id]
}

/// The minute's check of the connectors: whether `id` was collected, or tried.
async fn tick(app: &Arc<Steward>, id: &str) -> bool {
    let before = check(app, id);
    app.steward_collect_tick(CONNECTOR_SOURCES).await.unwrap();
    check(app, id) != before
}

/// Janus killed and started again over the same data, a moment later.
fn restarted(app: &Arc<Steward>, servers: &Servers) -> Arc<Steward> {
    janus_store::testkit::detach(&app.k.db);
    std::thread::sleep(std::time::Duration::from_millis(3));
    over(app.k.cfg.layout.home(), servers)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_does_not_start_an_account_s_interval_over() {
    let (app, servers) = ready("restart-interval");
    let id = connect_gmail(&app).await;
    let app = restarted(&app, &servers);
    let line = card(&app, &id)["status"]["line"].as_str().unwrap().to_string();
    assert!(line.contains("看过"), "when it was last collected is still said: {line}");
    assert!(!tick(&app, &id).await, "collected a moment ago");
    collection_ages(&app, &id, 4 * MINUTE);
    assert!(!tick(&restarted(&app, &servers), &id).await, "four minutes: not yet five");

    // Closed for hours: the many times missed are made up for by one.
    let app = restarted(&app, &servers);
    collection_ages(&app, &id, 180 * MINUTE);
    let app = restarted(&app, &servers);
    assert!(tick(&app, &id).await);
    assert!(!check(&app, &id).failed() && !tick(&app, &id).await, "once");
    assert_eq!(titles(&app, &id).len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_account_that_failed_is_made_up_for_once_and_why_is_not_kept() {
    let (app, mut servers) = ready("restart-failed");
    let id = connect_gmail(&app).await;
    servers.stop();
    collection_ages(&app, &id, 6 * MINUTE);
    assert!(tick(&app, &id).await && check(&app, &id).failed());
    let told = card(&app, &id)["status"].clone();
    assert!(told["line"].as_str().unwrap().contains("没连上"), "{told}");
    assert!(!tick(&app, &id).await, "not again before its time");
    // The person tries, and it fails too: that does not use up the one Janus makes up.
    collection_ages(&app, &id, 2 * MINUTE);
    let tried = check(&app, &id);
    app.collect_steward(CONNECTOR_SOURCES, Pace::Now).await.unwrap();
    assert_eq!(check(&app, &id), tried);

    let app = restarted(&app, &servers);
    let all = "SELECT group_concat(data) FROM steward_activity WHERE kind = 'checked'";
    let kept: String = app.k.db.conn().query_row(all, [], |r| r.get(0)).unwrap();
    assert!(!kept.contains("127.0.0.1") && !kept.contains("imap"), "no word of what went wrong: {kept}");
    let line = card(&app, &id)["status"]["line"].as_str().unwrap().to_string();
    assert!(line.ends_with("没收成，马上再收一次"), "{line}");
    assert!(tick(&app, &id).await && check(&app, &id).tried.made_up, "made up for");
    for _ in 0..2 {
        let app = restarted(&app, &servers);
        assert!(!tick(&app, &id).await, "once, however often Janus is opened");
        let line = card(&app, &id)["status"]["line"].as_str().unwrap().to_string();
        assert!(line.contains("没收成，") && line.ends_with(" 再收"), "{line}");
    }
    let app = restarted(&app, &servers);
    collection_ages(&app, &id, 6 * MINUTE);
    assert!(tick(&app, &id).await, "at its next time");
    assert!(check(&app, &id).went.is_some(), "the last that went well is told the agent still");
}

/// Signed out, removed, the consent withdrawn or everything forgotten, nothing is made up for, and
/// what ends after it leaves nothing.
#[tokio::test(flavor = "multi_thread")]
async fn when_an_account_was_collected_goes_with_it() {
    let (app, _servers) = ready("restart-forgotten");
    let kept = |app: &Steward| app.k.db.checks().unwrap().len();
    let late = |app: &Steward, id: &str| {
        let now = janus_base::util::now_ms();
        app.note_collecting(id, Pace::WhenDue, &Try { slot: now, at: now, made_up: false }).unwrap();
    };
    let id = connect_gmail(&app).await;
    app.sign_out_connector(&id).unwrap();
    late(&app, &id);
    assert_eq!(kept(&app), 0, "signed out");
    app.remove_steward_source(&id).unwrap();

    let id = connect_gmail(&app).await;
    assert_eq!(kept(&app), 1);
    app.remove_steward_source(&id).unwrap();
    late(&app, &id);
    assert_eq!(kept(&app), 0, "removed");

    let id = connect_gmail(&app).await;
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    late(&app, &id);
    assert_eq!(kept(&app), 0, "the consent withdrawn");
    app.steward_collect_tick(CONNECTOR_SOURCES).await.unwrap();
    assert_eq!(kept(&app), 0, "and not collected");
    app.steward_consent(typed(json!({ "agree": true }))).unwrap();
    app.steward_collect_tick(CONNECTOR_SOURCES).await.unwrap();
    assert_eq!(kept(&app), 1, "consented again: at once");
    app.forget_steward().unwrap();
    late(&app, &id);
    assert_eq!(kept(&app), 0, "everything forgotten");
}

/// Paused, a source is not made up for; an app on this Mac goes by the same rule.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread")]
async fn an_app_on_this_mac_goes_by_the_same_rule() {
    let (app, _file, log) = ready_on_this_mac("restart", &json!({ "calendar": { "events": [], "allowed": true } }));
    let id = connect_on_this_mac(&app, "calendar").await;
    janus_base::testkit::until("the first collection", || {
        app.k.db.checks().unwrap().get(&id).is_some_and(|c| c.went.is_some())
    })
    .await;
    let reads = || std::fs::read_to_string(&log).unwrap().lines().count();
    let before = reads();
    // As after a restart: only what is on record is known.
    app.state.collected.lock().unwrap().clear();
    app.k.opened();
    assert!(!tick(&app, &id).await && reads() == before, "read a moment ago");
    collection_ages(&app, &id, 60 * MINUTE);
    app.update_steward_source(&id, typed(json!({ "enabled": false }))).unwrap();
    app.k.opened();
    assert!(!tick(&app, &id).await && reads() == before, "paused");
    app.update_steward_source(&id, typed(json!({ "enabled": true }))).unwrap();
    assert!(tick(&app, &id).await && reads() > before);
}
