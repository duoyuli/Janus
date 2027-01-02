//! The shared board's facts: what holds work up, results and who took them, decisions.

use super::*;
use janus_model::pending::{PendingKind, QuotaChoice};

fn titles(v: &RecordView) -> Vec<String> {
    v.board.pending.iter().map(|o| o.title.clone()).collect()
}

#[test]
fn a_stalled_subtask_stays_open_until_the_agent_moves() {
    let stuck = "T1 可能卡住了".to_string();
    let mut log = goal_run();
    log.add(
        ev("subtask.stalled").to("lead").subtask("T1").attempt(1).data(json!({ "reason": "idle", "idleMs": 600000 })),
    );
    let v = log.view();
    assert!(v.board.pending.iter().any(|o| o.title == stuck && !o.you));
    assert!(log.view_in(Lang::En, true, &json!({})).board.pending.iter().any(|o| o.title == "T1 may be stuck"));
    log.add(
        ev("tool.call")
            .actor("researcher")
            .subtask("T1")
            .attempt(1)
            .data(json!({ "tool": "read", "status": "completed" })),
    );
    assert!(!titles(&log.view()).contains(&stuck));
    log.add(
        ev("subtask.stalled").to("lead").subtask("T1").attempt(1).data(json!({ "reason": "idle", "idleMs": 600000 })),
    );
    log.add(
        ev("subtask.stalled").to("lead").subtask("T1").attempt(1).data(json!({ "reason": "idle", "resolved": true })),
    );
    assert!(!titles(&log.view()).contains(&stuck), "the backend saw the agent move again");
    log.add(ev("subtask.stalled").to("lead").subtask("T1").attempt(1).data(json!({ "reason": "loop", "repeats": 5 })));
    log.add(ev("attempt.started").to("researcher").subtask("T1").attempt(2).data(json!({ "session": "s2" })));
    assert!(!titles(&log.view()).contains(&stuck), "a new attempt starts clean");
    log.add(ev("subtask.stalled").to("lead").subtask("T1").attempt(2).data(json!({ "reason": "loop", "repeats": 5 })));
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "x" })));
    assert!(!titles(&log.view()).contains(&stuck));
}

#[test]
fn lead_stalls_and_conflicts_open_on_the_board() {
    let mut log = goal_run();
    log.add(ev("lead.stalled").to("user").data(json!({ "reason": "idle", "idleMs": 600000 })));
    log.add(ev("subtask.conflict").to("lead").subtask("T1").data(json!({ "other": "T2", "paths": ["calc.py"] })));
    let v = log.view();
    assert!(
        v.board.pending.iter().any(|o| o.title == "负责人 10 分钟没有动静" && o.you),
        "nobody but the person watches the lead: {:?}",
        titles(&v)
    );
    assert!(v.board.pending.iter().any(|o| o.title == "T1 和 T2 改了同一个文件" && o.text == "calc.py" && !o.you));
    let en = log.view_in(Lang::En, true, &json!({}));
    assert!(titles(&en).contains(&"The lead has been quiet for 10 min".to_string()), "{:?}", titles(&en));
    assert!(titles(&en).contains(&"T1 and T2 edited the same file".to_string()));
    log.add(ev("lead.stalled").to("user").data(json!({ "reason": "idle", "resolved": true })));
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "x" })));
    let v = log.view();
    assert!(!v.board.pending.iter().any(|o| o.kind == PendingKind::LeadStall));
    assert!(!v.board.pending.iter().any(|o| o.title.contains("改了同一个文件")), "neither subtask is running any more");
}

