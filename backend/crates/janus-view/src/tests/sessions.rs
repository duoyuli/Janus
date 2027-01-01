//! Each conversation's events and composer, as the app's session tests had them (`chatSession`,
//! `agentSession`, `subtaskSession`, `SessionComposer`).

use super::super::sessions::{self, Composer, ControlsState, Drawn, SessionView, member_key};
use super::super::turns::Row;
use std::collections::{BTreeMap, HashMap};

/// The conversations of a state alone, without their events' rows.
fn sessions(st: &RunState, live: bool, replaying: bool) -> BTreeMap<String, SessionView> {
    let none = HashMap::new();
    let counts = |_: i64, _: usize| (0, 0);
    sessions::sessions(
        st,
        live,
        replaying,
        &Drawn {
            asked: &Default::default(),
            events: &none,
            counts: &counts,
            news: &[],
            lang: Lang::Zh,
            detail: false,
            reports: false,
            member: &|id| id.to_string(),
            words: &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC),
            clock: &janus_base::text::Clock { now: 0, zone: jiff::tz::TimeZone::UTC },
            stopped: None,
            only: None,
        },
    )
}
use super::*;

/// The conversation `key` of `log` at its end: `live` in the service's memory, or `replaying`.
fn session(log: &Log, key: &str, live: bool, replaying: bool) -> SessionView {
    fold(&log.events)
        .view(live, replaying, &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system()), Layout::default())
        .sessions[key]
        .clone()
}

/// Under a Loop's conversation the field names who hears it, as the page signs what they say: not the Loop, whose title may be
/// the whole of what it is to do.
#[test]
fn a_loops_composer_names_who_hears_it() {
    let mut log = chat_opened();
    log.events[0].data.as_mut().unwrap()["kind"] = json!("loop");
    let members = json!({ "members": [{ "id": "lead", "name": "项目主控", "lead": true }] });
    let field = |l: Lang, live: bool| {
        let mut words = Words::of(l, &members, jiff::tz::TimeZone::UTC);
        words.title = "看看有没有对不上的账".into();
        let v = fold(&log.events).view(live, false, &words, Layout::default());
        v.sessions["member:lead"].mode.placeholder.clone()
    };
    assert_eq!(field(Lang::Zh, true), "发消息给项目主控");
    assert_eq!(field(Lang::En, true), "Message 项目主控");
    assert_eq!(field(Lang::Zh, false), "发送后重新打开和项目主控的会话");
    assert_eq!(field(Lang::En, false), "Sending reopens the session with 项目主控");
}

/// A chat's composer: a plain message while the session waits, cutting in while it works, and a
/// message that reopens it once the session is gone, whatever ended it.
#[test]
fn a_chat_always_takes_the_next_message() {
    let mut log = chat_opened();
    let idle = session(&log, "member:lead", true, false);
    assert!(idle.open && idle.idle && idle.chat && idle.converse);
    assert_eq!(idle.composer, Composer::Converse);
    assert_eq!(session(&log, "member:lead", true, true).composer, Composer::Replay);

    log.add(
        ev("user.message")
            .actor("user")
            .to("lead")
            .text("再来")
            .data(json!({ "id": "m2", "text": "再来", "delivery": "pending" })),
    );
    log.add(ev("message.routed").to("lead").data(json!({ "id": "m2", "delivery": "prompt" })));
    let working = session(&log, "member:lead", true, false);
    assert_eq!(working.composer, Composer::Managed);
    assert!(working.chat, "a chat at work offers to stop the turn or add to it, never a takeover");
    // The line that the agent is at it is the detail level's; the summary says so on the turn's line.
    assert!(working.busy && !working.working);
    let detail = fold(&log.events)
        .view(
            true,
            false,
            &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system()),
            Layout { detail: true, ..Layout::default() },
        )
        .sessions["member:lead"]
        .clone();
    assert!(detail.busy && detail.working);

    // Stopping the turn: the chat waits for the next message, not in a takeover.
    log.add(ev("session.interrupted").actor("user").to("lead").text("停止 研究员 这一轮"));
    log.add(
        ev("member.status")
            .actor("lead")
            .text("这一轮已结束，等待你的消息")
            .data(json!({ "status": "waiting_for_input" })),
    );
    let stopped = session(&log, "member:lead", true, false);
    assert!(!stopped.human);
    assert_eq!(stopped.composer, Composer::Converse);

    log.add(ev("run.interrupted").text("编排器重启"));
    let closed = session(&log, "member:lead", false, false);
    assert!(!closed.open);
    assert_eq!(closed.composer, Composer::Converse, "not「从中断处继续」: sending reopens it");

    log.add(
        ev("member.status")
            .actor("lead")
            .text("恢复了之前的会话")
            .data(json!({ "status": "thinking", "session": "s1", "mode": "chat" })),
    );
    log.add(ev("run.failed").text("对话的会话结束了").data(json!({ "error": "Agent 进程已退出" })));
    assert_eq!(session(&log, "member:lead", false, false).composer, Composer::Converse);
}

/// A chat's changed files, each once over all its turns: every change to it, the lines added up,
/// the one changed last first. A goal's sessions list none: its own diff has them.
#[test]
fn a_chats_changed_files_are_listed_once() {
    let edit = |log: &mut Log, path: &str, old: &str, new: &str| {
        log.add(ev("tool.call").actor("lead").data(json!({
            "callId": format!("c{}", log.events.len()), "tool": "edit", "input": path, "status": "completed",
            "diffs": [{ "path": path, "old": old, "new": new }],
        })));
        log.events.last().unwrap().seq
    };
    let mut log = chat_opened();
    let first = edit(&mut log, "/c/a.md", "", "一\n二");
    let other = edit(&mut log, "/c/b.md", "", "一");
    log.add(
        ev("user.message")
            .actor("user")
            .to("lead")
            .text("再改")
            .data(json!({ "id": "m2", "text": "再改", "delivery": "pending" })),
    );
    log.add(ev("message.delivered").to("lead").data(json!({ "ids": ["m2"] })));
    let second = edit(&mut log, "/c/a.md", "二", "三");
    log.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input" })));
    let lead = session(&log, "member:lead", true, false);
    let turns = lead.rows.iter().filter(|r| matches!(r, super::super::turns::Row::Edits { .. })).count();
    assert_eq!(turns, 2, "in two turns");
    let files: Vec<_> = lead
        .edited
        .iter()
        .map(|f| (f.path.as_str(), f.added, f.removed, f.changes.iter().map(|c| c.seq).collect::<Vec<_>>()))
        .collect();
    assert_eq!(files, [("/c/a.md", 3, 1, vec![first, second]), ("/c/b.md", 1, 0, vec![other])]);

    let mut goal = Log::default();
    goal.add(ev("run.created").actor("user").data(json!({ "kind": "goal", "workdir": "/c" })));
    edit(&mut goal, "/c/a.md", "", "一");
    assert!(session(&goal, "member:lead", true, false).edited.is_empty());
}

