//! Work a chat handed out: what came of it in a line, on its card and in the chat's conversation; and, in
//! the work's own conversation, what whoever handed it out said, stopped and decided.

use super::*;
use crate::dispatched::goal_standing;
use crate::lines::{Line, Speaker};
use janus_kernel::records::{RecordOrigin, RecordRow};
use janus_model::dispatch::{HandedBack, HandedWhy};
use janus_model::record::LogOwner;

fn handed(why: HandedWhy, said: &str) -> Value {
    let (title, who) = ("导出账单支持 CSV".into(), "Claude Opus".into());
    json!(HandedBack { id: "c1".into(), title, who, why, until: 9, said: said.into(), key: None })
}

/// What the chat's conversation says of work that came back with `said`.
fn came_back(why: HandedWhy, said: &str, l: Lang) -> String {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "对账" })));
    log.add(ev("user.message").actor("janus").to("lead").data(json!({
        "id": "m1", "text": "做完了", "delivery": "pending", "handed": handed(why, said),
    })));
    log.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "prompt" })));
    let v = log.view_in(l, true, &json!({ "members": [{ "id": "lead", "name": "项目主控", "lead": true }] }));
    let line = v.lines.values().find_map(|line| match line {
        Line::HandedBack { line, .. } => Some(line.clone()),
        _ => None,
    });
    line.expect("a line for what came back")
}

/// Agents open a reply with 「## 结论」: the line says the conclusion, and of which work.
#[test]
fn what_came_back_says_which_work_and_what_came_of_it() {
    let said = "## 结论\n\n**表头**中文，金额两位小数。\n\n## 验证\n\n跑过测试";
    let cases = [
        (
            HandedWhy::Done,
            said,
            "Claude Opus 交回「导出账单支持 CSV」：表头中文，金额两位小数。",
            "Claude Opus handed back “导出账单支持 CSV”: 表头中文，金额两位小数。",
        ),
        (HandedWhy::Done, "", "Claude Opus 交回「导出账单支持 CSV」", "Claude Opus handed back “导出账单支持 CSV”"),
        (
            HandedWhy::Failed,
            "模型不可用",
            "「导出账单支持 CSV」中断了：模型不可用",
            "“导出账单支持 CSV” broke off: 模型不可用",
        ),
        (HandedWhy::Failed, "", "「导出账单支持 CSV」中断了", "“导出账单支持 CSV” broke off"),
    ];
    for (why, said, zh, en) in cases {
        assert_eq!((came_back(why, said, Lang::Zh).as_str(), came_back(why, said, Lang::En).as_str()), (zh, en));
    }
}

fn row(kind: RecordKind, status: RecordStatus) -> RecordRow {
    RecordRow {
        id: "r1".into(),
        goal: "导出".into(),
        workdir: "/w".into(),
        snapshot: json!({ "members": [] }),
        status,
        created_at: 0,
        kind,
        origin: RecordOrigin::Chat { chat_id: "hub".into() },
        queue_position: None,
        title: String::new(),
    }
}

/// A delivery's report has a headline only when the lead wrote that section; its card says what the report
/// opens with then, and nothing when it says nothing.
#[test]
fn a_delivered_teams_card_says_what_its_report_opens_with() {
    let card = |headline: &str, summary: &str| {
        let mut log = goal_run();
        log.add(ev("run.delivered").actor("lead").data(json!({ "headline": headline, "summary": summary })));
        let s = goal_standing(
            &row(RecordKind::Goal, RecordStatus::Delivered),
            &log.state(),
            false,
            &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC),
        );
        (s.state.text, s.detail)
    };
    let delivered = |said: &str| ("已交付".to_string(), said.to_string());
    assert_eq!(card("", "## Excel 能导出了\n\n三张表都能导出。"), delivered("三张表都能导出。"));
    assert_eq!(card("能导出了", "## 验证\n\n跑过测试"), delivered("能导出了"));
    assert_eq!(card("", ""), delivered(""));
}

/// A chat's work on its own page, its call waiting for approval, which the chat that handed it out has first.
fn asks_approval() -> Log {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "写说明" })));
    let (tool, input) = ("shell", "rm -rf build");
    log.add(ev("tool.started").actor("lead").data(json!({ "callId": "c1", "tool": tool, "input": input })));
    log.add(ev("approval.requested").actor("lead").data(json!({
        "key": "a1", "toolCallId": "c1", "title": input, "command": input,
        "options": [{ "optionId": "y", "name": "Allow", "kind": "allow_once" }, { "optionId": "n", "name": "No", "kind": "reject_once" }],
        "firstAsked": { "chat": "hub", "name": "项目主控" },
    })));
    log
}

