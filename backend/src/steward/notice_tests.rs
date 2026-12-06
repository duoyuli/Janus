//! Collecting notifications: the cursor, the versions of evidence, the gaps, the apps' tiers,
//! keeping words for 30 days, and never reading Janus's own nor those over the person's red lines.

use super::notices::{AGAIN_MS, KEEP_MS};
use super::notifications::{self, Fake, JANUS_APP, Mark};
use super::tests::ready;
use super::*;
use crate::db::{GapKind, NoticeItem, NoticesRead, RecordBy};
use crate::lang::Lang;
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SLACK: &str = "com.tinyspeck.slackmacgap";
const WECHAT: &str = "com.tencent.xinWeChat";

fn now() -> f64 {
    crate::util::now_ms() as f64 / 1000.0
}

/// An app with a notifications source reading the test's database, for `apps` at "collect".
fn source(name: &str, apps: &[&str]) -> (Arc<App>, String, PathBuf) {
    let (app, d) = ready(name);
    let db = d.join("usernoted/db");
    notifications::fake_db(&db, &[]);
    let v = app.add_steward_source(&json!({ "kind": "notifications" })).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    let mut s = app.db.get::<Source>(&id).unwrap().unwrap();
    s.path = db.to_string_lossy().into_owned();
    app.db.put(&s, 0).unwrap();
    let tiers: Vec<Value> = apps.iter().map(|a| json!({ "app": a, "tier": "collect" })).collect();
    app.update_steward_source(&id, &json!({ "apps": tiers })).unwrap();
    (app, id, db)
}

fn add(db: &Path, rows: &[Fake]) -> Vec<i64> {
    notifications::fake_db(db, rows)
}

async fn collect(app: &Arc<App>) -> i64 {
    app.collect_steward(&[SourceKind::Notifications]).await.unwrap()["new"].as_i64().unwrap()
}

fn bodies(app: &App, id: &str) -> Vec<String> {
    let mut b: Vec<String> =
        app.db.evidence_of(id).unwrap().into_iter().map(|v| v.body.unwrap_or_else(|| "∅".into())).collect();
    b.sort();
    b
}

#[test]
fn a_page_goes_on_from_its_mark_through_rows_delivered_at_the_same_time() {
    let d = super::tests::dir("notice-pages");
    let db = d.join("db");
    let at = now() - 10.0;
    let ids =
        add(&db, &(0..5).map(|i| Fake::new(SLACK, "同一刻", ["a", "b", "c", "d", "e"][i], at)).collect::<Vec<_>>());
    let conn = notifications::open(&db).unwrap();
    let mut after = Mark::START;
    let mut read = vec![];
    loop {
        let page = notifications::page(&conn, after, 2, &[SLACK]).unwrap();
        let Some(last) = page.last else { break };
        read.extend(page.notices.iter().map(|n| n.body.clone()));
        after = last;
    }
    assert_eq!(read, ["a", "b", "c", "d", "e"], "each once, in order, though all were delivered at once");
    assert_eq!(after.rec_id, *ids.last().unwrap());
}

/// Messages, Contacts and Photos are over the person's red lines: never listed, never put in a
/// tier, and never read, though one was in a tier from before the lines were drawn; the other
/// apps' tiers go on as they were.
#[tokio::test]
async fn messages_contacts_and_photos_are_never_read() {
    const SMS: &str = "com.apple.MobileSMS";
    let (app, id, db) = source("notice-red-lines", &[SLACK]);
    let at = now() - 30.0;
    add(
        &db,
        &[
            Fake::new(SMS, "妈妈", "周末回家吃饭吗", at),
            Fake::new("com.apple.Photos", "回忆", "一年前的今天", at),
            Fake::new("com.apple.AddressBook", "通讯录", "生日", at),
            Fake::new(SLACK, "王总", "明天上午十点开会", at),
        ],
    );
    let listed = app.notification_apps(&id).unwrap();
    let listed: Vec<&str> = listed["apps"].as_array().unwrap().iter().map(|a| a["app"].as_str().unwrap()).collect();
    assert_eq!(listed, [SLACK]);
    let refused = app.update_steward_source(&id, &json!({ "app": { "app": SMS, "tier": "judge" } }));
    assert!(refused.unwrap_err().to_string().contains("不读短信、通讯录和照片"));
    // Turning it off is no refusal.
    app.update_steward_source(&id, &json!({ "app": { "app": SMS, "tier": "off" } })).unwrap();

    // A tier given before the lines were drawn.
    let mut s = app.db.get::<Source>(&id).unwrap().unwrap();
    s.apps.push(AppTier { app: SMS.into(), tier: Tier::Judge, since: 0 });
    app.db.put(&s, 0).unwrap();
    assert_eq!(collect(&app).await, 1);
    assert_eq!(bodies(&app, &id), ["明天上午十点开会"], "only Slack's words were read");
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let shown = view["sources"].as_array().unwrap().iter().find(|v| v["id"] == id.as_str()).unwrap()["apps"].clone();
    assert_eq!(shown.as_array().unwrap().len(), 1, "{shown}");
    // Another app's tier changed: the old one over the line does not come back.
    app.update_steward_source(&id, &json!({ "app": { "app": WECHAT, "tier": "collect" } })).unwrap();
    let s = app.db.get::<Source>(&id).unwrap().unwrap();
    assert!(s.apps.iter().all(|a| a.app != SMS), "{:?}", s.apps);
}

