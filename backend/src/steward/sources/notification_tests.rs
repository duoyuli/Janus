//! Collecting notifications: the cursor, a notification's item taking its latest words, the apps
//! picked, keeping words for 30 days, and never reading Janus's own nor those over the person's
//! red lines.

use crate::steward::sources::notification_items::{AGAIN_MS, KEEP_MS};
use crate::steward::sources::notifications::{self, Fake, JANUS_APP, Mark};
use crate::steward::store::notifications::NotificationsDb;
use crate::steward::tests::ready;
use crate::steward::tests::typed;
use crate::steward::*;
use janus_base::lang::Lang;
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SLACK: &str = "com.tinyspeck.slackmacgap";
const WECHAT: &str = "com.tencent.xinWeChat";

fn now() -> f64 {
    janus_base::util::now_ms() as f64 / 1000.0
}

/// An app with a notifications source reading the test's database, collecting `apps`.
fn source(name: &str, apps: &[&str]) -> (Arc<App>, String, PathBuf) {
    let (app, d) = ready(name);
    let db = d.join("usernoted/db");
    notifications::fake_db(&db, &[]);
    let v = app.add_steward_source(typed(json!({ "kind": "notifications" }))).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    let mut s = app.k.db.get::<Source>(&id).unwrap().unwrap();
    notified(&mut s).0.clone_from(&db.to_string_lossy().into_owned());
    app.k.db.put(&s, 0).unwrap();
    app.update_steward_source(&id, typed(json!({ "apps": apps }))).unwrap();
    (app, id, db)
}

fn add(db: &Path, rows: &[Fake]) -> Vec<i64> {
    notifications::fake_db(db, rows)
}

async fn collect(app: &Arc<App>) -> i64 {
    app.collect_steward(&[SourceKind::Notifications], crate::steward::sources::Pace::Now).await.unwrap()["new"]
        .as_i64()
        .unwrap()
}

/// The words of each notification source `id` keeps, sorted: its items' last lines.
fn words(app: &App, id: &str) -> Vec<String> {
    let mut w: Vec<String> = app
        .k
        .db
        .latest_items(id, 100)
        .unwrap()
        .into_iter()
        .map(|it| it.body.lines().last().unwrap_or_default().to_string())
        .collect();
    w.sort();
    w
}

/// A notifications source's database and apps, to change in a test.
fn notified(s: &mut Source) -> (&mut String, &mut Vec<String>) {
    match &mut s.reads {
        crate::steward::Reads::Notifications { path, apps } => (path, apps),
        _ => panic!("not a notifications source"),
    }
}

#[test]
fn a_page_goes_on_from_its_mark_through_rows_delivered_at_the_same_time() {
    let d = crate::steward::tests::dir("notification-pages");
    let db = d.join("db");
    let at = now() - 10.0;
    let ids =
        add(&db, &(0..5).map(|i| Fake::new(SLACK, "同一刻", ["a", "b", "c", "d", "e"][i], at)).collect::<Vec<_>>());
    let conn = notifications::open(&db, janus_base::lang::Lang::Zh).unwrap();
    let mut after = Mark::START;
    let mut read = vec![];
    loop {
        let page = notifications::page(&conn, after, 2, &[SLACK]).unwrap();
        let Some(last) = page.last else { break };
        read.extend(page.notifications.iter().map(|n| n.body.clone()));
        after = last;
    }
    assert_eq!(read, ["a", "b", "c", "d", "e"], "each once, in order, though all were delivered at once");
    assert_eq!(after.rec_id, *ids.last().unwrap());
}

