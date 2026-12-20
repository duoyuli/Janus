//! The inbox: what each run waits on the person for, and what the person did with its entries.

use super::*;
use crate::inbox::marks::InboxMark;
use janus_base::pill::Tone;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::log::Event;
use janus_model::testkit::{Log, ev};
use janus_view::fold;
use janus_view::testkit::*;
use serde_json::{Value, json};

fn row(id: &str, kind: RecordKind, status: RecordStatus) -> RecordRow {
    RecordRow {
        id: id.into(),
        goal: "上线支付页".into(),
        workdir: "/tmp/x".into(),
        snapshot: snapshot(),
        status,
        created_at: 1_000_000,
        kind,
        origin: janus_kernel::records::RecordOrigin::User,
        queue_position: None,
    }
}

fn snapshot() -> Value {
    json!({ "members": [{ "id": "m1", "name": "实现者" }], "team": { "id": "w1", "name": "商城" } })
}

/// A run's entries, its events read as a live run's.
fn entries(log: &Log, status: RecordStatus) -> Vec<InboxEntry> {
    entries_in(log, status, Lang::Zh)
}

fn entries_in(log: &Log, status: RecordStatus, lang: Lang) -> Vec<InboxEntry> {
    let r = row("r1", RecordKind::Goal, status);
    let c = Candidate { row: &r, team_name: "商城".into(), why: String::new() };
    // What the service reads for the inbox: the person's items only, not the whole view.
    let words = Words::of(lang, &snapshot(), jiff::tz::TimeZone::system());
    let asks = fold(&log.events).asks(true, &words);
    // The run page's 「需要你处理」 says the same.
    let view = log.view_in(lang, true, &snapshot());
    let page: Vec<_> = view.board.pending.iter().filter(|o| o.you).map(|o| serde_json::to_value(o).unwrap()).collect();
    let mut read: Vec<_> = asks.pending.iter().map(|o| serde_json::to_value(o).unwrap()).collect();
    read.sort_by_key(|o| std::cmp::Reverse(o["seq"].as_i64()));
    assert_eq!(read, page, "the inbox reads what the run page shows");
    assert_eq!(serde_json::to_value(&asks.review).unwrap(), serde_json::to_value(&view.review).unwrap());
    inbox_entries(&c, Some(&asks), &words)
}

/// What a run's record alone asks.
fn row_entries(id: &str, kind: RecordKind, status: RecordStatus) -> Vec<InboxEntry> {
    let r = row(id, kind, status);
    let c = Candidate { row: &r, team_name: "W".into(), why: String::new() };
    inbox_entries(&c, None, &Words::of(Lang::Zh, &snapshot(), jiff::tz::TimeZone::system()))
}

fn kinds(e: &[InboxEntry]) -> Vec<&str> {
    e.iter().map(|x| x.kind.as_str()).collect()
}

fn start() -> Log {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "mode": "goal", "goal": "上线支付页" })));
    log
}

/// The inbox shows exactly the run page's 「需要你处理」, and only what nothing waits on can be put off.
#[test]
fn the_inbox_takes_the_persons_items_from_a_live_run() {
    let mut log = start();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T1", "title": "实现", "member": "m1", "deps": [], "accept": ["能付款"] },
    ]})));
    log.add(ev("attempt.started").subtask("T1"));
    log.add(ev("approval.requested").actor("m1").subtask("T1").data(json!({ "key": "a-1", "command": "npm publish" })));
    log.add(
        ev("question.escalated")
            .actor("lead")
            .data(json!({ "key": "q-lead-1", "question": "先上哪个地区？", "options": ["国内", "海外"] })),
    );
    // A collaborator's note is the lead's to read, not the person's.
    log.add(ev("board.posted").actor("m1").subtask("T1").data(json!({ "kind": "note", "text": "缺少测试账号" })));
    let e = entries(&log, RecordStatus::Running);
    assert_eq!(e.len(), 2);
    let approval = e.iter().find(|x| x.kind.as_str() == "approval").unwrap();
    let decision = e.iter().find(|x| x.kind.as_str() == "question").unwrap();
    assert!(!approval.can_wait && approval.text == "npm publish" && approval.team_name == "商城");
    assert!(decision.can_wait && decision.ts == 1_004_000);
    // The colour is the server's: what holds an agent up is red, what can wait amber.
    assert_eq!((approval.tone, decision.tone), (Tone::Red, Tone::Amber));
    assert!(e.iter().all(|x| x.key.starts_with("r1/") && x.goal == "上线支付页" && x.team == "w1"));
}

