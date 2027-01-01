//! The inbox as the service keeps it: what the person did with its entries, what it notifies of,
//! and a record that cannot be read leaving only itself out.

use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_holding::inbox::NotInInbox;
use janus_holding::inbox::marks::{InboxMark, InboxMarksDb};
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::inbox::InboxEntry;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::testkit::{Log, ev};
use serde_json::{Value, json};

fn snapshot() -> Value {
    json!({ "members": [{ "id": "m1", "name": "实现者" }], "project": { "id": "w1", "name": "商城" } })
}

fn start() -> Log {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "mode": "goal", "goal": "上线支付页" })));
    log
}

/// The service keeps what the person did with each entry: a snooze moves an entry that can wait to
/// `later` until its time, one that holds an agent up stays open whatever is asked; an ignored one
/// is gone; the marks of entries that are no longer there are forgotten.
#[test]
fn the_service_keeps_what_the_person_did_with_each_entry() {
    let dir = janus_base::testkit::scratch::dir("inbox");
    let app = crate::app::test_app(&dir);
    let db = &app.k.db;
    db.insert_record("r1", RecordKind::Goal, "上线支付页", "/tmp/x", &snapshot(), 1_000_000).unwrap();
    db.set_run_status("r1", RecordStatus::Running).unwrap();
    db.insert_record("r2", RecordKind::Goal, "修复", "/tmp/x", &snapshot(), 2_000_000).unwrap();
    db.set_run_status("r2", RecordStatus::Interrupted).unwrap();
    let mut log = start();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T1", "title": "实现", "member": "m1", "deps": [], "accept": ["能付款"] },
    ]})));
    log.add(ev("attempt.started").subtask("T1"));
    log.add(ev("approval.requested").actor("m1").subtask("T1").data(json!({ "key": "a-1", "command": "npm publish" })));
    log.add(
        ev("question.escalated")
            .actor("lead")
            .data(json!({ "key": "q-1", "question": "先上哪个？", "options": ["国内"] })),
    );
    for e in &log.events {
        db.insert_event(e).unwrap();
    }
    let now = 5_000_000;
    let inbox = app.holding.inbox(Lang::Zh, now).unwrap();
    let keys = |v: &[InboxEntry]| v.iter().map(|e| e.key.clone()).collect::<Vec<_>>();
    assert_eq!(inbox.pending.len(), 3, "{:?}", keys(&inbox.pending));
    let question = inbox.pending.iter().find(|e| e.kind.as_str() == "question").unwrap().key.clone();
    let approval = inbox.pending.iter().find(|e| e.kind.as_str() == "approval").unwrap().key.clone();
    assert_eq!(inbox.pending[0].key, "r2/interrupted", "newest first");
    // The project's page folds them into one row per goal, in the same order.
    let rows = &inbox.by_project["w1"];
    assert_eq!(rows.iter().map(|w| (w.run.as_str(), w.entries.len())).collect::<Vec<_>>(), [("r2", 1), ("r1", 2)]);
    assert_eq!((rows[0].title.as_str(), rows[0].label.as_str()), ("修复", "已中断"));
    assert_eq!(rows[1].label, "2 件事");
    // The sidebar's number and each run's row are counted here too, for every client alike.
    assert_eq!(inbox.project_counts["w1"], 3, "the project counts every entry of its rows");
    let r1 = &inbox.by_run["r1"];
    assert_eq!((r1.count, r1.label.text.as_str(), r1.label.tone), (2, "2 件待处理", Tone::Amber));
    assert_eq!(inbox.by_run["r2"].count, 1);

    app.holding.mark_inbox(&question, Some(InboxMark::Snoozed { until: now + 60_000 })).unwrap();
    // An approval holds an agent up: putting it off does not move it.
    app.holding.mark_inbox(&approval, Some(InboxMark::Snoozed { until: now + 60_000 })).unwrap();
    app.holding.mark_inbox("r2/interrupted", Some(InboxMark::Ignored)).unwrap();
    let err = app.holding.mark_inbox("r9/interrupted", Some(InboxMark::Ignored)).unwrap_err();
    assert!(err.is::<NotInInbox>(), "only an entry in the inbox is marked: {err}");
    let inbox = app.holding.inbox(Lang::Zh, now).unwrap();
    assert_eq!(keys(&inbox.pending), std::slice::from_ref(&approval));
    // What is put off or ignored is not counted.
    assert_eq!(inbox.by_run.keys().collect::<Vec<_>>(), ["r1"]);
    assert_eq!((inbox.by_run["r1"].count, inbox.project_counts["w1"]), (1, 1));
    assert!(!inbox.by_run["r1"].people.is_empty(), "a row of the inbox shows who is on it");
    assert_eq!(keys(&inbox.later), std::slice::from_ref(&question));
    assert_eq!(inbox.next_wake, Some(now + 60_000));
    assert_eq!(inbox.later[0].snoozed_until, Some(now + 60_000));
    // Its time comes: it is back.
    let back = app.holding.inbox(Lang::Zh, now + 61_000).unwrap();
    assert!(back.later.is_empty() && back.pending.iter().any(|e| e.key == question));

    // Answered elsewhere: the entry is gone; reading the inbox changes no mark, tidying does.
    db.insert_event(
        &ev("question.answered").actor("user").to("lead").data(json!({ "key": "q-1", "answer": "国内" })).0,
    )
    .unwrap();
    let inbox = app.holding.inbox(Lang::Zh, now).unwrap();
    assert!(!inbox.pending.iter().chain(&inbox.later).any(|e| e.key == question));
    assert!(db.inbox_marks().unwrap().contains_key(&question), "reading the inbox forgets nothing");
    app.holding.forget_gone_inbox_marks(Some("r1")).unwrap();
    let marks = db.inbox_marks().unwrap();
    assert!(!marks.contains_key(&question), "the mark of a gone entry is forgotten");
    assert_eq!(marks["r2/interrupted"], InboxMark::Ignored, "another run's marks are left alone");
    app.holding.forget_gone_inbox_marks(None).unwrap();
    assert_eq!(db.inbox_marks().unwrap()["r2/interrupted"], InboxMark::Ignored, "an entry still there keeps its mark");
    // The run is deleted: its marks go with it.
    db.delete_record("r2", janus_model::record::LogOwner::Run).unwrap();
    assert!(!db.inbox_marks().unwrap().contains_key("r2/interrupted"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the app's system notifications say comes from the service: an open entry with its run,
/// and a chat whose reply waits for the person, until the person answers it.
#[test]
fn the_inbox_says_what_to_notify_of() {
    let dir = janus_base::testkit::scratch::dir("inbox-alerts");
    let app = crate::app::test_app(&dir);
    let db = &app.k.db;
    db.insert_record("r1", RecordKind::Goal, "上线支付页", "/tmp/x", &snapshot(), 1_000_000).unwrap();
    db.set_run_status("r1", RecordStatus::Running).unwrap();
    let chat = json!({ "members": [{ "id": "lead", "name": "小林" }] });
    db.insert_record("c1", RecordKind::Solo(SoloKind::Chat), "看看日志", "/tmp/y", &chat, 2_000_000).unwrap();
    db.set_run_status("c1", RecordStatus::Running).unwrap();
    let mut log = start();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T1", "title": "实现", "member": "m1", "deps": [], "accept": ["能付款"] },
    ]})));
    log.add(ev("attempt.started").subtask("T1"));
    log.add(ev("approval.requested").actor("m1").subtask("T1").data(json!({ "key": "a-1", "command": "npm publish" })));
    for e in &log.events {
        db.insert_event(e).unwrap();
    }
    let mut talk = Log::default();
    talk.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "" })));
    talk.add(
        ev("user.message")
            .actor("user")
            .to("lead")
            .data(json!({ "id": "m1", "text": "看看日志", "delivery": "pending" })),
    );
    talk.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "prompt" })));
    let said = "## 结论\n\n**日志里**有两处报错\n细节在下面";
    talk.add(ev("member.message").actor("lead").data(json!({ "text": said })));
    talk.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input" })));
    let insert = |e: &Event| {
        db.insert_event(&Event { record_id: "c1".into(), ..e.clone() }).unwrap();
    };
    talk.events.iter().for_each(insert);

    let alerts = app.holding.inbox(Lang::Zh, 5_000_000).unwrap().alerts;
    let approval = alerts.iter().find(|a| a.run == "r1").expect("the open entry");
    assert!(approval.body.starts_with("上线支付页 · "), "{approval:?}");
    let reply = alerts.iter().find(|a| a.run == "c1").expect("the chat's reply");
    assert_eq!(reply.key, "c1/reply-4");
    assert_eq!((reply.title.as_str(), reply.body.as_str()), ("小林回复了", "看看日志 · 日志里有两处报错"));
    let en = app.holding.inbox(Lang::En, 5_000_000).unwrap().alerts;
    assert_eq!(en.iter().find(|a| a.run == "c1").unwrap().title, "小林 replied");

    // The person answers: nothing waits on them in the chat any more.
    talk.add(
        ev("user.message").actor("user").to("lead").data(json!({ "id": "m2", "text": "好", "delivery": "pending" })),
    );
    insert(talk.events.last().unwrap());
    assert!(!app.holding.inbox(Lang::Zh, 5_000_000).unwrap().alerts.iter().any(|a| a.run == "c1"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A delivery the person has seen leaves the inbox, and its log is not read for the inbox again; a
/// question it left stays until answered, what they ask for afterwards brings the run back, and the
/// next delivery is another entry.
#[test]
fn a_delivery_seen_leaves_the_inbox_until_something_new() {
    let dir = janus_base::testkit::scratch::dir("inbox-seen");
    let app = crate::app::test_app(&dir);
    let db = &app.k.db;
    let deliver = |log: &mut Log| {
        log.add(
            ev("run.delivered").actor("lead").data(json!({ "summary": "做好了", "merge": { "status": "merged" } })),
        );
    };
    let ask = |log: &mut Log| {
        log.add(
            ev("question.escalated")
                .actor("lead")
                .data(json!({ "key": "q-1", "question": "先上哪个？", "options": ["国内"] })),
        );
    };
    let store = |run: &str, events: &[Event]| {
        for e in events {
            db.insert_event(&Event { record_id: run.into(), ..e.clone() }).unwrap();
        }
    };
    let (mut quiet, mut asking) = (start(), start());
    deliver(&mut quiet);
    ask(&mut asking);
    deliver(&mut asking);
    for (run, log) in [("quiet", &quiet), ("asking", &asking)] {
        db.insert_record(run, RecordKind::Goal, "上线支付页", "/tmp/x", &snapshot(), 1_000_000).unwrap();
        db.set_run_status(run, RecordStatus::Delivered).unwrap();
        store(run, &log.events);
    }
    let keys = || {
        let inbox = app.holding.inbox(Lang::Zh, 0).unwrap();
        let mut keys: Vec<String> = inbox.pending.into_iter().map(|e| e.key).collect();
        keys.sort();
        keys
    };
    let first = keys();
    assert_eq!(first.len(), 3, "{first:?}");
    for run in ["quiet", "asking"] {
        app.holding.mark_inbox(&format!("{run}/delivered-1"), Some(InboxMark::Ignored)).unwrap();
    }
    let left = keys();
    assert_eq!(left.len(), 1, "{left:?}");
    assert!(left[0].starts_with("asking/") && first.contains(&left[0]), "the question stays: {left:?}");
    assert_eq!(db.resting_deliveries().unwrap().keys().collect::<Vec<_>>(), ["quiet"], "only its log is let be");
    app.holding.forget_gone_inbox_marks(None).unwrap();
    assert_eq!(db.inbox_marks().unwrap().len(), 2, "both are still seen after a restart");

    // Answered: nothing is left of it.
    asking.add(ev("question.answered").actor("user").to("lead").data(json!({ "key": "q-1", "answer": "国内" })));
    store("asking", &asking.events[asking.events.len() - 1..]);
    assert!(keys().is_empty());
    assert_eq!(db.resting_deliveries().unwrap().len(), 2);

    // Something was said since: the log is read again. The next delivery is a new entry.
    let from = quiet.events.len();
    quiet.add(
        ev("user.message")
            .actor("user")
            .to("lead")
            .data(json!({ "id": "m1", "text": "再加一行", "delivery": "pending" })),
    );
    store("quiet", &quiet.events[from..]);
    assert!(!db.resting_deliveries().unwrap().contains_key("quiet"));
    let from = quiet.events.len();
    deliver(&mut quiet);
    store("quiet", &quiet.events[from..]);
    assert_eq!(keys(), ["quiet/delivered-2"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Deliveries pile up: past the newest 500 of them, a run that broke off before is still listed.
#[test]
fn deliveries_push_nothing_else_out_of_the_inbox() {
    let dir = janus_base::testkit::scratch::dir("inbox-piled");
    let app = crate::app::test_app(&dir);
    let db = &app.k.db;
    db.insert_record("old", RecordKind::Goal, "很早的任务", "/tmp/x", &snapshot(), 1).unwrap();
    db.set_run_status("old", RecordStatus::Interrupted).unwrap();
    for i in 0..501 {
        let id = format!("n{i}");
        db.insert_record(&id, RecordKind::Goal, "新任务", "/tmp/x", &snapshot(), 1_000 + i).unwrap();
        db.set_run_status(&id, RecordStatus::Delivered).unwrap();
    }
    assert!(app.holding.inbox(Lang::Zh, 0).unwrap().pending.iter().any(|e| e.run == "old"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The marks of runs past the newest 500 of their kind, which the inbox does not list, are kept
/// when gone marks are forgotten: each run with a mark is read in full, whatever the inbox shows.
/// A record whose entries cannot be read leaves only itself out of the inbox.
#[test]
fn marks_outlive_the_inbox_page_and_a_broken_record_leaves_only_itself_out() {
    let dir = janus_base::testkit::scratch::dir("inbox-marks-kept");
    let app = crate::app::test_app(&dir);
    let db = &app.k.db;
    db.insert_record("old", RecordKind::Goal, "很早的任务", "/tmp/x", &snapshot(), 1).unwrap();
    db.set_run_status("old", RecordStatus::Interrupted).unwrap();
    app.holding.mark_inbox("old/interrupted", Some(InboxMark::Ignored)).unwrap();
    for i in 0..501 {
        let id = format!("n{i}");
        db.insert_record(&id, RecordKind::Goal, "新任务", "/tmp/x", &snapshot(), 1_000 + i).unwrap();
        db.set_run_status(&id, RecordStatus::Interrupted).unwrap();
    }
    assert!(!app.holding.inbox(Lang::Zh, 0).unwrap().pending.iter().any(|e| e.run == "old"), "past the page");
    app.holding.forget_gone_inbox_marks(None).unwrap();
    assert_eq!(db.inbox_marks().unwrap().get("old/interrupted"), Some(&InboxMark::Ignored));

    // A run that resumed and stopped again asks again: its old mark was forgotten in between.
    db.set_run_status("old", RecordStatus::Running).unwrap();
    app.holding.forget_gone_inbox_marks(Some("old")).unwrap();
    assert!(db.inbox_marks().unwrap().is_empty());

    // A running run whose events cannot be read: the others are still listed.
    for e in &start().events {
        db.insert_event(&Event { record_id: "old".into(), ..e.clone() }).unwrap();
    }
    db.conn().execute_batch("UPDATE events SET owner = 'nobody' WHERE record_id = 'old'").unwrap();
    assert!(
        app.views.asks_of(&db.record("old").unwrap().unwrap(), false, Lang::Zh).is_err(),
        "its events cannot be read"
    );
    let inbox = app.holding.inbox(Lang::Zh, 0).unwrap();
    assert!(inbox.pending.iter().any(|e| e.run == "n500"), "the other runs are still listed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A goal run whose lead can lead no more asks for another lead, not to go on, however it stopped: paused by the
/// person too, which asks nothing of them otherwise.
#[test]
fn a_run_whose_lead_can_lead_no_more_asks_for_another() {
    let dir = janus_base::testkit::scratch::dir("inbox-cannot-lead");
    let app = crate::app::test_app(&dir);
    let db = &app.k.db;
    let mut snapshot = snapshot();
    snapshot["members"][0] = json!({ "id": "lead", "name": "队长", "lead": true, "kind": "grok" });
    for (id, status) in [("r1", RecordStatus::Interrupted), ("r2", RecordStatus::Failed)] {
        db.insert_record(id, RecordKind::Goal, "修复", "/tmp/x", &snapshot, 1_000_000).unwrap();
        db.set_run_status(id, status).unwrap();
    }
    let mut log = start();
    log.add(ev("run.interrupted").actor("janus").data(json!({ "after": "paused" })));
    for e in &log.events {
        db.insert_event(e).unwrap();
    }
    let inbox = app.holding.inbox(Lang::Zh, 5_000_000).unwrap();
    assert_eq!(inbox.pending.len(), 2);
    for e in &inbox.pending {
        assert!(e.text.contains("Grok 不能再担任负责人") && e.text.contains("Codex 或 Claude Code"), "{}", e.text);
        assert!(!format!("{}{}", e.title, e.sub).contains("继续"), "{} {}", e.title, e.sub);
    }
    // One delivered whose lead was on a conflict: nobody is on it now, and no message in its conversation helps.
    db.insert_record("r3", RecordKind::Goal, "修复", "/tmp/x", &snapshot, 1_000_000).unwrap();
    db.set_run_status("r3", RecordStatus::Delivered).unwrap();
    let mut log = start();
    log.add(
        ev("run.delivered").actor("lead").data(json!({ "merge": { "state": "resolving", "note": "同一处都改了" } })),
    );
    for mut e in log.events {
        e.record_id = "r3".into();
        db.insert_event(&e).unwrap();
    }
    let inbox = app.holding.inbox(Lang::Zh, 5_000_000).unwrap();
    let conflict = inbox.pending.iter().find(|e| e.run == "r3").expect("the conflict waits on the person");
    assert!(conflict.sub.contains("要你自己用 git 合并"), "{}", conflict.sub);
}
