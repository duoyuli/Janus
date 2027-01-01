//! What a chat's agent runs in the background, and the turns it begins by itself: the row over the composer
//! while something runs, and what is left in the conversation.

use super::super::lines::{CallState, Line};
use super::super::preview::{Conversation, Previews};
use super::*;

/// The lead says it, one second after the last.
fn add(log: &mut Log, kind: &str, d: Value) {
    log.add(ev(kind).actor("lead").data(d));
}

/// Command `name` begins: its call comes back, and it runs on.
fn start(log: &mut Log, name: &str) {
    let command = format!("run {name}");
    add(
        log,
        "tool.call",
        json!({ "callId": format!("c-{name}"), "tool": "execute", "input": command, "output": "", "status": "background" }),
    );
    add(
        log,
        "background.started",
        json!({ "id": name, "callId": format!("c-{name}"), "command": command, "since": 5_000, "canStop": name != "b" }),
    );
}

fn end(log: &mut Log, name: &str, how: &str, more: Value) {
    let mut d = json!({ "id": name, "callId": format!("c-{name}"), "tool": "execute", "input": format!("run {name}"), "output": "", "how": how, "ms": 42_000 });
    d.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    add(log, "background.ended", d);
}

fn status(log: &mut Log, status: &str) {
    add(log, "member.status", json!({ "status": status }));
}

/// A chat whose turn is over with `a` and `b` in the background.
fn running() -> Log {
    let mut log = chat_opened();
    start(&mut log, "a");
    start(&mut log, "b");
    status(&mut log, "waiting_for_input");
    log
}

fn shown(log: &Log, live: bool, l: Lang) -> super::super::sessions::SessionView {
    let words = Words::of(l, &json!({}), jiff::tz::TimeZone::UTC);
    fold(&log.events).view(live, false, &words, Layout::default()).sessions["member:lead"].clone()
}

/// The line of event `seq`, as the conversation shows it.
fn line_at(log: &Log, seq: i64, l: Lang) -> super::super::lines::ToolLine {
    let words = Words::of(l, &json!({}), jiff::tz::TimeZone::UTC);
    match fold(&log.events).view(true, false, &words, Layout::default()).lines.remove(&seq) {
        Some(Line::Tool(t)) => t,
        other => panic!("{seq}: {other:?}"),
    }
}

/// The row counts what runs, and goes with the last of it. The composer is that of a chat at rest.
#[test]
fn the_row_says_what_runs_now() {
    let mut log = running();
    let v = shown(&log, true, Lang::Zh);
    assert!(v.idle && v.composer == super::super::sessions::Composer::Converse);
    assert_eq!(
        json!(v.background),
        json!({ "title": "2 个命令在后台运行", "commands": [
            { "id": "a", "command": "run a", "since": 5_000, "canStop": true },
            { "id": "b", "command": "run b", "since": 5_000, "canStop": false },
        ] })
    );
    assert_eq!(shown(&log, true, Lang::En).background.unwrap().title, "2 commands running in the background");
    assert_eq!(shown(&log, false, Lang::Zh).background, None, "its session is gone, and they are with it");
    end(&mut log, "a", "stopped", json!({}));
    let left = shown(&log, true, Lang::En).background.unwrap();
    assert_eq!((left.title.as_str(), left.commands.len()), ("1 command running in the background", 1));
    end(&mut log, "b", "completed", json!({}));
    assert_eq!(shown(&log, true, Lang::Zh).background, None);
}

/// A plan that waits on the person leaves the row as it is.
#[test]
fn the_row_stays_while_a_plan_waits() {
    let mut log = running();
    let before = shown(&log, true, Lang::Zh).background;
    status(&mut log, "working");
    let options = json!([{ "optionId": "yes", "name": "Yes", "kind": "allow_once", "plan": "approve" }]);
    let plan = json!({ "key": "k1", "member": "lead", "title": "Approve Plan", "plan": { "text": "# 改 a" }, "options": options });
    add(&mut log, "approval.requested", plan);
    let v = shown(&log, true, Lang::Zh);
    assert_eq!((v.requests.len(), v.background), (1, before), "both are there");
}

/// The line each leaves says how it ended; its call in the turn says that it went on.
#[test]
fn each_leaves_a_line_that_says_how_it_ended() {
    let line = |how: &str, more: Value, l: Lang| {
        let mut log = running();
        end(&mut log, "a", how, more);
        let seq = log.events.last().unwrap().seq;
        let t = line_at(&log, seq, l);
        (t.verb, t.what, t.state, t.badge.map(|b| b.text).unwrap_or_default())
    };
    let cases = [
        ("completed", json!({ "exit": 0 }), CallState::Done, "后台运行完", ""),
        ("failed", json!({ "exit": 3 }), CallState::Failed, "后台运行完", "失败 · 退出码 3"),
        ("failed", json!({}), CallState::Failed, "后台运行完", "失败"),
        ("stopped", json!({ "exit": -1 }), CallState::Cancelled, "后台运行过", "已停止"),
        ("over", json!({}), CallState::Done, "后台运行完", ""),
        ("closed", json!({}), CallState::Cancelled, "后台运行过", "随会话关闭而结束"),
        ("lost", json!({}), CallState::Cancelled, "后台运行过", "Janus 重启后已经不在了"),
    ];
    for (how, more, state, verb, badge) in cases {
        assert_eq!(line(how, more, Lang::Zh), (verb.into(), "run a".into(), state, badge.into()), "{how}");
    }
    let en = line("lost", json!({}), Lang::En);
    assert_eq!((en.0.as_str(), en.3.as_str()), ("Ran in the background", "Gone: Janus restarted"));
    let codex = line("completed", json!({ "input": "/bin/zsh -lc 'npm run dev'" }), Lang::Zh);
    assert_eq!(codex.1, "npm run dev", "without the shell it was handed to");
    let mut wrote = running();
    end(&mut wrote, "a", "completed", json!({ "output": "1\n2\n3" }));
    let seq = wrote.events.last().unwrap().seq;
    assert_eq!(line_at(&wrote, seq, Lang::Zh).tail, None, "one line, however much it wrote");
    let log = running();
    let call = log.events.iter().find(|e| e.kind() == EventKind::ToolCall).unwrap().seq;
    let t = line_at(&log, call, Lang::Zh);
    assert_eq!((t.verb.as_str(), t.state, t.badge), ("转到后台运行", CallState::Done, None));
}