/// A chat just started: its session is still opening, and the person can already write the first
/// message, which waits for it.
#[test]
fn a_new_chat_takes_the_first_message_while_it_opens() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "workdir": "/c", "git": false })));
    let mut st = log.state();
    st.run.status = Some(RecordStatus::Starting);
    let s = &sessions(&st, true, false)["member:lead"];
    assert!(s.open && s.idle);
    assert_eq!(s.composer, Composer::Converse);
}

/// A chat's controls are there whenever it is looked at (issue #12): switchable while its session
/// is open, greyed with their last values while it is closed and opening again; never while
/// replaying, nor once the chat is stopped. A goal's lead shows them only while live.
#[test]
fn a_chats_controls_stay_and_grey_while_its_session_opens() {
    let mut log = chat_opened();
    assert_eq!(session(&log, "member:lead", true, false).controls_state, ControlsState::Ready);
    assert_eq!(session(&log, "member:lead", true, true).controls_state, ControlsState::Hidden, "a past position");

    log.add(
        ev("session.parked").actor("janus").to("lead").text("同时开着的对话满了").data(json!({ "reason": "chats" })),
    );
    log.add(ev("run.interrupted").text("关掉 Agent 进程"));
    assert_eq!(session(&log, "member:lead", false, false).controls_state, ControlsState::Opening, "closed: greyed");
    // Opening it again: in memory, its record still says interrupted until the session is open.
    assert_eq!(session(&log, "member:lead", true, false).controls_state, ControlsState::Opening);
    log.add(
        ev("member.status")
            .actor("lead")
            .text("恢复了之前的会话")
            .data(json!({ "status": "thinking", "session": "s1", "mode": "chat" })),
    );
    assert_eq!(session(&log, "member:lead", true, false).controls_state, ControlsState::Ready, "open again");

    log.add(ev("run.cancelled").actor("user").text("停止对话"));
    assert_eq!(session(&log, "member:lead", false, false).controls_state, ControlsState::Hidden, "stopped");

    let goal = RunState {
        run: RunInfo { status: Some(RecordStatus::Interrupted), ..RunInfo::default() },
        ..RunState::default()
    };
    assert_eq!(sessions(&goal, false, false)["member:lead"].controls_state, ControlsState::Hidden, "not a chat");
}

/// A chat Janus closed between turns (idle, put in a project) was not cut off by a restart, and says
/// nothing of one; one a restart did cut off does, also after it had been closed before.
#[test]
fn only_a_chat_a_restart_cut_off_says_so() {
    let note = |log: &Log| log.view_in(Lang::Zh, false, &json!({})).resume_note;
    let mut log = chat_opened();
    log.add(ev("session.parked").actor("janus").to("lead").data(json!({ "reason": "project" })));
    assert_eq!(log.state().run.status, Some(RecordStatus::Interrupted));
    assert_eq!(note(&log), None);
    log.add(ev("member.status").actor("lead").data(json!({ "status": "thinking", "session": "s1", "mode": "chat" })));
    log.add(ev("run.interrupted").actor("janus").data(json!({ "after": "person" })));
    assert!(note(&log).is_some_and(|n| n.starts_with("Janus 服务重启")));
}

/// A goal run whose lead can lead no more says so, and who can, wherever its page would have the person go on:
/// over the run, in the composers, in what was open when Janus paused it. Live, or a chat, nothing of it shows.
#[test]
fn a_run_whose_lead_can_lead_no_more_asks_for_nothing() {
    let on = |kind: &str| {
        json!({ "members": [
        { "id": "lead", "name": "队长", "lead": true, "kind": kind }, { "id": "m1", "name": "开发", "kind": "codex" },
    ] })
    };
    let of = |last: janus_model::testkit::E| {
        let mut log = Log::default();
        log.add(ev("run.created").data(json!({ "kind": "goal", "workdir": "/w", "git": false })));
        log.add(ev("member.status").actor("lead").data(json!({ "status": "thinking", "session": "s1" })));
        log.add(last);
        log
    };
    let why = "负责人用的是 Grok，Grok 不能再担任负责人";
    for (last, over) in [
        (ev("run.interrupted").actor("janus").data(json!({ "after": "goes_on" })), true),
        (ev("run.interrupted").actor("janus").data(json!({ "after": "paused" })), true),
        (ev("run.failed").actor("janus").data(json!({ "error": "断了" })), true),
        (ev("run.delivered").actor("janus").data(json!({ "summary": "好了" })), false),
    ] {
        let log = of(last);
        let view = log.view_in(Lang::Zh, false, &on("grok"));
        assert_eq!(view.resume_note.as_ref().is_some_and(|n| n.contains(why)), over, "{:?}", view.resume_note);
        let mode = &view.sessions["member:lead"].mode;
        assert_eq!((mode.enabled, mode.buttons.len()), (false, 0), "{mode:?}");
        assert!(mode.placeholder.contains("Grok 不能再担任负责人"), "{mode:?}");
        let codex = log.view_in(Lang::Zh, false, &on("codex"));
        assert!(codex.sessions["member:lead"].mode.enabled);
        assert!(!codex.resume_note.unwrap_or_default().contains("不能再担任"));
        assert!(log.view_in(Lang::Zh, true, &on("grok")).sessions["member:lead"].mode.enabled, "at work");
    }
    let mut chat = chat_opened();
    chat.add(ev("run.interrupted").actor("janus").data(json!({ "after": "person" })));
    let view = chat.view_in(Lang::Zh, false, &on("grok"));
    assert!(view.sessions["member:lead"].mode.enabled && view.resume_note.unwrap().starts_with("Janus 服务重启"));
}