/// Messages, Contacts and Photos are over the person's red lines: never listed, never collected,
/// and never read, though one was picked before the lines were drawn; the other apps go on as
/// they were.
#[tokio::test]
async fn messages_contacts_and_photos_are_never_read() {
    const SMS: &str = "com.apple.MobileSMS";
    let (app, id, db) = source("notification-red-lines", &[SLACK]);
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
    let refused = app.update_steward_source(&id, typed(json!({ "app": { "app": SMS, "collect": true } })));
    assert!(refused.unwrap_err().to_string().contains("不读短信、通讯录和照片"));
    // Turning it off is no refusal.
    app.update_steward_source(&id, typed(json!({ "app": { "app": SMS, "collect": false } }))).unwrap();

    // Picked before the lines were drawn.
    let mut s = app.k.db.get::<Source>(&id).unwrap().unwrap();
    notified(&mut s).1.push(SMS.into());
    app.k.db.put(&s, 0).unwrap();
    assert_eq!(collect(&app).await, 1);
    assert_eq!(words(&app, &id), ["明天上午十点开会"], "only Slack's words were read");
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let shown = view["sources"].as_array().unwrap().iter().find(|v| v["id"] == id.as_str()).unwrap()["apps"].clone();
    assert_eq!(shown.as_array().unwrap().len(), 1, "{shown}");
    // Another app turned on: the old one over the line does not come back.
    app.update_steward_source(&id, typed(json!({ "app": { "app": WECHAT, "collect": true } }))).unwrap();
    let mut s = app.k.db.get::<Source>(&id).unwrap().unwrap();
    let apps = notified(&mut s).1;
    assert!(apps.iter().all(|a| a != SMS), "{apps:?}");
}

#[tokio::test]
async fn only_the_apps_picked_are_read_and_never_janus_itself() {
    let (app, d) = ready("notification-apps");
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
    let v = app.add_steward_source(typed(json!({ "kind": "notifications" }))).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    assert!(v["path"].as_str().unwrap().ends_with("group.com.apple.usernoted/db2/db"), "{v}");
    // Nothing picked, nothing read, not even the database.
    collect(&app).await;
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["sources"][0]["line"], "还没选读哪些应用的通知", "{view}");
    // The database missing reads as the Mac refusing it without Full Disk Access.
    let err = format!("{:#}", app.notification_apps(&id).unwrap_err());
    assert!(err.contains("完整磁盘访问"), "{err}");

    let mut s = app.k.db.get::<Source>(&id).unwrap().unwrap();
    notified(&mut s).0.clone_from(&db.to_string_lossy().into_owned());
    app.k.db.put(&s, 0).unwrap();
    collect(&app).await;
    assert_eq!(app.k.db.item_counts(0, i64::MAX).unwrap().get(&id), None, "no app picked, nothing read");
    let apps = app.notification_apps(&id).unwrap();
    let listed: Vec<&str> = apps["apps"].as_array().unwrap().iter().map(|a| a["app"].as_str().unwrap()).collect();
    assert_eq!(listed.len(), 2, "Janus is not an app to pick: {listed:?}");
    assert!(!listed.contains(&JANUS_APP));

    // Janus asked for too: never read.
    app.update_steward_source(&id, typed(json!({ "apps": [SLACK, JANUS_APP] }))).unwrap();
    assert_eq!(*notified(&mut app.k.db.get::<Source>(&id).unwrap().unwrap()).1, [SLACK, JANUS_APP]);
    assert_eq!(collect(&app).await, 1);
    let items = app.k.db.find_items("", None, 10).unwrap();
    assert_eq!(items.len(), 1, "Janus's own notification is not read: {items:?}");
    assert!(items[0].body.contains("明天上午十点开会"), "{items:?}");
    assert_eq!(collect(&app).await, 0, "read from where it stopped");
    // An app is collected or not: nothing in between.
    let judged = json!({ "app": { "app": SLACK, "tier": "judge" } });
    assert!(serde_json::from_value::<crate::steward::SourceEdit>(judged).is_err());
}

