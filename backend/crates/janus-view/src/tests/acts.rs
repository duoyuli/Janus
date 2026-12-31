//! What each of the collaboration tools shows in the conversation that used it: its card or line once it
//! did something, what it is at while it runs, what it left undone when it was refused or stopped. Calls
//! of an earlier Janus's tools read the same.

use super::*;
use crate::lines::Line;
use crate::sessions::member_key;
use crate::turns::Row;
use crate::words::Given;
use janus_model::record::LogOwner;
use janus_model::shown::{Asked, AskedKind};

/// One call: its tool, its arguments, how it ended (`None` while it runs).
fn call(log: &mut Log, tool: &str, args: Value, end: Option<&str>) {
    let kind = if end.is_some() { "tool.completed" } else { "tool.started" };
    let data = json!({
        "callId": format!("c{}", log.events.len()), "tool": format!("janus.{tool}"), "args": args,
        "input": args.to_string(), "output": "{\"ok\":true,\"note\":\"给 Agent 看的\"}", "status": end, "live": end.is_none(),
    });
    log.add(ev(kind).actor("lead").data(data));
}

/// The words of a chat that dispatched a chat (`c1`) and a team's goal (`r1`), whose question is #4 and
/// whose approval is #5.
fn words(l: Lang) -> Words {
    let mut w = Words::of(l, &json!({}), jiff::tz::TimeZone::UTC);
    w.id = "hub".into();
    let given = |title: &str, owner| Given {
        title: title.into(),
        owner,
        people: vec![],
        agent: String::new(),
        delivered: None,
    };
    w.dispatched.insert("c1".into(), given("登录页扫码", LogOwner::Solo));
    w.dispatched.insert("r1".into(), given("导出", LogOwner::Run));
    for (n, record, key, kind) in [(4, "c1", "q1", AskedKind::Question), (5, "r1", "a1", AskedKind::Approval)] {
        w.numbers.insert((record.into(), key.into()), n);
        w.asked.insert((record.into(), key.into()), asked(kind));
    }
    w
}

fn asked(kind: AskedKind) -> Asked {
    let mut log = goal_run();
    log.add(ev("question.asked").actor("researcher").subtask("T1").data(json!({ "key": "q1", "question": "几次？" })));
    let v = log.view();
    let posts = v.feed.topics["T1"].iter().find_map(|p| p.asked.clone()).unwrap();
    Asked { kind, ..posts }
}

/// What stands by itself in the lead's conversation of `log`, and what is on its last turn's line.
fn shown(log: &Log, l: Lang, live: bool) -> (Vec<String>, String) {
    let v = fold(&log.events).view(live, false, &words(l), Layout::default());
    let session = &v.sessions[&member_key("lead")];
    let own = |r: &Row| match r {
        Row::Item { seq, .. } => match v.lines.get(seq)? {
            Line::Act(act) => Some(line_of(act)),
            Line::Found(found) => Some(found.title.clone()),
            Line::Dispatched { id } => Some(format!("card {id}")),
            _ => None,
        },
        _ => None,
    };
    let head = session.rows.iter().rev().find_map(|r| match r {
        Row::Head { stats, .. } => Some(stats.clone()),
        _ => None,
    });
    (session.rows.iter().filter_map(own).collect(), head.unwrap_or_default())
}

/// The line of the only call of `log`, among the turn's calls.
fn among(log: &Log, l: Lang) -> String {
    let v = fold(&log.events).view(true, false, &words(l), Layout { detail: true, ..Layout::default() });
    let call = log.events.last().unwrap().seq;
    match &v.lines[&call] {
        Line::Tool(t) => {
            assert!(t.board && t.summary.is_empty() && t.verb.is_empty(), "{t:?}");
            t.what.clone()
        }
        other => panic!("{other:?}"),
    }
}

fn one(open: fn() -> Log, tool: &str, args: &Value, end: Option<&str>) -> Log {
    let mut log = open();
    call(&mut log, tool, args.clone(), end);
    log
}