#[tokio::test]
async fn only_the_apps_picked_are_read_and_never_janus_itself() {
    let (app, d) = ready("notice-apps");
    let db = d.join("usernoted/db");
    let at = now();
    add(
        &db,
        &[
            Fake::new(SLACK, "王总", "明天上午十点开会", at - 60.0),
            Fake::new(WECHAT, "妈妈", "周末回家吃饭吗", at - 30.0),
            Fake::new(JANUS_APP, "Janus", "Janus 有一件事告诉你", at - 20.0),
        ],
    );
    let v = app.add_steward_source(&json!({ "kind": "notifications" })).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    assert!(v["path"].as_str().unwrap().ends_with("group.com.apple.usernoted/db2/db"), "{v}");
    // Nothing picked, nothing read, not even the database.
    collect(&app).await;
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["sources"][0]["line"], "还没选读哪些应用的通知", "{view}");
    // The database missing reads as the Mac refusing it without Full Disk Access.
    let err = format!("{:#}", app.notification_apps(&id).unwrap_err());
    assert!(err.contains("完整磁盘访问"), "{err}");

    let mut s = app.db.get::<Source>(&id).unwrap().unwrap();
    s.path = db.to_string_lossy().into_owned();
    app.db.put(&s, 0).unwrap();
    collect(&app).await;
    assert_eq!(app.db.item_counts(0).unwrap().get(&id), None, "no app picked, nothing read");
    let apps = app.notification_apps(&id).unwrap();
    let listed: Vec<&str> = apps["apps"].as_array().unwrap().iter().map(|a| a["app"].as_str().unwrap()).collect();
    assert_eq!(listed.len(), 2, "Janus is not an app to pick: {listed:?}");
    assert!(!listed.contains(&JANUS_APP));

    // Janus asked for too: never read.
    let tiers = json!({ "apps": [
        { "app": SLACK, "tier": "collect" }, { "app": WECHAT, "tier": "off" }, { "app": JANUS_APP, "tier": "collect" },
    ]});
    app.update_steward_source(&id, &tiers).unwrap();
    let s = app.db.get::<Source>(&id).unwrap().unwrap();
    assert_eq!(
        s.apps.iter().map(|a| (a.app.as_str(), a.tier)).collect::<Vec<_>>(),
        [(SLACK, Tier::Collect), (JANUS_APP, Tier::Collect)]
    );
    assert_eq!(collect(&app).await, 1);
    let items = app.db.find_items(&[], None, 10).unwrap();
    assert_eq!(items.len(), 1);
    assert!(items[0].body.contains("明天上午十点开会"), "{items:?}");
    assert_eq!(app.db.evidence_of(&id).unwrap().len(), 1, "Janus's own notification is not evidence");
    assert_eq!(collect(&app).await, 0, "read from where it stopped");

    // An app kept in its tier keeps when it was put there.
    let since = s.apps[0].since;
    std::thread::sleep(std::time::Duration::from_millis(5));
    app.update_steward_source(
        &id,
        &json!({ "apps": [{ "app": SLACK, "tier": "collect" }, { "app": WECHAT, "tier": "collect" }] }),
    )
    .unwrap();
    let s = app.db.get::<Source>(&id).unwrap().unwrap();
    assert_eq!(s.apps[0].since, since);
    assert!(s.apps[1].since > since);
    assert!(app.update_steward_source(&id, &json!({ "apps": [{ "app": SLACK, "tier": "loud" }] })).is_err());
}

