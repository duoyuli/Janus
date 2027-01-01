//! The inbox's entries of one record: what each run waits on the person for, from the same facts
//! its page shows.

use crate::inbox::{Candidate, inbox_entries, reads_events};
use crate::testkit::*;
use crate::{Words, fold};
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_kernel::records::RecordRow;
use janus_model::inbox::{Alert, InboxEntry};
use janus_model::pending::QuickAction;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::testkit::{Log, ev};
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
        // A Solo's title is its `goal`; a goal run has none of the person's.
        title: if kind == RecordKind::Goal { String::new() } else { "上线支付页".into() },
    }
}

fn snapshot() -> Value {
    json!({ "members": [{ "id": "m1", "name": "实现者" }], "project": { "id": "w1", "name": "商城" } })
}

/// A run's entries, its events read as a live run's.
pub(super) fn entries(log: &Log, status: RecordStatus) -> Vec<InboxEntry> {
    entries_in(log, status, Lang::Zh)
}

fn entries_in(log: &Log, status: RecordStatus, lang: Lang) -> Vec<InboxEntry> {
    let r = row("r1", RecordKind::Goal, status);
    let c = Candidate { row: &r, project_name: "商城".into(), stopped: None, left: None };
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
    let c = Candidate { row: &r, project_name: "W".into(), stopped: None, left: None };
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
    assert!(!approval.can_wait && approval.text == "npm publish" && approval.project_name == "商城");
    assert!(decision.can_wait && decision.ts == 1_004_000);
    // The colour is the server's: what holds an agent up is red, what can wait amber.
    assert_eq!((approval.tone, decision.tone), (Tone::Red, Tone::Amber));
    assert!(e.iter().all(|x| x.key.starts_with("r1/") && x.goal == "上线支付页" && x.project == "w1"));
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
    assert!(row_entries("r5", RecordKind::Goal, RecordStatus::Cancelled).is_empty());
}

/// A Loop's session closes between wakes, and a chat's between messages: that is how they rest.
#[test]
fn resting_loops_and_chats_ask_nothing() {
    assert!(row_entries("l1", RecordKind::Solo(SoloKind::Loop), RecordStatus::Interrupted).is_empty());
    assert!(row_entries("c1", RecordKind::Solo(SoloKind::Chat), RecordStatus::Interrupted).is_empty());
    assert_eq!(row_entries("r6", RecordKind::Goal, RecordStatus::Interrupted).len(), 1);
}

/// A delivery is the lead's turn ending: the run is in the inbox once, not also for a reply,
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
    assert!(e[0].text == "做完了" && e[0].title == "已交付" && e[0].sub == "没有没解决的问题");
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
    assert_eq!(second[0].title, "第 2 次交付");
    assert_eq!(entries_in(&working, RecordStatus::Delivered, Lang::En)[0].title, "Delivery 2");
    let mut held = first.clone();
    ask(&mut held, "再查");
    held.add(ev("session.interrupted").actor("user").to("lead"));
    held.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input" })));
    assert_eq!(kinds(&entries(&held, RecordStatus::Delivered)), ["held"]);
    let mut conflict = start();
    delivered(&mut conflict, json!({ "merge": { "state": "conflict", "note": "仍然冲突" } }));
    let e = entries(&conflict, RecordStatus::Delivered);
    assert!(kinds(&e) == ["merge_blocked"] && e[0].text == "仍然冲突");
    // What a delivery left unfinished is counted; the lighter reminders only make the number.
    let mut unfinished = start();
    delivered(
        &mut unfinished,
        json!({ "headline": "做了一部分", "notDone": [
            { "subtask": "T1", "title": "改", "status": "failed" },
        ] }),
    );
    let e = entries(&unfinished, RecordStatus::Delivered);
    assert!(e[0].title == "已交付" && e[0].sub == "1 个子任务失败", "{:?}", e[0].sub);
    assert_eq!(e[0].tone, Tone::Amber, "amber as the run card is, not green");
    assert_eq!(entries(&first, RecordStatus::Delivered)[0].tone, Tone::Green);
    // Held off the branch for what was left unfinished: asking for it is what brings it.
    let mut held_back = start();
    delivered(
        &mut held_back,
        json!({ "headline": "做了一部分", "merge": { "state": "held", "note": "没有放进" }, "notDone": [
            { "subtask": "T1", "title": "改", "status": "failed" },
        ] }),
    );
    let e = entries(&held_back, RecordStatus::Delivered);
    assert_eq!(e[0].sub, "1 个子任务失败，还没放进你的分支：看过后在对话里说一声就合并");
    assert_eq!(e[0].tone, Tone::Amber);
    let mut asked = start();
    delivered(&mut asked, json!({ "headline": "回答了", "merge": { "state": "held", "note": "没有放进" } }));
    assert_eq!(
        entries(&asked, RecordStatus::Delivered)[0].sub,
        "有没完成的，还没放进你的分支：看过后在对话里说一声就合并"
    );
    assert_eq!(entries(&asked, RecordStatus::Delivered)[0].tone, Tone::Amber);
    let mut light = start();
    delivered(&mut light, json!({ "headline": "做完了", "decisions": ["要不要删掉旧接口"] }));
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