/// Where the failure of one person's session is told, it says first that the session ended, and for a
/// Loop when it goes on. A team's run says only what went wrong.
#[test]
fn a_failed_session_says_that_it_ended() {
    let said = |kind: &str, reason: &str| {
        let mut log = Log::default();
        log.add(ev("run.created").data(json!({ "kind": kind, "workdir": "/w", "git": false })));
        log.add(ev("run.failed").data(json!({ "error": "claude 退出了", "reason": reason })));
        log.view_in(Lang::Zh, false, &json!({})).state.run.problem.expect("what went wrong").context
    };
    assert_eq!(said("chat", "session_ended").as_deref(), Some("会话已结束"));
    assert_eq!(said("loop", "session_ended").as_deref(), Some("会话已结束，下次开工时再接上"));
    assert_eq!(said("goal", "failed"), None);
    // One that could not be gone back into did not end.
    assert_eq!(said("chat", "not_reopened").as_deref(), Some("没能回到原来的会话，它还在"));
    assert_eq!(said("loop", "not_reopened").as_deref(), Some("没能回到原来的会话，它还在"));
}

/// A Loop that has stopped does not say when it goes on, wherever its session's page would: under the
/// composer, open or not, stands why, and over a failure only that the session ended.
#[test]
fn a_stopped_loops_session_says_so_and_not_when_it_goes_on() {
    let mut log = Log::default();
    log.add(ev("run.created").data(json!({ "kind": "loop", "workdir": "/w", "git": false })));
    log.add(ev("run.failed").data(json!({ "error": "claude 退出了" })));
    let said = |stopped: Option<&str>| {
        let mut words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system());
        words.loop_stopped = stopped.map(str::to_string);
        let view = fold(&log.events).view(false, false, &words, Layout::default());
        (view.sessions["member:lead"].mode.state.clone(), view.state.run.problem.unwrap().context.unwrap())
    };
    let ended = "会话已结束，下次开工时再接上".to_string();
    assert_eq!(said(None), (ended.clone(), ended));
    assert_eq!(said(Some("值班停了：没有项目主控")), ("值班停了：没有项目主控".into(), "会话已结束".into()));
}

/// Looking at a chat whose session cannot be gone back into tries again each time: why is said once, until the
/// person writes or the reason is another.
#[test]
fn a_session_not_gone_back_into_is_said_once() {
    let mut log = chat_opened();
    let fails = |log: &mut Log, error: &str| {
        log.add(ev("run.failed").data(json!({ "error": error, "reason": "not_reopened" })));
        let view = log.view_in(Lang::Zh, true, &json!({}));
        let rows = serde_json::to_value(&view.sessions["member:lead"].rows).unwrap();
        let shown = |e: &&Event| rows.as_array().unwrap().iter().any(|r| r["seq"] == e.seq);
        log.events.iter().filter(|e| e.kind == "run.failed").filter(shown).count()
    };
    assert_eq!([fails(&mut log, "signed out"), fails(&mut log, "signed out")], [1, 1]);
    assert_eq!(fails(&mut log, "timed out"), 2);
    log.add(ev("user.message").to("lead").data(json!({ "id": "m9", "text": "还在吗", "delivery": "note" })));
    assert_eq!(fails(&mut log, "timed out"), 3);
}

/// Why a chat's last turn failed stays over its composer when the chat is only opened again, and goes once a
/// turn gets through or its quota is settled; where the turn was, its line stays.
#[test]
fn why_a_turn_failed_outlives_the_session() {
    let opened = |log: &mut Log| {
        let data = json!({ "status": "thinking", "session": "s2", "mode": "chat", "note": "chat_resumed" });
        log.add(ev("member.status").actor("lead").data(data));
    };
    let problem = |log: &Log| log.view_in(Lang::Zh, true, &json!({})).state.run.problem;
    let lines = |log: &Log| {
        let view = log.view_in(Lang::Zh, true, &json!({}));
        let texts = view.lines.values().filter_map(|l| match l {
            crate::lines::Line::Note { text, .. } => Some(text.clone()),
            _ => None,
        });
        texts.filter(|t| t.starts_with('✕')).collect::<Vec<_>>()
    };
    let mut log = chat_opened();
    log.add(ev("run.failed").data(json!({ "error": "401: bad key", "reason": "session_ended" })));
    let first = problem(&log).unwrap();
    assert_eq!(first.context.as_deref(), Some("会话已结束"));

    opened(&mut log);
    let waits = json!({ "status": "waiting_for_input", "note": "session_open" });
    log.add(ev("member.status").actor("lead").data(waits));
    let again = problem(&log).expect("opened again, nothing got through yet");
    assert_eq!((again.title, again.fix), (first.title.clone(), first.fix.clone()));
    assert_eq!(again.context.as_deref(), Some("上一轮没有成功"));
    let line = lines(&log);
    assert!(line.len() == 1 && line[0].contains(&first.title) && line[0].contains(&first.fix), "{line:?}");
    log.add(ev("session.parked").actor("janus").to("lead").data(json!({ "reason": "idle" })));
    assert!(problem(&log).is_some(), "closed to free its seat");

    let mut settled = log.clone();
    settled.add(ev("quota.settled").actor("user").data(json!({ "key": "quota:a" })));
    assert!(problem(&settled).is_none());

    opened(&mut log);
    log.add(ev("member.message").actor("lead").text("好").data(json!({ "text": "好" })));
    let over = json!({ "status": "waiting_for_input", "note": "turn_over" });
    log.add(ev("member.status").actor("lead").data(over));
    assert!(problem(&log).is_none(), "a turn got through");
    assert_eq!(lines(&log), line, "the failed turn still says why");

    // A failure said right beside it is not said twice.
    let mut quota = chat_opened();
    quota.add(ev("run.failed").data(json!({ "error": "402 Insufficient Balance" })));
    quota.add(ev("quota.ran_out").actor("janus").data(json!({ "key": "quota:a", "agent": "a" })));
    let rows = session(&quota, "member:lead", false, false).rows;
    let failed = quota.events.iter().find(|e| e.kind == "run.failed").unwrap().seq;
    assert!(!rows.iter().any(|r| matches!(r, crate::turns::Row::Item { seq, .. } if *seq == failed)), "{rows:?}");
}