#[tokio::test]
async fn a_notification_changed_in_place_is_a_new_version_and_the_same_words_are_not() {
    let (app, id, db) = source("notice-versions", &[SLACK]);
    let ids = add(
        &db,
        &[
            Fake { uuid: Some(&[9]), ..Fake::new(SLACK, "旧的", "一小时前", now() - 3600.0) },
            Fake { uuid: Some(&[1, 2, 3]), ..Fake::new(SLACK, "张敏", "报价周五要", now() - 120.0) },
        ],
    );
    assert_eq!(collect(&app).await, 2);
    let v = &app.db.evidence_of(&id).unwrap()[1];
    assert_eq!((v.record.as_str(), v.record_by), ("010203", RecordBy::Uuid));

    // Read again in the last half hour: the same words make no new version.
    assert_eq!(collect(&app).await, 0);
    assert_eq!(app.db.evidence_of(&id).unwrap().len(), 2);

    // The app changes it in place.
    let conn = Connection::open(&db).unwrap();
    conn.execute(
        "UPDATE record SET data = ?1 WHERE rec_id = ?2",
        params![bplist::tests::notification(SLACK, "张敏", "报价提前到今天", None), ids[1]],
    )
    .unwrap();
    assert_eq!(collect(&app).await, 1, "its item has the new words");
    assert_eq!(bodies(&app, &id), ["一小时前", "报价周五要", "报价提前到今天"], "both versions kept");
    let items = app.db.find_items(&["张敏".into()], None, 10).unwrap();
    assert_eq!(items.len(), 1, "one notification, one item");
    assert!(items[0].body.contains("报价提前到今天"));

    // Delivered over half an hour ago: changes to it are not looked for.
    conn.execute(
        "UPDATE record SET data = ?1 WHERE rec_id = ?2",
        params![bplist::tests::notification(SLACK, "旧的", "改过了", None), ids[0]],
    )
    .unwrap();
    assert_eq!(collect(&app).await, 0, "only the last {AGAIN_MS} ms are read again");
}

#[tokio::test]
async fn the_same_title_in_two_threads_or_without_an_id_is_two_notifications() {
    let (app, id, db) = source("notice-threads", &[WECHAT]);
    let at = now() - 60.0;
    add(
        &db,
        &[
            Fake { uuid: Some(&[1]), thread: Some("群聊 A"), ..Fake::new(WECHAT, "收到", "好的", at) },
            Fake { uuid: Some(&[2]), thread: Some("群聊 B"), ..Fake::new(WECHAT, "收到", "好的", at) },
            Fake::new(WECHAT, "快递", "到了", at),
            Fake::new(WECHAT, "快递", "到了", at),
        ],
    );
    assert_eq!(collect(&app).await, 4);
    let ev = app.db.evidence_of(&id).unwrap();
    assert_eq!(ev.len(), 4, "nothing is merged by its title: {ev:?}");
    let threads: Vec<Option<&str>> = ev.iter().map(|v| v.thread.as_deref()).collect();
    assert!(threads.contains(&Some("群聊 A")) && threads.contains(&Some("群聊 B")));
    let rows: Vec<&crate::db::Evidence> = ev.iter().filter(|v| v.record_by == RecordBy::Row).collect();
    assert_eq!(rows.len(), 2, "no id: named by the row it was read from");
    assert_ne!(rows[0].record, rows[1].record);
}

#[tokio::test]
async fn rows_macos_drops_leave_a_gap_and_reading_goes_on_from_a_row_that_is_gone() {
    let (app, id, db) = source("notice-gaps", &[SLACK]);
    let at = now() - 300.0;
    let ids =
        add(&db, &(0..3).map(|i| Fake::new(SLACK, "消息", ["一", "二", "三"][i], at + i as f64)).collect::<Vec<_>>());
    assert_eq!(collect(&app).await, 3);
    let conn = Connection::open(&db).unwrap();
    // macOS drops the row the cursor names, and the next ones come before a collection does.
    conn.execute("DELETE FROM record WHERE rec_id = ?1", params![ids[2]]).unwrap();
    let more = add(
        &db,
        &(0..3).map(|i| Fake::new(SLACK, "消息", ["四", "五", "六"][i], at + 10.0 + i as f64)).collect::<Vec<_>>(),
    );
    conn.execute("DELETE FROM record WHERE rec_id = ?1", params![more[1]]).unwrap();
    assert_eq!(collect(&app).await, 2, "read on from the row that is gone");
    assert_eq!(bodies(&app, &id), ["一", "三", "二", "六", "四"]);
    let gaps = app.db.gaps_of(&id).unwrap();
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert_eq!((gaps[0].kind, gaps[0].first, gaps[0].last), (GapKind::Rows, Some(more[1]), Some(more[1])));
}