/// A repeated-call report has no explicit resolution: the lead doing anything again closes it.
#[test]
fn a_lead_stall_clears_when_the_lead_moves_again() {
    let mut log = goal_run();
    log.add(ev("lead.stalled").to("user").data(json!({ "reason": "loop", "tool": "Read", "repeats": 5 })));
    let v = log.view();
    let o = v.board.pending.iter().find(|o| o.kind == PendingKind::LeadStall && o.you).unwrap();
    assert_eq!((o.title.as_str(), o.text.as_str()), ("负责人在重复同样的调用", "Read，连续 5 次"));
    // What it says to press is called as the button is.
    let en = log.view_in(Lang::En, true, &json!({}));
    let o = en.board.pending.iter().find(|o| o.kind == PendingKind::LeadStall).unwrap();
    assert_eq!(o.sub, "Send a message in the lead’s session, stop and take over, or keep waiting");
    log.add(ev("member.message").actor("lead").text("换个办法"));
    assert!(!log.view().board.pending.iter().any(|o| o.kind == PendingKind::LeadStall));
}

/// A finished run's lead stall is not open any more: only an active run's lead can be stuck.
#[test]
fn a_lead_stall_of_a_finished_run_is_not_open() {
    let mut log = goal_run();
    log.add(ev("lead.stalled").to("user").data(json!({ "reason": "idle" })));
    log.add(ev("run.delivered").data(json!({ "summary": "好了" })));
    assert!(!log.view().board.pending.iter().any(|o| o.kind == PendingKind::LeadStall));
}

#[test]
fn traces_open_on_the_board_until_the_lead_acts() {
    let mut log = goal_run();
    log.add(
        ev("subtask.conflict")
            .to("lead")
            .subtask("T1")
            .data(json!({ "other": "T2", "paths": ["calc.py"], "owned": true })),
    );
    let v = log.view();
    assert!(v.board.pending.iter().any(|o| o.title == "T1 改了 T2 负责的文件" && o.text == "calc.py" && !o.you));
    // The same edit also seen as both subtasks editing one file: the overstep says it all.
    log.add(ev("subtask.conflict").to("lead").subtask("T1").data(json!({ "other": "T2", "paths": ["calc.py"] })));
    let v = log.view();
    assert_eq!(
        v.board.pending.iter().filter(|o| o.subtasks.contains(&"T2".to_string()) && o.text == "calc.py").count(),
        1
    );
    assert_eq!(v.board.pending.iter().find(|o| o.text == "calc.py").unwrap().kind, PendingKind::Overstep);
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({
        "summary": "x", "traceGaps": ["改了负责范围（notes.md）以外的文件：calc.py"],
    })));
    let v = log.view();
    assert!(!v.board.pending.iter().any(|o| o.title.contains("负责的文件")), "the subtask that stepped over stopped");
    assert!(v.board.pending.iter().any(|o| o.title == "T1 的结果和工作目录对不上" && o.text.contains("calc.py")));
    log.add(ev("result.amended").actor("lead").subtask("T1").data(json!({ "text": "calc.py 的改动由 T2 负责" })));
    assert!(!log.view().board.pending.iter().any(|o| o.title.contains("对不上")), "the lead corrected it");
}

#[test]
fn a_steered_message_is_marked_read() {
    let mut log = goal_run();
    log.add(
        ev("user.message")
            .actor("user")
            .to("lead")
            .data(json!({ "id": "m1", "text": "先看 T1", "delivery": "pending" })),
    );
    log.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "steer" })));
    assert!(log.state().msgs[0].delivered_seq.is_none());
    log.add(ev("message.delivered").to("lead").data(json!({ "ids": ["m1"], "applied": true })));
    assert!(log.state().msgs[0].delivered_seq.is_some());
}

