//! A chat's running turn in view, and its fold once it is over (`unfold`).

use super::super::turns::{self, Row};
use super::turns::{add, chat_rows, kinds, none, shown_rows, turn};
use super::*;
use std::collections::HashMap;

/// A chat's turn goes on.
fn running() -> Log {
    let mut log = turn();
    log.events.truncate(log.events.len() - 2);
    log
}

fn head(rows: &[Row]) -> (i64, Option<bool>, Option<String>) {
    let head =
        |r: &Row| if let Row::Head { id, open, heading, .. } = r { Some((*id, *open, heading.clone())) } else { None };
    rows.iter().find_map(head).expect("a turn has its line")
}

/// While it goes on, all of it is in view as it came, each command and change on its own; once its reply is
/// there it folds to its line, and the reply and the files it changed stay.
#[test]
fn a_running_turn_is_open_and_folds_once_over() {
    let log = running();
    let rows = chat_rows(&log, true);
    let at_it = [
        "section:attempt.started+0",
        "head:open",
        "activity:1:folded",
        "activity:1:open",
        "text:2",
        "activity:1:open",
        "activity:1:open",
    ];
    assert_eq!(kinds(&log, &shown_rows(&rows, &none())), at_it, "its changes show where it made them, with no card");
    let card = [&at_it[..1], &["head:folded", "edits:1"]].concat();
    let id = head(&rows).0;
    assert_eq!(kinds(&log, &shown_rows(&rows, &HashMap::from([(id, false)]))), card, "folded by hand, it stays folded");
    assert_eq!(turns::edited_files(&rows).len(), 1, "the changes of the chat count it all along");

    let mut log = log;
    add(&mut log, "member.message", json!({ "text": "导出加好了。" }));
    let over = chat_rows(&log, false);
    let folded = ["section:attempt.started+0", "head:folded", "text:1:reply", "edits:1"];
    assert_eq!(kinds(&log, &shown_rows(&over, &none())), folded);
    assert!(!turns::in_view(&over, &[]).contains(&5), "its calls are sent when it is opened");
    let opened = [&at_it[..], &["text:1:reply", "edits:1"]].concat();
    assert_eq!(kinds(&log, &shown_rows(&over, &HashMap::from([(id, true)]))), opened, "opened by hand, as it was");
}

/// A turn cut short has no reply to read instead: it stays open, also when it had said something before.
#[test]
fn a_turn_cut_short_stays_open() {
    let mut silent = running();
    silent.events.retain(|e| e.kind() != EventKind::MemberMessage);
    assert_eq!(head(&chat_rows(&silent, false)).1, Some(true), "over without a word");
    for said in [false, true] {
        let mut log = running();
        if said {
            add(&mut log, "member.message", json!({ "text": "接着跑" }));
        }
        add(&mut log, "session.interrupted", json!({}));
        assert_eq!(head(&chat_rows(&log, false)).1, Some(true), "interrupted, said: {said}");
    }
}

/// Reading and searching in a row are one line, its calls a click away.
#[test]
fn reading_in_a_row_is_one_line() {
    let mut log = Log::default();
    for (id, tool) in [("c1", "read"), ("c2", "search"), ("c3", "read"), ("c4", "execute"), ("c5", "read")] {
        add(&mut log, "tool.call", json!({ "callId": id, "tool": tool, "input": id, "status": "completed" }));
    }
    let rows = chat_rows(&log, true);
    assert_eq!(kinds(&log, &rows), ["head:open", "activity:3:folded", "activity:1:open", "activity:1:folded"]);
}

/// Calls made at once come back in any order: each row stays where its call began, under the same id.
#[test]
fn a_call_that_comes_back_keeps_its_place() {
    let start = |log: &mut Log, id: &str| {
        add(log, "tool.started", json!({ "callId": id, "tool": "execute", "input": id, "live": true }));
    };
    let end = |log: &mut Log, id: &str| {
        add(log, "tool.call", json!({ "callId": id, "tool": "execute", "input": id, "status": "completed" }));
    };
    let ids = |log: &Log| -> Vec<i64> {
        let rows = chat_rows(log, true);
        rows.iter().filter_map(|r| if let Row::Activity { id, .. } = r { Some(*id) } else { None }).collect()
    };
    let mut log = Log::default();
    log.add(ev("user.message").actor("user").to("m1").data(json!({ "text": "跑", "delivery": "prompt" })));
    start(&mut log, "a");
    start(&mut log, "b");
    let before = ids(&log);
    end(&mut log, "b");
    assert_eq!(ids(&log), before);
    end(&mut log, "a");
    assert_eq!(ids(&log), before);

    // An agent that counts its calls from one again in each turn: the earlier call stays in its own.
    add(&mut log, "member.message", json!({ "text": "跑完了。" }));
    add(&mut log, "member.status", json!({ "status": "waiting_for_input" }));
    log.add(ev("user.message").actor("user").to("m1").data(json!({ "text": "再跑", "delivery": "prompt" })));
    start(&mut log, "a");
    let going = ids(&log);
    assert!(going.len() == 3 && going.starts_with(&before), "shown while it runs: {going:?}");
    end(&mut log, "a");
    let after = ids(&log);
    assert_eq!(after, going);
    assert!(after.len() == 3 && after.starts_with(&before) && !before.contains(&after[2]), "{after:?}");

    // One that was over as soon as it was told of has no start: it is this turn's too.
    add(&mut log, "member.message", json!({ "text": "又跑完了。" }));
    add(&mut log, "member.status", json!({ "status": "waiting_for_input" }));
    log.add(ev("user.message").actor("user").to("m1").data(json!({ "text": "还跑", "delivery": "prompt" })));
    end(&mut log, "a");
    let at_once = ids(&log);
    assert!(at_once.len() == 4 && at_once.starts_with(&after) && !after.contains(&at_once[3]), "{at_once:?}");
}