#[test]
fn a_finished_run_asks_for_a_final_word() {
    // A delivered run is read like a live one: its delivery speaks for it.
    assert!(row_entries("r2", RecordKind::Goal, RecordStatus::Delivered).is_empty());
    let stopped = row_entries("r3", RecordKind::Goal, RecordStatus::Interrupted);
    assert!(stopped.len() == 1 && stopped[0].can_wait && stopped[0].key == "r3/interrupted");
    assert_eq!(stopped[0].title, "已中断，可以从中断处继续");
    assert_eq!(row_entries("r3", RecordKind::Goal, RecordStatus::Failed)[0].kind.as_str(), "failed");
    assert_eq!(stopped[0].tone, Tone::Gray);
    assert_eq!(row_entries("r3", RecordKind::Goal, RecordStatus::Failed)[0].tone, Tone::Red);
    assert!(row_entries("r4", RecordKind::Goal, RecordStatus::Accepted).is_empty());
    assert!(row_entries("r5", RecordKind::Goal, RecordStatus::Cancelled).is_empty());
}

/// A Loop's session closes between wakes, and a chat's between messages: that is how they rest.
#[test]
fn resting_loops_and_chats_ask_nothing() {
    assert!(row_entries("l1", RecordKind::Solo(SoloKind::Loop), RecordStatus::Interrupted).is_empty());
    assert!(row_entries("c1", RecordKind::Solo(SoloKind::Chat), RecordStatus::Interrupted).is_empty());
    assert_eq!(row_entries("r6", RecordKind::Goal, RecordStatus::Interrupted).len(), 1);
}

/// A delivery is the lead's turn ending: the run asks for acceptance once, not also for a reply,
/// whichever of the two events comes first. Before the delivery, a turn that ends still asks.
#[test]
fn a_delivered_run_asks_once_not_also_for_a_reply() {
    let idle = json!({ "status": "waiting_for_input" });
    let mut asking = start();
    asking.add(ev("member.status").actor("lead").data(idle.clone()));
    assert_eq!(kinds(&entries(&asking, RecordStatus::Running)), ["session"]);
    for idle_first in [true, false] {
        let mut log = start();
        if idle_first {
            log.add(ev("member.status").actor("lead").data(idle.clone()));
        }
        log.add(ev("run.delivered").actor("lead").data(json!({ "summary": "好了" })));
        if !idle_first {
            log.add(ev("member.status").actor("lead").data(idle.clone()));
        }
        assert_eq!(kinds(&entries(&log, RecordStatus::Delivered)), ["delivered"]);
    }
}