/// Why a turn of the lead's after its delivery came to nothing: over the composer until a turn gets through,
/// as in a chat, and where the turn was for good. The run stays delivered. What failed before the delivery
/// was dealt with, and how the goal's own session broke off is not in the conversation.
#[test]
fn a_turn_that_broke_off_after_the_delivery_says_why() {
    let said = |log: &Log| log.view_in(Lang::Zh, true, &json!({})).state.run.problem;
    let broke = |log: &mut Log, next: &str| {
        let data = json!({ "error": "Upstream request failed: Model is unavailable.", "next": next });
        log.add(ev("lead.failed").data(data));
        log.events.last().unwrap().seq
    };
    let shows = |log: &Log, seq: i64| {
        let rows = session(log, "member:lead", false, false).rows;
        rows.iter().any(|r| matches!(r, crate::turns::Row::Item { seq: s, .. } if *s == seq))
    };
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "goal": "目标", "workdir": "/tmp/x" })));
    let early = broke(&mut log, "stop");
    log.add(ev("run.failed").data(json!({ "error": "claude 退出了" })));
    log.add(ev("run.recovered").data(json!({ "status": "running" })));
    log.add(ev("run.delivered").data(json!({ "summary": "做好了" })));
    assert!(said(&log).is_none() && !shows(&log, early), "it was dealt with");

    let ask = |log: &mut Log, id: &str| {
        log.add(ev("user.message").actor("user").to("lead").data(json!({ "id": id, "text": "合并吧" })));
        log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": "prompt" })));
    };
    ask(&mut log, "a");
    let failed = broke(&mut log, "person");
    let why = said(&log).expect("why it has no reply");
    assert_eq!(why.context.as_deref(), Some("上一轮没有成功"));
    assert_eq!(log.state().run.status, Some(RecordStatus::Delivered));
    let lead = session(&log, "member:lead", false, false);
    assert!(shows(&log, failed) && lead.idle && lead.mode.enabled, "the next message goes on");

    let waits =
        |note: &str| ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input", "note": note }));
    log.add(waits("session_open"));
    assert!(said(&log).is_some(), "opened again, nothing got through yet");
    ask(&mut log, "b");
    log.add(waits("turn_over"));
    assert!(said(&log).is_none() && shows(&log, failed), "a turn got through; the failed one still says why");

    // A restart cut one off: that is all there is to say, no Agent failed.
    ask(&mut log, "c");
    log.add(ev("lead.failed").data(json!({ "next": "person", "after": "person" })));
    let cut = log.events.last().unwrap().seq;
    let why = said(&log).expect("why it has no reply");
    assert!(why.title.contains("重启") && why.fix.contains("再发一条消息"), "{why:?}");
    assert_eq!((why.context.as_deref(), why.actions.len()), (Some("上一轮没有成功"), 0));
    assert!(shows(&log, cut) && log.state().run.status == Some(RecordStatus::Delivered));
    ask(&mut log, "d");
    log.add(waits("turn_over"));
    assert!(said(&log).is_none());
}

/// A stopped chat takes no message, from the moment it is stopped: still in memory while its agent
/// exits, and after; a closed one reopens on the next message.
#[test]
fn a_stopped_chat_takes_no_message() {
    let mut log = chat_opened();
    log.add(ev("run.interrupted").text("关掉 Agent 进程"));
    let closed = session(&log, "member:lead", false, false);
    assert!(closed.converse && closed.mode.enabled, "a closed chat reopens on the next message");
    log.add(ev("run.cancelled").actor("user").text("停止对话"));
    for live in [true, false] {
        let s = session(&log, "member:lead", live, false);
        assert!(!s.converse && !s.mode.enabled, "live: {live}");
        assert_eq!(s.composer, Composer::Ended, "live: {live}");
    }
}

/// A goal's lead conversation keeps its own composer: an open lead session is still managed.
#[test]
fn a_goal_lead_is_not_a_chat() {
    let st =
        RunState { run: RunInfo { status: Some(RecordStatus::Running), ..RunInfo::default() }, ..RunState::default() };
    let lead = &sessions(&st, true, false)["member:lead"];
    assert!(!lead.chat);
    assert_eq!(lead.composer, Composer::Managed);
}

/// What the person wrote is a chat's prompt itself: it shows once, as their message.
#[test]
fn a_chat_shows_the_persons_message_not_the_prompt_carrying_it() {
    let mut log = chat_opened();
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "followup", "prompt": "再来" })));
    let s = session(&log, "member:lead", true, false);
    let shown: Vec<&str> = s.events.iter().map(|seq| log.events[*seq as usize - 1].kind.as_str()).collect();
    assert!(!shown.contains(&"session.prompt"), "{shown:?}");
    assert!(shown.contains(&"user.message") && shown.contains(&"member.message"));
    assert!(shown.contains(&"run.created"), "the run it works on opens the lead's conversation");
}

/// A Loop's and a consolidation's one session is a conversation too, with its wakes in it.
#[test]
fn a_loop_and_a_consolidation_are_conversations() {
    for kind in ["loop", "consolidation"] {
        let mut log = Log::default();
        log.add(ev("run.created").actor("user").data(json!({ "kind": kind, "workdir": "/repo", "git": false })));
        log.add(ev("loop.woke").data(json!({ "reason": "manual", "n": 1 })));
        log.add(ev("member.message").actor("lead").data(json!({ "text": "看过了" })));
        log.add(ev("loop.slept").data(json!({ "until": null, "reason": null, "summary": "看过了" })));
        log.add(ev("loop.failed").text("没能醒来"));
        let s = session(&log, "member:lead", true, false);
        assert!(s.chat && s.converse, "{kind}");
        assert_eq!(s.events, [1, 2, 3, 4, 5], "{kind}: the run's start and each wake are in the lead's conversation");
    }
    // Why its next session is a new one, or goes on otherwise, is in it too.
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "loop", "workdir": "/repo", "git": false })));
    log.add(ev("loop.handed_over").actor("janus").text("换了"));
    log.add(ev("loop.retuned").actor("janus").text("接着"));
    assert_eq!(session(&log, "member:lead", true, false).events, [1, 2, 3]);
}

