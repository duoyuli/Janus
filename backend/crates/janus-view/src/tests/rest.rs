//! The lead's turn over: when it waits for its collaborators or Janus goes on by itself, nothing
//! asks the person; when only they can go on, one item says where the run stands and what they can do.

use super::*;
use crate::inbox::{Candidate, inbox_entries};
use crate::lines::Line;
use janus_kernel::records::RecordRow;
use janus_model::inbox::InboxEntry;
use janus_model::pending::PendingKind;
use janus_model::record::status::RecordStatus;

/// The team of these runs: a lead and two collaborators.
fn team() -> serde_json::Value {
    json!({ "members": [
        { "id": "lead", "name": "一鸣", "lead": true },
        { "id": "m1", "name": "研究员" },
        { "id": "m2", "name": "实现者" },
    ], "project": { "id": "w1", "name": "BigA" } })
}

fn words(lang: Lang) -> Words {
    Words::of(lang, &team(), jiff::tz::TimeZone::system())
}

/// The run's entries in the inbox: the project page, the sidebar, the notifications and the steward
/// all count these.
fn inbox_in(log: &Log, lang: Lang) -> Vec<InboxEntry> {
    let row = RecordRow {
        id: "r1".into(),
        goal: "研究一下紫金矿业股票".into(),
        workdir: "/tmp/x".into(),
        snapshot: team(),
        status: RecordStatus::Running,
        created_at: 1,
        kind: RecordKind::Goal,
        origin: janus_kernel::records::RecordOrigin::User,
        queue_position: None,
        title: String::new(),
    };
    let c = Candidate { row: &row, project_name: "BigA".into(), stopped: None, left: None };
    inbox_entries(&c, Some(&fold(&log.events).asks(true, &words(lang))), &words(lang))
}

fn inbox(log: &Log) -> Vec<InboxEntry> {
    inbox_in(log, Lang::Zh)
}

fn asks(log: &Log) -> Vec<(PendingKind, Option<String>)> {
    log.state().inbox.iter().map(|r| (kind_of(r.kind), r.subtask.clone())).collect()
}

fn kind_of(k: RequestKind) -> PendingKind {
    match k {
        RequestKind::Question => PendingKind::Question,
        RequestKind::Approval => PendingKind::Approval,
        RequestKind::Input => PendingKind::Input,
        RequestKind::Session => PendingKind::Session,
    }
}

fn view(log: &Log) -> RecordView {
    log.view_in(Lang::Zh, true, &team())
}

/// What the members panel says of the lead: what it is doing and the line below.
fn lead(log: &Log) -> (String, String) {
    let v = view(log);
    let m = v.members.iter().find(|m| m.lead).expect("the lead");
    (m.pill.text.clone(), m.line.clone())
}

/// The lead's status rows in its conversation.
fn said(log: &Log, lang: Lang) -> Vec<String> {
    let v = log.view_in(lang, true, &team());
    log.events
        .iter()
        .filter(|e| e.kind == "member.status" && e.actor == "lead")
        .filter_map(|e| match v.lines.get(&e.seq) {
            Some(Line::Note { text, .. }) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn started() -> Log {
    let mut log = Log::default();
    log.add(
        ev("run.created")
            .actor("user")
            .data(json!({ "mode": "goal", "goal": "研究一下紫金矿业股票", "workdir": "/tmp/x" })),
    );
    log.add(
        ev("member.status")
            .actor("lead")
            .data(json!({ "status": "thinking", "note": "goal_started", "session": "s0" })),
    );
    log
}

/// The lead hands out `subtasks`: each its id and who does it.
fn hands_out(log: &mut Log, subtasks: &[(&str, &str)]) {
    let subtasks: Vec<_> = subtasks
        .iter()
        .map(|(id, m)| json!({ "id": id, "title": format!("做 {id}"), "member": m, "deps": [], "accept": [] }))
        .collect();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": subtasks })));
}

fn starts(log: &mut Log, id: &str, member: &str) {
    log.add(ev("subtask.ready").subtask(id));
    log.add(ev("attempt.started").to(member).subtask(id).attempt(1).data(json!({ "session": format!("s-{id}") })));
}

fn done(log: &mut Log, id: &str) {
    log.add(ev("subtask.succeeded").subtask(id).attempt(1).data(json!({ "summary": "做完了" })));
}

/// The lead's turn ends with Janus's `note`.
fn over(log: &mut Log, note: &str) {
    let text = match note {
        "goal_done" => "目标已完成，可以继续对话或设置新的目标",
        "turn_over_taken_over" => "这一轮已结束，等待你的消息（人工接管中）",
        _ => "这一轮已结束，等待你的消息",
    };
    log.add(ev("member.status").actor("lead").text(text).data(json!({ "status": "waiting_for_input", "note": note })));
}

/// Janus puts what the board says into the lead's session as a new turn.
fn woken(log: &mut Log) {
    let id = format!("push{}", log.events.len());
    log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": "prompt" })));
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "board", "prompt": "子任务完成" })));
}