#[test]
fn split_proposals_and_lead_conflicts() {
    let mut log = Log::default();
    log.add(
        ev("run.created")
            .actor("user")
            .data(json!({ "mode": "goal", "goal": "核验与协作", "workdir": "/tmp/x", "git": true })),
    );
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T1", "title": "实现", "member": "dev", "deps": [], "owns": ["src/api.rs"], "accept": ["接口可用"] },
        { "id": "V1", "title": "核验", "member": "qa", "deps": ["T1"], "accept": ["边界通过"] },
        { "id": "T2", "title": "修复", "member": "dev", "deps": ["V1"], "continues": "T1", "accept": ["修复通过"] },
    ]})));
    log.add(ev("attempt.started").to("dev").subtask("T1").attempt(1).data(json!({ "session": "s1" })));
    log.add(ev("subtask.split_requested").actor("dev").to("lead").subtask("T1").data(json!({
        "reason": "模块过大", "subtasks": [{ "title": "解析器" }, { "title": "生成器" }],
    })));
    log.add(
        ev("subtask.conflict")
            .to("lead")
            .subtask("T1")
            .data(json!({ "other": "lead", "byLead": true, "owned": true, "paths": ["src/api.rs"] })),
    );
    let v1 = log.view();
    assert_eq!(v1.state.subtask("T2").unwrap().continues, "T1");
    assert!(v1.board.pending.iter().any(|o| o.kind == PendingKind::SplitRequest && o.title == "T1 请求拆分子任务"));
    assert!(v1.board.pending.iter().any(|o| o.kind == PendingKind::Overstep && o.title == "负责人改了 T1 负责的文件"));
    let en = log.view_in(Lang::En, true, &json!({}));
    assert!(titles(&en).contains(&"T1 requested a subtask split".to_string()));
    assert!(titles(&en).contains(&"The lead edited files owned by T1".to_string()));

    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({
        "summary": "初版：parse() 返回 Result",
    })));
    log.add(ev("attempt.started").to("qa").subtask("V1").attempt(1).data(json!({ "session": "s2" })));
    log.add(ev("subtask.succeeded").subtask("V1").attempt(1).data(json!({
        "summary": "空输入崩溃",
    })));
    let v2 = log.view();
    assert_eq!(v2.state.subtask("V1").unwrap().status, SubtaskShown::Succeeded);
    assert_eq!(v2.state.run.status, Some(RecordStatus::Running));
    assert!(!v2.board.pending.iter().any(|o| o.kind == PendingKind::SplitRequest));
}

/// A Loop's last wake reaches the person when it changed files in its directory or could not wake; the
/// next wake replaces it.
#[test]
fn a_loops_wake_notices_reach_the_person_until_the_next_wake() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "loop", "workdir": "/tmp/ws", "git": false })));
    log.add(ev("loop.woke").data(json!({ "reason": "timer", "n": 1 })));
    log.add(ev("loop.touched").text("Loop 醒来期间副本多了 1 处改动").data(json!({ "files": ["notes.md"] })));
    let v = log.view();
    let touched = v.board.pending.iter().find(|o| o.kind == PendingKind::LoopTouched).unwrap();
    assert!(touched.you && touched.sub == "notes.md");
    log.add(ev("loop.woke").data(json!({ "reason": "timer", "n": 2 })));
    assert!(!log.view().board.pending.iter().any(|o| o.kind == PendingKind::LoopTouched), "the next wake replaces it");
    log.add(ev("loop.failed").text("Loop 没能醒来：项目不存在"));
    assert!(log.view().board.pending.iter().any(|o| o.kind == PendingKind::LoopFailed));
}

/// Open items never share an id, whatever the subtask ids: `T1` stalled at 24 and `T12` at 4 are two.
#[test]
fn open_items_never_share_an_id() {
    let mut log = Log::default();
    log.add(
        ev("run.created").actor("user").data(json!({ "mode": "goal", "goal": "g", "workdir": "/tmp/x", "git": true })),
    );
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T1", "title": "a", "member": "m1", "deps": [], "accept": [] },
        { "id": "T12", "title": "b", "member": "m2", "deps": [], "accept": [] },
    ]})));
    log.add(ev("attempt.started").to("m2").subtask("T12").attempt(1).data(json!({ "session": "s2" })));
    log.add(ev("subtask.stalled").subtask("T12").text("卡住"));
    while log.events.len() < 22 {
        log.add(ev("subtask.ready").subtask("T1"));
    }
    log.add(ev("attempt.started").to("m1").subtask("T1").attempt(1).data(json!({ "session": "s1" })));
    log.add(ev("subtask.stalled").subtask("T1").text("卡住"));
    assert!(log.events[3].seq == 4 && log.events.last().unwrap().seq == 24);
    let open = log.view().board.pending;
    assert_eq!(open.iter().filter(|o| o.kind == PendingKind::Stall).count(), 2);
    let keys: std::collections::HashSet<&str> = open.iter().map(|o| o.key.as_str()).collect();
    assert_eq!(keys.len(), open.len());
}