#[tokio::test]
async fn a_replaced_database_is_read_from_its_last_half_hour_even_before_the_old_mark() {
    let (app, id, db) = source("notice-replaced", &[SLACK]);
    add(&db, &[Fake::new(SLACK, "旧库", "最新的一条", now() - 30.0)]);
    collect(&app).await;
    // macOS starts a new database: its times are earlier than where the old one stopped. (The old
    // file is kept aside, so the new one cannot get its inode.)
    std::fs::rename(&db, db.with_extension("old")).unwrap();
    add(
        &db,
        &[Fake::new(SLACK, "新库", "十分钟前", now() - 600.0), Fake::new(SLACK, "新库", "两小时前", now() - 7200.0)],
    );
    assert_eq!(collect(&app).await, 1);
    assert_eq!(bodies(&app, &id), ["十分钟前", "最新的一条"], "only the last half hour of the new one");
    let gaps = app.db.gaps_of(&id).unwrap();
    assert_eq!(gaps.iter().map(|g| g.kind).collect::<Vec<_>>(), [GapKind::Replaced]);
}

#[tokio::test]
async fn reading_again_after_a_cut_short_collection_keeps_nothing_twice() {
    let (app, id, db) = source("notice-replay", &[SLACK]);
    let at = now() - 3000.0;
    add(&db, &(0..4).map(|i| Fake::new(SLACK, "消息", ["一", "二", "三", "四"][i], at + i as f64)).collect::<Vec<_>>());
    assert_eq!(collect(&app).await, 4);
    // As if Janus stopped after keeping the page and before moving the cursor: it is back at the start.
    let c = app.db.notice_cursor(&id).unwrap().unwrap();
    let back = crate::db::NoticeCursor { delivered: f64::MIN, rec_id: i64::MIN, ..c };
    app.db.keep_notices(&id, &NoticesRead::default(), &[], Some(&back), |_| false).unwrap();
    assert_eq!(collect(&app).await, 0, "the same rows again change nothing");
    assert_eq!(app.db.evidence_of(&id).unwrap().len(), 4);
    assert_eq!(app.db.item_counts(0).unwrap()[&id], 4);
}

#[tokio::test]
async fn two_collections_at_once_read_a_source_one_after_the_other() {
    let (app, id, db) = source("notice-serial", &[SLACK]);
    add(&db, &(0..50).map(|i| Fake::new(SLACK, "消息", "同时", now() - 100.0 + i as f64)).collect::<Vec<_>>());
    let (a, b) = tokio::join!(collect(&app), collect(&app));
    assert_eq!(a + b, 50, "each notification counted once");
    assert_eq!(app.db.evidence_of(&id).unwrap().len(), 50);
}

