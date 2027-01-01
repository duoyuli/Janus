//! The agents an agent handed work to by itself, as its conversation shows them.

use super::super::lines::Line;
use super::super::preview::{Conversation, Previews};
use super::super::subagents::{SubagentLine, SubagentState};
use super::super::turns::Row;
use super::*;
use janus_session::subagents::{Doing, Now};
use std::collections::HashMap;

fn began(log: &mut Log, id: &str, more: Value) {
    let mut d = json!({ "id": id, "parent": null, "name": format!("任务 {id}"), "opens": true, "untold": false });
    d.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    log.add(ev("subagent.spawned").actor("m1").subtask("T1").data(d));
}

fn ended(log: &mut Log, id: &str, state: &str) {
    let d = json!({ "id": id, "state": state, "ms": 24_000, "calls": 3, "said": "\n共 3 处：\n```text\na.rs b.rs c.rs\n```" });
    log.add(ev("subagent.ended").actor("m1").subtask("T1").data(d));
}

fn lines_of(view: &RecordView) -> Vec<&SubagentLine> {
    view.lines.values().filter_map(|l| if let Line::Subagent(s) = l { Some(s) } else { None }).collect()
}

fn view_with(log: &Log, at_work: Option<&[(&str, Doing)]>, detail: bool) -> RecordView {
    let mut words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC);
    words.subagents = at_work.map(|all| {
        let now = |d: &Doing| Now { doing: d.clone(), asks: false, moved: 1 };
        all.iter().map(|(id, d)| (id.to_string(), now(d))).collect::<HashMap<_, _>>()
    });
    fold(&log.events).view(true, false, &words, Layout { detail, ..Layout::default() })
}

/// In a team's subtask: one line each, where it was handed the work, saying how it stands. One that never said
/// how it ended is at work only while its agent is there; what one handed on is not here.
#[test]
fn each_says_how_it_stands() {
    let mut log = goal_run();
    for (id, more) in [("a", json!({})), ("b", json!({})), ("c", json!({})), ("d", json!({})), ("e", json!({}))] {
        began(&mut log, id, more);
    }
    began(&mut log, "f", json!({ "untold": true, "opens": false }));
    began(&mut log, "g", json!({ "parent": "a" }));
    ended(&mut log, "b", "completed");
    ended(&mut log, "c", "failed");
    ended(&mut log, "d", "cancelled");
    let reading =
        Doing::Call { tool: "read".into(), title: "Read".into(), input: "/tmp/x/a/customers.py".into(), over: false };
    let view = view_with(&log, Some(&[("a", reading)]), true);
    let told: Vec<(&str, SubagentState, &str, &str)> = lines_of(&view)
        .iter()
        .map(|s| (s.id.as_str(), s.state, s.doing.as_str(), s.badge.as_ref().map_or("", |b| b.text.as_str())))
        .collect();
    assert_eq!(
        told,
        [
            ("a", SubagentState::Running, "正在读 customers.py", ""),
            ("b", SubagentState::Done, "", ""),
            ("c", SubagentState::Failed, "", "失败"),
            ("d", SubagentState::Stopped, "", "已停止"),
            ("e", SubagentState::Lost, "", "中断了"),
            ("f", SubagentState::Untold, "", "已派出"),
        ]
    );
    let b = lines_of(&view)[1];
    assert_eq!((b.took.as_str(), b.said.as_str(), b.preview.as_str()), ("24 秒", "共 3 处： a.rs b.rs c.rs", ""));
    assert_eq!(lines_of(&view)[0].preview, "subtask:T1");
    // What one that was stopped last said is no result.
    assert_eq!(lines_of(&view)[3].said, "");
    // Parameters as they come in are no words: the call's title is.
    let coming = Doing::Call {
        tool: "read".into(),
        title: "customers.py".into(),
        input: "{\"path\": \"cus".into(),
        over: false,
    };
    assert_eq!(lines_of(&view_with(&log, Some(&[("a", coming)]), true))[0].doing, "正在读 customers.py");
    // It is no member of the team, and no subtask.
    assert!(!view.state.members.contains_key("a") && view.state.subtasks.len() == 2);
}

/// One at work stays in view under a folded turn, and folds with it once over, counted in its line.
#[test]
fn one_over_folds_with_its_turn() {
    let mut log = goal_run();
    log.add(ev("session.prompt").to("m1").subtask("T1").data(json!({ "channel": "attempt" })));
    began(&mut log, "a", json!({}));
    began(&mut log, "b", json!({}));
    let folds = |view: &RecordView| -> Vec<bool> {
        let at = |r: &Row| match r {
            Row::Item { seq, fold, .. } if matches!(view.lines.get(seq), Some(Line::Subagent(_))) => Some(*fold),
            _ => None,
        };
        view.sessions["subtask:T1"].rows.iter().filter_map(at).collect()
    };
    ended(&mut log, "a", "completed");
    assert_eq!(folds(&view_with(&log, None, false)), [true, false]);
    ended(&mut log, "b", "completed");
    log.add(ev("member.message").actor("m1").subtask("T1").data(json!({ "text": "都查完了" })));
    let view = view_with(&log, None, false);
    assert_eq!(folds(&view), [true, true]);
    let said = json!(view.sessions["subtask:T1"].rows).to_string();
    assert!(said.contains("派出 2 个子 Agent"), "{said}");
}

/// A frame of one at work changes its conversation's preview alone; the end of the turn leaves those that go on,
/// and its end on record takes it away.
#[test]
fn a_frame_says_what_one_does_now() {
    let mut log = goal_run();
    let mut p = Previews::new(Lang::Zh, "/tmp/x".into());
    let here = Conversation::Subtask("T1".into());
    let frame = |id: &str, moved: u64, over: bool| {
        json!({ "kind": "subagent", "actor": "m1", "subtask": "T1", "seq": 4, "id": id, "moved": moved, "over": over,
            "asks": false, "doing": { "at": "call", "tool": "execute", "title": "ls", "input": "ls", "over": true } })
    };
    assert!(p.apply(&frame("a", 3, false)).contains(&here));
    p.apply(&frame("b", 1, false));
    let of = |p: &Previews| -> Vec<(String, String, u64)> {
        let all = p.of(&Conversation::Subtask("T1".into())).map(|p| p.subagents.clone()).unwrap_or_default();
        all.into_iter().map(|(id, a)| (id, a.doing, a.moved)).collect()
    };
    let (a, b) = (("a".to_string(), "运行 ls".to_string(), 3), ("b".to_string(), "运行 ls".to_string(), 1));
    assert_eq!(of(&p), [a.clone(), b]);
    p.apply(&json!({ "kind": "say", "actor": "m1", "subtask": "T1", "seq": 4, "text": "写", "thought": "" }));
    p.apply(&json!({ "kind": "end", "actor": "m1", "subtask": "T1" }));
    assert_eq!((of(&p).len(), p.of(&here).unwrap().text.as_str()), (2, ""));
    assert!(p.apply(&frame("b", 2, true)).contains(&here));
    assert_eq!(of(&p), [a]);
    ended(&mut log, "a", "completed");
    assert!(p.recorded(log.events.last().unwrap()).contains(&here));
    assert!(p.of(&here).is_none());
    assert!(p.apply(&frame("a", 9, true)).is_empty(), "told late, it is gone already");
}
