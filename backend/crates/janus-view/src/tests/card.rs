//! The run card's status and the members panel's rows.

use super::*;
use janus_base::pill::{Pill, Tone};
use janus_model::session::SessionKey;
use janus_model::session::now::{InCall, Now};

fn snapshot() -> Value {
    json!({ "members": [
        { "id": "lead", "name": "负责人", "lead": true },
        { "id": "researcher", "name": "研究员" },
        { "id": "implementer", "name": "实现者" },
        { "id": "idle", "name": "闲着的" },
    ]})
}

#[test]
fn the_card_says_the_first_state_that_applies() {
    let mut log = goal_run();
    let v = log.view();
    assert_eq!((v.capsule.text.as_str(), v.capsule.tone), ("团队干活中", Tone::Blue));
    log.add(ev("approval.requested").actor("researcher").subtask("T1").attempt(1).data(json!({ "key": "a-1" })));
    assert_eq!(log.view().capsule.text, "1 件待处理");
    log.add(ev("run.paused").actor("user"));
    assert_eq!(log.view().capsule.text, "已暂停", "paused comes before what waits");
    let en = log.view_in(Lang::En, true, &snapshot());
    assert_eq!((en.capsule.text.as_str(), en.capsule.tone), ("Paused", Tone::Gray));
    log.add(ev("run.interrupted"));
    assert_eq!(log.view().capsule.text, "已中断");
}

/// A pause ends when the run leaves starting and running, as in the service's memory: a run
/// paused until its delivery shows the delivery, and new work after it is not paused.
#[test]
fn leaving_running_ends_the_pause() {
    let mut log = goal_run();
    log.add(ev("run.paused").actor("user"));
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "好了" })));
    log.add(ev("run.delivered").actor("lead").data(json!({ "summary": "交付" })));
    assert_eq!(log.view().capsule.text, "已交付");
    assert!(!log.state().run.paused, "a delivered run is not paused");
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T9", "title": "追加", "member": "implementer", "deps": [], "accept": ["做完"] },
    ]})));
    let st = log.state();
    assert_eq!((st.run.status, st.run.paused), (Some(RecordStatus::Running), false), "new work after it is not paused");
    assert_ne!(log.view().capsule.text, "已暂停");
    for end in ["run.failed", "run.interrupted", "run.cancelled"] {
        let mut log = goal_run();
        log.add(ev("run.paused").actor("user"));
        log.add(ev(end));
        assert!(!log.state().run.paused, "{end} ends the pause");
    }
}

#[test]
fn each_member_says_what_it_is_on_and_how_its_work_went() {
    let mut log = goal_run();
    let rows = |log: &Log| log.view_in(Lang::Zh, true, &snapshot()).members;
    let r = rows(&log);
    assert_eq!(r.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["lead", "researcher", "implementer", "idle"]);
    assert_eq!(r[0].line, "按依赖调度子任务");
    assert_eq!(r[1].line, "T1 调研");
    assert_eq!(r[1].phase, MemberStatus::Thinking);
    assert_eq!(r[2].line, "下一步 T2 · 等待 T1");
    assert_eq!(r[2].phase, MemberStatus::Idle, "no subtask in progress is idle");
    assert_eq!(r[3].line, "负责人没有给它派子任务");
    assert!(r[1].stats.is_none(), "nothing ended yet");

    log.add(ev("attempt.failed").subtask("T1").attempt(1).data(json!({ "error": "断了", "next": "retry" })));
    log.add(ev("attempt.started").to("researcher").subtask("T1").attempt(2).data(json!({ "session": "s2" })));
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "好了" })));
    let r = rows(&log);
    assert_eq!(r[1].line, "派给它的子任务都做完了");
    assert_eq!(r[1].stats.as_deref(), Some("本次 0/1 一次做成"));
    assert_eq!(r[2].line, "下一步 T2 · 等待调度");
}

/// A member at a tool of Janus's is said to be by Janus's own record of the call, not by the name its agent
/// reports it under.
#[test]
fn a_member_at_a_janus_tool_is_not_named_by_its_agents_report() {
    let mut log = goal_run();
    log.add(ev("tool.started").actor("lead").text("等待").data(json!({ "tool": "janus.wait", "callId": "c1" })));
    let echo = json!({ "tool": "execute", "callId": "c2", "live": true, "mcp": { "server": "janus", "tool": "wait" } });
    log.add(ev("tool.started").actor("lead").text("janus: wait").data(echo));
    let lead = &log.view_in(Lang::Zh, true, &snapshot()).members[0];
    assert_eq!((lead.line.as_str(), lead.phase), ("正在等协作者进展", MemberStatus::WaitingForMember));
}