#[tokio::test]
async fn a_notification_changed_in_place_takes_its_new_words() {
    let (app, id, db) = source("notification-versions", &[SLACK]);
    let ids = add(
        &db,
        &[
            Fake { uuid: Some(&[9]), ..Fake::new(SLACK, "旧的", "一小时前", now() - 3600.0) },
            Fake { uuid: Some(&[1, 2, 3]), ..Fake::new(SLACK, "张敏", "报价周五要", now() - 120.0) },
        ],
    );
    assert_eq!(collect(&app).await, 2);
    let keys: Vec<String> = app.k.db.latest_items(&id, 10).unwrap().into_iter().map(|it| it.key).collect();
    assert!(keys.contains(&"uuid:010203".to_string()), "{keys:?}");

    // Read again in the last half hour: the same words change nothing.
    assert_eq!(collect(&app).await, 0);

    // The app changes it in place.
    let conn = Connection::open(&db).unwrap();
    conn.execute(
        "UPDATE record SET data = ?1 WHERE rec_id = ?2",
        params![crate::steward::sources::bplist::tests::notification(SLACK, "张敏", "报价提前到今天", None), ids[1]],
    )
    .unwrap();
    assert_eq!(collect(&app).await, 1, "its item has the new words");
    assert_eq!(words(&app, &id), ["一小时前", "报价提前到今天"], "one item a notification");

    // Delivered over half an hour ago: changes to it are not looked for.
    conn.execute(
        "UPDATE record SET data = ?1 WHERE rec_id = ?2",
        params![crate::steward::sources::bplist::tests::notification(SLACK, "旧的", "改过了", None), ids[0]],
    )
    .unwrap();
    assert_eq!(collect(&app).await, 0, "only the last {AGAIN_MS} ms are read again");
}

#[tokio::test]
async fn the_same_words_without_an_id_are_two_notifications() {
    let (app, id, db) = source("notification-threads", &[WECHAT]);
    let at = now() - 60.0;
    add(&db, &[Fake::new(WECHAT, "快递", "到了", at), Fake::new(WECHAT, "快递", "到了", at)]);
    assert_eq!(collect(&app).await, 2);
    let keys: Vec<String> = app.k.db.latest_items(&id, 10).unwrap().into_iter().map(|it| it.key).collect();
    assert_eq!(keys.len(), 2, "nothing is merged by its words: {keys:?}");
    assert!(keys.iter().all(|k| k.starts_with("row:")), "no id: named by the row it was read from");
}

#[tokio::test]
async fn reading_goes_on_from_a_row_macos_dropped() {
    let (app, id, db) = source("notification-gaps", &[SLACK]);
    let at = now() - 300.0;
    let ids =
        add(&db, &(0..3).map(|i| Fake::new(SLACK, "消息", ["一", "二", "三"][i], at + i as f64)).collect::<Vec<_>>());
    assert_eq!(collect(&app).await, 3);
    let conn = Connection::open(&db).unwrap();
    // macOS drops the row the cursor names, and the next ones come before a collection does.
    conn.execute("DELETE FROM record WHERE rec_id = ?1", params![ids[2]]).unwrap();
    add(&db, &(0..2).map(|i| Fake::new(SLACK, "消息", ["四", "五"][i], at + 10.0 + i as f64)).collect::<Vec<_>>());
    assert_eq!(collect(&app).await, 2, "read on from the row that is gone");
    assert_eq!(words(&app, &id), ["一", "三", "二", "五", "四"]);
}

#[tokio::test]
async fn a_replaced_database_is_read_from_its_last_half_hour_even_before_the_old_mark() {
    let (app, id, db) = source("notification-replaced", &[SLACK]);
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
    assert_eq!(words(&app, &id), ["十分钟前", "最新的一条"], "only the last half hour of the new one");
}