/// The order a person's run went in: the lead ended its goal with four subtasks to go, Janus woke
/// it as one finished, and it ended that turn with two still at work.
fn waiting_on_two() -> Log {
    let mut log = started();
    hands_out(&mut log, &[("T4", "m1"), ("T5", "m2"), ("T6", "m1"), ("T7", "m2")]);
    starts(&mut log, "T4", "m1");
    starts(&mut log, "T5", "m2");
    over(&mut log, "goal_done");
    done(&mut log, "T4");
    starts(&mut log, "T6", "m1");
    done(&mut log, "T5");
    woken(&mut log);
    starts(&mut log, "T7", "m2");
    over(&mut log, "turn_over");
    log.add(ev("tool.started").actor("m1").subtask("T6").data(json!({ "tool": "WebSearch" })));
    log
}

/// The reported case: nobody took anything over, two subtasks are at work, and the run asked the
/// person to reply all the while.
#[test]
fn a_lead_waiting_for_its_collaborators_asks_nothing() {
    let log = waiting_on_two();
    assert_eq!(asks(&log), []);
    assert!(inbox(&log).is_empty(), "{:?}", inbox(&log));
    let v = view(&log);
    assert!(v.cards.is_empty() && v.board.pending.is_empty());
    assert_eq!(v.capsule.text, "团队干活中");
    assert_eq!(lead(&log), ("等队友".into(), "这一轮已结束，在等协作者：T6、T7".into()));
    let composer = &v.sessions["member:lead"].mode;
    assert_eq!(composer.state, "托管中 · 在等协作者");
    assert!(composer.enabled, "the person can still write to it");
    let buttons: Vec<_> = composer.buttons.iter().map(|b| b.label.as_str()).collect();
    assert_eq!(buttons, ["接管", "发送"], "no turn to interrupt");
}

/// Each time it stopped, the conversation says what it waited for then, not that it waits for the
/// person or that the goal is done.
#[test]
fn its_conversation_says_what_it_waited_for() {
    let mut log = waiting_on_two();
    let zh = ["◌ 这一轮已结束，在等协作者：T4、T5、T6、T7", "◌ 这一轮已结束，在等协作者：T6、T7"];
    assert_eq!(said(&log, Lang::Zh), zh);
    assert_eq!(said(&log, Lang::En)[1], "◌ This turn is over; waiting for collaborators: T6, T7");
    // What it waited for then stays as it was once they are done.
    done(&mut log, "T6");
    done(&mut log, "T7");
    assert_eq!(said(&log, Lang::Zh), zh);
}

/// Subtasks waiting to start count as much as one at work: Janus starts them by itself.
#[test]
fn queued_subtasks_go_on_by_themselves() {
    let mut log = started();
    hands_out(&mut log, &[("T1", "m1"), ("T2", "m1")]);
    over(&mut log, "goal_done");
    assert_eq!(asks(&log), []);
    starts(&mut log, "T1", "m1");
    log.add(ev("attempt.failed").subtask("T1").attempt(1).data(json!({ "error": "断了", "next": "retry" })));
    assert_eq!(asks(&log), [], "it is tried again");
}