fn members() -> Value {
    json!({ "members": [{ "id": "lead", "name": "小林", "lead": true }] })
}

/// What the card of the work in the chat that handed it out says it is on.
fn doing(log: &Log, l: Lang) -> Option<String> {
    fold(&log.events).doing(&Words::of(l, &members(), jiff::tz::TimeZone::UTC))
}

/// While the chat that handed the work out has an approval, the work's own page only says so where it was
/// asked: nothing above the composer asks the person. It comes there once it is theirs, and says why.
#[test]
fn an_approval_someone_else_has_first_asks_nothing_above_the_composer() {
    let mut log = asks_approval();
    let above = |v: &RecordView| v.sessions["member:lead"].requests.iter().map(|r| r.key.clone()).collect::<Vec<_>>();
    let badge = |v: &RecordView| match &v.lines[&2] {
        Line::Tool(tool) => tool.asks.clone(),
        other => panic!("{other:?}"),
    };
    let v = log.view_in(Lang::Zh, true, &members());
    assert_eq!((above(&v), badge(&v).as_str()), (vec![], "等项目主控审批"));
    assert_eq!(badge(&log.view_in(Lang::En, true, &members())), "Waiting for 项目主控");

    log.add(ev("question.returned").to("user").data(json!({
        "key": "a1", "why": "unanswered", "name": "项目主控", "approval": true,
    })));
    let v = log.view_in(Lang::Zh, true, &members());
    assert_eq!((above(&v), badge(&v).as_str()), (vec!["a1".to_string()], "等你审批"));
    // It is the one conversation of the page: nothing on the card says whose session asks.
    let labels: Vec<_> = v.cards[0].facts.iter().map(|(label, _)| label.as_str()).collect();
    assert_eq!(labels, ["原因"]);
}

/// A call waits to be approved: nothing of it runs, so its line says what it is to do, and the turn's line does
/// not count it. What the agent wrote of it since the call began is in the request alone.
#[test]
fn a_call_that_waits_to_be_approved_does_not_run() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "写说明" })));
    let call = |log: &mut Log, kind: &str, data: Value| log.add(ev(kind).actor("lead").text("Terminal").data(data));
    call(&mut log, "tool.call", json!({ "callId": "c0", "tool": "execute", "input": "ls", "status": "completed" }));
    call(&mut log, "tool.started", json!({ "callId": "c1", "tool": "execute", "input": "Terminal", "live": true }));
    log.add(ev("approval.requested").actor("lead").data(json!({
        "key": "a1", "toolCallId": "c1", "title": "Terminal", "command": "npm install",
        "firstAsked": { "chat": "hub", "name": "项目主控" },
    })));
    let line = |log: &Log, l: Lang| {
        let v = log.view_in(l, true, &members());
        let stats = v.sessions["member:lead"].rows.iter().find_map(|r| match r {
            crate::turns::Row::Head { stats, .. } => Some(stats.clone()),
            _ => None,
        });
        match &v.lines[&3] {
            Line::Tool(t) => [t.verb.clone(), t.what.clone(), t.asks.clone(), t.preview.clone(), stats.unwrap()],
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(line(&log, Lang::Zh), ["要运行", "npm install", "等项目主控审批", "", "运行 1 条命令"]);
    assert_eq!(line(&log, Lang::En), ["Wants to run", "npm install", "Waiting for 项目主控", "", "Ran 1 command"]);
    let asks = "要运行 npm install";
    assert_eq!(doing(&log, Lang::Zh).as_deref(), Some(asks));

    log.add(ev("approval.granted").actor("janus").data(json!({ "key": "a1", "option": "y", "by": "chat" })));
    assert_eq!(line(&log, Lang::Zh), ["正在运行", "Terminal", "", "member:lead", "运行 2 条命令"]);
}

/// One that was turned down, or waited yet when the turn was stopped, never ran, and is not counted as one that did.
#[test]
fn a_call_that_was_not_approved_never_ran() {
    let denied = json!({ "key": "a1", "option": "n", "by": "chat" });
    let stopped = json!({ "key": "a1", "reason": "stopped" });
    for (kind, end) in [("approval.denied", denied), ("decision.withdrawn", stopped)] {
        let mut log = Log::default();
        log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "写说明" })));
        let mut call = |kind: &str, data: Value| log.add(ev(kind).actor("lead").text("Terminal").data(data));
        call("tool.call", json!({ "callId": "c0", "tool": "execute", "input": "ls", "status": "completed" }));
        call("tool.started", json!({ "callId": "c1", "tool": "execute", "input": "rm -rf old", "live": true }));
        call("approval.requested", json!({ "key": "a1", "toolCallId": "c1", "command": "rm -rf old" }));
        log.add(ev(kind).actor("janus").data(end));
        log.add(ev("tool.call").actor("lead").data(json!({
            "callId": "c1", "tool": "execute", "input": "rm -rf old", "status": "failed",
        })));
        let v = log.view_in(Lang::Zh, true, &members());
        let head = v.sessions["member:lead"].rows.iter().find_map(|r| match r {
            crate::turns::Row::Head { stats, .. } => Some(stats.as_str()),
            _ => None,
        });
        assert_eq!(head, Some("运行 1 条命令"), "{kind}");
        let verb = v.lines.values().find_map(|line| match line {
            Line::Tool(t) if t.what == "rm -rf old" => Some(t.verb.as_str()),
            _ => None,
        });
        assert_eq!(verb, Some("没有运行"), "{kind}");
        // The card in the chat that handed it out says the same of the work's last call.
        for (l, said) in [(Lang::Zh, "没有运行 rm -rf old"), (Lang::En, "Did not run rm -rf old")] {
            assert_eq!(doing(&log, l).as_deref(), Some(said), "{kind}");
        }
    }
}