/// The lead's line says what Janus noted of it in the reader's language, until something else is
/// noted.
#[test]
fn the_leads_line_reads_janus_notes_in_the_readers_language() {
    let mut log = goal_run();
    log.add(
        ev("member.status")
            .actor("lead")
            .text("开始推进目标")
            .data(json!({ "status": "thinking", "note": "goal_started" })),
    );
    let lead = |log: &Log, l: Lang| log.view_in(l, true, &snapshot()).members[0].line.clone();
    assert_eq!(lead(&log, Lang::Zh), "开始推进目标");
    assert_eq!(lead(&log, Lang::En), "Working on the goal");
    let call = json!({ "callId": "c1", "tool": "janus.remember", "status": "pending" });
    log.add(ev("tool.started").actor("lead").text("调用 janus.remember，等待返回").data(call));
    assert_eq!(lead(&log, Lang::Zh), "正在用 Janus 的一项功能");
    assert_eq!(lead(&log, Lang::En), "Now using a feature of Janus");
    log.add(ev("goal.status").actor("lead").text("目标已暂停（paused）").data(json!({ "status": "paused" })));
    assert_eq!(lead(&log, Lang::En), "Goal paused (paused)");
    let parked = json!({ "reason": "idle", "n": 30 });
    log.add(ev("session.parked").actor("janus").text("闲置了 30 分钟").data(parked));
    assert_eq!(lead(&log, Lang::En), "Idle for 30 minutes, so its agent is closed; a message opens it again");
    log.add(ev("member.status").actor("lead").text("在看测试结果").data(json!({ "status": "thinking" })));
    assert_eq!(lead(&log, Lang::En), "在看测试结果", "the lead's own words are shown as it wrote them");
}

/// Every status a client draws comes worded and coloured from the view, in the reader's language:
/// each subtask's, each attempt's and each member's. The clients keep no table of their own.
#[test]
fn subtasks_attempts_and_members_come_with_their_pills() {
    let log = goal_run();
    let pills = |l: Lang| {
        let v = log.view_in(l, true, &snapshot());
        let pill = |p: &Option<Pill>| p.as_ref().map(|p| (p.text.clone(), p.tone)).unwrap();
        let t1 = v.state.subtasks.iter().find(|t| t.id == "T1").unwrap();
        let t2 = v.state.subtasks.iter().find(|t| t.id == "T2").unwrap();
        let researcher = v.members.iter().find(|m| m.id == "researcher").unwrap();
        (
            pill(&t1.pill),
            pill(&t1.attempts[0].pill),
            pill(&t2.pill),
            (researcher.pill.text.clone(), researcher.pill.tone),
        )
    };
    let s = |x: &str| x.to_string();
    let zh = pills(Lang::Zh);
    assert_eq!(zh.0, (s("干活中"), Tone::Blue));
    assert_eq!(zh.1, (s("进行中"), Tone::Blue));
    assert_eq!(zh.2, (s("等上游"), Tone::Gray));
    let en = pills(Lang::En);
    assert_eq!(en.0, (s("Working"), Tone::Blue));
    assert_eq!(en.1, (s("In Progress"), Tone::Blue));
    assert_eq!(en.2, (s("Waiting on upstream"), Tone::Gray));
    assert_eq!(zh.3.1, en.3.1, "the colour does not depend on the language");
    assert!(!zh.3.0.is_empty() && zh.3.0 != en.3.0);
}