/// The last subtask is done and Janus is about to wake the lead or deliver: no reminder flashes at
/// any event on the way, so no notification goes out either.
#[test]
fn nothing_flashes_between_the_last_subtask_and_the_lead_waking() {
    let mut log = waiting_on_two();
    done(&mut log, "T6");
    log.add(ev("board.posted").actor("m2").subtask("T7").data(json!({ "kind": "note", "text": "快好了" })));
    done(&mut log, "T7");
    assert_eq!(lead(&log).1, "这一轮已结束，正在准备交付");
    // Janus has the result critiqued, and wakes the lead with what it found.
    log.add(ev("critique.opened").data(json!({ "subtasks": [
        { "id": "T8", "title": "挑错", "member": "m1", "deps": [], "accept": [], "critique": {} },
    ] })));
    starts(&mut log, "T8", "m1");
    done(&mut log, "T8");
    woken(&mut log);
    over(&mut log, "report_ready");
    log.add(ev("run.delivered").data(json!({ "headline": "可以买" })));
    for n in 1..=log.events.len() {
        let upto = Log { events: log.events[..n].to_vec() };
        assert_eq!(asks(&upto), [], "after {}", log.events[n - 1].kind);
    }
}

/// A later round, after a delivery: the lead hands out more work and ends its turn.
#[test]
fn a_later_round_waits_the_same_way() {
    let mut log = waiting_on_two();
    done(&mut log, "T6");
    done(&mut log, "T7");
    log.add(ev("run.delivered").data(json!({ "headline": "可以买" })));
    ask(&mut log, "再看看港股");
    hands_out(&mut log, &[("T9", "m1")]);
    over(&mut log, "report_ready");
    assert_eq!(asks(&log), []);
    assert_eq!(lead(&log).1, "这一轮已结束，在等协作者：T9");
    starts(&mut log, "T9", "m1");
    done(&mut log, "T9");
    assert_eq!(asks(&log), []);
}

/// A subtask the person took over stops and waits for them, whatever the lead waits for.
#[test]
fn a_subtask_the_person_took_over_still_asks() {
    let mut log = waiting_on_two();
    log.add(ev("session.taken_over").actor("user").to("m1").subtask("T6"));
    assert_eq!(asks(&log), []);
    log.add(
        ev("member.status")
            .actor("m1")
            .subtask("T6")
            .data(json!({ "status": "waiting_for_input", "note": "turn_over_taken_over" })),
    );
    assert_eq!(asks(&log), [(PendingKind::Session, Some("T6".into()))]);
    let e = inbox(&log);
    assert_eq!((e.len(), e[0].label.as_str(), e[0].can_wait), (1, "等你回话", false));
    assert_eq!(view(&log).cards[0].title, "「研究员」在 T6 等你回话");
}

/// So does the lead's own session once the person took it over, at work collaborators or not; what
/// the board says meanwhile waits and takes nothing back, their word or handing it back does.
#[test]
fn a_lead_the_person_took_over_still_asks() {
    let mut log = waiting_on_two();
    woken(&mut log);
    log.add(ev("session.taken_over").actor("user").to("lead"));
    over(&mut log, "turn_over_taken_over");
    assert_eq!(asks(&log), [(PendingKind::Session, None)]);
    let e = inbox(&log);
    assert_eq!((e[0].label.as_str(), e[0].title.as_str()), ("等你回话", "你接管了负责人，它在等你的消息"));
    assert!(e[0].text.contains("交还托管"), "{}", e[0].text);
    assert_eq!(said(&log, Lang::Zh).last().unwrap(), "◌ 这一轮已结束，等待你的消息（人工接管中）");
    done(&mut log, "T6");
    log.add(ev("message.routed").to("lead").data(json!({ "id": "p9", "delivery": "queued" })));
    assert_eq!(asks(&log), [(PendingKind::Session, None)]);
    log.add(ev("session.handed_back").actor("user").to("lead"));
    assert_eq!(asks(&log), []);
}