/// Why an approval came to the person is said of an approval, and of whom, on the card and where it was asked.
#[test]
fn an_approval_that_came_back_says_why_and_whose_it_is() {
    let cases = [
        ("unanswered", "项目主控看过了，留给你决定", "项目主控 read it and leaves it to you"),
        ("took_long", "项目主控一直没有审批", "项目主控 has not decided for a while"),
        ("out_of_quota", "项目主控的 Agent 额度用完了，批不了", "项目主控's Agent is out of quota and cannot decide"),
        ("gone", "项目主控的对话停了，批不了", "项目主控's chat has stopped and cannot decide"),
        ("paused", "项目主控暂停了，批不了", "项目主控 is paused and cannot decide"),
        ("restarted", "项目主控还没审批，Janus 就重启了", "Janus restarted before 项目主控 decided"),
    ];
    for (why, zh, en) in cases {
        let mut log = asks_approval();
        let back = json!({ "key": "a1", "why": why, "name": "项目主控", "approval": true });
        log.add(ev("question.returned").to("user").data(back));
        for (l, said, mode) in [
            (Lang::Zh, zh, "小林的权限模式要求这一步由你决定"),
            (Lang::En, en, "小林's permission mode leaves this step to you"),
        ] {
            let v = log.view_in(l, true, &members());
            assert_eq!((v.cards[0].reason.as_str(), v.cards[0].facts[0].1.as_str()), (said, mode));
            let asked = v.lines.values().find_map(|line| match line {
                Line::Asked(asked) => Some(asked.came.clone()),
                _ => None,
            });
            assert_eq!(asked.as_deref(), Some(said));
        }
    }
}

/// The chat that handed the work out did so with the first thing it said there; what it said since, along
/// with an answer or on its own, hands out nothing. A team has its goal, so all it is told is said to it.
#[test]
fn only_the_first_word_hands_the_work_out() {
    let by = |mut log: Log| {
        for (id, text) in [("m1", "改导出"), ("m2", "列名也改"), ("m3", "旧的先留着")] {
            let d = json!({ "id": id, "text": text, "delivery": "pending", "by": "chat", "byName": "项目主控" });
            log.add(ev("user.message").actor("janus").to("lead").text(text).data(d));
            log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": "prompt" })));
        }
        let mut words = Words::of(Lang::Zh, &members(), jiff::tz::TimeZone::UTC);
        words.sender = Some(Speaker::Named { name: "项目主控".into(), people: vec![], back: true });
        words.works = Some("小林".into());
        let v = fold(&log.events).view(true, false, &words, Layout::default());
        let said = v.lines.into_values().filter_map(|line| match line {
            Line::Bubbles { items } => Some(items.into_iter().filter_map(|b| b.by).map(|by| by.line)),
            _ => None,
        });
        said.flatten().collect::<Vec<_>>()
    };
    let mut chat = Log::default();
    chat.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "" })));
    assert_eq!(by(chat), ["项目主控派给小林", "项目主控告诉小林", "项目主控告诉小林"]);
    assert_eq!(by(goal_run()), ["项目主控告诉小林"; 3]);
}

