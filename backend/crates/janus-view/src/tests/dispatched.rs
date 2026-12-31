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