/// A collaborator's question is the lead's until it is passed on: only then does its row, its pill
/// or its subtask's say it waits for the person. A form it opens itself is the person's at once.
#[test]
fn a_question_waits_for_the_person_only_once_it_is_passed_on() {
    let mut log = goal_run();
    let said = |log: &Log, l: Lang| {
        let v = log.view_in(l, true, &snapshot());
        let m = v.members.iter().find(|m| m.id == "researcher").unwrap();
        let line = m.line.rsplit(" · ").next().unwrap().to_string();
        (v.state.subtask("T1").unwrap().pill.clone().unwrap().text, m.pill.text.clone(), line)
    };
    let says = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
    let t1 = |kind: &str, actor: &str, d: Value| ev(kind).actor(actor).subtask("T1").attempt(1).data(d);
    let yours = |log: &Log| log.view().board.pending.iter().filter(|o| o.you).count();

    log.add(t1("question.asked", "researcher", json!({ "key": "q1", "question": "上限？", "blocking": true })));
    assert_eq!(said(&log, Lang::Zh), says("等负责人回答", "等队友", "等负责人回答"));
    let en = "Waiting for the lead's answer";
    assert_eq!(said(&log, Lang::En), says(en, "Waiting on a teammate", en));
    assert_eq!(yours(&log), 0);

    log.add(t1("question.escalated", "janus", json!({ "key": "q1" })));
    assert_eq!(said(&log, Lang::Zh), says("等你回答", "等你输入", "等你回答"));
    let en = "Waiting for your answer";
    assert_eq!(said(&log, Lang::En), says(en, "Needs input", en));
    assert_eq!(yours(&log), 1);

    log.add(t1("question.answered", "user", json!({ "key": "q1", "answer": "1 万" })));
    assert_eq!(said(&log, Lang::Zh).0, "干活中");
    log.add(t1("question.asked", "researcher", json!({ "key": "q2", "question": "下限？", "blocking": true })));
    assert_eq!(said(&log, Lang::Zh).0, "等负责人回答", "the next one is the lead's again");
    log.add(t1("input.requested", "researcher", json!({ "key": "f1", "message": "填一下" })));
    assert_eq!(said(&log, Lang::Zh), says("等你回答", "等你输入", "等你回答"));
}

/// Janus stopping takes the request with it, not whose answer the question waited for.
#[test]
fn a_question_passed_on_is_not_the_leads_after_a_restart() {
    let pill = |escalated: bool| {
        let mut log = goal_run();
        let t1 = |kind: &str, d: Value| ev(kind).actor("researcher").subtask("T1").attempt(1).data(d);
        log.add(t1("question.asked", json!({ "key": "q1", "question": "上限？", "blocking": true })));
        if escalated {
            log.add(t1("question.escalated", json!({ "key": "q1" })));
        }
        log.add(ev("run.interrupted").actor("janus"));
        log.view().state.subtask("T1").unwrap().pill.clone().unwrap().text
    };
    assert_eq!((pill(false).as_str(), pill(true).as_str()), ("等负责人回答", "等你回答"));
}

/// A pending subtask whose dependencies have all succeeded only waits its turn (the concurrency cap,
/// or its member being busy): it reads 「排队中」. One with a dependency still open waits on upstream.
#[test]
fn a_pending_subtask_with_its_dependencies_done_is_queued() {
    let mut log = goal_run();
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T3", "title": "文档", "member": "researcher", "deps": [], "accept": ["写好"] },
    ]})));
    let pill = |log: &Log, l: Lang, id: &str| {
        let v = log.view_in(l, true, &snapshot());
        let p = v.state.subtasks.iter().find(|t| t.id == id).unwrap().pill.clone().unwrap();
        (p.text, p.tone)
    };
    let s = |x: &str| x.to_string();
    assert_eq!(pill(&log, Lang::Zh, "T3"), (s("排队中"), Tone::Gray), "no dependencies, its member is busy");
    assert_eq!(pill(&log, Lang::En, "T3"), (s("Queued"), Tone::Gray));
    assert_eq!(pill(&log, Lang::Zh, "T2"), (s("等上游"), Tone::Gray), "T1 is still at work");
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "x" })));
    assert_eq!(pill(&log, Lang::Zh, "T2"), (s("排队中"), Tone::Gray), "T1 is done: T2 only waits for a slot");
    assert_eq!(pill(&log, Lang::En, "T2"), (s("Queued"), Tone::Gray));
    // Nothing starts it while the run is paused, nor once it stopped short: it waits for that, not
    // for upstream (D6). One with a dependency still open still waits on upstream.
    log.add(ev("run.paused").actor("user"));
    assert_eq!(pill(&log, Lang::Zh, "T2"), (s("已暂停"), Tone::Gray), "a paused run starts nothing");
    log.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T4", "title": "收尾", "member": "idle", "deps": ["T3"], "accept": ["好"] },
    ]})));
    assert_eq!(pill(&log, Lang::Zh, "T4"), (s("等上游"), Tone::Gray));
    log.add(ev("run.interrupted"));
    assert_eq!(pill(&log, Lang::Zh, "T3"), (s("等你继续"), Tone::Gray), "an interrupted run starts nothing");
    assert_eq!(pill(&log, Lang::En, "T3"), (s("Waiting for you to resume"), Tone::Gray));
    // Interrupted while the person had it paused, it still reads as the pause they made.
    log.add(ev("run.interrupted").data(json!({ "after": "paused" })));
    assert_eq!(pill(&log, Lang::Zh, "T3"), (s("已暂停"), Tone::Gray));
    let v = log.view_in(Lang::Zh, false, &snapshot());
    assert_eq!(v.capsule.text, "已暂停");
    assert_eq!(v.sessions["member:lead"].mode.state, "已暂停", "the composer says so too");
    assert!(v.resume_note.unwrap().starts_with("你暂停了这个任务"));
}

