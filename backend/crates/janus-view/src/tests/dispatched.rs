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