/// A consolidation of the project memory asks only to be looked at; while it works its row asks
/// nothing.
#[test]
fn a_consolidation_asks_to_be_looked_at() {
    let done = row_entries("d1", RecordKind::Solo(SoloKind::Consolidation), RecordStatus::Delivered);
    assert!(done.len() == 1 && done[0].kind.as_str() == "consolidated" && done[0].can_wait);
    assert_eq!(done[0].title, "项目记忆整理好了");
    let broke = row_entries("d2", RecordKind::Solo(SoloKind::Consolidation), RecordStatus::Failed);
    assert!(broke.len() == 1 && broke[0].kind.as_str() == "consolidation_failed" && broke[0].can_wait);
    assert!(row_entries("d3", RecordKind::Solo(SoloKind::Consolidation), RecordStatus::Running).is_empty());
}

/// A run that failed or was interrupted says why, as its last `run.failed` or `run.interrupted`
/// said it; the reader's language is the service's to word (`said`).
#[test]
fn a_stopped_run_says_why() {
    let r = row("r7", RecordKind::Goal, RecordStatus::Failed);
    let failed = ev("run.failed").text("任务失败：Agent 进程退出").data(json!({ "error": "Agent 进程退出" })).0;
    let why = janus_model::record::said::said(&failed, Lang::Zh);
    assert!(why.contains("Agent 进程退出"));
    let c = Candidate { row: &r, project_name: "W".into(), stopped: Some(failed), left: None };
    let e = inbox_entries(&c, None, &Words::of(Lang::Zh, &snapshot(), jiff::tz::TimeZone::system()));
    assert_eq!((e[0].kind.as_str(), e[0].text.as_str()), ("failed", why.as_str()));
    assert_eq!(Alert::of(&e[0]).body, format!("上线支付页 · {why}"), "the notification says why too");
    let interrupted = ev("run.interrupted").text("编排器重启……").data(json!({ "after": "paused" })).0;
    assert_eq!(
        janus_model::record::said::said(&interrupted, Lang::En),
        "Janus restarted and closed the agent sessions at work. You paused it before the restart; it waits for you to resume it"
    );
}

/// A run a restart interrupted while the person had it paused asks nothing: the pause is theirs.
/// Interrupted for any other reason, it does.
#[test]
fn a_run_interrupted_while_the_person_paused_it_asks_nothing() {
    let r = row("r8", RecordKind::Goal, RecordStatus::Interrupted);
    let after = |after: &str| {
        let e = ev("run.interrupted").text("编排器重启……").data(json!({ "after": after })).0;
        let c = Candidate { row: &r, project_name: "W".into(), stopped: Some(e), left: None };
        let entries = inbox_entries(&c, None, &Words::of(Lang::Zh, &snapshot(), jiff::tz::TimeZone::system()));
        entries.iter().map(|e| e.kind.as_str().to_string()).collect::<Vec<_>>()
    };
    assert!(after("paused").is_empty());
    for why in ["janus_paused", "no_progress", "person"] {
        assert_eq!(after(why), ["interrupted"], "{why}");
    }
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

/// A question the chat that dispatched the run has first asks nothing of the person: no entry and no
/// count, and its card says whose it is and can still be answered. Once it comes back to them it is one
/// entry that says why, under the key it always had.
#[test]
fn a_question_someone_else_has_first_waits_for_nobody_here() {
    let mut log = start();
    log.add(ev("question.escalated").actor("lead").data(json!({
        "key": "q-lead-1", "question": "先上哪个地区？", "options": ["国内", "海外"], "reason": "要定范围",
        "firstAsked": { "chat": "c1", "name": "小林" },
    })));
    assert!(entries(&log, RecordStatus::Running).is_empty());
    let v = log.view();
    let held = v.board.pending.iter().find(|o| o.decision == "q-lead-1").expect("the page still says it");
    assert!(!held.you && held.sub.contains("先交给小林"), "{}", held.sub);
    assert!(!v.capsule.text.contains("待处理"), "{}", v.capsule.text);
    let c = &v.cards[0];
    assert!(c.answerable && c.reply.is_some() && c.pill.text == "先问了小林" && c.pill.tone == Tone::Gray);

    // A restart keeps it: the lead's question outlives the session that asked.
    log.add(ev("run.interrupted").data(json!({ "after": "goes_on" })));
    log.add(ev("run.recovered").data(json!({ "status": "running", "subtasks": [] })));
    assert!(entries(&log, RecordStatus::Running).is_empty() && log.view().cards.len() == 1);

    log.add(
        ev("question.returned").to("user").data(json!({ "key": "q-lead-1", "why": "out_of_quota", "name": "小林" })),
    );
    let e = entries(&log, RecordStatus::Running);
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].key, "r1/o2question");
    assert!(e[0].sub.contains("小林的 Agent 额度用完了") && e[0].actions.len() == 2, "{}", e[0].sub);
    let c = &log.view().cards[0];
    assert!(c.reason.contains("要定范围") && c.reason.contains("额度用完了"), "{}", c.reason);
    let en = entries_in(&log, RecordStatus::Running, Lang::En);
    assert!(en[0].sub.contains("out of quota"), "{}", en[0].sub);

    // Answered in either place, it is gone from both.
    log.add(ev("question.answered").actor("janus").data(json!({ "key": "q-lead-1", "answer": "国内", "by": "chat" })));
    assert!(entries(&log, RecordStatus::Running).is_empty() && log.view().cards.is_empty());
}