/// The turn the agent begins by itself is one of the conversation's, at work until it is over, and nobody's
/// words stand over it. What ended before it stays with the turn that left it running.
#[test]
fn a_turn_of_its_own_is_a_turn() {
    let mut log = running();
    end(&mut log, "a", "completed", json!({ "output": "编译好了" }));
    add(&mut log, "turn.began", json!({}));
    add(&mut log, "member.message", json!({ "text": "编译过了，接着跑测试。" }));
    let v = shown(&log, true, Lang::Zh);
    assert!(v.busy && !v.idle);
    assert_eq!(v.composer, super::super::sessions::Composer::Managed);
    status(&mut log, "waiting_for_input");
    let v = shown(&log, true, Lang::Zh);
    assert!(v.idle);
    let rows = json!(v.rows);
    let rows = rows.as_array().unwrap();
    let heads: Vec<&Value> = rows.iter().filter(|r| r["kind"] == "head").collect();
    let began = log.events.iter().find(|e| e.kind() == EventKind::TurnBegan).unwrap().seq;
    assert_eq!((heads.len(), heads[1]["turn"].as_i64()), (2, Some(began)));
    assert!(rows.iter().all(|r| r["seq"] != began), "nothing stands over it");
    let ended = rows
        .iter()
        .find(|r| r["seq"] == log.events.iter().find(|e| e.kind() == EventKind::BackgroundEnded).unwrap().seq);
    assert_eq!(
        (&ended.unwrap()["turn"], &ended.unwrap()["kind"]),
        (&heads[0]["turn"], &json!("item")),
        "seen, not folded away"
    );
}

/// Its work is in view while it is at it and folds to one line, with how long it took, once it has answered,
/// as in a turn the person opened.
#[test]
fn a_turn_of_its_own_unfolds_and_folds() {
    let last = |log: &Log| {
        let rows = json!(shown(log, true, Lang::Zh).rows);
        let head = rows.as_array().unwrap().iter().rev().find(|r| r["kind"] == "head").unwrap().clone();
        (head["open"] == true, head["running"] == true, text(&head["summary"]))
    };
    let mut log = running();
    end(&mut log, "a", "completed", json!({ "exit": 0 }));
    add(&mut log, "turn.began", json!({}));
    assert!(last(&log).1, "at work before it has done anything");
    add(
        &mut log,
        "tool.call",
        json!({ "callId": "t", "tool": "execute", "input": "cargo test", "output": "ok", "status": "completed" }),
    );
    let (open, at_work, _) = last(&log);
    assert!(open && at_work);
    end(&mut log, "b", "stopped", json!({}));
    let (open, at_work, _) = last(&log);
    assert!(open && at_work, "another that ends meanwhile leaves it at work");
    add(&mut log, "member.message", json!({ "text": "测试都过了。" }));
    status(&mut log, "waiting_for_input");
    let (open, at_work, summary) = last(&log);
    assert!(!open && !at_work && summary.starts_with("工作了 "), "{summary}");
}

/// The last lines of each are in the conversation's preview until it is over, whatever its turns do.
#[test]
fn what_it_writes_outlives_the_turn() {
    let lead = Conversation::Member("lead".into());
    let mut p = Previews::default();
    let says =
        |id: &str, out: &str| json!({ "kind": "background", "actor": "lead", "seq": 1, "id": id, "output": out });
    p.apply(&says("a", "1\n2"));
    p.apply(&says("b", "x"));
    p.apply(&json!({ "kind": "say", "actor": "lead", "seq": 1, "text": "写到一半", "thought": "" }));
    p.apply(&json!({ "kind": "end", "actor": "lead", "seq": 1 }));
    let s = p.of(&lead).unwrap();
    assert!(s.text.is_empty() && s.background["a"] == "1\n2" && s.background["b"] == "x");
    let mut log = Log::default();
    status(&mut log, "waiting_for_input");
    end(&mut log, "a", "completed", json!({}));
    end(&mut log, "b", "completed", json!({}));
    p.recorded(&log.events[1]);
    assert_eq!(p.of(&lead).unwrap().background.len(), 1);
    assert!(p.apply(&says("a", "late")).is_empty());
    p.recorded(&log.events[2]);
    assert!(p.of(&lead).is_none());
}