#[tokio::test]
async fn words_go_after_30_days_and_with_their_source_but_the_versions_stay() {
    let (app, id, db) = source("notice-keep", &[SLACK]);
    let old = now() - (KEEP_MS / 1000) as f64 - 60.0;
    add(
        &db,
        &[
            Fake { uuid: Some(&[7]), ..Fake::new(SLACK, "很久以前", "31 天前", old) },
            Fake::new(SLACK, "今天", "刚刚", now()),
        ],
    );
    collect(&app).await;
    assert_eq!(bodies(&app, &id), ["∅", "刚刚"], "a notification read past its 30 days is never kept with its words");
    let items = app.db.find_items(&[], None, 10).unwrap();
    assert_eq!(items.len(), 1, "nor as an item: {items:?}");

    // Words kept 30 days ago are cleared every minute, even with the source off and no consent.
    let mut aged = app.db.evidence_of(&id).unwrap().into_iter().find(|v| v.body.is_some()).unwrap();
    aged.id = "v-aged".into();
    aged.digest = "aged".into();
    aged.delivered_at -= KEEP_MS + 1000;
    let item = crate::db::Item { id: "i-aged".into(), key: "aged".into(), at: aged.delivered_at, ..items[0].clone() };
    let read = NoticesRead {
        versions: vec![aged],
        items: vec![NoticeItem { item, app: SLACK.into(), was: String::new() }],
        skipped: vec![],
    };
    app.db.keep_notices(&id, &read, &[], None, |_| false).unwrap();
    assert_eq!(app.db.item_counts(0).unwrap()[&id], 2);
    app.update_steward_source(&id, &json!({ "enabled": false })).unwrap();
    app.steward_consent(&json!({ "agree": false })).unwrap();
    app.steward_collect_tick(super::work::NOTICE_SOURCES).await.unwrap();
    assert_eq!(bodies(&app, &id), ["∅", "∅", "刚刚"]);
    assert_eq!(app.db.item_counts(0).unwrap()[&id], 1);

    assert!(app.remove_steward_source(&id).unwrap());
    let ev = app.db.evidence_of(&id).unwrap();
    assert_eq!(ev.len(), 3, "the versions stay, to know them again");
    assert!(ev.iter().all(|v| v.title.is_none() && v.body.is_none()), "without their words: {ev:?}");
    assert!(app.db.notice_cursor(&id).unwrap().is_none());
    assert!(app.db.find_items(&[], None, 10).unwrap().is_empty());

    app.forget_steward().unwrap();
    assert!(app.db.evidence_of(&id).unwrap().is_empty(), "removing everything removes them whole");
}

/// A collection of the notifications sources waits for `id` (another one holds it, on a thread of
/// its own) while `meanwhile` happens; then it gets its turn and is done.
async fn while_a_collection_waits(app: &Arc<App>, id: &str, meanwhile: impl FnOnce()) {
    let lock = app.steward.collecting.lock().unwrap().entry(id.to_string()).or_default().clone();
    let (held, go) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
    let holder = {
        let lock = lock.clone();
        std::thread::spawn(move || {
            let _one = lock.lock().unwrap();
            held.0.send(()).unwrap();
            go.1.recv().unwrap();
        })
    };
    held.1.recv().unwrap();
    let a = app.clone();
    let waiting = tokio::spawn(async move { a.collect_steward(&[SourceKind::Notifications]).await });
    // The waiting collection holds the lock's fourth handle: the map's, this one's, the holder's.
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while Arc::strong_count(&lock) < 4 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    meanwhile();
    go.0.send(()).unwrap();
    holder.join().unwrap();
    waiting.await.unwrap().unwrap();
}

/// A collection waiting its turn while the source, or everything, is removed keeps nothing.
async fn removed_while_a_collection_waits(forget: bool) {
    let (app, id, db) = source(if forget { "notice-forget-race" } else { "notice-remove-race" }, &[SLACK]);
    add(&db, &[Fake::new(SLACK, "删掉了", "不该回来", now() - 60.0)]);
    while_a_collection_waits(&app, &id, || {
        if forget {
            app.forget_steward().unwrap();
        } else {
            assert!(app.remove_steward_source(&id).unwrap());
        }
    })
    .await;
    assert!(app.db.evidence_of(&id).unwrap().iter().all(|v| v.body.is_none()));
    assert!(app.db.notice_cursor(&id).unwrap().is_none());
    assert!(app.db.find_items(&["不该回来".into()], None, 10).unwrap().is_empty());
    // One already reading when the source went keeps nothing either: the writes check it.
    let late = crate::db::Item {
        id: "i-late".into(),
        source: id.clone(),
        key: "late".into(),
        title: "迟到".into(),
        body: "不该回来".into(),
        at: 0,
        link: String::new(),
    };
    let cursor = crate::db::NoticeCursor { delivered: 0.0, rec_id: 1, file: 1, high_rec: Some(1) };
    let read = NoticesRead {
        items: vec![NoticeItem { item: late.clone(), app: SLACK.into(), was: String::new() }],
        ..Default::default()
    };
    assert_eq!(app.db.keep_notices(&id, &read, &[], Some(&cursor), |_| false).unwrap(), 0);
    assert_eq!(app.db.keep_items(&id, std::slice::from_ref(&late), &[]).unwrap(), 0);
    assert!(app.db.notice_cursor(&id).unwrap().is_none());
    assert!(app.db.find_items(&["不该回来".into()], None, 10).unwrap().is_empty());
}

#[tokio::test]
async fn a_source_removed_while_its_collection_waits_gets_nothing() {
    removed_while_a_collection_waits(false).await;
}