/// What the steward says for the person is under its own name, without what it told the agent of whose words
/// they are; theirs stand apart. It is not the person's to take back. An answer it passed on says so once.
#[test]
fn what_the_steward_passes_on_is_not_said_by_the_person() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "" })));
    let steward = |id: &str, text: &str, passed: Value| json!({ "id": id, "text": text, "by": "steward", "passed": passed, "delivery": "pending" });
    let mut say = |d: Value, routed: bool| {
        let id = d["id"].clone();
        log.add(ev("user.message").actor("user").to("lead").data(d));
        if routed {
            log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": "prompt" })));
        }
    };
    let full = "改导出\n\n（以上是用户的管家写的）\n\n用户的原话，经管家转来：\n「导出改一下」";
    say(steward("m1", full, json!({ "text": "改导出", "words": "导出改一下" })), true);
    say(steward("m2", "来自用户的管家，转述用户的话：列名也改", json!({ "text": "列名也改" })), true);
    say(json!({ "id": "m3", "text": "我来看看", "delivery": "pending" }), true);
    say(steward("m4", "发周报", Value::Null), true);
    say(steward("m5", "来自用户的管家：再快点", json!({ "text": "再快点", "words": "快" })), false);
    log.add(ev("message.routed").to("lead").data(json!({ "id": "m5", "delivery": "queued" })));
    let mut words = Words::of(Lang::Zh, &members(), jiff::tz::TimeZone::UTC);
    words.works = Some("小林".into());
    let v = fold(&log.events).view(true, false, &words, Layout::default());
    let said: Vec<_> = v
        .lines
        .iter()
        // As they went in: what is only sent has no line of its own in the conversation.
        .filter(|(seq, _)| log.events[**seq as usize - 1].kind == "message.routed")
        .filter_map(|(_, line)| if let Line::Bubbles { items } = line { Some(items) } else { None })
        .flatten()
        .map(|b| (b.text.as_str(), b.by.as_ref().map(|by| (by.line.as_str(), by.words.as_str()))))
        .collect();
    let of = |line, words| Some((line, words));
    assert_eq!(
        said,
        [
            ("改导出", of("管家派给小林", "导出改一下")),
            ("列名也改", of("管家告诉小林", "")),
            ("我来看看", None),
            ("发周报", of("管家告诉小林", "")),
            ("再快点", of("管家告诉小林", "快")),
        ]
    );
    let lead = &v.sessions["member:lead"];
    assert_eq!(lead.pending.iter().map(|p| p.text.as_str()).collect::<Vec<_>>(), ["再快点"]);
    assert!(last_from_person(&v.state, None, Some("lead")).is_none(), "the steward has spoken since");
}

/// Once the steward says something after the person, there is nothing to take back: Esc would stop the turn on the
/// steward's words for a message the agent read long ago. What the person writes next is theirs to take back again.
#[test]
fn what_the_person_said_before_the_steward_is_not_taken_back() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "" })));
    let mut say = |id: &str, by: Value, delivery: &str| {
        let d = json!({ "id": id, "text": id, "by": by, "delivery": "pending" });
        log.add(ev("user.message").actor("user").to("lead").data(d));
        log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": delivery })));
        let retract = log.view_in(Lang::Zh, true, &members()).sessions["member:lead"].retract.clone();
        retract.map(|r| r.id)
    };
    assert_eq!(say("m1", Value::Null, "prompt").as_deref(), Some("m1"));
    assert_eq!(say("m2", json!("steward"), "prompt"), None, "its turn is on the steward's words");
    assert_eq!(say("m3", json!("steward"), "queued"), None);
    assert_eq!(say("m4", Value::Null, "queued").as_deref(), Some("m4"));
}

/// A message taken back says that what the agent changed for it stays changed, and only when it changed something:
/// reading is not, and neither is what it does in a later turn.
#[test]
fn a_message_taken_back_says_that_files_stay_changed() {
    let via = |calls: &[&str], after: &[&str]| {
        let mut log = Log::default();
        log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "" })));
        let d = json!({ "id": "m1", "text": "改一下", "delivery": "pending" });
        log.add(ev("user.message").actor("user").to("lead").data(d));
        log.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "prompt" })));
        let turn = || ev("session.prompt").to("lead").data(json!({ "channel": "followup", "prompt": "改一下" }));
        let call = |tool: &str| ev("tool.call").actor("lead").data(json!({ "callId": tool, "tool": tool }));
        log.add(turn());
        for tool in calls {
            log.add(call(tool));
        }
        log.add(ev("message.retracted").actor("user").to("lead").data(json!({ "id": "m1", "read": true })));
        log.add(turn());
        for tool in after {
            log.add(call(tool));
        }
        let text = |l: Lang| {
            let lines = log.view_in(l, true, &members()).lines.into_values();
            let mut items =
                lines.filter_map(|l| if let Line::Bubbles { items } = l { Some(items) } else { None }).flatten();
            items.find(|b| !b.via.is_empty()).unwrap().via
        };
        (text(Lang::Zh), text(Lang::En))
    };
    let changed = ("已撤回，Agent 改过的文件没有还原", "Taken back · files the Agent changed were not restored");
    let plain = ("已撤回", "Taken back");
    for (calls, after, says) in [
        (&["read", "edit"][..], &[][..], changed),
        (&["execute"], &[], changed),
        (&["read", "search"], &[], plain),
        (&[], &["edit"], plain),
    ] {
        assert_eq!(via(calls, after), (says.0.into(), says.1.into()), "{calls:?} {after:?}");
    }
}