#[tokio::test]
async fn reading_again_after_a_cut_short_collection_keeps_nothing_twice() {
    let (app, id, db) = source("notification-replay", &[SLACK]);
    let at = now() - 3000.0;
    add(&db, &(0..4).map(|i| Fake::new(SLACK, "消息", ["一", "二", "三", "四"][i], at + i as f64)).collect::<Vec<_>>());
    assert_eq!(collect(&app).await, 4);
    // As if Janus stopped after keeping the page and before moving the cursor: it is back at the start.
    let c = app.k.db.notification_cursor(&id).unwrap().unwrap();
    let back = crate::steward::store::notifications::NotificationCursor { delivered: f64::MIN, rec_id: i64::MIN, ..c };
    app.k.db.keep_notifications(&id, &[], Some(&back)).unwrap();
    assert_eq!(collect(&app).await, 0, "the same rows again change nothing");
    assert_eq!(app.k.db.item_counts(0, i64::MAX).unwrap()[&id], 4);
}

#[tokio::test]
async fn two_collections_at_once_read_a_source_one_after_the_other() {
    let (app, id, db) = source("notification-serial", &[SLACK]);
    add(&db, &(0..50).map(|i| Fake::new(SLACK, "消息", "同时", now() - 100.0 + i as f64)).collect::<Vec<_>>());
    let (a, b) = tokio::join!(collect(&app), collect(&app));
    assert_eq!(a + b, 50, "each notification counted once");
    assert_eq!(app.k.db.item_counts(0, i64::MAX).unwrap()[&id], 50);
}

#[tokio::test]
async fn words_go_after_30_days_and_with_their_source() {
    let (app, id, db) = source("notification-keep", &[SLACK]);
    let old = now() - (KEEP_MS / 1000) as f64 - 60.0;
    add(
        &db,
        &[
            Fake { uuid: Some(&[7]), ..Fake::new(SLACK, "很久以前", "31 天前", old) },
            Fake::new(SLACK, "今天", "刚刚", now()),
        ],
    );
    collect(&app).await;
    assert_eq!(words(&app, &id), ["刚刚"], "a notification read past its 30 days is never kept");

    // Items kept 30 days ago are cleared every minute, even with the source off and no consent.
    let items = app.k.db.latest_items(&id, 10).unwrap();
    let aged = crate::steward::store::Item {
        id: "i-aged".into(),
        key: "aged".into(),
        at: janus_base::util::now_ms() - KEEP_MS - 1000,
        ..items[0].clone()
    };
    app.k.db.keep_notifications(&id, &[aged], None).unwrap();
    assert_eq!(app.k.db.item_counts(0, i64::MAX).unwrap()[&id], 2);
    app.update_steward_source(&id, typed(json!({ "enabled": false }))).unwrap();
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    app.steward_collect_tick(crate::steward::agent::work::NOTIFICATION_SOURCES).await.unwrap();
    assert_eq!(app.k.db.item_counts(0, i64::MAX).unwrap()[&id], 1);

    assert!(app.remove_steward_source(&id).unwrap());
    assert!(app.k.db.notification_cursor(&id).unwrap().is_none());
    assert!(app.k.db.find_items("", None, 10).unwrap().is_empty());
}