#[tokio::test]
async fn forgetting_everything_while_a_collection_waits_leaves_nothing() {
    removed_while_a_collection_waits(true).await;
}

#[tokio::test]
async fn after_the_upgrade_a_notification_kept_under_its_row_id_is_not_kept_again() {
    let (app, id, db) = source("notice-upgrade", &[SLACK]);
    let rec = add(&db, &[Fake { uuid: Some(&[12]), ..Fake::new(SLACK, "升级前", "收过了", now() - 120.0) }])[0];
    let conn = notifications::open(&db).unwrap();
    let n = &notifications::page(&conn, Mark::START, 1, &[SLACK]).unwrap().notices[0];
    // What data version 42 kept: the row id as the key.
    let old = crate::db::Item {
        id: "i-42".into(),
        source: id.clone(),
        key: rec.to_string(),
        title: format!("{SLACK} · 升级前"),
        body: format!("{SLACK}\n升级前\n收过了"),
        at: n.delivered,
        link: String::new(),
    };
    app.db.keep_items(&id, &[old], &[]).unwrap();
    add(&db, &[Fake::new(SLACK, "升级后", "新来的", now() - 60.0)]);
    assert_eq!(collect(&app).await, 1, "only the one after it");
    // The next collection reads the last half hour again, the old one among it.
    add(&db, &[Fake::new(SLACK, "再后来", "又一条", now() - 30.0)]);
    collect(&app).await;
    let items = app.db.find_items(&["收过了".into()], None, 10).unwrap();
    assert_eq!(items.len(), 1, "kept once: {items:?}");
    assert_eq!((items[0].id.as_str(), items[0].key.as_str()), ("i-42", "uuid:0c"), "taken over under its id");
    assert_eq!(app.db.find_items(&[], None, 10).unwrap().len(), 3);
}

#[tokio::test]
async fn a_row_delivered_before_the_mark_but_read_again_is_no_gap() {
    let (app, id, db) = source("notice-late", &[SLACK]);
    let at = now() - 600.0;
    add(&db, &[Fake::new(SLACK, "游标", "一", at)]);
    collect(&app).await;
    // Row 2 is delivered before the mark (read again in the last half hour), row 3 after it.
    add(&db, &[Fake::new(SLACK, "晚到", "二", at - 120.0), Fake::new(SLACK, "后来", "三", at + 120.0)]);
    assert_eq!(collect(&app).await, 2);
    assert_eq!(app.db.gaps_of(&id).unwrap(), vec![], "both were read");
}

#[tokio::test]
async fn a_replaced_database_is_kept_as_a_gap_even_when_its_first_reading_fails() {
    let (app, id, db) = source("notice-replaced-fail", &[SLACK]);
    let at = now() - 600.0;
    add(&db, &[Fake::new(SLACK, "旧库", "旧", at)]);
    collect(&app).await;
    std::fs::rename(&db, db.with_extension("old")).unwrap();
    // A new file Janus cannot page through yet: its record table lacks a column.
    let conn = Connection::open(&db).unwrap();
    conn.execute_batch(
        "CREATE TABLE app (app_id INTEGER PRIMARY KEY, identifier VARCHAR);
         CREATE TABLE record (rec_id INTEGER PRIMARY KEY, app_id INTEGER, data BLOB, delivered_date REAL);",
    )
    .unwrap();
    collect(&app).await;
    assert!(app.steward.collected.lock().unwrap()[&id].error.is_some(), "the reading failed");
    conn.execute_batch("ALTER TABLE record ADD COLUMN uuid BLOB;").unwrap();
    add(&db, &[Fake::new(SLACK, "新库", "新", at - 120.0)]);
    assert_eq!(collect(&app).await, 1, "the same file, read on once it can be");
    let gaps = app.db.gaps_of(&id).unwrap();
    assert_eq!(gaps.iter().map(|g| g.kind).collect::<Vec<_>>(), [GapKind::Replaced], "{gaps:?}");
}

#[tokio::test]
async fn the_words_of_apps_not_read_are_never_taken_out_of_the_database() {
    let (app, id, db) = source("notice-off", &[SLACK]);
    add(&db, &[Fake::new(WECHAT, "银行", "验证码", now() - 60.0), Fake::new(SLACK, "王总", "开会", now() - 30.0)]);
    // A row of an app not read that Janus could not even decode does not hold up the others.
    let conn = Connection::open(&db).unwrap();
    conn.execute("UPDATE record SET data = 'not a plist', uuid = 42 WHERE rec_id = 1", []).unwrap();
    assert_eq!(collect(&app).await, 1);
    assert_eq!(bodies(&app, &id), ["开会"]);
}