/// An answer the steward passed on says that it did, and not what it told the agent of it.
#[test]
fn an_answer_the_steward_passed_on_has_no_note_to_the_agent() {
    let answered = |by: Value| {
        let mut log = goal_run();
        let asks = json!({ "key": "q1", "question": "带上附件吗？", "options": [], "reason": "" });
        log.add(ev("question.escalated").actor("lead").data(asks));
        let mut d = json!({ "key": "q1", "answer": "带", "note": "用户经管家转述的回答。原话：「带」" });
        d["by"] = by;
        log.add(ev("question.answered").actor("user").data(d));
        let v = log.view_in(Lang::Zh, true, &members());
        let asked =
            v.lines.into_values().find_map(|l| if let Line::Asked(a) = l { Some((a.answer, a.note)) } else { None });
        asked.expect("the question's card")
    };
    assert_eq!(answered(json!("steward")), ("你让管家转达，回答：带".into(), String::new()));
    assert!(!answered(Value::Null).1.is_empty(), "the person's own note is theirs to read");
}

/// A refusal is said once, and what whoever refused added is their message after it; how an approval was given or refused for good says
/// more than that.
#[test]
fn a_decision_says_what_was_picked_only_when_that_says_more() {
    let settled = |kind: &str, option: &str, note: Option<&str>, l: Lang| {
        let mut log = Log::default();
        log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "写说明" })));
        let options: Vec<_> = ["allow_once", "reject_once", "reject_always"]
            .map(|k| json!({ "optionId": k, "name": k, "kind": k }))
            .into();
        log.add(ev("approval.requested").actor("lead").data(json!({
            "key": "a1", "title": "rm -rf build", "options": options, "firstAsked": { "chat": "hub", "name": "项目主控" },
        })));
        let mut d = json!({ "key": "a1", "option": option, "label": option, "by": "chat" });
        if let Some(note) = note {
            d["note"] = json!(note);
        }
        log.add(ev(kind).actor("janus").data(d));
        let v = log.view_in(l, true, &members());
        let asked =
            v.lines.into_values().find_map(|line| if let Line::Asked(asked) = line { Some(asked) } else { None });
        let asked = asked.expect("the approval's card");
        (asked.answer, asked.note)
    };
    let (yes, no) = ("approval.granted", "approval.denied");
    let kept = "旧的导出先留着";
    let of = |answer: &str, note: &str| (answer.to_string(), note.to_string());
    assert_eq!(settled(no, "reject_once", Some(kept), Lang::Zh), of("项目主控拒绝了", ""));
    assert_eq!(settled(no, "reject_once", None, Lang::En), of("项目主控 denied it", ""));
    assert_eq!(settled(no, "reject_always", None, Lang::Zh), of("项目主控拒绝了：始终拒绝", ""));
    assert_eq!(settled(yes, "allow_once", Some(kept), Lang::Zh), of("项目主控批准了：允许一次", ""));
}

/// What the page of a record says of it being stopped by whoever `by` is, in its conversation: `kind` of an
/// event in a chat, or in a team's run.
fn stopped(run: bool, kind: &str, by: Value, l: Lang) -> Vec<String> {
    let mut log = Log::default();
    match run {
        true => log.add(ev("run.created").actor("user").data(json!({ "goal": "导出" }))),
        false => log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "导出" }))),
    };
    let actor = if by["by"].is_null() { "user" } else { "janus" };
    let mut e = ev(kind).actor(actor).data(by);
    if kind == "session.interrupted" {
        e = e.to("lead");
    }
    if !run {
        e.0.owner = LogOwner::Solo;
    }
    log.add(e);
    let seq = log.events.last().unwrap().seq;
    let v = log.view_in(l, !run, &members());
    let shown = serde_json::to_string(&v.sessions["member:lead"].rows).unwrap();
    match v.lines.get(&seq) {
        Some(Line::Note { text, .. }) if shown.contains(&format!("\"seq\":{seq},")) => vec![text.clone()],
        _ => vec![],
    }
}