/// They end the lead's session with what is there: it reports, and waits for its collaborators.
#[test]
fn a_lead_the_person_finished_waits_for_the_others() {
    let mut log = started();
    hands_out(&mut log, &[("T1", "m1")]);
    starts(&mut log, "T1", "m1");
    log.add(ev("session.interrupted").actor("user").to("lead"));
    over(&mut log, "turn_over_taken_over");
    assert_eq!(asks(&log), [(PendingKind::Session, None)]);
    log.add(ev("session.interrupted").actor("user").to("lead").data(json!({ "finish": true })));
    over(&mut log, "goal_done");
    assert_eq!(asks(&log), []);
    assert_eq!(lead(&log).1, "这一轮已结束，在等协作者：T1");
}

/// What an agent asks the person stays on the list while the lead waits for the others.
#[test]
fn what_agents_ask_still_asks() {
    let mut log = waiting_on_two();
    log.add(ev("approval.requested").actor("m1").subtask("T6").data(json!({ "key": "a-1", "command": "npm publish" })));
    log.add(
        ev("question.escalated").actor("lead").data(json!({ "key": "q-1", "question": "看几年？", "options": [] })),
    );
    log.add(ev("input.requested").actor("m2").subtask("T7").data(json!({ "key": "i-1", "message": "填一下" })));
    let kinds: Vec<_> = asks(&log).into_iter().map(|(k, _)| k).collect();
    assert_eq!(kinds, [PendingKind::Approval, PendingKind::Question, PendingKind::Input]);
    assert_eq!(inbox(&log).len(), 3);
}

/// Janus's own pause and an Agent out of quota ask with items of their own; the lead adds none.
#[test]
fn a_pause_of_januss_and_quota_ask_once() {
    let mut log = waiting_on_two();
    log.add(
        ev("attempt.failed")
            .subtask("T6")
            .attempt(1)
            .data(json!({ "error": "断了", "next": "paused", "kind": "other" })),
    );
    log.add(ev("run.paused").actor("janus").data(json!({ "error": "断了", "subtask": "T6" })));
    done(&mut log, "T7");
    let kinds: Vec<_> = inbox(&log).iter().map(|e| e.kind.as_str().to_string()).collect();
    assert_eq!(kinds, ["run_paused"]);
}

/// The person paused the run: that is their own decision, so nothing asks for it, also once
/// nobody is at work any more. The run says it is paused and can be resumed.
#[test]
fn a_run_the_person_paused_asks_nothing() {
    let mut log = waiting_on_two();
    hands_out(&mut log, &[("T8", "m1"), ("T9", "m2")]);
    over(&mut log, "turn_over");
    log.add(ev("run.paused").actor("user"));
    assert_eq!(asks(&log), []);
    assert_eq!(lead(&log).1, "这一轮已结束，在等协作者：T6、T7、T8、T9", "T6 and T7 go on");
    done(&mut log, "T6");
    done(&mut log, "T7");
    assert_eq!(asks(&log), []);
    assert!(inbox(&log).is_empty(), "{:?}", inbox(&log));
    let v = view(&log);
    assert!(v.cards.is_empty() && v.board.pending.is_empty());
    assert_eq!(v.capsule.text, "已暂停");
    assert_eq!(lead(&log), ("摸鱼中".into(), "这一轮已结束，任务暂停着，继续后接着做：T8、T9".into()));
    assert_eq!(v.sessions["member:lead"].mode.state, "托管中 · 任务已暂停");
    log.add(ev("run.resumed").actor("user"));
    assert_eq!(asks(&log), []);
    assert_eq!(lead(&log).1, "这一轮已结束，在等协作者：T8、T9");
}

/// Nor does a lead that stopped with nothing left on the board, until the run is resumed.
#[test]
fn a_lead_that_stopped_in_a_paused_run_asks_once_resumed() {
    let mut log = started();
    log.add(ev("run.paused").actor("user"));
    log.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input" })));
    assert_eq!(asks(&log), []);
    assert_eq!(lead(&log).1, "这一轮已结束，任务暂停着");
    log.add(ev("run.resumed").actor("user"));
    assert_eq!(asks(&log), [(PendingKind::Session, None)]);
}