/// The inbox asks for a delivery only where the person has to act, one entry per delivery.
#[test]
fn the_inbox_asks_for_a_delivery_by_its_stage() {
    let done = json!({ "headline": "做完了", "summary": "改了 a.rs" });
    let mut first = start();
    delivered(&mut first, done.clone());
    let e = entries(&first, RecordStatus::Delivered);
    assert_eq!(e.iter().map(|x| x.key.as_str()).collect::<Vec<_>>(), ["r1/delivered-1"]);
    assert!(e[0].text == "做完了" && e[0].title == "已交付，等你验收" && e[0].sub == "没有需要你看的，核对后验收");
    let mut working = first.clone();
    ask(&mut working, "再改");
    assert!(entries(&working, RecordStatus::Delivered).is_empty(), "the lead works on it");
    delivered(&mut working, done.clone());
    let second = entries(&working, RecordStatus::Delivered);
    assert_eq!(
        second.iter().map(|x| x.key.as_str()).collect::<Vec<_>>(),
        ["r1/delivered-2"],
        "a new delivery is a new entry"
    );
    assert_eq!(second[0].title, "第 2 次交付，等你验收");
    assert_eq!(
        entries_in(&working, RecordStatus::Delivered, Lang::En)[0].title,
        "Delivery 2, waiting for your acceptance"
    );
    let mut held = first.clone();
    ask(&mut held, "再查");
    held.add(ev("session.interrupted").actor("user").to("lead"));
    held.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input" })));
    assert_eq!(kinds(&entries(&held, RecordStatus::Delivered)), ["held"]);
    let mut conflict = start();
    delivered(&mut conflict, json!({ "merge": { "state": "conflict", "note": "仍然冲突" } }));
    let e = entries(&conflict, RecordStatus::Delivered);
    assert!(kinds(&e) == ["merge_blocked"] && e[0].text == "仍然冲突");
    let mut accepted = first.clone();
    accepted.add(ev("run.accepted").actor("user"));
    assert!(entries(&accepted, RecordStatus::Accepted).is_empty());
    // What a delivery left unfinished is counted; the lighter reminders only make the number.
    let mut unfinished = start();
    delivered(
        &mut unfinished,
        json!({ "headline": "做了一部分", "leadEdits": ["a.rs"], "acceptance": [
            { "subtask": "T1", "title": "改", "status": "failed", "criteria": 1, "passed": 0 },
        ] }),
    );
    let e = entries(&unfinished, RecordStatus::Delivered);
    assert!(e[0].title == "已交付，等你验收" && e[0].sub == "1 个子任务失败", "{:?}", e[0].sub);
    assert_eq!(e[0].tone, Tone::Amber, "amber as the run card is, not green");
    assert_eq!(entries(&first, RecordStatus::Delivered)[0].tone, Tone::Green);
    // Held off the branch for what was left unfinished: accepting is what brings it.
    let mut held_back = start();
    delivered(
        &mut held_back,
        json!({ "headline": "做了一部分", "merge": { "state": "held", "note": "没有放进" }, "acceptance": [
            { "subtask": "T1", "title": "改", "status": "failed", "criteria": 1, "passed": 0 },
        ] }),
    );
    let e = entries(&held_back, RecordStatus::Delivered);
    assert_eq!(e[0].sub, "1 个子任务失败，还没放进你的分支：看过后验收就放进去");
    assert_eq!(e[0].tone, Tone::Amber);
    let mut asked = start();
    delivered(&mut asked, json!({ "headline": "回答了", "merge": { "state": "held", "note": "没有放进" } }));
    assert_eq!(entries(&asked, RecordStatus::Delivered)[0].sub, "有没完成的，还没放进你的分支：看过后验收就放进去");
    assert_eq!(entries(&asked, RecordStatus::Delivered)[0].tone, Tone::Amber);
    let mut light = start();
    delivered(&mut light, json!({ "headline": "做完了", "leadEdits": ["a.rs"] }));
    assert_eq!(entries(&light, RecordStatus::Delivered)[0].sub, "需要你看的 1 件");
    assert_eq!(entries(&light, RecordStatus::Delivered)[0].tone, Tone::Green, "light reminders colour nothing");
}