/// Work stopped by whoever dispatched it says who, and why; stopped by the person there, it says what it
/// always did.
#[test]
fn stopped_work_says_who_stopped_it_and_why() {
    let chat = json!({ "by": "chat", "byName": "项目主控", "reason": "先不改了" });
    let (lp, steward) = (json!({ "by": "loop", "byName": "看看 CI" }), json!({ "by": "steward", "reason": "先想想" }));
    let cases = [
        (
            false,
            "session.interrupted",
            &chat,
            "‖ 项目主控停下了这一轮：先不改了",
            "‖ 项目主控 stopped this turn: 先不改了",
        ),
        (false, "session.interrupted", &lp, "‖ 值班「看看 CI」停下了这一轮", "‖ The Loop “看看 CI” stopped this turn"),
        (
            false,
            "session.interrupted",
            &steward,
            "‖ 管家停下了这一轮：先想想",
            "‖ The steward stopped this turn: 先想想",
        ),
        (true, "run.cancelled", &chat, "■ 项目主控停下了这个任务：先不改了", "■ 项目主控 stopped this run: 先不改了"),
        (
            true,
            "run.round_stopped",
            &chat,
            "■ 项目主控停下了这一轮，之前交付的结果不变：先不改了",
            "■ 项目主控 stopped this round; what was delivered before stands: 先不改了",
        ),
    ];
    for (run, kind, by, zh, en) in cases {
        assert_eq!(stopped(run, kind, by.clone(), Lang::Zh), [zh], "{kind}");
        assert_eq!(stopped(run, kind, by.clone(), Lang::En), [en], "{kind}");
    }
    let theirs = [
        (false, "session.interrupted", false, "‖ 你：停下这一轮", "‖ You: Stopped this turn"),
        (
            true,
            "session.interrupted",
            false,
            "‖ 你：打断这一轮，转为人工接管",
            "‖ You: Interrupted this turn, and took over by hand",
        ),
        (
            true,
            "session.interrupted",
            true,
            "‖ 你：停下这一轮，以当前结果完成子任务",
            "‖ You: Stopped this turn, and finished the subtask with the result so far",
        ),
    ];
    for (run, kind, finish, zh, en) in theirs {
        let by = json!({ "finish": finish });
        assert_eq!(stopped(run, kind, by.clone(), Lang::Zh), [zh]);
        assert_eq!(stopped(run, kind, by, Lang::En), [en]);
    }
    assert!(stopped(true, "run.cancelled", json!({}), Lang::Zh).is_empty(), "the page says they stopped it");
}

/// An approval of dispatched work, or a question, that comes while the chat that hears it first is at work
/// shows as its card where it came, once; what the agent will read of it never waits above the composer, where
/// what the person and whoever handed the work out say does, with whose it is.
#[test]
fn what_is_asked_of_a_chat_at_work_shows_as_it_comes() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "对账" })));
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "followup", "prompt": "对账" })));
    log.add(ev("tool.completed").actor("lead").data(json!({ "callId": "c1", "tool": "shell", "status": "completed" })));
    let back = HandedBack {
        key: Some("a1".into()),
        ..serde_json::from_value(handed(HandedWhy::Asked, "rm -rf build")).unwrap()
    };
    let send = |log: &mut Log, id: &str, actor: &str, data: Value| {
        let mut d = json!({ "id": id, "delivery": "pending" });
        d.as_object_mut().unwrap().extend(data.as_object().unwrap().clone());
        log.add(ev("user.message").actor(actor).to("lead").data(d));
        log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": "queued" })));
    };
    send(
        &mut log,
        "m1",
        "janus",
        json!({ "text": "你派出的「导出」（c1，Codex）要批准才能往下做，用 send 回答", "handed": back }),
    );
    let came = log.events.len() as i64 - 1;
    let told = json!({ "text": "做完了（Janus 送来的）", "handed": handed(HandedWhy::Done, "做完了") });
    send(&mut log, "m2", "janus", told);
    send(&mut log, "m3", "janus", json!({ "text": "再补一个测试", "by": "loop", "byName": "账本巡检" }));
    send(&mut log, "m4", "user", json!({ "text": "先看表头" }));
    let rows = |v: &RecordView| serde_json::to_value(&v.sessions["member:lead"].rows).unwrap();
    let asks = |v: &RecordView| -> Vec<i64> {
        let shown = rows(v);
        let seqs = shown.as_array().unwrap().iter().filter_map(|r| r["seq"].as_i64());
        seqs.filter(|s| matches!(v.lines.get(s), Some(Line::HandedBack { line, .. }) if line.contains("rm -rf")))
            .collect()
    };
    let v = log.view_in(Lang::Zh, true, &members());
    let waiting = |v: &RecordView| -> Vec<String> {
        v.sessions["member:lead"].pending.iter().map(|p| format!("{} | {}", p.label, p.text)).collect()
    };
    let queued =
        ["来自值班「账本巡检」 · 排队 · 这一轮结束后发送 | 再补一个测试", "排队 · 这一轮结束后发送 | 先看表头"];
    assert_eq!((waiting(&v), asks(&v)), (queued.map(String::from).to_vec(), vec![came]));
    let en = waiting(&log.view_in(Lang::En, true, &members()));
    assert_eq!(en[0], "From the Loop “账本巡检” · Queued · Sends after this turn | 再补一个测试");

    log.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input", "note": "turn_over" })));
    log.add(ev("message.delivered").to("lead").data(json!({ "ids": ["m1"] })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "批准了" })));
    let v = log.view_in(Lang::Zh, true, &members());
    assert_eq!(asks(&v), [came], "read, it does not show again");
    let of_it = |l: &&Line| matches!(l, Line::HandedBack { line, .. } if line.contains("rm -rf"));
    assert_eq!(v.lines.values().filter(of_it).count(), 1);
}