/// A chat's tools: while each runs, when it did it, when it was refused for good, when it was cut off.
#[test]
fn a_chats_calls_say_what_they_do_and_did() {
    let send = json!({ "to": "c1", "text": "超时也要提示" });
    let cases: Vec<(&str, Value, &str, &[&str], &str)> = vec![
        ("send", send, "正在告诉「登录页扫码」", &["告诉「登录页扫码」：超时也要提示"], "没有告诉「登录页扫码」"),
        (
            "send",
            json!({ "to": "#4", "text": "三次" }),
            "正在回答「登录页扫码」",
            &["回答「登录页扫码」：三次"],
            "没有回答「登录页扫码」",
        ),
        (
            "send",
            json!({ "to": "#5", "text": "允许" }),
            "正在回答「导出」",
            &["答复「导出」的审批：允许"],
            "没有回答「导出」",
        ),
        (
            "stop",
            json!({ "id": "c1", "reason": "先不做" }),
            "正在停下「登录页扫码」",
            &["停下「登录页扫码」这一轮：先不做 · 之后还能接着做"],
            "没有停下「登录页扫码」",
        ),
        ("stop", json!({ "id": "r1" }), "正在停下「导出」", &["结束「导出」 · 不能再接着做"], "没有停下「导出」"),
        (
            "dispatch",
            json!({ "title": "改导出", "goal": "带表头" }),
            "正在派出「改导出」",
            &["派出「改导出」"],
            "没有派出「改导出」",
        ),
        (
            "settle_questions",
            json!({ "keys": ["#4", "#5"] }),
            "正在收回提问",
            // Each question's own event says it (`feed`).
            &[],
            "没有收回提问",
        ),
        ("status", json!({}), "正在看进展", &[], ""),
        ("wait", json!({}), "正在等协作者进展", &[], ""),
    ];
    for (tool, args, running, did, undone) in cases {
        let log = |end| one(chat_opened, tool, &args, end);
        assert_eq!(among(&log(None), Lang::Zh), running, "{tool} runs");
        assert_eq!(shown(&log(Some("completed")), Lang::Zh, false).0, did, "{tool} did it");
        let undone: Vec<&str> = [undone].into_iter().filter(|s| !s.is_empty()).collect();
        assert_eq!(shown(&log(Some("failed")), Lang::Zh, false).0, undone, "{tool} was refused");
        if !undone.is_empty() {
            assert_eq!(among(&log(Some("cancelled")), Lang::Zh), undone[0], "{tool} was cut off");
        }
        for end in [None, Some("completed"), Some("failed"), Some("cancelled")] {
            let v = fold(&log(end).events).view(true, false, &words(Lang::En), Layout::default());
            let line = json!(v.lines.values().filter(|l| !matches!(l, Line::Divider { .. })).collect::<Vec<_>>());
            let said = line.to_string();
            assert!(!said.contains("janus.") && !said.contains("给 Agent 看的"), "{tool}: {said}");
        }
    }
}

/// In a goal run each of these has an event of its own, which the group shows; the call itself is not
/// said again, and one refused is.
#[test]
fn a_leads_calls_are_said_by_their_events() {
    let cases = [
        ("orchestrate", json!({ "subtasks": [{ "id": "T3", "title": "写测试" }] }), "正在派活", "有活没有派出"),
        ("amend", json!({ "subtask": "T1", "text": "x" }), "正在改 T1 的结论", "没有改 T1 的结论"),
        ("issues", json!({ "raise": [{ "what": "漏了", "basis": "grep" }] }), "正在记问题", "没有记下问题"),
        ("ask", json!({ "question": "发布吗？" }), "正在提问", "没有问出去"),
        ("send", json!({ "to": "T1", "text": "x" }), "正在告诉 T1", "没有告诉 T1"),
        ("stop", json!({ "id": "T1" }), "正在停下 T1", "没有停下 T1"),
        ("submit", json!({ "summary": "好了" }), "正在交结果", "没有交出结果"),
        ("board_post", json!({ "text": "读完了" }), "正在写进展", "没有写下进展"),
        ("merge", json!({}), "正在合并", "没有合并"),
    ];
    for (tool, args, running, undone) in cases {
        let log = |end| one(goal_run, tool, &args, end);
        assert_eq!(among(&log(None), Lang::Zh), running, "{tool} runs");
        assert_eq!(shown(&log(Some("completed")), Lang::Zh, false).0, [""; 0], "{tool} did it");
        assert_eq!(shown(&log(Some("failed")), Lang::Zh, false).0, [undone], "{tool} was refused");
        assert_eq!(among(&log(Some("cancelled")), Lang::Zh), undone, "{tool} was cut off");
    }
}