/// The subtask whose retry broke off again waits for the attempt Janus paused the run for: it
/// reads 「已暂停」, not 「待开工」 (D6).
#[test]
fn a_subtask_janus_paused_the_run_for_reads_paused() {
    let mut log = goal_run();
    log.add(ev("run.paused").actor("janus").to("user").data(json!({
        "reason": "no_progress", "subtask": "T1", "member": "researcher", "error": "429"
    })));
    log.add(ev("attempt.failed").subtask("T1").attempt(1).data(json!({ "error": "429", "next": "paused" })));
    let v = log.view();
    let t1 = v.state.subtasks.iter().find(|t| t.id == "T1").unwrap();
    assert_eq!(t1.pill.as_ref().unwrap().text, "已暂停");
    log.add(ev("run.resumed").actor("user"));
    let v = log.view();
    assert_eq!(v.state.subtasks.iter().find(|t| t.id == "T1").unwrap().pill.as_ref().unwrap().text, "待开工");
}

/// A subtask tried more than once says which attempt it is on, in the reader's language; on its
/// first it says nothing.
#[test]
fn a_subtask_tried_again_says_which_attempt_it_is_on() {
    let mut log = goal_run();
    let label = |log: &Log, l: Lang, id: &str| {
        let v = log.view_in(l, true, &snapshot());
        v.state.subtasks.iter().find(|t| t.id == id).unwrap().attempt_label.clone()
    };
    assert_eq!(label(&log, Lang::Zh, "T1"), None, "the first attempt");
    assert_eq!(label(&log, Lang::Zh, "T2"), None, "not tried yet");
    log.add(ev("attempt.failed").subtask("T1").attempt(1).data(json!({ "error": "429" })));
    log.add(
        ev("attempt.started")
            .to("researcher")
            .subtask("T1")
            .attempt(2)
            .data(json!({ "session": "s2", "workdir": "/tmp/x" })),
    );
    assert_eq!(label(&log, Lang::Zh, "T1").as_deref(), Some("第 2 次尝试"));
    assert_eq!(label(&log, Lang::En, "T1").as_deref(), Some("Attempt 2"));
}

/// An approval the lead has first waits for the lead, not the person, wherever the collaborator's status is
/// written, and is nothing for the person to see to; passed on, it waits for the person.
#[test]
fn an_approval_the_lead_has_first_waits_for_the_lead() {
    let mut log = goal_run();
    let first = json!({ "key": "a-1", "firstAsked": { "name": "林舟" } });
    log.add(ev("approval.requested").actor("researcher").subtask("T1").attempt(1).data(first));
    let said = |log: &Log, l: Lang| {
        let v = log.view_in(l, true, &snapshot());
        let pill = |p: &Pill| (p.text.clone(), p.tone);
        let m = v.members.iter().find(|m| m.id == "researcher").unwrap();
        let track = v.timeline.as_ref().unwrap().tracks.iter().find(|t| t.member == "researcher").unwrap();
        (
            pill(v.state.subtask("T1").unwrap().pill.as_ref().unwrap()),
            pill(&m.pill),
            m.line.rsplit(" · ").next().unwrap().to_string(),
            pill(&track.segments.last().unwrap().pill),
        )
    };
    let all = |text: &str, tone: Tone| {
        let p = (text.to_string(), tone);
        (p.clone(), p.clone(), text.to_string(), p)
    };
    assert_eq!(said(&log, Lang::Zh), all("等负责人审批", Tone::Gray));
    assert_eq!(said(&log, Lang::En), all("Waiting for the lead", Tone::Gray));
    let back = json!({ "key": "a-1", "why": "unanswered", "name": "林舟", "lead": true });
    log.add(ev("question.returned").subtask("T1").data(back));
    assert_eq!(said(&log, Lang::Zh), all("等你审批", Tone::Amber));
}