/// A collaborator's approval the lead has first is the lead's to handle until it comes back; who decided
/// it is said where it was asked.
#[test]
fn an_approval_the_lead_has_first_waits_for_nobody_here() {
    let mut log = start();
    log.add(ev("approval.requested").subtask("T1").actor("m1").data(json!({
        "key": "a1", "title": "rm -rf build", "command": "rm -rf build",
        "options": [{ "optionId": "y", "name": "Allow", "kind": "allow_once" }, { "optionId": "n", "name": "No", "kind": "reject_once" }],
        "firstAsked": { "name": "小林" },
    })));
    assert!(entries(&log, RecordStatus::Running).is_empty());
    let c = &log.view().cards[0];
    assert!(c.pill.text == "先问了负责人" && c.actions.len() == 2, "the person may still decide it");
    log.add(ev("question.returned").subtask("T1").to("user").data(json!({
        "key": "a1", "why": "took_long", "name": "小林", "lead": true, "approval": true,
    })));
    let e = entries(&log, RecordStatus::Running);
    assert_eq!(kinds(&e), ["approval"]);
    assert!(e[0].sub.contains("负责人一直没有审批") && e[0].actions.len() == 2, "{}", e[0].sub);
    let en = entries_in(&log, RecordStatus::Running, Lang::En);
    assert!(en[0].sub.contains("The lead has not decided for a while"), "{}", en[0].sub);
    log.add(
        ev("approval.granted").subtask("T1").actor("lead").data(json!({ "key": "a1", "option": "y", "by": "lead" })),
    );
    assert!(entries(&log, RecordStatus::Running).is_empty() && log.view().cards.is_empty());
}

/// Two options that allow for good are told apart by the agent's words, on the card and in the inbox, and
/// so is the one picked once it is.
#[test]
fn two_options_of_one_kind_are_told_apart() {
    let mut log = start();
    log.add(ev("approval.requested").actor("m1").subtask("T1").data(json!({
        "key": "a1", "title": "Edit", "options": [
            { "optionId": "y", "name": "Yes", "kind": "allow_once" },
            { "optionId": "auto", "name": "use auto mode", "kind": "allow_always" },
            { "optionId": "edits", "name": "auto-accept edits", "kind": "allow_always" },
        ],
    })));
    let named = ["允许一次", "始终允许（use auto mode）", "始终允许（auto-accept edits）"];
    let labels = |actions: &[QuickAction]| actions.iter().map(|a| a.label.clone()).collect::<Vec<_>>();
    let c = log.view().cards.into_iter().next().unwrap();
    assert_eq!(labels(&c.actions), named);
    assert_eq!(labels(&entries(&log, RecordStatus::Running)[0].actions), named);
    let explained: Vec<&str> = c.always.lines().collect();
    assert!(explained.len() == 2 && explained[0].contains(named[1]) && explained[1].contains(named[2]), "{}", c.always);
}