/// After delivery the lead's session is a regular conversation, not a closed one; other agents
/// stay closed; a stopped run is no conversation.
#[test]
fn a_delivered_lead_stays_in_conversation() {
    let mut st = RunState::default();
    st.run.goal = "目标".into();
    st.members.insert("m1".into(), MemberView::default());
    let at = |st: &RunState, member: &str| sessions(st, false, false)[&format!("member:{member}")].converse;
    st.run.status = Some(RecordStatus::Delivered);
    assert!(at(&st, "lead"));
    assert!(!at(&st, "m1"));
    st.run.status = Some(RecordStatus::Cancelled);
    assert!(!at(&st, "lead"));
}

/// Replaying a delivered or interrupted run shows its sessions read-only: the composer the live
/// run offers there is not offered at a replayed position.
#[test]
fn replayed_sessions_take_no_messages() {
    let mut st = RunState::default();
    st.run.goal = "目标".into();
    st.run.status = Some(RecordStatus::Delivered);
    assert_eq!(
        sessions(&st, false, false)["member:lead"].composer,
        Composer::Converse,
        "a historical run reopens on send"
    );
    assert_eq!(sessions(&st, false, true)["member:lead"].composer, Composer::Replay);
    st.run.status = Some(RecordStatus::Interrupted);
    assert_eq!(sessions(&st, false, false)["member:lead"].composer, Composer::Interrupted);
    assert_eq!(sessions(&st, false, true)["member:lead"].composer, Composer::Replay);
}

/// A subtask's conversation is its attempts: open while its session is, the person holding it after a
/// takeover, and a conflict found by another subtask's edit shows in both.
#[test]
fn a_subtasks_conversation_follows_its_session() {
    let mut log = goal_run();
    let s = session(&log, "subtask:T1", true, false);
    assert!(s.open && !s.human && !s.idle);
    assert_eq!(s.composer, Composer::Managed);
    assert_eq!(
        session(&log, "subtask:T2", true, false).composer,
        Composer::Ended,
        "a subtask not started takes nothing"
    );

    log.add(ev("session.taken_over").actor("user").to("researcher").subtask("T1"));
    let held = session(&log, "subtask:T1", true, false);
    assert!(held.human);
    assert_eq!(held.composer, Composer::Human);

    log.add(ev("subtask.conflict").actor("janus").subtask("T2").data(json!({ "other": "T1", "paths": ["calc.py"] })));
    let conflict = log.events.len() as i64;
    assert!(session(&log, "subtask:T1", true, false).events.contains(&conflict), "the other subtask shows it");
    assert!(session(&log, "subtask:T2", true, false).events.contains(&conflict));

    log.add(ev("run.interrupted"));
    let s = session(&log, "subtask:T1", false, false);
    assert!(!s.open);
    assert_eq!(s.composer, Composer::Interrupted, "sending resumes a run stopped part-way");
}

/// An agent's conversation is everything it did or was told in the run, and its turn follows the
/// same rule as a subtask's session; with no open session a message waits for its next one.
#[test]
fn an_agents_conversation_is_what_it_did_in_the_run() {
    let mut log = goal_run();
    log.add(ev("member.message").actor("researcher").subtask("T1").data(json!({ "text": "读完了" })));
    log.add(ev("member.status").actor("researcher").subtask("T1").data(json!({ "status": "thinking" })));
    let s = session(&log, "member:researcher", true, false);
    let shown: Vec<&str> = s.events.iter().map(|seq| log.events[*seq as usize - 1].kind.as_str()).collect();
    assert_eq!(shown, ["attempt.started", "member.message"], "a status without an idle turn is not shown");
    assert!(s.open, "its subtask's session is open");
    log.add(ev("subtask.succeeded").subtask("T1").data(json!({ "summary": "x" })));
    let done = session(&log, "member:researcher", true, false);
    assert!(!done.open);
    assert_eq!(done.composer, Composer::Leave);
}

/// A delivery ends the lead's turn for the review and for its composer alike, before the status
/// that says so arrives: one fold of the lead's turn answers both.
#[test]
fn a_delivery_ends_the_leads_turn_for_the_review_and_the_composer() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "mode": "goal", "goal": "上线支付页" })));
    log.add(ev("run.status").data(json!({ "status": "running" })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "开始" })));
    log.add(ev("run.delivered").data(json!({ "headline": "做完了" })));
    let lead = session(&log, "member:lead", true, false);
    assert!(lead.idle && !lead.human, "the composer sends a plain message");
    let review = fold(&log.events)
        .view(true, false, &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system()), Layout::default())
        .review
        .unwrap();
    assert_eq!(review.stage, crate::review::ReviewStage::Delivered);
}