/// The lead answers a collaborator's question by its number: that is of the subtask it was asked in, while the
/// call runs and when it is refused. A number or an id there is not says which was meant by what was said.
#[test]
fn an_answer_by_number_says_whose_question_it_is() {
    let asked = || {
        let mut log = goal_run();
        let q = json!({ "key": "q1", "question": "要导出吗？" });
        log.add(ev("question.asked").actor("researcher").subtask("T1").data(q));
        log
    };
    let own = |log: &Log, end: bool| {
        let mut w = words(Lang::Zh);
        (w.id, w.numbers) = ("run".into(), HashMap::from([(("run".into(), "q1".into()), 1)]));
        let v = fold(&log.events).view(!end, false, &w, Layout { detail: true, ..Layout::default() });
        match &v.lines[&log.events.last().unwrap().seq] {
            Line::Tool(t) => t.what.clone(),
            Line::Act(act) => line_of(act),
            other => panic!("{other:?}"),
        }
    };
    let of = |to: &str, end| one(asked, "send", &json!({ "to": to, "text": "不导出" }), end);
    assert_eq!(own(&of("#1", None), false), "正在回答 T1");
    assert_eq!(own(&of("#1", Some("failed")), true), "没有回答 T1");
    assert_eq!(own(&of("#1", Some("cancelled")), true), "没有回答 T1");
    assert_eq!(own(&of("#88", None), false), "正在回答 #88");
    assert_eq!(own(&of("#88", Some("failed")), true), "没有回答 #88：不导出");
    assert_eq!(own(&of("T9", Some("failed")), true), "话没有带到：不导出");
}

/// What a critique hands in is its card in its own conversation: the last of those in a turn, from its
/// arguments until the run has the issues on its list.
#[test]
fn what_a_critique_hands_in_is_its_card() {
    let log = one(
        goal_run,
        "report_issues",
        &json!({ "found": [{ "what": "漏了一处", "basis": "grep" }], "earlier": [
        { "issue": "I1", "still": false }] }),
        Some("completed"),
    );
    let v = fold(&log.events).view(true, false, &words(Lang::Zh), Layout::default());
    let Some(Line::Found(found)) = v.lines.get(&log.events.last().unwrap().seq) else { panic!("{:?}", v.lines) };
    assert_eq!((found.title.as_str(), found.resolved.as_str()), ("挑出 1 个问题", "确认已经解决：I1"));
    assert_eq!((found.issues[0].text.as_str(), found.issues[0].detail.as_str()), ("漏了一处", "依据：grep"));
    assert_eq!(among(&one(goal_run, "report_issues", &json!({}), None), Lang::Zh), "正在交挑错的结论");
    assert_eq!(
        shown(&one(goal_run, "report_issues", &json!({}), Some("failed")), Lang::Zh, false).0,
        ["没有交出挑错的结论"]
    );
}

/// One refused and then put right is only counted; one left undone when the turn is over is said.
#[test]
fn a_refusal_put_right_is_only_counted() {
    let mut log = chat_opened();
    log.add(ev("member.status").actor("lead").data(json!({ "status": "thinking", "session": "s1", "mode": "chat" })));
    let send = |to: &str| json!({ "to": to, "text": "超时也要提示" });
    call(&mut log, "send", send("T9"), Some("failed"));
    let (own, _) = shown(&log, Lang::Zh, true);
    assert_eq!(own, [""; 0], "it may still put it right");
    call(&mut log, "send", send("c1"), Some("completed"));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "说过了。" })));
    let (own, stats) = shown(&log, Lang::Zh, false);
    assert_eq!((own, stats), (vec!["告诉「登录页扫码」：超时也要提示".to_string()], "退回 1 次".into()));
    call(&mut log, "stop", json!({ "id": "c1" }), Some("failed"));
    assert_eq!(shown(&log, Lang::En, false).0.last().unwrap(), "Did not stop “登录页扫码”");
}

/// Two to be told the same: what one was told does not hide that the other was not.
#[test]
fn what_was_done_to_another_hides_no_refusal() {
    let mut log = chat_opened();
    let send = |to: &str| json!({ "to": to, "text": "周五要用" });
    call(&mut log, "send", send("r1"), Some("failed"));
    call(&mut log, "send", send("c1"), Some("completed"));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "都说了。" })));
    let (own, stats) = shown(&log, Lang::Zh, false);
    assert_eq!((own, stats), (vec!["没有告诉「导出」".into(), "告诉「登录页扫码」：周五要用".into()], String::new()));
    let mut log = goal_run();
    let found = json!({ "found": [{ "what": "漏了表头" }], "earlier": [] });
    for _ in 0..2 {
        call(&mut log, "report_issues", found.clone(), Some("failed"));
    }
    assert_eq!(shown(&log, Lang::Zh, false), (vec!["没有交出挑错的结论".into()], "退回 1 次".into()));
}