/// The running line says what the agent last called its thinking; one that gives its thoughts no heading has
/// none, and a turn that is over says what it did.
#[test]
fn a_running_turn_says_what_it_is_thinking_about() {
    let mut log = running();
    assert_eq!(head(&chat_rows(&log, true)).2, None, "先跑测试 is no heading");
    add(&mut log, "member.thought", json!({ "text": "**Checking the export**\n\nIt writes one row too many." }));
    add(&mut log, "member.thought", json!({ "text": "还要看一下编码。" }));
    assert_eq!(head(&chat_rows(&log, true)).2.as_deref(), Some("Checking the export"));
    assert_eq!(head(&chat_rows(&log, false)).2, None);
}

/// Only a chat's summary unfolds: a team's and a Loop's turn is one line while it goes on, and the detail is
/// open from first to last, its changes in their card.
#[test]
fn only_a_chats_summary_unfolds() {
    let drawn = |kind: &str, detail: bool| {
        let mut log = Log::default();
        log.add(ev("run.created").actor("user").data(json!({ "kind": kind, "workdir": "/w", "git": false })));
        log.add(ev("member.status").actor("lead").data(json!({ "status": "thinking", "session": "s1" })));
        let said = json!({ "id": "m1", "text": "改一下", "delivery": "prompt" });
        log.add(ev("user.message").actor("user").to("lead").data(said));
        let edit = json!({ "callId": "c1", "tool": "edit", "input": "a.py", "status": "completed",
                           "diffs": [{ "path": "/w/a.py", "old": "a", "new": "b" }] });
        log.add(ev("tool.call").actor("lead").data(edit));
        let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC);
        let v = fold(&log.events).view(true, false, &words, Layout { detail, ..Layout::default() });
        let rows = &v.sessions[&crate::sessions::member_key("lead")].rows;
        assert!(rows.iter().any(|r| matches!(r, Row::Head { running: true, .. })), "{kind}: {rows:?}");
        let card =
            rows.iter().find_map(|r| if let Row::Edits { while_folded, .. } = r { Some(!while_folded) } else { None });
        (head(rows).1, card)
    };
    assert_eq!(drawn("chat", false), (Some(true), Some(false)));
    for kind in ["goal", "loop"] {
        assert_eq!(drawn(kind, false), (Some(false), Some(true)), "{kind}");
    }
    for kind in ["chat", "goal", "loop"] {
        assert_eq!(drawn(kind, true), (Some(true), Some(true)), "{kind}, in detail");
    }
}

/// Those a chat's agent handed work to fold with the turn that did, where they stood in it; one that failed, or
/// waits for an approval, is seen without opening it. A compaction is where it was, folded or not.
#[test]
fn what_needs_a_look_stays_when_its_turn_folds() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "workdir": "/w", "git": false })));
    log.add(
        ev("user.message").actor("user").to("lead").data(json!({ "id": "m1", "text": "查", "delivery": "prompt" })),
    );
    for id in ["done", "failed", "asks"] {
        let d = json!({ "id": id, "parent": null, "name": id, "opens": true, "untold": false });
        log.add(ev("subagent.spawned").actor("lead").data(d));
    }
    log.add(ev("session.compaction").actor("lead").data(json!({ "state": "completed" })));
    for (id, state) in [("done", "completed"), ("failed", "failed")] {
        log.add(ev("subagent.ended").actor("lead").data(json!({ "id": id, "state": state, "ms": 9000, "said": "" })));
    }
    let asked = json!({ "key": "k", "title": "push", "kind": "execute", "options": [], "subagent": { "id": "asks", "name": "asks" } });
    log.add(ev("approval.requested").actor("lead").data(asked));
    let shown = |log: &Log, busy: bool| {
        let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC);
        let v = fold(&log.events).view(busy, false, &words, Layout::default());
        let rows = &v.sessions[&crate::sessions::member_key("lead")].rows;
        let name = |seq: &i64| match v.lines.get(seq) {
            Some(crate::lines::Line::Subagent(s)) => Some(s.name.clone()),
            _ if log.events.iter().any(|e| e.seq == *seq && e.kind() == EventKind::SessionCompaction) => {
                Some("room".into())
            }
            _ => None,
        };
        let folded = turns::folded_turns(rows, &|_| None);
        let names = rows.iter().filter(|r| turns::shows(r, &folded));
        let names: Vec<String> =
            names.filter_map(|r| if let Row::Item { seq, .. } = r { name(seq) } else { None }).collect();
        (head(rows).1, names)
    };
    assert_eq!(shown(&log, true), (Some(true), ["done", "failed", "asks", "room"].map(String::from).to_vec()));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "查完了。" })));
    log.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input", "note": "turn_over" })));
    assert_eq!(shown(&log, true), (Some(false), ["failed", "asks", "room"].map(String::from).to_vec()));
}