/// What needs the person in a run they paused still asks: a question, an approval, and a session
/// they hold, the lead's and a subtask's.
#[test]
fn a_paused_run_still_passes_on_what_agents_ask() {
    let mut log = waiting_on_two();
    log.add(ev("run.paused").actor("user"));
    log.add(ev("approval.requested").actor("m1").subtask("T6").data(json!({ "key": "a-1", "command": "npm publish" })));
    log.add(
        ev("question.escalated").actor("lead").data(json!({ "key": "q-1", "question": "看几年？", "options": [] })),
    );
    log.add(ev("session.taken_over").actor("user").to("m2").subtask("T7"));
    log.add(
        ev("member.status")
            .actor("m2")
            .subtask("T7")
            .data(json!({ "status": "waiting_for_input", "note": "turn_over_taken_over" })),
    );
    woken(&mut log);
    log.add(ev("session.taken_over").actor("user").to("lead"));
    over(&mut log, "turn_over_taken_over");
    let expected = [
        (PendingKind::Approval, Some("T6".to_string())),
        (PendingKind::Question, None),
        (PendingKind::Session, Some("T7".to_string())),
        (PendingKind::Session, None),
    ];
    assert_eq!(asks(&log), expected);
    assert_eq!(inbox(&log).len(), 4);
}

/// The lead stopped and nothing goes on by itself: the item says where the run stands and what
/// to do about it.
#[test]
fn a_stopped_run_says_where_it_stands() {
    let mut log = started();
    log.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input" })));
    let e = inbox(&log);
    assert_eq!((e.len(), e[0].label.as_str()), (1, "等你继续"));
    assert_eq!(e[0].title, "负责人停下来了，现在没有人在做事");
    assert_eq!(e[0].text, "还没有派出子任务。在对话里告诉负责人接下来做什么，它会接着做。");
    let en = inbox_in(&log, Lang::En);
    assert!(en.iter().all(|e| [&e.label, &e.title, &e.text].iter().all(|t| t.is_ascii())), "{en:?}");
    let v = view(&log);
    assert_eq!((v.cards[0].title.as_str(), v.cards[0].text.as_str()), (e[0].title.as_str(), e[0].text.as_str()));
    assert_eq!(v.cards[0].reply.as_ref().unwrap().body["member"], "lead");

    let mut log = started();
    hands_out(&mut log, &[("T1", "m1"), ("T2", "m2")]);
    starts(&mut log, "T1", "m1");
    starts(&mut log, "T2", "m2");
    log.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input" })));
    assert_eq!(asks(&log), []);
    done(&mut log, "T1");
    log.add(ev("subtask.failed").subtask("T2").data(json!({ "error": "测不过" })));
    assert_eq!(
        inbox(&log)[0].text,
        "子任务完成 1 个，失败 1 个，结果还没有交付。在对话里告诉负责人接下来做什么，它会接着做。"
    );
    ask(&mut log, "重做 T2");
    assert_eq!(asks(&log), []);
}

/// Janus restarted while a lead waited: its session opens again, and nothing asks on the way.
#[test]
fn a_restart_leaves_no_reminder() {
    let mut log = waiting_on_two();
    log.add(ev("run.interrupted").data(json!({ "error": "Janus 停止了" })));
    log.add(ev("run.recovered").data(json!({ "status": "running", "subtasks": [
        { "id": "T6", "status": "pending" }, { "id": "T7", "status": "pending" },
    ] })));
    assert_eq!(asks(&log), []);
    log.add(
        ev("member.status")
            .actor("lead")
            .data(json!({ "status": "thinking", "note": "goal_resumed", "session": "s0" })),
    );
    assert_eq!(asks(&log), []);
    assert_eq!(log.state().lead_turn(), SessionTurn::OPENED);
    assert_eq!(view(&log).sessions["member:lead"].mode.state, "托管中 · Agent 自主推进");
}