/// While the agent tries a failed model request again, its turn says so at once, with the reason in the
/// person's words and the agent's own on hover; not once it got through, nor in the conversation itself.
#[test]
fn a_running_turn_says_that_it_tries_a_request_again() {
    let mut log = goal_run();
    let retrying = |data: Value| ev("session.retrying").actor("researcher").subtask("T1").attempt(1).data(data);
    let rows = |log: &Log| session(log, "subtask:T1", true, false).rows.len();
    let before = rows(&log);
    let reason = "unexpected status 503 Service Unavailable: overloaded";
    log.add(retrying(json!({ "step": "Reconnecting... 2/5", "reason": reason, "agentName": "Codex" })));
    let quiet = session(&log, "subtask:T1", true, false).quiet.unwrap();
    assert_eq!((quiet.since, quiet.from), (log.last_ts(), log.last_ts()), "at once");
    assert_eq!(quiet.text, "正在重试：Codex 的服务商暂时出了问题");
    assert_eq!(quiet.help, format!("Reconnecting... 2/5\n{reason}"));
    log.add(retrying(json!({ "step": "Reconnecting... 3/5", "reason": "stream closed early", "agentName": "Codex" })));
    assert_eq!(session(&log, "subtask:T1", true, false).quiet.unwrap().text, "正在重试：stream closed early");
    assert_eq!(rows(&log), before, "beside the conversation, not in it");
    assert!(session(&log, "subtask:T1", false, false).quiet.is_none(), "not in a run that is not going on");
    log.add(retrying(json!({ "over": true })));
    assert_eq!(session(&log, "subtask:T1", true, false).quiet.unwrap().text, "没有新输出");
}

/// An agent making room in its context: its turn says so at once, and a line across the conversation says how
/// it went, one line for all it says of one; nothing of it waits for a turn that is over.
#[test]
fn a_compaction_is_a_line_across_the_conversation() {
    let mut log = goal_run();
    let told = |data: Value| ev("session.compaction").actor("researcher").subtask("T1").attempt(1).data(data);
    let lines = |log: &Log, live: bool, lang: Lang| -> Vec<(String, Option<String>)> {
        let words = Words::of(lang, &json!({}), jiff::tz::TimeZone::system());
        let v = fold(&log.events).view(live, false, &words, Layout::default());
        let rows = v.sessions["subtask:T1"].rows.iter().filter_map(|r| match r {
            crate::turns::Row::Item { seq, fold: false, .. } => v.lines.get(seq),
            _ => None,
        });
        rows.filter_map(|l| match l {
            crate::lines::Line::Divider { text, sub, .. } => Some((text.clone(), sub.clone())),
            _ => None,
        })
        .collect()
    };
    let said = |text: &str| vec![(text.to_string(), None)];
    log.add(told(json!({ "state": "in_progress" })));
    let first = log.events.last().unwrap().seq;
    let quiet = session(&log, "subtask:T1", true, false).quiet.unwrap();
    assert_eq!((quiet.from, quiet.text.as_str()), (log.last_ts(), "正在压缩上下文"), "at once");
    assert_eq!(lines(&log, true, Lang::Zh), said("正在压缩上下文"));
    assert_eq!(lines(&log, false, Lang::Zh), said("上下文没有压缩完"), "Janus was stopped in it");
    log.add(told(json!({ "state": "completed", "of": first })));
    assert_eq!(session(&log, "subtask:T1", true, false).quiet.unwrap().text, "没有新输出");
    assert_eq!(lines(&log, true, Lang::Zh), said("已压缩上下文"));
    log.add(told(json!({ "state": "completed", "of": first, "before": 13219, "after": 3405 })));
    assert_eq!(lines(&log, false, Lang::En), said("Context compacted · 13.2K → 3.4K tokens"));
    log.add(told(json!({ "state": "failed", "error": "Model request failed:\noverloaded" })));
    let failed = ("上下文没有压缩成功".to_string(), Some("Model request failed: overloaded".to_string()));
    assert_eq!(lines(&log, true, Lang::Zh), [said("已压缩上下文 · 13.2K → 3.4K tokens"), vec![failed]].concat());
}

/// A permission mode a session took as it opened is not offered for switching beside its conversation, and
/// is before a chat starts.
#[test]
fn a_mode_taken_at_opening_is_not_switched() {
    let choices = json!([{ "value": "ask", "name": "Ask" }, { "value": "always-approve", "name": "Always-approve" }]);
    let options = json!({ "controls": [{
        "id": "mode", "name": "Mode", "category": "mode", "type": "select", "via": "opening", "permission": true,
        "current": "ask", "options": choices,
    }] });
    let mut log = chat_opened();
    log.add(ev("session.controls").actor("lead").data(options.clone()));
    assert!(session(&log, "member:lead", true, false).controls.is_empty());
    let start = crate::session_controls(&options, Lang::Zh);
    assert_eq!((start.len(), start[0].label.as_str()), (1, "模式：Ask"));
}

/// A running turn says, from `QUIET_AFTER_MS` after its newest event, that nothing new has come;
/// not while it waits on the person, nor once it is no longer running.
#[test]
fn a_running_turn_says_when_it_has_gone_quiet() {
    let mut log = goal_run();
    log.add(ev("member.message").actor("researcher").subtask("T1").attempt(1).data(json!({ "text": "在看" })));
    let at_work = session(&log, "subtask:T1", true, false);
    assert!(at_work.busy);
    let quiet = at_work.quiet.expect("a running turn counts its quiet");
    assert_eq!(quiet.since, log.last_ts(), "counted from its newest event");
    assert_eq!(quiet.from, quiet.since + sessions::QUIET_AFTER_MS);
    assert_eq!(quiet.text, "没有新输出");
    assert!(session(&log, "subtask:T1", true, true).quiet.is_none(), "a past position is not running");
    assert!(session(&log, "subtask:T1", false, false).quiet.is_none(), "nor a run out of the service's memory");
    log.add(ev("approval.requested").actor("researcher").subtask("T1").attempt(1).data(json!({ "key": "a-1" })));
    assert!(
        session(&log, "subtask:T1", true, false).quiet.is_none(),
        "waiting on the person is not the agent's silence"
    );
}

/// The agent's lines in conversation `key`: its line once over, `running since …` while it goes on.
fn heads(v: &RecordView, key: &str) -> Vec<String> {
    let head = |r: &Row| match r {
        Row::Head { running: true, start, .. } => Some(format!("running since {start}")),
        Row::Head { summary, .. } => Some(summary.clone()),
        _ => None,
    };
    v.sessions[key].rows.iter().filter_map(head).collect()
}