/// Work dispatched is its card; the call that did it is not said beside it. One message may go to several.
#[test]
fn dispatched_work_is_its_card_once() {
    let mut log = chat_opened();
    for id in ["c1", "r1"] {
        log.add(ev("work.dispatched").actor("lead").data(json!({ "id": id })));
        call(&mut log, "dispatch", json!({ "title": id, "goal": "x" }), Some("completed"));
    }
    assert_eq!(shown(&log, Lang::Zh, false).0, ["card c1", "card r1"]);
}

/// What a chat brought to a branch says who, where, of which work and how it is taken back.
#[test]
fn work_brought_to_a_branch_is_its_card() {
    let mut log = chat_opened();
    log.add(ev("work.merged").actor("lead").data(json!({
        "id": "c1", "branch": "main", "result": "a1b2c3d4e5", "files": 3, "commits": 1, "onto": "ffff", "by": "chat",
        "why": "测试都过了",
    })));
    let v = fold(&log.events).view(true, false, &words(Lang::Zh), Layout::default());
    let Some(Line::Merged(card)) = v.lines.get(&log.events.last().unwrap().seq) else { panic!() };
    assert_eq!((card.title.as_str(), card.files.as_str()), ("lead 合并到了 main", "改了 3 个文件"));
    assert_eq!((card.work[0].text.as_str(), card.why.as_str()), ("登录页扫码", "测试都过了"));
    assert_eq!(card.undo, "git revert a1b2c3d4");
}

/// Conversations from before the tools were made thirteen read as they do now, each old name included.
#[test]
fn the_tools_of_an_earlier_janus_still_read() {
    let chat: &[(&str, Value, &[&str])] = &[
        ("dispatch", json!({ "id": "c1", "goal": "列名也改" }), &["告诉「登录页扫码」：列名也改"]),
        ("dispatched", json!({}), &[]),
    ];
    for (tool, args, did) in chat {
        assert_eq!(shown(&one(chat_opened, tool, args, Some("completed")), Lang::Zh, false).0, *did, "{tool}");
    }
    let lead = [
        ("board", json!({ "subtask": "T1" }), "看 T1"),
        ("board", json!({}), "看进展"),
        ("reply", json!({ "subtask": "T1", "text": "ok" }), "没有告诉 T1"),
        ("retry", json!({ "subtask": "T1" }), "没有告诉 T1"),
        ("cancel", json!({ "subtasks": ["T1", "T2"] }), "没有停下 T1"),
        ("ask_user", json!({ "question": "Ship?" }), "没有问出去"),
        ("something_gone", json!({}), "用了 Janus 的一项功能"),
    ];
    for (tool, args, among_calls) in lead {
        assert_eq!(among(&one(goal_run, tool, &args, Some("cancelled")), Lang::Zh), among_calls, "{tool}");
        assert_eq!(shown(&one(goal_run, tool, &args, Some("completed")), Lang::Zh, false).0, [""; 0], "{tool}");
    }
}

/// What the chat said along with a decision is in the line of its own answer: the card of what was asked does not
/// say it again. With no such line, one that did not go through among them, the card does.
#[test]
fn what_was_said_with_a_decision_is_in_the_answers_line_alone() {
    let note = |answers: &[(&str, &str)]| {
        let mut log = Log::default();
        log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "对账" })));
        let handed = json!({ "id": "r1", "title": "导出", "who": "Codex", "why": "asked", "until": 9, "said": "rm x", "key": "a1" });
        log.add(
            ev("user.message")
                .actor("janus")
                .to("lead")
                .data(json!({ "id": "m1", "text": "要批准", "delivery": "pending", "handed": handed })),
        );
        log.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "prompt" })));
        for (to, end) in answers {
            call(&mut log, "send", json!({ "to": to, "text": "拒绝，旧的先留着" }), Some(end));
        }
        let mut w = words(Lang::Zh);
        w.asked.get_mut(&("r1".to_string(), "a1".to_string())).unwrap().note = "旧的先留着".into();
        let v = fold(&log.events).view(true, false, &w, Layout::default());
        let asked = v.lines.values().find_map(|l| match l {
            Line::HandedBack { asked, .. } => asked.clone(),
            _ => None,
        });
        asked.expect("its card").note
    };
    assert_eq!(note(&[("#5", "completed")]), "");
    assert_eq!(note(&[]), "旧的先留着", "answered on the card, or by who else");
    assert_eq!(note(&[("#5", "failed"), ("#4", "completed")]), "旧的先留着", "nothing says it");
}