/// What is the person's comes first, then the newest.
#[test]
fn the_persons_items_come_first() {
    let mut log = goal_run();
    log.add(
        ev("question.escalated").actor("lead").data(json!({ "key": "q1", "question": "哪个？", "options": ["A"] })),
    );
    log.add(ev("subtask.stalled").subtask("T1").text("卡住"));
    let open = log.view().board.pending;
    assert!(open[0].you && !open.last().unwrap().you);
}

/// A run that waited long on the queue asks the person until it starts, worded from its event's
/// data: how long, how many at work and ahead of it. A new spell on the queue starts clean.
#[test]
fn a_long_wait_on_the_queue_opens_until_the_run_starts() {
    let mut log = Log::default();
    log.add(ev("run.queued").actor("user").data(json!({ "goal": "上线支付页" })));
    let note = |log: &Log| log.view_in(Lang::Zh, false, &json!({})).queue_note;
    assert!(note(&log).unwrap().contains("已经到上限"), "why it waits");
    let mut stopped = log.clone();
    stopped.add(ev("run.cancelled").actor("user"));
    assert_eq!(note(&stopped).as_deref(), Some("排队时就停下了，没有人开始做。"));
    let wait = json!({ "waitedMs": 40 * 60_000, "ahead": 2, "running": 8, "maxRunning": 8 });
    log.add(ev("run.queue_waited").to("user").data(wait.clone()));
    let v = log.view();
    let o = v.board.pending.iter().find(|o| o.kind == PendingKind::QueueWait).expect("open while queued");
    assert!(o.you && o.key.starts_with("oqueue"));
    assert_eq!(o.title, "排队 40 分钟还没开始");
    assert_eq!(o.text, "在做的任务 8 个，最多同时做 8 个；排在它前面的 2 个");
    assert_eq!(o.label, "还在排队");
    let en = log.view_in(Lang::En, true, &json!({}));
    assert!(titles(&en).contains(&"Queued for 40 min, not started yet".to_string()), "{:?}", titles(&en));
    log.add(ev("run.starting"));
    assert!(!log.view().board.pending.iter().any(|o| o.kind == PendingKind::QueueWait), "started");
    log.add(ev("run.requeued"));
    assert!(!log.view().board.pending.iter().any(|o| o.kind == PendingKind::QueueWait), "a new spell on the queue");
}

/// A session that waited long for a seat asks the person until it has one: its own `resolved`, a
/// new status of the same session, or a restart closes it; a finished subtask's wait is gone.
#[test]
fn a_long_wait_for_a_seat_opens_until_the_session_has_one() {
    let seat = |subtask: Option<&str>, member: &str, resolved: bool| {
        let mut e = ev("member.seat_waited").to("user");
        if let Some(t) = subtask {
            e = e.subtask(t);
        }
        let d = if resolved {
            json!({ "member": member, "resolved": true })
        } else {
            json!({ "member": member, "waitedMs": 31 * 60_000, "seats": 12 })
        };
        e.data(d)
    };
    let waits = |log: &Log| -> Vec<String> {
        log.view().board.pending.iter().filter(|o| o.kind == PendingKind::SeatWait).map(|o| o.title.clone()).collect()
    };
    let mut log = goal_run();
    log.add(seat(Some("T1"), "researcher", false));
    let v = log.view();
    let o = v.board.pending.iter().find(|o| o.kind == PendingKind::SeatWait).unwrap();
    assert_eq!(o.title, "researcher（T1）等 Agent 空位 31 分钟");
    assert_eq!(o.text, "同时开着的 Agent 进程最多 12 个，都占着");
    assert!(o.you && o.subtasks == ["T1"] && o.who == "researcher");
    log.add(seat(Some("T1"), "researcher", true));
    assert!(waits(&log).is_empty(), "it has its seat");

    log.add(seat(None, "lead", false));
    assert_eq!(waits(&log), ["lead 等 Agent 空位 31 分钟"]);
    log.add(ev("member.status").actor("lead").data(json!({ "status": "thinking" })));
    assert!(waits(&log).is_empty(), "the lead's session says what it does now");

    log.add(seat(Some("T1"), "researcher", false));
    log.add(ev("run.interrupted").data(json!({ "after": "goes_on" })));
    log.add(ev("run.recovered"));
    assert!(waits(&log).is_empty(), "a restart ended the wait");
}