/// Sent back to do again, a subtask's finished turn stays finished, with what it did not get done; the new
/// attempt has its own line from its start on, before the agent did anything in it.
#[test]
fn a_new_attempt_leaves_the_finished_turn_finished() {
    let mut log = goal_run();
    let work = |kind: &str, d: Value| ev(kind).actor("researcher").subtask("T1").data(d);
    let refused = json!({ "tool": "janus.ask", "callId": "c1", "args": { "question": "" }, "status": "failed" });
    log.add(work("tool.completed", refused));
    log.add(work("member.message", json!({ "text": "列好了。" })));
    log.add(ev("subtask.succeeded").subtask("T1").attempt(1).data(json!({ "summary": "列好了" })));
    let key = crate::sessions::subtask_key("T1");
    let over = heads(&log.view(), &key);
    assert_eq!(over.len(), 1);
    assert!(over[0].starts_with("工作了"), "{over:?}");
    let not_done = |v: &RecordView| {
        let lines = v.sessions[&key].rows.iter().filter(|r| matches!(r, Row::Item { fold: false, .. }));
        lines.count()
    };
    assert_eq!(not_done(&log.view()), 1);

    log.add(ev("attempt.started").to("researcher").subtask("T1").attempt(2).data(json!({ "session": "s1" })));
    let start = log.events.last().unwrap().ts;
    let running = [over[0].clone(), format!("running since {start}")];
    for next in ["", "session.prompt", "member.thought"] {
        if next == "session.prompt" {
            let d = json!({ "channel": "collaboration", "prompt": "协作约定" });
            log.add(ev(next).to("researcher").subtask("T1").data(d));
        } else if !next.is_empty() {
            log.add(work(next, json!({ "text": "先看哪里不对" })));
        }
        let v = log.view();
        assert_eq!((heads(&v, &key), not_done(&v)), (running.to_vec(), 1), "after {next:?}");
        assert_eq!(heads(&v, &member_key("researcher")), running, "the member's own conversation too");
    }
}

/// A collaborator that asked is not at work until it is answered; then a new turn counts from the answer. The
/// lead's turn that gave the answer goes on as one.
#[test]
fn a_collaborator_that_asked_waits_and_goes_on_from_the_answer() {
    let mut log = goal_run();
    let work = |kind: &str, d: Value| ev(kind).actor("researcher").subtask("T1").data(d);
    log.add(work("member.message", json!({ "text": "要先定一件事。" })));
    let asked = json!({ "key": "q1", "question": "上限多少？", "options": [], "blocking": true });
    log.add(work("question.asked", asked).to("lead"));
    let key = crate::sessions::subtask_key("T1");
    let v = log.view();
    let over = heads(&v, &key);
    assert_eq!((over.len(), v.sessions[&key].busy), (1, false), "{over:?}");
    assert!(over[0].starts_with("工作了"), "{over:?}");

    log.add(ev("member.message").actor("lead").data(json!({ "text": "我来定。" })));
    let answer = json!({ "key": "q1", "answer": "1 万" });
    log.add(ev("question.answered").actor("lead").subtask("T1").to("researcher").data(answer));
    let start = log.events.last().unwrap().ts;
    log.add(ev("member.thought").actor("lead").data(json!({ "text": "继续等" })));
    let running = [over[0].clone(), format!("running since {start}")];
    let v = log.view();
    assert_eq!((heads(&v, &key), v.sessions[&key].busy), (running.to_vec(), true));
    assert_eq!(heads(&v, &member_key("lead")).len(), 1, "one turn of the lead's");
    log.add(work("member.message", json!({ "text": "按 1 万写。" })));
    assert_eq!(heads(&log.view(), &key), running);
}

/// Told something that is no answer, a collaborator that asked reads it in a turn of its own and then waits for
/// the answer as before. One answered during that turn is at work.
#[test]
fn a_collaborator_told_something_meanwhile_waits_for_its_answer_again() {
    let mut log = goal_run();
    let work = |kind: &str, d: Value| ev(kind).actor("researcher").subtask("T1").data(d);
    let asked = json!({ "key": "q1", "question": "上限多少？", "options": [], "blocking": true });
    log.add(work("question.asked", asked).to("lead"));
    let keys = [crate::sessions::subtask_key("T1"), member_key("researcher")];
    let at_it = |log: &Log| -> Vec<bool> {
        let v = log.view();
        let running = |key: &String| heads(&v, key).last().is_some_and(|h| h.starts_with("running"));
        keys.iter().map(|k| (running(k), v.sessions[k].busy)).inspect(|(r, b)| assert_eq!(r, b)).map(|b| b.0).collect()
    };
    let told = |log: &mut Log, id: &str| {
        let d = json!({ "id": id, "text": "文件名带月份", "delivery": "pending" });
        log.add(ev("user.message").actor("lead").to("researcher").subtask("T1").data(d));
        let d = json!({ "id": id, "delivery": "prompt" });
        log.add(ev("message.routed").to("researcher").subtask("T1").data(d));
    };
    let waits = json!({ "status": "waiting_for_member", "note": "still_asking" });
    assert_eq!(at_it(&log), [false, false]);
    told(&mut log, "m1");
    log.add(work("member.message", json!({ "text": "知道了，还等上限。" })));
    assert_eq!(at_it(&log), [true, true], "it reads it");
    log.add(work("member.status", waits.clone()));
    assert_eq!(at_it(&log), [false, false], "and waits again");
    assert_eq!(log.state().subtask("T1").unwrap().status, SubtaskShown::WaitingForInput);

    // The answer came as it was reading the next one: what it said of waiting is out of date.
    told(&mut log, "m2");
    let answer = json!({ "key": "q1", "answer": "1 万" });
    log.add(ev("question.answered").actor("lead").subtask("T1").to("researcher").data(answer));
    log.add(work("member.status", waits));
    assert_eq!(at_it(&log), [true, true]);
}