/// What came back to a Loop is a line each, as in a chat, which opens to all of it; the turn before did not
/// work until then.
#[test]
fn what_came_back_to_a_loop_says_which_work_and_what_came_of_it() {
    let mut log = Log::default();
    log.add(ev("run.created").data(json!({ "kind": "loop", "goal": "对账" })));
    log.add(ev("loop.woke").data(json!({ "reason": "timer", "n": 1 })));
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "followup", "prompt": "看一眼" })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "派出去了" })));
    log.add(ev("loop.slept").data(json!({ "until": null })));
    let hour = 3_600_000;
    for (why, said) in [(HandedWhy::Done, "## 结论\n\n表头改好了"), (HandedWhy::Failed, "模型不可用")] {
        log.add(ev("loop.dispatch_ended").data(handed(why, said)));
        log.events.last_mut().unwrap().ts += hour;
    }
    log.add(ev("loop.woke").data(json!({ "reason": "dispatch", "n": 2 })));
    let lines = |l: Lang| -> Vec<(String, String)> {
        let v = log.view_in(l, true, &members());
        let shown = serde_json::to_value(&v.sessions["member:lead"].rows).unwrap();
        let seqs: Vec<i64> = shown.as_array().unwrap().iter().filter_map(|r| r["seq"].as_i64()).collect();
        let said = |seq: &i64| match v.lines.get(seq) {
            Some(Line::HandedBack { line, text, .. }) => Some((line.clone(), text.clone())),
            _ => None,
        };
        seqs.iter().filter_map(said).collect()
    };
    let zh = lines(Lang::Zh);
    let heads: Vec<_> = zh.iter().map(|(line, _)| line.as_str()).collect();
    assert_eq!(heads, ["Claude Opus 交回「导出账单支持 CSV」：表头改好了", "「导出账单支持 CSV」中断了：模型不可用"]);
    assert_eq!(zh[0].1, "## 结论\n\n表头改好了", "opened, it says all of it");
    assert_eq!(lines(Lang::En)[0].0, "Claude Opus handed back “导出账单支持 CSV”: 表头改好了");

    let v = log.view_in(Lang::Zh, true, &members());
    let rows = serde_json::to_value(&v.sessions["member:lead"].rows).unwrap();
    let head = rows.as_array().unwrap().iter().find(|r| r["kind"] == "head").expect("the turn's own line").clone();
    assert!(head["end"].as_i64().unwrap() - head["start"].as_i64().unwrap() < hour, "{head}");
}

/// What a Loop asks the person is its digital employee's to ask: no lead, and nothing goes on meanwhile. A
/// team's lead asks as it did.
#[test]
fn a_loops_question_is_its_digital_employees() {
    let ask = |kind: &str| {
        let mut log = Log::default();
        log.add(ev("run.created").actor("user").data(json!({ "kind": kind, "goal": "对账" })));
        log.add(ev("question.escalated").actor("lead").to("user").data(json!({
            "key": "q-lead-1", "question": "直接改，还是只列出来？", "options": ["列出来", "直接改"],
        })));
        log
    };
    let by = json!({ "members": [{ "id": "lead", "name": "项目主控", "lead": true }] });
    let said = |log: &Log, l: Lang| {
        let v = log.view_in(l, true, &by);
        let open = v.board.pending.iter().find(|o| o.you).expect("it waits for the person");
        assert_eq!(open.title, v.cards[0].title, "the inbox says it as the card does");
        (v.cards[0].title.clone(), v.cards[0].footnote.clone())
    };
    let told = |a: &str, b: &str| (a.to_string(), b.to_string());
    let log = ask("loop");
    assert_eq!(said(&log, Lang::Zh), told("项目主控等你拍板：直接改，还是只列出来？", "你回答以后它接着做。"));
    let en = told("项目主控 needs your call: 直接改，还是只列出来？", "It goes on once you answer.");
    assert_eq!(said(&log, Lang::En), en);
    let team = said(&ask("goal"), Lang::Zh);
    assert!(team.0.starts_with("负责人等你拍板：") && team.1.starts_with("负责人在等这个决定期间"), "{team:?}");
}