/// Janus's own pause opens for the person with who broke off and what the error comes down to,
/// above the run card with 「继续」; continuing ends it. The person's own pause opens nothing.
#[test]
fn a_pause_by_janus_opens_for_the_person() {
    let mut log = goal_run();
    log.add(ev("run.paused").actor("user"));
    assert!(!log.view().board.pending.iter().any(|o| o.kind == PendingKind::RunPaused));
    log.add(ev("run.resumed").actor("user"));
    let error = "session/prompt: 429 rate_limit_error: You have reached your monthly usage limit";
    log.add(ev("run.paused").actor("janus").to("user").data(json!({
        "reason": "no_progress", "subtask": "T1", "member": "researcher", "error": error
    })));
    let v = log.view();
    let o = v.board.pending.iter().find(|o| o.kind == PendingKind::RunPaused).unwrap();
    assert!(o.you && o.title.contains("（T1）重试时还是断了"), "{}", o.title);
    assert!(o.text.contains("额度用完了"), "what the error comes down to: {}", o.text);
    let note = v.pause_note.as_ref().expect("a pause note above the run card");
    assert_eq!((note.actions[0].label.as_str(), note.detail.as_str()), ("继续", error));
    let en = log.view_in(Lang::En, true, &json!({}));
    assert!(en.board.pending.iter().any(|o| o.title.contains("broke off again on its retry")));
    log.add(ev("run.resumed").actor("user"));
    let v = log.view();
    assert!(!v.board.pending.iter().any(|o| o.kind == PendingKind::RunPaused) && v.pause_note.is_none());
    // An error nobody can read still says what to do.
    let mut log = goal_run();
    log.add(ev("run.paused").actor("janus").to("user").data(json!({
        "reason": "no_progress", "member": "lead", "error": "gateway said something new"
    })));
    let o = log.view().board.pending.into_iter().find(|o| o.kind == PendingKind::RunPaused).unwrap();
    assert!(o.title.starts_with("负责人重新打开会话后还是断了") && o.text.contains("看详细信息里的错误"), "{o:?}");
}

/// Every session that broke off while Janus had the run paused is in its one open item, each
/// with why (A7, D9): the later ones by their failure, or by a pause of their own in a log from
/// before. A restart keeps it, worded for going on from where it stopped (D8), until the run goes on.
#[test]
fn a_pause_by_janus_lists_every_session_and_outlives_a_restart() {
    let mut log = goal_run();
    log.add(ev("run.paused").actor("janus").to("user").data(json!({
        "reason": "no_progress", "subtask": "T1", "member": "researcher", "error": "first"
    })));
    log.add(ev("attempt.failed").subtask("T1").data(json!({ "error": "first", "next": "paused" })));
    log.add(ev("lead.failed").data(json!({ "error": "lead broke", "next": "pause" })));
    let v = log.view();
    let o = v.board.pending.iter().find(|o| o.kind == PendingKind::RunPaused).unwrap();
    assert_eq!(
        (o.subtasks.clone(), o.members.clone()),
        (vec!["T1".to_string()], vec!["researcher".into(), "lead".into()])
    );
    assert!(o.title.starts_with("2 个会话"), "{}", o.title);
    let note = v.pause_note.as_ref().unwrap();
    assert!(note.fix.contains("（T1）：first") && note.fix.contains("负责人：lead broke"), "{}", note.fix);
    assert!(note.detail.contains("first") && note.detail.contains("lead broke"), "{}", note.detail);
    // Before A7 each session paused the run again: the same item, not one per pause.
    log.add(ev("run.paused").actor("janus").to("user").data(json!({
        "reason": "no_progress", "member": "lead", "error": "lead again"
    })));
    let v = log.view();
    assert_eq!(v.board.pending.iter().filter(|o| o.kind == PendingKind::RunPaused).count(), 1);
    assert!(v.pause_note.as_ref().unwrap().fix.contains("负责人：lead again"));
    log.add(ev("run.interrupted").data(json!({ "after": "janus_paused" })));
    let v = log.view();
    let note = v.pause_note.as_ref().expect("the pause outlives the restart");
    assert!(note.fix.contains("从中断处继续"), "{}", note.fix);
    log.add(ev("run.recovered").data(json!({ "status": "running" })));
    assert!(log.view().pause_note.is_none(), "going on is over it");
}

