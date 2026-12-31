//! Work a chat handed out: what came of it in a line, on its card and in the chat's conversation; and, in
//! the work's own conversation, what whoever handed it out said, stopped and decided.

use super::*;
use crate::dispatched::goal_standing;
use crate::lines::Line;
use janus_kernel::records::{RecordOrigin, RecordRow};
use janus_model::dispatch::{HandedBack, HandedWhy};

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
    let v = log.view_in(l, true, &json!({ "members": [{ "id": "lead", "name": "接口人", "lead": true }] }));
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
        let s = goal_standing(&row(RecordKind::Goal, RecordStatus::Delivered), &log.state(), false, Lang::Zh);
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
        "firstAsked": { "chat": "hub", "name": "接口人" },
    })));
    log
}

fn members() -> Value {
    json!({ "members": [{ "id": "lead", "name": "小林", "lead": true }] })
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
    assert_eq!((above(&v), badge(&v).as_str()), (vec![], "等接口人审批"));
    assert_eq!(badge(&log.view_in(Lang::En, true, &members())), "Waiting for 接口人");

    log.add(ev("question.returned").to("user").data(json!({
        "key": "a1", "why": "unanswered", "name": "接口人", "approval": true,
    })));
    let v = log.view_in(Lang::Zh, true, &members());
    assert_eq!((above(&v), badge(&v).as_str()), (vec!["a1".to_string()], "等你审批"));
    // It is the one conversation of the page: nothing on the card says whose session asks.
    let labels: Vec<_> = v.cards[0].facts.iter().map(|(label, _)| label.as_str()).collect();
    assert_eq!(labels, ["原因"]);
}

/// Why an approval came to the person is said of an approval, and of whom, on the card and where it was asked.
#[test]
fn an_approval_that_came_back_says_why_and_whose_it_is() {
    let cases = [
        ("unanswered", "接口人看过了，留给你决定", "接口人 read it and leaves it to you"),
        ("took_long", "接口人一直没有审批", "接口人 has not decided for a while"),
        ("out_of_quota", "接口人的 Agent 额度用完了，批不了", "接口人's Agent is out of quota and cannot decide"),
        ("gone", "接口人的对话停了，批不了", "接口人's chat has stopped and cannot decide"),
        ("paused", "接口人暂停了，批不了", "接口人 is paused and cannot decide"),
        ("restarted", "接口人还没审批，Janus 就重启了", "Janus restarted before 接口人 decided"),
    ];
    for (why, zh, en) in cases {
        let mut log = asks_approval();
        let back = json!({ "key": "a1", "why": why, "name": "接口人", "approval": true });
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
            let d = json!({ "id": id, "text": text, "delivery": "pending", "by": "chat", "byName": "接口人" });
            log.add(ev("user.message").actor("janus").to("lead").text(text).data(d));
            log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": "prompt" })));
        }
        let mut words = Words::of(Lang::Zh, &members(), jiff::tz::TimeZone::UTC);
        let over = |line: &str| Some(crate::lines::SentBy { line: line.into(), people: vec![] });
        (words.sent_by, words.told_by) = (over("接口人派给小林"), over("接口人告诉小林"));
        let v = fold(&log.events).view(true, false, &words, Layout::default());
        let said = v.lines.into_values().filter_map(|line| match line {
            Line::Bubbles { items } => Some(items.into_iter().filter_map(|b| b.by).map(|by| by.line)),
            _ => None,
        });
        said.flatten().collect::<Vec<_>>()
    };
    let mut chat = Log::default();
    chat.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "goal": "" })));
    assert_eq!(by(chat), ["接口人派给小林", "接口人告诉小林", "接口人告诉小林"]);
    assert_eq!(by(goal_run()), ["接口人告诉小林"; 3]);
}

/// A refusal is said once, with what whoever refused added; how an approval was given or refused for good says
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
            "key": "a1", "title": "rm -rf build", "options": options, "firstAsked": { "chat": "hub", "name": "接口人" },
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
    assert_eq!(settled(no, "reject_once", Some(kept), Lang::Zh), of("接口人拒绝了", kept));
    assert_eq!(settled(no, "reject_once", None, Lang::En), of("接口人 denied it", ""));
    assert_eq!(settled(no, "reject_always", None, Lang::Zh), of("接口人拒绝了：始终拒绝", ""));
    assert_eq!(settled(yes, "allow_once", Some(kept), Lang::Zh), of("接口人批准了：允许一次", kept));
}