#[tokio::test]
async fn rows_without_an_id_in_two_database_files_are_two_notifications() {
    let (app, id, db) = source("notice-files", &[SLACK]);
    let at = now() - 60.0;
    add(&db, &[Fake::new(SLACK, "同一行", "同样的字", at)]);
    collect(&app).await;
    std::fs::rename(&db, db.with_extension("old")).unwrap();
    add(&db, &[Fake::new(SLACK, "同一行", "同样的字", at)]);
    assert_eq!(collect(&app).await, 1, "the same row id and time in a new file is another notification");
    let ev = app.db.evidence_of(&id).unwrap();
    assert_eq!(ev.len(), 2);
    assert!(ev.iter().all(|v| v.record_by == RecordBy::Row), "{ev:?}");
    assert_ne!(ev[0].record, ev[1].record);
}

#[tokio::test]
async fn a_text_id_like_a_row_s_does_not_take_its_item() {
    let (app, id, db) = source("notice-namespaces", &[SLACK]);
    add(&db, &[Fake::new(SLACK, "没有 id", "一", now() - 60.0)]);
    collect(&app).await;
    let row = app.db.evidence_of(&id).unwrap()[0].record.clone();
    add(&db, &[Fake::new(SLACK, "文字 id", "二", now() - 30.0)]);
    Connection::open(&db).unwrap().execute("UPDATE record SET uuid = ?1 WHERE rec_id = 2", params![row]).unwrap();
    collect(&app).await;
    assert_eq!((app.db.evidence_of(&id).unwrap().len(), app.db.item_counts(0).unwrap()[&id]), (2, 2));
}

#[tokio::test]
async fn a_row_delivered_at_no_time_is_passed_over() {
    let (app, id, db) = source("notice-bad-time", &[SLACK]);
    add(&db, &[Fake::new(WECHAT, "银行", "验证码", now() - 60.0), Fake::new(SLACK, "王总", "开会", now() - 30.0)]);
    Connection::open(&db).unwrap().execute("UPDATE record SET delivered_date = 'x' WHERE rec_id = 1", []).unwrap();
    assert_eq!(collect(&app).await, 1);
    assert_eq!(app.steward.collected.lock().unwrap()[&id].error, None);
}

#[tokio::test]
async fn a_source_removed_leaves_no_collection_state_and_cannot_be_edited_back() {
    let (app, id, db) = source("notice-state", &[SLACK]);
    add(&db, &[Fake::new(SLACK, "王总", "开会", now() - 30.0)]);
    while_a_collection_waits(&app, &id, || assert!(app.remove_steward_source(&id).unwrap())).await;
    assert!(!app.steward.collected.lock().unwrap().contains_key(&id));
    assert!(app.update_steward_source(&id, &json!({ "enabled": false })).unwrap().is_none());
    assert!(app.db.get::<Source>(&id).unwrap().is_none(), "an edit after the removal does not bring it back");
}

/// What data version 42 kept for a notification: its row id as the key.
fn kept_by_42(app: &App, id: &str, rec: i64, from: &str, words: &str, at: i64) -> crate::db::Item {
    let it = crate::db::Item {
        id: format!("i-42-{rec}"),
        source: id.to_string(),
        key: rec.to_string(),
        title: format!("{from} · {words}"),
        body: format!("{from}\n{words}"),
        at,
        link: String::new(),
    };
    app.db.keep_items(id, std::slice::from_ref(&it), &[]).unwrap();
    it
}

#[tokio::test]
async fn an_item_of_another_app_is_never_taken_over() {
    let (app, id, db) = source("notice-takeover-app", &[SLACK]);
    let rec = add(&db, &[Fake::new(SLACK, "王总", "开会", now() - 60.0)])[0];
    let conn = notifications::open(&db).unwrap();
    let at = notifications::page(&conn, Mark::START, 1, &[SLACK]).unwrap().notices[0].delivered;
    // The same row id and time, but version 42 kept it as another app's (a database since replaced).
    let old = kept_by_42(&app, &id, rec, WECHAT, "银行 验证码", at);
    collect(&app).await;
    assert_eq!(app.db.item(&old.id).unwrap().unwrap().body, old.body, "the old one stays as it was");
    assert_eq!(app.db.item_counts(0).unwrap()[&id], 2);
}