/// The card of a chat's work says the call its turn is on, not the agent's own report of a call to Janus's tools,
/// nor one of those once it is done, nor what the turn before was last at.
#[test]
fn a_card_says_only_what_its_work_is_at() {
    let mut log = Log::default();
    let told = |log: &mut Log| {
        log.add(ev("session.prompt").to("lead").data(json!({ "channel": "followup", "prompt": "改首页" })));
    };
    let call = |log: &mut Log, kind: &str, data: Value| log.add(ev(kind).actor("lead").data(data));
    let janus = json!({ "callId": "j1", "tool": "janus.dispatch", "args": { "goal": "改首页配色" } });
    let echo =
        json!({ "callId": "e1", "tool": "other", "input": "{}", "mcp": { "server": "janus", "tool": "dispatch" } });
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "首页" })));
    told(&mut log);
    assert_eq!(doing(&log, Lang::Zh), None);
    call(&mut log, "tool.started", janus.clone());
    call(&mut log, "tool.started", echo.clone());
    assert_eq!(doing(&log, Lang::Zh).as_deref(), Some("正在派出「改首页配色」"));
    assert_eq!(doing(&log, Lang::En).as_deref(), Some("Handing out “改首页配色”"));
    call(&mut log, "tool.completed", janus);
    call(&mut log, "tool.call", echo);
    assert_eq!(doing(&log, Lang::Zh), None, "handed out, its card says so");

    let shell = json!({ "callId": "c1", "tool": "execute", "input": "pytest" });
    call(&mut log, "tool.started", shell.clone());
    assert_eq!(doing(&log, Lang::Zh).as_deref(), Some("正在运行 pytest"));
    call(&mut log, "tool.call", shell);
    assert_eq!(doing(&log, Lang::Zh).as_deref(), Some("运行 pytest"));
    log.add(
        ev("user.message").actor("user").to("lead").data(json!({ "id": "m1", "text": "快点", "delivery": "pending" })),
    );
    assert_eq!(doing(&log, Lang::Zh).as_deref(), Some("运行 pytest"), "it waits for the turn to end");
    told(&mut log);
    assert_eq!(doing(&log, Lang::Zh), None, "a turn that has only begun is at nothing yet");
}

/// Why work broke off is said the way the app says it elsewhere, not in the agent's protocol: on its card, and
/// in the line that came back to the chat.
#[test]
fn work_that_broke_off_says_why_in_words() {
    const RAW: &str = "session/prompt: API Error: 401 authentication_error: OAuth token has expired";
    let who = json!({ "members": [{ "id": "lead", "name": "小林", "lead": true, "agentName": "Codex" }] });
    let card = |raw: &str, l: Lang| {
        let mut log = goal_run();
        log.add(ev("run.failed").data(json!({ "error": raw, "reason": "failed" })));
        let words = Words::of(l, &who, jiff::tz::TimeZone::UTC);
        let s = goal_standing(&row(RecordKind::Goal, RecordStatus::Failed), &log.state(), false, &words);
        (s.state.text, s.detail)
    };
    let said = |state: &str, why: &str| (state.to_string(), why.to_string());
    assert_eq!(card(RAW, Lang::Zh), said("中断了", "Codex 没有登录，或凭据失效了"));
    assert_eq!(card(RAW, Lang::En).1, "Codex is not signed in, or its credentials expired");
    assert_eq!(card("", Lang::Zh), said("中断了", ""));
    assert_eq!(card("画图的服务没有响应", Lang::Zh), said("中断了", "画图的服务没有响应"), "one it does not know");

    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "对账" })));
    let back = handed(HandedWhy::Failed, &format!("任务失败：{RAW}"));
    let d = json!({ "id": "m1", "text": "中断了", "delivery": "pending", "handed": back });
    log.add(ev("user.message").actor("janus").to("lead").data(d));
    log.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "prompt" })));
    let mut words = Words::of(Lang::Zh, &members(), jiff::tz::TimeZone::UTC);
    let given = |agent: &str| crate::words::Given {
        title: "导出账单支持 CSV".into(),
        owner: LogOwner::Solo,
        people: vec![],
        agent: agent.into(),
        delivered: None,
    };
    words.dispatched.insert("c1".into(), given("Codex"));
    let v = fold(&log.events).view(true, false, &words, Layout::default());
    let line =
        v.lines.into_values().find_map(|l| if let Line::HandedBack { line, .. } = l { Some(line) } else { None });
    assert_eq!(line.as_deref(), Some("「导出账单支持 CSV」中断了：Codex 没有登录，或凭据失效了"));
}