/// A plain choice is answered in the inbox: an approval's options in the app's words, and a
/// decision's options with the lead's pick standing out; each click is the run page's own action.
#[test]
fn plain_choices_can_be_answered_from_the_inbox() {
    let mut log = start();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T1", "title": "清理旧构建", "member": "m1", "deps": [], "accept": ["干净"] },
    ]})));
    log.add(ev("attempt.started").subtask("T1"));
    log.add(ev("approval.requested").actor("m1").subtask("T1").data(
        json!({ "key": "a-1", "command": "rm -rf build", "options": [
            { "optionId": "o1", "name": "Allow once", "kind": "allow_once" },
            { "optionId": "o2", "name": "Always allow", "kind": "allow_always" },
            { "optionId": "o3", "name": "Reject", "kind": "reject_once" },
        ]}),
    ));
    log.add(ev("question.escalated").actor("lead").data(json!({
        "key": "q-lead-1", "question": "先上哪个地区？", "options": ["国内", "海外"], "recommend": "海外",
    })));
    log.add(
        ev("input.requested")
            .actor("m1")
            .subtask("T1")
            .data(json!({ "key": "i-1", "message": "账号", "schema": { "type": "object" } })),
    );
    let e = entries(&log, RecordStatus::Running);
    let approval = e.iter().find(|x| x.kind.as_str() == "approval").unwrap();
    assert_eq!(approval.title, "「实现者」等你拍板", "named like the request card");
    assert_eq!(approval.sub, "T1 · 清理旧构建");
    let labels: Vec<&str> = approval.actions.iter().map(|a| a.label.as_str()).collect();
    assert_eq!(labels, ["允许一次", "始终允许", "拒绝"]);
    let a = &approval.actions;
    assert!(a[0].prominent && a[0].body["option"] == "o1" && a[0].body["allow"] == true);
    assert!(
        a[0].body["type"] == "approve"
            && a[0].body["key"] == "a-1"
            && a[0].body["subtask"] == "T1"
            && a[0].body["member"] == "m1"
    );
    assert!(a[2].body["allow"] == false && a[2].body["label"] == "Reject", "the agent's own words go back");
    assert!(a[1].help.contains("不再询问") && a[1].help.contains("Always allow"), "{}", a[1].help);
    let decision = e.iter().find(|x| x.kind.as_str() == "question").unwrap();
    assert_eq!(decision.title, "负责人等你拍板：先上哪个地区？");
    assert_eq!(decision.actions.iter().map(|a| a.label.as_str()).collect::<Vec<_>>(), ["国内", "海外"]);
    assert!(
        decision.actions[1].prominent
            && decision.actions[1].help == "负责人建议"
            && decision.actions[0].help.is_empty()
    );
    assert!(
        decision.actions[0].body["type"] == "answer"
            && decision.actions[0].body["key"] == "q-lead-1"
            && decision.actions[0].body["subtask"] == ""
    );
    let form = e.iter().find(|x| x.key.ends_with("input")).unwrap();
    assert!(form.actions.is_empty(), "a form opens the run");
    assert_eq!(form.title, "「实现者」需要你填一张表");
    let en = entries_in(&log, RecordStatus::Running, Lang::En);
    let approval = en.iter().find(|x| x.kind.as_str() == "approval").unwrap();
    assert_eq!(approval.title, "实现者 needs your call");
    assert_eq!(
        approval.actions.iter().map(|a| a.label.as_str()).collect::<Vec<_>>(),
        ["Allow Once", "Always Allow", "Deny"]
    );
    assert_eq!(en.iter().find(|x| x.kind.as_str() == "question").unwrap().actions[1].help, "Lead’s recommendation");
}

#[test]
fn permission_options_without_options_allow_or_reject_once() {
    let w = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system());
    let opts = w.permission_options(&Value::Null);
    assert_eq!(opts.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["允许一次", "拒绝"]);
    assert!(opts.iter().all(|o| o.id.is_empty()));
    let other = w.permission_options(&json!([{ "optionId": "x", "name": "Proceed", "kind": "other" }]));
    assert_eq!(other[0].label, "Proceed", "an unknown kind keeps the agent's words");
}