#[tokio::test]
async fn after_the_upgrade_the_last_half_hour_is_read_even_when_the_newest_row_is_gone() {
    let (app, id, db) = source("notice-upgrade-window", &[SLACK]);
    let at = now() - 600.0;
    add(&db, &[Fake::new(SLACK, "早一分钟", "还在", at - 60.0)]);
    // Version 42's newest item is of a row macOS has since dropped.
    kept_by_42(&app, &id, 99, SLACK, "已经清掉", (at * 1000.0) as i64);
    assert_eq!(collect(&app).await, 1);
    assert_eq!(app.db.find_items(&["还在".into()], None, 10).unwrap().len(), 1);
    assert!(app.db.notice_cursor(&id).unwrap().is_some());
}

#[tokio::test]
async fn a_row_delivered_at_an_endless_time_does_not_become_the_mark() {
    let (app, id, db) = source("notice-inf", &[SLACK]);
    add(&db, &[Fake::new(WECHAT, "银行", "验证码", now() - 60.0)]);
    Connection::open(&db)
        .unwrap()
        .execute("UPDATE record SET delivered_date = ?1 WHERE rec_id = 1", params![f64::INFINITY])
        .unwrap();
    collect(&app).await;
    add(&db, &[Fake::new(SLACK, "王总", "开会", now() - 3600.0)]);
    assert_eq!(collect(&app).await, 1, "a row after a real mark is still read, though older than the half hour");
    assert!(app.db.notice_cursor(&id).unwrap().is_some_and(|c| c.delivered.is_finite()));
}

/// What is never read is never read from a notification either: no version of it (so nothing to
/// judge), no item, only its title and why, kept to show; a card number keeps only the title,
/// masked, in the version and the item; the rest is kept as it came.
#[tokio::test]
async fn notifications_go_through_what_is_never_read() {
    let (app, id, db) = source("notice-never", &[SLACK, WECHAT]);
    let mut s = app.steward_settings().unwrap();
    s.never.push(NeverRule::tidy(RuleKind::Word, "工资条").unwrap());
    app.db.put(&s, 0).unwrap();
    let at = now() - 60.0;
    add(
        &db,
        &[
            Fake::new(WECHAT, "微信支付", "你的验证码是 482913，5 分钟内有效", at),
            Fake::new(SLACK, "HR", "十一月工资条已发出", at + 1.0),
            Fake::new(SLACK, "财务", "报销打到卡 4111 1111 1111 1111", at + 2.0),
            Fake::new(SLACK, "王总", "明天上午十点开会", at + 3.0),
        ],
    );
    assert_eq!(collect(&app).await, 2);
    let ev = app.db.evidence_of(&id).unwrap();
    assert_eq!(ev.len(), 2, "no version of what is never read: {ev:?}");
    assert!(ev.iter().all(|v| !v.body.as_deref().unwrap_or_default().contains("4111")), "{ev:?}");
    let items = app.db.latest_items(&id, 10).unwrap();
    let card = items.iter().find(|i| i.title.contains("财务")).unwrap();
    assert_eq!(card.body, SLACK, "only its title: {card:?}");
    let meeting = items.iter().find(|i| i.title.contains("王总")).unwrap();
    assert!(meeting.body.contains("明天上午十点开会"), "the rest is kept whole");
    assert!(app.db.find_items(&["482913".into()], None, 10).unwrap().is_empty());
    let mut why: Vec<(String, String)> = app
        .db
        .skipped(&id, 0, 10)
        .unwrap()
        .iter()
        .map(|k| (k.who.clone(), serde_json::to_value(&k.why).unwrap()["never"]["rule"].to_string()))
        .collect();
    why.sort();
    assert_eq!(why, [(WECHAT.to_string(), "\"builtin\"".to_string()), (SLACK.to_string(), "\"own\"".to_string())]);
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let line = view["sources"][0]["line"].as_str().unwrap();
    assert!(line.ends_with("今天有 2 条永远不读"), "{line}");
    // Read again, nothing comes back and nothing is noted twice.
    assert_eq!(collect(&app).await, 0);
    assert_eq!(app.db.skipped(&id, 0, 10).unwrap().len(), 2);
}