/// A collection of the notifications sources waits for `id` (another one holds it, on a thread of
/// its own) while `meanwhile` happens; then it gets its turn and is done.
async fn while_a_collection_waits(app: &Arc<App>, id: &str, meanwhile: impl FnOnce()) {
    let (held, go) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
    let holder = {
        let (app, id) = (app.clone(), id.to_string());
        std::thread::spawn(move || {
            let _one = app.steward.sources.hold(&id);
            held.0.send(()).unwrap();
            go.1.recv().unwrap();
        })
    };
    held.1.recv().unwrap();
    let a = app.clone();
    let waiting = tokio::spawn(async move {
        a.collect_steward(&[SourceKind::Notifications], crate::steward::sources::Pace::Now).await
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while app.steward.sources.waiting.load(std::sync::atomic::Ordering::SeqCst) == 0 {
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
    let (app, id, db) = source(if forget { "notification-forget-race" } else { "notification-remove-race" }, &[SLACK]);
    add(&db, &[Fake::new(SLACK, "删掉了", "不该回来", now() - 60.0)]);
    while_a_collection_waits(&app, &id, || {
        if forget {
            app.forget_steward().unwrap();
        } else {
            assert!(app.remove_steward_source(&id).unwrap());
        }
    })
    .await;
    assert!(app.k.db.notification_cursor(&id).unwrap().is_none());
    assert!(app.k.db.find_items("不该回来", None, 10).unwrap().is_empty());
    // One already reading when the source went keeps nothing either: the writes check it.
    let late = crate::steward::store::Item {
        id: "i-late".into(),
        source: id.clone(),
        key: "late".into(),
        title: "迟到".into(),
        body: "不该回来".into(),
        summary: String::new(),
        at: 0,
        link: String::new(),
        place: crate::steward::store::Place::Whole,
    };
    let cursor = crate::steward::store::notifications::NotificationCursor { delivered: 0.0, rec_id: 1, file: 1 };
    assert_eq!(app.k.db.keep_notifications(&id, std::slice::from_ref(&late), Some(&cursor)).unwrap(), 0);
    assert_eq!(app.k.db.keep_items(&id, std::slice::from_ref(&late), &[]).unwrap(), 0);
    assert!(app.k.db.notification_cursor(&id).unwrap().is_none());
    assert!(app.k.db.find_items("不该回来", None, 10).unwrap().is_empty());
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
async fn a_row_delivered_before_the_mark_but_read_again_is_kept() {
    let (app, id, db) = source("notification-late", &[SLACK]);
    let at = now() - 600.0;
    add(&db, &[Fake::new(SLACK, "游标", "一", at)]);
    collect(&app).await;
    // Row 2 is delivered before the mark (read again in the last half hour), row 3 after it.
    add(&db, &[Fake::new(SLACK, "晚到", "二", at - 120.0), Fake::new(SLACK, "后来", "三", at + 120.0)]);
    assert_eq!(collect(&app).await, 2);
    assert_eq!(words(&app, &id), ["一", "三", "二"], "both were read");
}

#[tokio::test]
async fn a_replaced_database_that_cannot_be_read_yet_is_read_once_it_can() {
    let (app, id, db) = source("notification-replaced-fail", &[SLACK]);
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
    assert!(app.steward.collected.lock().unwrap()[&id].error().is_some(), "the reading failed");
    conn.execute_batch("ALTER TABLE record ADD COLUMN uuid BLOB;").unwrap();
    add(&db, &[Fake::new(SLACK, "新库", "新", at - 120.0)]);
    assert_eq!(collect(&app).await, 1, "the same file, read on once it can be");
}

#[tokio::test]
async fn the_words_of_apps_not_read_are_never_taken_out_of_the_database() {
    let (app, id, db) = source("notification-off", &[SLACK]);
    add(&db, &[Fake::new(WECHAT, "银行", "验证码", now() - 60.0), Fake::new(SLACK, "王总", "开会", now() - 30.0)]);
    // A row of an app not read that Janus could not even decode does not hold up the others.
    let conn = Connection::open(&db).unwrap();
    conn.execute("UPDATE record SET data = 'not a plist', uuid = 42 WHERE rec_id = 1", []).unwrap();
    assert_eq!(collect(&app).await, 1);
    assert_eq!(words(&app, &id), ["开会"]);
}

#[tokio::test]
async fn rows_without_an_id_in_two_database_files_are_two_notifications() {
    let (app, id, db) = source("notification-files", &[SLACK]);
    let at = now() - 60.0;
    add(&db, &[Fake::new(SLACK, "同一行", "同样的字", at)]);
    collect(&app).await;
    std::fs::rename(&db, db.with_extension("old")).unwrap();
    add(&db, &[Fake::new(SLACK, "同一行", "同样的字", at)]);
    assert_eq!(collect(&app).await, 1, "the same row id and time in a new file is another notification");
    let keys: Vec<String> = app.k.db.latest_items(&id, 10).unwrap().into_iter().map(|it| it.key).collect();
    assert_eq!(keys.len(), 2);
    assert!(keys.iter().all(|k| k.starts_with("row:")), "{keys:?}");
}

#[tokio::test]
async fn a_text_id_like_a_row_s_does_not_take_its_item() {
    let (app, id, db) = source("notification-namespaces", &[SLACK]);
    add(&db, &[Fake::new(SLACK, "没有 id", "一", now() - 60.0)]);
    collect(&app).await;
    let row = app.k.db.latest_items(&id, 1).unwrap()[0].key.clone();
    add(&db, &[Fake::new(SLACK, "文字 id", "二", now() - 30.0)]);
    Connection::open(&db).unwrap().execute("UPDATE record SET uuid = ?1 WHERE rec_id = 2", params![row]).unwrap();
    collect(&app).await;
    assert_eq!(app.k.db.item_counts(0, i64::MAX).unwrap()[&id], 2);
}

#[tokio::test]
async fn a_row_delivered_at_no_time_is_passed_over() {
    let (app, id, db) = source("notification-bad-time", &[SLACK]);
    add(&db, &[Fake::new(WECHAT, "银行", "验证码", now() - 60.0), Fake::new(SLACK, "王总", "开会", now() - 30.0)]);
    Connection::open(&db).unwrap().execute("UPDATE record SET delivered_date = 'x' WHERE rec_id = 1", []).unwrap();
    assert_eq!(collect(&app).await, 1);
    assert!(app.steward.collected.lock().unwrap()[&id].error().is_none());
}

#[tokio::test]
async fn a_source_removed_leaves_no_collection_state_and_cannot_be_edited_back() {
    let (app, id, db) = source("notification-state", &[SLACK]);
    add(&db, &[Fake::new(SLACK, "王总", "开会", now() - 30.0)]);
    while_a_collection_waits(&app, &id, || assert!(app.remove_steward_source(&id).unwrap())).await;
    assert!(!app.steward.collected.lock().unwrap().contains_key(&id));
    assert!(app.update_steward_source(&id, typed(json!({ "enabled": false }))).unwrap().is_none());
    assert!(app.k.db.get::<Source>(&id).unwrap().is_none(), "an edit after the removal does not bring it back");
}

/// A notification's item kept before, under `key`.
fn kept_before(app: &App, id: &str, key: &str, from: &str, words: &str, at: i64) -> crate::steward::store::Item {
    let it = crate::steward::store::Item {
        id: format!("i-{key}"),
        source: id.to_string(),
        key: key.to_string(),
        title: format!("{from} · {words}"),
        body: format!("{from}\n{words}"),
        summary: String::new(),
        at,
        link: String::new(),
        place: crate::steward::store::Place::Whole,
    };
    app.k.db.keep_items(id, std::slice::from_ref(&it), &[]).unwrap();
    it
}

#[tokio::test]
async fn the_first_reading_takes_the_last_half_hour_even_when_the_newest_row_is_gone() {
    let (app, id, db) = source("notification-upgrade-window", &[SLACK]);
    let at = now() - 600.0;
    add(&db, &[Fake::new(SLACK, "早一分钟", "还在", at - 60.0)]);
    // The newest item is of a row macOS has since dropped.
    kept_before(&app, &id, "uuid:99", SLACK, "已经清掉", (at * 1000.0) as i64);
    assert_eq!(collect(&app).await, 1);
    assert_eq!(app.k.db.find_items("还在", None, 10).unwrap().len(), 1);
    assert!(app.k.db.notification_cursor(&id).unwrap().is_some());
}

#[tokio::test]
async fn a_row_delivered_at_an_endless_time_does_not_become_the_mark() {
    let (app, id, db) = source("notification-inf", &[SLACK]);
    add(&db, &[Fake::new(WECHAT, "银行", "验证码", now() - 60.0)]);
    Connection::open(&db)
        .unwrap()
        .execute("UPDATE record SET delivered_date = ?1 WHERE rec_id = 1", params![f64::INFINITY])
        .unwrap();
    collect(&app).await;
    add(&db, &[Fake::new(SLACK, "王总", "开会", now() - 3600.0)]);
    assert_eq!(collect(&app).await, 1, "a row after a real mark is still read, though older than the half hour");
    assert!(app.k.db.notification_cursor(&id).unwrap().is_some_and(|c| c.delivered.is_finite()));
}

/// A look lists one chat's notifications together, where its first one is, each with its id and
/// time: two people writing at the same hour are two chats, not one, and a lone notification
/// keeps its own line.
#[tokio::test]
async fn a_look_lists_one_chat_s_notifications_together() {
    let (app, _id, db) = source("notification-look-threads", &[SLACK, WECHAT]);
    let at = now() - 600.0;
    add(
        &db,
        &[
            Fake::new(WECHAT, "柯瞻", "现在这个市场我都不知道怎么形容", at),
            Fake::new(WECHAT, "杨学元", "财富自由了", at + 60.0),
            Fake::new(WECHAT, "柯瞻", "你现在怎么样？", at + 120.0),
            Fake::new(SLACK, "王总", "明天上午十点开会", at + 180.0),
            Fake::new(WECHAT, "杨学元", "在家待着也烦呀", at + 240.0),
            Fake::new(WECHAT, "柯瞻", "我这边也是刚领完大礼包", at + 300.0),
        ],
    );
    assert_eq!(collect(&app).await, 6);
    let items = app.k.db.items_to_look(0, 60).unwrap().items;
    let id_of = |words: &str| items.iter().find(|it| it.body.ends_with(words)).unwrap().id.clone();
    let text = crate::steward::agent::tools::items_text(&app, &items, 0, Lang::Zh).unwrap();
    assert!(text.contains("收进或改过的条目 6 条"), "{text}");
    let lines: Vec<&str> = text.lines().skip_while(|l| !l.contains("收进或改过的条目")).skip(1).collect();
    assert_eq!(lines.len(), 9, "{text}");
    assert!(lines[0].ends_with(&format!("· 系统通知 · {WECHAT} · 柯瞻 · 3 条")), "{}", lines[0]);
    let said: Vec<String> = lines[1..4].iter().map(|l| l.split_once("] ").unwrap().1[6..].to_string()).collect();
    assert_eq!(
        said,
        ["现在这个市场我都不知道怎么形容", "你现在怎么样？", "我这边也是刚领完大礼包"],
        "in order, without the app and title"
    );
    assert!(lines[1].starts_with(&format!("  [{}] ", id_of("现在这个市场我都不知道怎么形容"))), "{}", lines[1]);
    assert!(lines[4].ends_with("· 杨学元 · 2 条") && lines[6].contains(&id_of("在家待着也烦呀")), "{text}");
    assert!(
        lines[7].starts_with(&format!("[{}] ", id_of("明天上午十点开会"))) && lines[7].ends_with("· 王总"),
        "{}",
        lines[7]
    );
    assert!(lines[8].trim().ends_with("明天上午十点开会"), "a lone one keeps its own line: {}", lines[8]);
}

/// The lines of a look's prompt after its heading, for `items`.
fn look_lines(app: &App, items: &[crate::steward::store::Item]) -> Vec<String> {
    let text = crate::steward::agent::tools::items_text(app, items, 0, Lang::Zh).unwrap();
    text.lines().skip_while(|l| !l.contains("收进或改过的条目")).skip(1).map(str::to_string).collect()
}

/// A group chat's notifications come together under the group's name, each still beginning
/// with who said it, so the look tells the group from a private chat; one chat over two days
/// gives the day it ended too.
#[tokio::test]
async fn a_group_chat_keeps_who_said_each_and_a_chat_over_days_its_last_day() {
    let (app, _id, db) = source("notification-look-group", &[WECHAT]);
    let at = now() - 600.0;
    add(
        &db,
        &[
            Fake::new(WECHAT, "产品群", "王五: 李四的方案明天评审", at - 2.0 * 86400.0),
            Fake::new(WECHAT, "产品群", "赵六: 收到", at),
            Fake::new(WECHAT, "柯瞻", "周末一起吃饭吗", at - 86400.0),
            Fake::new(WECHAT, "柯瞻", "我订好位子了", at + 60.0),
        ],
    );
    assert_eq!(collect(&app).await, 4);
    let items = app.k.db.items_to_look(0, 60).unwrap().items;
    let lines = look_lines(&app, &items);
    assert_eq!(lines.len(), 6, "{lines:#?}");
    let c = app.k.clock();
    let day = |s: f64| c.format((s * 1000.0) as i64, "%Y-%m-%d %H:%M");
    assert!(
        lines[0].starts_with(&format!("{}–{} · ", day(at - 2.0 * 86400.0), day(at)))
            && lines[0].ends_with("· 产品群 · 2 条"),
        "over days, the end gives its day: {}",
        lines[0]
    );
    assert!(
        lines[1].ends_with("王五: 李四的方案明天评审") && lines[2].ends_with("赵六: 收到"),
        "who said it stays: {lines:#?}"
    );
    assert!(
        lines[3].starts_with(&format!("{}–{} · ", day(at - 86400.0), day(at + 60.0)))
            && lines[3].ends_with("· 柯瞻 · 2 条")
    );
}

/// A notification with no title is listed by its words: two such, from different senders, are
/// not taken for one chat.
#[tokio::test]
async fn notifications_without_a_title_are_not_one_chat() {
    const SMS: &str = "com.apple.mobilesms";
    let (app, _id, db) = source("notification-look-untitled", &[SMS]);
    let at = now() - 600.0;
    add(
        &db,
        &[
            Fake::new(SMS, "", "【招商银行】验证码 123456", at),
            Fake::new(SMS, "", "【工商银行】验证码 654321", at + 60.0),
        ],
    );
    assert_eq!(collect(&app).await, 2);
    let items = app.k.db.items_to_look(0, 60).unwrap().items;
    let lines = look_lines(&app, &items);
    assert_eq!(lines.len(), 4, "a line and its words each: {lines:#?}");
    assert!(
        lines[0].ends_with("【招商银行】验证码 123456") && lines[2].ends_with("【工商银行】验证码 654321"),
        "{lines:#?}"
    );
}

/// Only a notifications source's items come together: two mails of one subject from an account
/// are two lines, each with its own id.
#[tokio::test]
async fn mails_of_one_subject_are_not_one_chat() {
    let (app, _d) = ready("notification-look-mail");
    let row = json!({ "id": "smail", "kind": "connector", "name": "", "enabled": true, "path": "", "records": [], "janus": [],
        "apps": [], "tidy": "off", "createdAt": 5, "connector": { "preset": "gmail", "url": "imaps://imap.example.com:993",
        "want": "", "signedAt": 5, "me": [], "uses": "collect", "tools": [], "known": [], "readOnly": [], "account": "me@example.com", "every": "5m" } });
    app.k.db.put(&serde_json::from_value::<Source>(row).unwrap(), 0).unwrap();
    let mail = |id: &str, from: &str, at: i64| crate::steward::store::Item {
        id: id.to_string(),
        source: "smail".to_string(),
        key: id.to_string(),
        title: "周报".to_string(),
        body: format!("{from}：本周进展见附件"),
        summary: String::new(),
        at,
        link: String::new(),
        place: crate::steward::store::Place::Whole,
    };
    let at = janus_base::util::now_ms();
    let lines = look_lines(&app, &[mail("m1", "张三", at), mail("m2", "李四", at + 60_000)]);
    assert_eq!(lines.len(), 4, "{lines:#?}");
    assert!(lines[0].starts_with("[m1] ") && lines[2].starts_with("[m2] "), "{lines:#?}");
}