/// Once the run is over the lead's line says how it ended, not what it was last at.
#[test]
fn a_run_that_is_over_leaves_nobody_at_anything() {
    let asks = |log: &mut Log| {
        let d = json!({ "tool": "janus.ask", "callId": "c1", "args": { "question": "发不发？" } });
        log.add(ev("tool.started").actor("lead").data(d));
    };
    let line = |log: &Log, l: Lang| log.view_in(l, true, &snapshot()).members[0].line.clone();
    let mut log = goal_run();
    asks(&mut log);
    assert_eq!(line(&log, Lang::Zh), "正在提问");
    for (end, zh, en) in [
        ("run.cancelled", "已停止", "Stopped"),
        ("run.failed", "没有做成", "Did not finish"),
        ("run.interrupted", "已中断", "Interrupted"),
        ("run.delivered", "已交付", "Delivered"),
    ] {
        let mut log = goal_run();
        asks(&mut log);
        log.add(ev(end).actor("lead").data(json!({ "summary": "好了" })));
        assert_eq!((line(&log, Lang::Zh).as_str(), line(&log, Lang::En).as_str()), (zh, en), "{end}");
    }
}

/// An agent may have several requests out at once: each has its card, and it waits until the last is settled,
/// whichever is answered first and whatever it runs beside them.
#[test]
fn two_requests_out_at_once_are_both_shown() {
    let mut log = goal_run();
    let ask = |key: &str| {
        ev("approval.requested").actor("researcher").subtask("T1").attempt(1).data(json!({ "key": key, "title": key }))
    };
    let row = |log: &Log| {
        let v = log.view_in(Lang::Zh, true, &snapshot());
        (v.members[1].phase, v.cards.iter().map(|c| c.key.clone()).collect::<Vec<_>>())
    };
    log.add(ask("a-1"));
    log.add(ask("a-2"));
    log.add(ev("tool.started").actor("researcher").subtask("T1").attempt(1).text("ls docs").data(json!({
        "callId": "c3", "tool": "execute", "live": true,
    })));
    assert_eq!(row(&log), (MemberStatus::WaitingForApproval, vec!["a-1".into(), "a-2".into()]));
    assert_eq!(log.view().capsule.text, "2 件待处理");
    log.add(ev("approval.denied").actor("user").subtask("T1").attempt(1).data(json!({ "key": "a-2" })));
    assert_eq!(row(&log), (MemberStatus::WaitingForApproval, vec!["a-1".into()]), "the other still waits");
    assert_eq!(log.state().subtasks[0].status, SubtaskShown::WaitingForApproval);
    log.add(ev("approval.granted").actor("user").subtask("T1").attempt(1).data(json!({ "key": "a-1" })));
    assert_eq!(row(&log), (MemberStatus::RunningTool, vec![]));
    assert_eq!(log.state().subtasks[0].status, SubtaskShown::Running);
}

/// The call a member is in reads as its agent words it now, from the open session; the log alone says what it
/// was called when it started.
#[test]
fn a_member_shows_the_call_its_session_is_in() {
    let mut log = goal_run();
    log.add(ev("tool.started").actor("researcher").subtask("T1").attempt(1).text("Terminal").data(json!({
        "callId": "c1", "tool": "execute", "live": true,
    })));
    let mut words = Words::of(Lang::Zh, &snapshot(), jiff::tz::TimeZone::system());
    let row = |log: &Log, words: &Words| {
        let v = fold(&log.events).view(true, false, words, Layout::default());
        (v.members[1].phase, v.members[1].line.clone())
    };
    assert_eq!(row(&log, &words).0, MemberStatus::RunningTool);
    words.now = vec![Now {
        session: SessionKey::subtask("T1"),
        member: "researcher".into(),
        heard: 5,
        context: None,
        call: Some(InCall { id: "c1".into(), phase: MemberStatus::RunningTest, title: "cargo test".into() }),
        steers: true,
    }];
    let (phase, line) = row(&log, &words);
    assert!(phase == MemberStatus::RunningTest && line.contains("cargo test"), "{line}");
    log.add(ev("approval.requested").actor("researcher").subtask("T1").attempt(1).data(json!({ "key": "a-1" })));
    assert_eq!(row(&log, &words).0, MemberStatus::WaitingForApproval, "what it asked comes first");
}