/// A consolidation of the team memory asks only to be looked at; while it works its row asks
/// nothing.
#[test]
fn a_consolidation_asks_to_be_looked_at() {
    let done = row_entries("d1", RecordKind::Solo(SoloKind::Consolidation), RecordStatus::Delivered);
    assert!(done.len() == 1 && done[0].kind.as_str() == "consolidated" && done[0].can_wait);
    assert_eq!(done[0].title, "团队记忆整理好了");
    let broke = row_entries("d2", RecordKind::Solo(SoloKind::Consolidation), RecordStatus::Failed);
    assert!(broke.len() == 1 && broke[0].kind.as_str() == "consolidation_failed" && broke[0].can_wait);
    assert!(row_entries("d3", RecordKind::Solo(SoloKind::Consolidation), RecordStatus::Running).is_empty());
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
    // The team's page folds them into one row per goal, in the same order.
    let rows = &inbox.by_team["w1"];
    assert_eq!(rows.iter().map(|w| (w.run.as_str(), w.entries.len())).collect::<Vec<_>>(), [("r2", 1), ("r1", 2)]);
    assert_eq!((rows[0].title.as_str(), rows[0].label.as_str()), ("修复", "已中断"));
    assert_eq!(rows[1].label, "2 件事");
    // The sidebar's number and each run's row are counted here too, for every client alike.
    assert_eq!(inbox.team_counts["w1"], 3, "the team counts every entry of its rows");
    let r1 = &inbox.by_run["r1"];
    assert_eq!((r1.count, r1.label.text.as_str(), r1.label.tone), (2, "2 件待处理", Tone::Amber));
    assert_eq!(inbox.by_run["r2"].count, 1);

    app.holding.mark_inbox(&question, Some(InboxMark::Snoozed { until: now + 60_000 })).unwrap();
    // An approval holds an agent up: putting it off does not move it.
    app.holding.mark_inbox(&approval, Some(InboxMark::Snoozed { until: now + 60_000 })).unwrap();
    app.holding.mark_inbox("r2/interrupted", Some(InboxMark::Ignored)).unwrap();
    let err = app.holding.mark_inbox("r9/interrupted", Some(InboxMark::Ignored)).unwrap_err();
    assert!(err.is::<crate::inbox::NotInInbox>(), "only an entry in the inbox is marked: {err}");
    let inbox = app.holding.inbox(Lang::Zh, now).unwrap();
    assert_eq!(keys(&inbox.pending), std::slice::from_ref(&approval));
    // What is put off or ignored is not counted.
    assert_eq!(inbox.by_run.keys().collect::<Vec<_>>(), ["r1"]);
    assert_eq!((inbox.by_run["r1"].count, inbox.team_counts["w1"]), (1, 1));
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
    talk.add(ev("member.message").actor("lead").data(json!({ "text": "**日志里**有两处报错\n细节在下面" })));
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
    assert_eq!((reply.title.as_str(), reply.body.as_str()), ("小林 回复了", "看看日志 · 日志里有两处报错"));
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
    assert!(app.holding.run_asks(&db.record("old").unwrap().unwrap(), Lang::Zh).is_err(), "its events cannot be read");
    let inbox = app.holding.inbox(Lang::Zh, 0).unwrap();
    assert!(inbox.pending.iter().any(|e| e.run == "n500"), "the other runs are still listed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A run that failed or was interrupted says why, as its last `run.failed` or `run.interrupted`
/// said it; the reader's language is the service's to word (`said`).
#[test]
fn a_stopped_run_says_why() {
    let r = row("r7", RecordKind::Goal, RecordStatus::Failed);
    let c = Candidate { row: &r, team_name: "W".into(), why: "任务失败：Agent 进程退出".into() };
    let e = inbox_entries(&c, None, &Words::of(Lang::Zh, &snapshot(), jiff::tz::TimeZone::system()));
    assert_eq!((e[0].kind.as_str(), e[0].text.as_str()), ("failed", "任务失败：Agent 进程退出"));
    assert_eq!(Alert::of(&e[0]).body, "上线支付页 · 任务失败：Agent 进程退出", "the notification says why too");
    let interrupted = ev("run.interrupted").text("编排器重启……").data(json!({ "after": "paused" })).0;
    assert_eq!(
        janus_model::record::said::said(&interrupted, Lang::En),
        "Janus restarted and closed the agent sessions at work. You paused it before the restart; it waits for you to resume it"
    );
}

/// A queued run is read for what it asks: nothing until it has waited long, then the wait, which
/// can be put off.
#[test]
fn a_queued_run_asks_once_it_has_waited_long() {
    let mut log = Log::default();
    log.add(ev("run.queued").actor("user").data(json!({ "goal": "上线支付页" })));
    assert!(reads_events(&row("r1", RecordKind::Goal, RecordStatus::Queued)), "its events are read");
    assert!(entries(&log, RecordStatus::Queued).is_empty());
    log.add(
        ev("run.queue_waited")
            .to("user")
            .data(json!({ "waitedMs": 1_800_000, "ahead": 0, "running": 8, "maxRunning": 8 })),
    );
    let e = entries(&log, RecordStatus::Queued);
    assert_eq!(kinds(&e), ["queue_wait"]);
    assert!(e[0].can_wait && e[0].tone == Tone::Amber && e[0].title == "排队 30 分钟还没开始");
}