/// A question passed on to the person waits for them still once its collaborator has gone over something it was told
/// meanwhile; one the lead has to answer waits for the lead.
#[test]
fn a_question_escalated_still_waits_for_the_person() {
    for (escalated, waits) in [(true, MemberStatus::WaitingForInput), (false, MemberStatus::WaitingForMember)] {
        let mut log = goal_run();
        let work = |kind: &str, d: Value| ev(kind).actor("researcher").subtask("T1").data(d);
        let asked = json!({ "key": "q1", "question": "上限多少？", "options": [], "blocking": true });
        log.add(work("question.asked", asked).to("lead"));
        if escalated {
            log.add(
                ev("question.escalated").actor("lead").subtask("T1").data(json!({ "key": "q1", "reason": "拿不准" })),
            );
        }
        let phase = |log: &Log| log.state().members["researcher"].phase;
        assert_eq!(phase(&log), waits);
        let d = json!({ "id": "m1", "text": "文件名带月份", "delivery": "pending" });
        log.add(ev("user.message").actor("lead").to("researcher").subtask("T1").data(d));
        let d = json!({ "id": "m1", "delivery": "prompt" });
        log.add(ev("message.routed").to("researcher").subtask("T1").data(d));
        log.add(work("member.message", json!({ "text": "知道了，还等上限。" })));
        log.add(work("member.status", json!({ "status": "waiting_for_member", "note": "still_asking" })));
        assert_eq!(phase(&log), waits, "escalated: {escalated}");
    }
}

/// The lead does a critique itself: at it from the attempt's start on, below its own turn that is over, and done
/// once the critique is. Its own turn, waiting in a call meanwhile, goes on.
#[test]
fn a_subtask_the_lead_does_itself_ends_with_its_own_session() {
    for waiting in [false, true] {
        let mut log = Log::default();
        let lead = |kind: &str, d: Value| ev(kind).actor("lead").data(d);
        log.add(ev("run.created").actor("user").data(json!({ "mode": "goal", "goal": "挑错", "workdir": "/tmp/x" })));
        let critique = json!([{ "id": "C1", "title": "挑错", "member": "lead", "deps": [] }]);
        log.add(lead("orchestration.accepted", json!({ "subtasks": critique })));
        log.add(lead("member.message", json!({ "text": "分好工了。" })));
        let own = log.events.last().unwrap().ts;
        if !waiting {
            log.add(lead("member.status", json!({ "status": "waiting_for_input" })));
            assert!(!log.view().sessions["member:lead"].busy);
        }
        log.add(ev("attempt.started").to("lead").subtask("C1").attempt(1).data(json!({ "session": "c1" })));
        let start = log.events.last().unwrap().ts;
        let v = log.view();
        assert!(v.sessions["member:lead"].busy);
        let rows = &v.sessions["member:lead"].rows;
        let started = rows.iter().rposition(|r| matches!(r, Row::Post { .. }));
        let at_it = rows.iter().rposition(|r| matches!(r, Row::Head { running: true, .. }));
        assert_eq!(started < at_it, !waiting, "that it started stands above what it is at: {rows:?}");
        let now = heads(&v, "member:lead");
        let running = if waiting { own } else { start };
        assert_eq!(now.last(), Some(&format!("running since {running}")), "{now:?}");

        log.add(ev("member.message").actor("lead").subtask("C1").data(json!({ "text": "没有问题。" })));
        assert_eq!(heads(&log.view(), "member:lead").iter().filter(|h| h.starts_with("running")).count(), 1);
        log.add(ev("subtask.succeeded").subtask("C1").attempt(1).data(json!({ "summary": "没有问题" })));
        let v = log.view();
        let now = heads(&v, "member:lead");
        assert_eq!(v.sessions["member:lead"].busy, waiting, "{now:?}");
        assert!(now.last().unwrap().starts_with("工作了"), "{now:?}");
        assert_eq!(now.iter().any(|h| h == &format!("running since {own}")), waiting, "{now:?}");
    }
}

/// The lead cuts in before the collaborator said anything: the turn is the collaborator's all the same, and stays
/// theirs once the subtask is given to another.
#[test]
fn a_turn_nobody_spoke_in_yet_names_whose_session_it_is() {
    let mut log = goal_run();
    let told = json!({ "id": "m9", "text": "文件名带月份。", "delivery": "steer" });
    log.add(ev("message.routed").actor("lead").to("researcher").subtask("T1").data(told));
    log.add(ev("message.delivered").subtask("T1").data(json!({ "id": "m9" })));
    let names = |log: &Log, key: &str| -> Vec<String> {
        let rows = log.view().sessions[key].rows.clone();
        rows.iter().filter_map(|r| if let Row::Head { member, .. } = r { Some(member.clone()) } else { None }).collect()
    };
    let key = crate::sessions::subtask_key("T1");
    assert_eq!(names(&log, &key), ["researcher"]);
    assert_eq!(names(&log, &member_key("researcher")), ["researcher"]);

    let given = json!({ "subtasks": [{ "id": "T1", "title": "调研", "member": "implementer", "deps": [] }] });
    log.add(ev("orchestration.changed").actor("lead").data(given));
    log.add(ev("attempt.started").to("implementer").subtask("T1").attempt(2).data(json!({ "session": "s2" })));
    let now = names(&log, &key);
    assert_eq!(now.last().unwrap(), "implementer");
    assert!(now.len() == 1 || now[0] == "researcher", "{now:?}");
}

/// The composer of a dispatched team's page names whom it talks to: the collaborator in its conversation, the
/// lead in the lead's.
#[test]
fn a_composer_names_whom_it_talks_to() {
    let log = goal_run();
    let members = json!({ "members": [
        { "id": "lead", "name": "林舟", "lead": true }, { "id": "researcher", "name": "韩松" },
    ]});
    let placeholder = |l: Lang, key: &str| {
        let mut words = Words::of(l, &members, jiff::tz::TimeZone::UTC);
        words.reports = true;
        let v = fold(&log.events).view(true, false, &words, Layout::default());
        v.sessions[key].mode.placeholder.clone()
    };
    let subtask = crate::sessions::subtask_key("T1");
    assert_eq!(placeholder(Lang::Zh, &member_key("lead")), "直接和林舟说，说了就由你接手");
    for key in [subtask.clone(), member_key("researcher")] {
        assert_eq!(placeholder(Lang::Zh, &key), "直接和韩松说，说了就由你接手");
    }
    assert_eq!(placeholder(Lang::En, &subtask), "Talk to 韩松 directly; from then on it is yours");
}