/// What to do about a failure names the Agent as Settings lists it: nothing there is called 「负责人」 or
/// by the name of who works on it.
#[test]
fn a_known_failure_names_the_agent_and_not_who_is_on_it() {
    let snapshot = json!({ "members": [
        { "id": "lead", "name": "张一鸣", "lead": true, "agentName": "我的 Codex" },
        { "id": "researcher", "name": "研究员", "agentName": "Claude 二号" },
    ] });
    let mut log = goal_run();
    log.add(ev("attempt.failed").subtask("T1").attempt(1).data(json!({ "error": "401 Unauthorized" })));
    log.add(ev("run.paused").actor("janus").to("user").data(json!({
        "reason": "no_progress", "member": "lead", "error": "401 Unauthorized"
    })));
    let v = log.view_in(Lang::Zh, true, &snapshot);
    let note = v.pause_note.as_ref().unwrap();
    assert!(note.title.starts_with("负责人") && note.fix.contains("打开我的 Codex"), "{note:?}");
    let failed = v.state.subtasks[0].attempts[0].problem.as_ref().unwrap();
    assert!(failed.title.starts_with("Claude 二号没有登录") && failed.fix.contains("打开 Claude 二号"), "{failed:?}");
    log.add(ev("run.failed").data(json!({ "error": "401 Unauthorized" })));
    let ended = log.view_in(Lang::Zh, false, &snapshot).state.run.problem.unwrap();
    assert!(ended.title.starts_with("我的 Codex 没有登录") && ended.fix.contains("打开我的 Codex"), "{ended:?}");
}

/// The collaborator's Agent is out of quota: `members` stopped, and the attempt it was on waits.
fn out_of_quota(log: &mut Log, members: Value, names: Value) {
    log.add(ev("quota.ran_out").actor("janus").to("user").data(json!({
        "key": "q-1", "agent": "cx", "agentName": "Codex", "members": members, "names": names, "error": "usage limit", "at": 1
    })));
    log.add(ev("attempt.failed").subtask("T1").attempt(1).data(json!({ "error": "usage limit", "next": "quota" })));
}

/// The person is asked once per Agent, told who stopped and who goes on, and can answer with the
/// suggested Agent or with the same one; what waits for it says so until it is settled.
#[test]
fn an_agent_out_of_quota_asks_the_person() {
    let mut log = goal_run();
    out_of_quota(&mut log, json!(["researcher"]), json!(["研究员"]));
    let mut words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC);
    let other = QuotaChoice {
        agent: "cx2".into(),
        name: "Codex 2".into(),
        same_kind: true,
        line: "换个账号".into(),
        go_on: "换成 Codex 2 接着做".into(),
    };
    let resets = "Codex 给的重置时间：今天 15:00。";
    let now = QuotaNow { choices: vec![other], suggested: "cx2".into(), resets: resets.into() };
    words.quota.insert("q-1".into(), now);
    let v = fold(&log.events).view(true, false, &words, Layout::default());
    let o = v.board.pending.iter().find(|o| o.kind == PendingKind::Quota).unwrap();
    assert!(o.you && o.title == "Codex 的额度用完了" && o.text.starts_with("研究员停在这里"), "{o:?}");
    assert!(o.text.contains("其他人不受影响"), "{}", o.text);
    assert_eq!(o.subtasks, ["T1"]);
    let q = serde_json::to_value(o.quota.as_ref().unwrap()).unwrap();
    assert_eq!((&q["agent"]["id"], &q["members"], &q["suggested"]), (&json!("cx"), &json!(["研究员"]), &json!("cx2")));
    assert_eq!((&q["choices"][0]["sameKind"], &q["resets"]), (&json!(true), &json!(resets)));
    assert!(
        !o.text.contains("重置"),
        "what others read of it, the steward's model among them, does not tell: {}",
        o.text
    );
    assert_eq!(
        (&q["choices"][0]["goOn"], &q["goOn"]),
        (&json!("换成 Codex 2 接着做"), &json!("还用 Codex 接着做")),
        "each answer's button says whom it goes on on"
    );
    assert_eq!(o.actions[0].label, "换成 Codex 2 接着做");
    let bodies: Vec<&Value> = o.actions.iter().map(|a| &a.body).collect();
    assert_eq!(
        bodies,
        [&json!({ "type": "quota", "key": "q-1", "to": "cx2" }), &json!({ "type": "quota", "key": "q-1" })]
    );
    assert_eq!(v.state.subtask("T1").unwrap().pill.as_ref().unwrap().text, "等额度");
    assert_eq!(v.capsule.text, "1 件待处理");
    let mut latin = goal_run();
    out_of_quota(&mut latin, json!(["researcher"]), json!(["Codex"]));
    let said =
        |o: &janus_model::pending::PendingFact| o.kind == PendingKind::Quota && o.text.starts_with("Codex 停在这里，");
    assert!(latin.view().board.pending.iter().any(said), "a name in Latin letters stands apart");
    // Nobody can take it over: only "I dealt with it" is left.
    let alone = log.view();
    let o = alone.board.pending.iter().find(|o| o.kind == PendingKind::Quota).unwrap();
    let q = o.quota.as_ref().unwrap();
    assert!(o.actions.len() == 1 && q.suggested.is_empty() && q.resets.is_empty());

    log.add(ev("quota.settled").actor("user").data(json!({ "key": "q-1", "agent": "cx", "members": ["researcher"] })));
    let v = log.view();
    assert!(!v.board.pending.iter().any(|o| o.kind == PendingKind::Quota));
    assert_ne!(v.state.subtask("T1").unwrap().pill.as_ref().unwrap().text, "等额度");
}

/// The lead's Agent is out: the whole run waits, and its card, its member and every subtask that
/// has not started say so.
#[test]
fn a_lead_out_of_quota_holds_the_whole_run() {
    let mut log = goal_run();
    out_of_quota(&mut log, json!(["lead"]), json!(["负责人"]));
    let v = log.view_in(Lang::Zh, true, &json!({ "members": [{ "id": "lead", "name": "负责人", "lead": true }] }));
    let o = v.board.pending.iter().find(|o| o.kind == PendingKind::Quota).unwrap();
    assert!(o.text.contains("整个任务停在这里"), "{}", o.text);
    assert_eq!((v.capsule.text.as_str(), v.members[0].pill.text.as_str()), ("额度用完", "额度用完了"));
    assert_eq!(v.state.subtask("T1").unwrap().pill.as_ref().unwrap().text, "等额度", "another Agent's, too");
    let shown: Vec<i64> = v.sessions["member:lead"].events.clone();
    let asked = log.events.iter().find(|e| e.kind() == EventKind::QuotaRanOut).unwrap().seq;
    assert!(shown.contains(&asked), "the lead's conversation says it");
    assert!(serde_json::to_string(&v.lines[&asked]).unwrap().contains("Codex 的额度用完了"));
    log.add(ev("run.cancelled").actor("user"));
    let v = log.view();
    assert_eq!(v.capsule.text, "已停止");
    assert!(!v.board.pending.iter().any(|o| o.kind == PendingKind::Quota), "a stopped run asks nothing");
}
