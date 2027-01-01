//! A conversation in turns, as the app's tests had it (`ChatTurnsTests`), and how a client applies
//! the person's clicks to the rows (`shown_rows`).

use super::super::asked::AskedFold;
use super::super::turns::{self, Gap, Options, Row, Stats};
use super::super::unfold::Begun;
use super::*;
use std::collections::HashMap;

/// A subtask session's events: `m1` on `T1` unless said otherwise, one second apart.
pub(super) fn add(log: &mut Log, kind: &str, d: Value) {
    log.add(ev(kind).actor("m1").subtask("T1").data(d));
}

/// An attempt with Janus's system layer, then one turn: thinking, two commands, an edit, a remark
/// between them, and the reply.
pub(super) fn turn() -> Log {
    let mut l = Log::default();
    l.add(ev("attempt.started").to("m1").subtask("T1").data(json!({ "agentName": "Claude Code", "prompt": "做 T1" })));
    l.add(
        ev("session.prompt").to("m1").subtask("T1").data(json!({ "channel": "collaboration", "prompt": "协作约定" })),
    );
    l.add(ev("session.prompt").to("m1").subtask("T1").data(json!({ "channel": "instructions", "prompt": "指令" })));
    add(&mut l, "member.thought", json!({ "text": "先跑测试" }));
    add(
        &mut l,
        "tool.call",
        json!({ "callId": "c1", "tool": "execute", "input": "pytest -q", "output": "3 passed", "status": "completed" }),
    );
    add(&mut l, "member.message", json!({ "text": "测试都过了，" }));
    add(&mut l, "member.message", json!({ "text": "接着改导出。" }));
    add(
        &mut l,
        "tool.call",
        json!({ "callId": "c2", "tool": "edit", "input": "export.py", "status": "completed",
                "diffs": [{ "path": "/w/export.py", "old": "a\nb", "new": "a\nc\nd" }] }),
    );
    add(
        &mut l,
        "tool.call",
        json!({ "callId": "c3", "tool": "execute", "input": "pytest -q", "output": "4 passed", "status": "completed" }),
    );
    add(&mut l, "member.message", json!({ "text": "导出加好了，" }));
    add(&mut l, "member.message", json!({ "text": "测试 4 个都过。" }));
    l
}

fn counts(log: &Log) -> impl Fn(i64, usize) -> (usize, usize) + '_ {
    move |seq, i| {
        let e = log.events.iter().find(|e| e.seq == seq).unwrap();
        let x = &e.data.as_ref().unwrap()["diffs"][i];
        janus_model::run::diff::edit(&text(&x["old"]), &text(&x["new"]), None).1
    }
}

/// The rows of `log` at a level, `busy` when its newest turn runs.
fn rows_of(log: &Log, detail: bool, busy: bool, workdir: &str) -> Vec<Row> {
    let evs: Vec<&Event> = log.events.iter().collect();
    rows_with(log, &evs, &Begun::of(&evs), detail, busy, workdir, false)
}

/// The rows of `log` as a chat's summary has them (`unfold`), without the calls that came back.
pub(super) fn chat_rows(log: &Log, busy: bool) -> Vec<Row> {
    let evs: Vec<&Event> = log.events.iter().collect();
    let begun = Begun::of(&evs);
    rows_with(log, &turns::shown(&evs, &RunState::default(), &[]), &begun, false, busy, "", true)
}

fn rows_with(
    log: &Log,
    evs: &[&Event],
    begun: &Begun,
    detail: bool,
    busy: bool,
    workdir: &str,
    unfolds: bool,
) -> Vec<Row> {
    let c = counts(log);
    let st = RunState::default();
    let news: Vec<i64> = vec![];
    turns::rows(
        evs,
        &Options {
            unfolds,
            begun,
            detail,
            busy,
            replaying: false,
            workdir,
            lang: Lang::Zh,
            counts: &c,
            st: &st,
            words: &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC),
            news: &news,
            whose: "lead",
            asked: &AskedFold::default(),
        },
    )
}

/// What a client shows: the rows with the person's clicks (`open`, by row id) applied.
pub(super) fn shown_rows(rows: &[Row], open: &HashMap<i64, bool>) -> Vec<Row> {
    let heads: HashMap<i64, Option<bool>> = rows
        .iter()
        .filter_map(|r| match r {
            Row::Head { turn, open: o, id, .. } => Some((*turn, o.map(|o| *open.get(id).unwrap_or(&o)))),
            _ => None,
        })
        .collect();
    let folded: std::collections::HashSet<i64> =
        heads.iter().filter(|(_, o)| **o == Some(false)).map(|(t, _)| *t).collect();
    assert_eq!(folded, turns::folded_turns(rows, &|id| open.get(&id).copied()), "as the server works it out");
    rows.iter()
        .filter(|r| turns::shows(r, &folded))
        .cloned()
        .map(|mut r| {
            match &mut r {
                Row::Head { id, open: Some(o), .. } | Row::Activity { id, open: Some(o), .. } => {
                    *o = *open.get(id).unwrap_or(o)
                }
                _ => {}
            }
            r
        })
        .collect()
}

pub(super) fn kinds(log: &Log, rows: &[Row]) -> Vec<String> {
    let kind = |seq: i64| log.events.iter().find(|e| e.seq == seq).unwrap().kind.clone();
    let state = |o: &Option<bool>| match o {
        Some(true) => "open",
        Some(false) => "folded",
        None => "-",
    };
    rows.iter()
        .map(|r| match r {
            Row::Section { seq, injected, .. } => format!("section:{}+{}", kind(*seq), injected.len()),
            Row::Item { seq, .. } => format!("item:{}", kind(*seq)),
            Row::Head { open, .. } => format!("head:{}", state(open)),
            Row::Activity { events, open, .. } => format!("activity:{}:{}", events.len(), state(open)),
            Row::Older { count, .. } => format!("older:{count}"),
            Row::Text { events, reply, .. } => format!("text:{}{}", events.len(), if *reply { ":reply" } else { "" }),
            Row::Edits { files, .. } => format!("edits:{}", files.len()),
            Row::Post { post, .. } => format!("post:{}", post.kind.as_str()),
        })
        .collect()
}

pub(super) fn none() -> HashMap<i64, bool> {
    HashMap::new()
}

/// A finished turn folds to the agent's line: the reply and the files it changed stay, the work
/// opens on a click. Janus's injected layer is listed under its attempt at the detail level only.
#[test]
fn a_finished_turn_folds_to_its_reply() {
    let log = turn();
    let rows = rows_of(&log, false, false, "");
    assert_eq!(
        kinds(&log, &shown_rows(&rows, &none())),
        ["section:attempt.started+0", "head:folded", "text:2:reply", "edits:1"]
    );
    assert_eq!(kinds(&log, &rows_of(&log, true, false, ""))[0], "section:attempt.started+2");
    let Row::Head { start, end, stats, summary, member, .. } = &rows[1] else { panic!("no head") };
    assert_eq!(end - start, 10000, "from the attempt's start to its last event");
    assert_eq!(stats, "运行 2 条命令 · 改 1 个文件");
    assert_eq!(summary, "工作了 10 秒 · 运行 2 条命令 · 改 1 个文件");
    assert_eq!(member, "m1");
    let Row::Edits { files, .. } = rows.last().unwrap() else { panic!("no edits") };
    assert_eq!((files[0].added, files[0].removed), (2, 1));
    assert_eq!(files[0].changes[0].seq, 8);
}

/// How long a turn takes is counted from when its session started, however long the agent took to say anything:
/// the clock does not jump back once the turn is over. One a message opened later counts from that message.
#[test]
fn a_turn_counts_from_the_same_moment_while_it_runs_and_once_it_is_over() {
    let head = |log: &Log, busy: bool| {
        let rows = rows_of(log, false, busy, "");
        rows.iter().rev().find_map(|r| match r {
            Row::Head { start, summary, running, .. } => Some((*start, summary.clone(), *running)),
            _ => None,
        })
    };
    let started = json!({ "agentName": "Codex", "prompt": "做 T1" });
    for (kind, data) in [("attempt.started", started), ("loop.woke", json!({ "reason": "schedule" }))] {
        let mut log = Log::default();
        log.add(ev(kind).to("m1").subtask("T1").data(data));
        let from = log.events[0].ts;
        assert_eq!(head(&log, true).map(|h| h.0), Some(from), "{kind}: nothing said yet");
        add(&mut log, "member.thought", json!({ "text": "先看看" }));
        add(&mut log, "member.message", json!({ "text": "做好了。" }));
        log.events[1].ts = from + 48_000;
        log.events[2].ts = from + 52_000;
        assert_eq!(head(&log, true), Some((from, String::new(), true)), "{kind}");
        assert_eq!(head(&log, false), Some((from, "工作了 52 秒".into(), false)), "{kind}");

        let mut log = Log::default();
        log.add(ev(kind).to("m1").subtask("T1").data(json!({ "agentName": "Codex" })));
        log.add(ev("user.message").actor("user").to("m1").subtask("T1").data(json!({ "text": "在吗" })));
        add(&mut log, "member.message", json!({ "text": "在" }));
        log.events[1].ts = from + 3_600_000;
        log.events[2].ts = from + 3_602_000;
        for busy in [true, false] {
            assert_eq!(head(&log, busy).map(|h| h.0), Some(from + 3_600_000), "{kind}: from the message");
        }
    }
}

/// How long it took follows the words before it with a space only where it opens with a number.
#[test]
fn a_turn_over_at_once_took_under_a_second() {
    let mut log = Log::default();
    add(&mut log, "user.message", json!({ "text": "在吗" }));
    add(&mut log, "member.message", json!({ "text": "在" }));
    log.events[1].ts = log.events[0].ts + 400;
    let line = rows_of(&log, false, false, "").into_iter().find_map(|r| match r {
        Row::Head { summary, .. } => Some(summary),
        _ => None,
    });
    assert_eq!(line.as_deref(), Some("工作了不到 1 秒"));
}

/// Opened (by the person, or the detail level), the work shows in order: calls grouped, the
/// remark between them quieter than the reply; the person's own click wins over the level.
#[test]
fn an_open_turn_shows_its_work_in_order() {
    let log = turn();
    let rows = rows_of(&log, true, false, "");
    let open = [
        "section:attempt.started+2",
        "head:open",
        "activity:2:open",
        "text:2",
        "activity:2:open",
        "text:2:reply",
        "edits:1",
    ];
    assert_eq!(kinds(&log, &shown_rows(&rows, &none())), open);
    let head = turns::head_id(log.events[3].seq);
    assert_eq!(
        kinds(&log, &shown_rows(&rows, &HashMap::from([(head, false)]))),
        ["section:attempt.started+2", "head:folded", "text:2:reply", "edits:1"]
    );
    // Opening the folded turn of the summary level shows what the detail level shows, its calls folded.
    let summary = rows_of(&log, false, false, "");
    assert_eq!(
        kinds(&log, &shown_rows(&summary, &HashMap::from([(head, true)]))),
        [
            "section:attempt.started+0",
            "head:open",
            "activity:2:folded",
            "text:2",
            "activity:2:folded",
            "text:2:reply",
            "edits:1"
        ]
    );
    let gaps: Vec<Gap> = rows
        .iter()
        .map(|r| match r {
            Row::Section { gap, .. }
            | Row::Item { gap, .. }
            | Row::Head { gap, .. }
            | Row::Activity { gap, .. }
            | Row::Older { gap, .. }
            | Row::Text { gap, .. }
            | Row::Edits { gap, .. }
            | Row::Post { gap, .. } => *gap,
        })
        .collect();
    assert_eq!(gaps, [Gap::None, Gap::Block, Gap::Line, Gap::Loose, Gap::Line, Gap::Block, Gap::Block]);
}

/// While the agent is at it, the summary shows the turn as its one line, which names the step the
/// agent is on (its newest call); the work opens on a click, its newest calls open. The detail
/// shows every call, and nothing is called its reply yet.
#[test]
fn a_running_turn_is_one_line_in_the_summary() {
    let mut log = turn();
    log.events.truncate(log.events.len() - 2);
    let newest = log.events.last().unwrap().seq;
    let rows = rows_of(&log, false, true, "");
    assert_eq!(kinds(&log, &shown_rows(&rows, &none())), ["section:attempt.started+0", "head:folded", "edits:1"]);
    let Row::Head { id, running, summary, step, stats, .. } = &rows[1] else { panic!() };
    assert!(*running && summary.is_empty(), "a running turn's line is its clock and its stats");
    assert_eq!((stats.as_str(), *step), ("运行 2 条命令 · 改 1 个文件", Some(newest)));
    let drawn = turns::in_view(&rows, &[]);
    assert!(drawn.contains(&newest) && !drawn.contains(&(newest - 1)), "only the step is drawn: {drawn:?}");
    assert_eq!(
        kinds(&log, &shown_rows(&rows, &HashMap::from([(*id, true)]))),
        ["section:attempt.started+0", "head:open", "activity:2:folded", "text:2", "activity:2:open", "edits:1"]
    );
    let detail = rows_of(&log, true, true, "");
    assert_eq!(
        kinds(&log, &shown_rows(&detail, &none())),
        ["section:attempt.started+2", "head:open", "activity:2:open", "text:2", "activity:2:open", "edits:1"]
    );
    let Row::Head { step, .. } = &detail[1] else { panic!() };
    assert_eq!(*step, None, "the detail shows the step among the calls");

    // Its newest words, with nothing after them yet, are its reply so far: they stay in view.
    add(&mut log, "member.message", json!({ "text": "导出加好了，" }));
    let rows = rows_of(&log, false, true, "");
    assert_eq!(
        kinds(&log, &shown_rows(&rows, &none())),
        ["section:attempt.started+0", "head:folded", "text:1:reply", "edits:1"]
    );
    assert_eq!(kinds(&log, &shown_rows(&rows_of(&log, true, true, ""), &none()))[5], "text:1");
    // A call after them makes them words along the way: they fold with the work.
    add(&mut log, "tool.started", json!({ "callId": "c4", "tool": "execute", "input": "git log", "live": true }));
    let rows = rows_of(&log, false, true, "");
    assert_eq!(kinds(&log, &shown_rows(&rows, &none())), ["section:attempt.started+0", "head:folded", "edits:1"]);
    let Row::Head { step, .. } = &rows[1] else { panic!() };
    assert_eq!(*step, Some(log.events.last().unwrap().seq));
}

/// A turn that has only just started has its line already: in the summary it is all that says the
/// agent is at it.
#[test]
fn a_turn_just_sent_has_its_line() {
    let mut log = Log::default();
    log.add(ev("user.message").actor("user").to("m1").data(json!({ "text": "看看日志", "delivery": "prompt" })));
    for detail in [false, true] {
        let rows = rows_of(&log, detail, true, "");
        assert_eq!(kinds(&log, &rows), ["item:user.message", "head:-"]);
        let Row::Head { running, member, step, .. } = &rows[1] else { panic!() };
        assert!(*running && member == "m1" && step.is_none());
    }
    assert_eq!(kinds(&log, &rows_of(&log, false, false, "")), ["item:user.message"], "nothing to say once over");
}

/// A turn over without a reply says so on its line, folded like any other; one that a line of its
/// own says ended (interrupted, failed) leaves that line to say it. Calls after the agent's last
/// words are work: they fold with the turn.
#[test]
fn a_turn_without_a_reply_says_how_it_ended() {
    let mut log = Log::default();
    add(&mut log, "member.thought", json!({ "text": "跑一下" }));
    add(&mut log, "tool.call", json!({ "callId": "c1", "tool": "execute", "input": "make", "status": "completed" }));
    let line = |log: &Log| -> String {
        rows_of(log, false, false, "")
            .iter()
            .find_map(|r| if let Row::Head { summary, .. } = r { Some(summary.clone()) } else { None })
            .unwrap()
    };
    assert_eq!(kinds(&log, &shown_rows(&rows_of(&log, false, false, ""), &none())), ["head:folded"]);
    assert_eq!(line(&log), "工作了 1 秒 · 运行 1 条命令 · 没有回复");
    assert_eq!(kinds(&log, &shown_rows(&rows_of(&log, true, false, ""), &none())), ["head:open", "activity:2:-"]);

    let mut stopped = log.clone();
    add(&mut stopped, "session.interrupted", json!({}));
    assert_eq!(
        kinds(&stopped, &shown_rows(&rows_of(&stopped, false, false, ""), &none())),
        ["head:folded", "item:session.interrupted"]
    );
    assert_eq!(line(&stopped), "工作了 2 秒 · 运行 1 条命令");
    let mut failed = log.clone();
    add(&mut failed, "attempt.failed", json!({ "error": "模型不可用" }));
    assert!(!line(&failed).contains("没有回复"));

    let mut said = Log::default();
    add(&mut said, "member.message", json!({ "text": "改好了，提交一下。" }));
    add(
        &mut said,
        "tool.call",
        json!({ "callId": "c1", "tool": "execute", "input": "git commit", "status": "completed" }),
    );
    assert_eq!(kinds(&said, &shown_rows(&rows_of(&said, false, false, ""), &none())), ["head:folded", "text:1:reply"]);
    assert_eq!(
        kinds(&said, &shown_rows(&rows_of(&said, true, false, ""), &none())),
        ["head:open", "text:1:reply", "activity:1:-"]
    );
}

/// What must not be missed stays when the work folds: a request, a message cut into the turn, a
/// result handed in; a person's message opens the next turn.
#[test]
fn pinned_items_stay_when_the_turn_folds() {
    let mut log = turn();
    log.events.truncate(log.events.len() - 2);
    add(&mut log, "approval.requested", json!({ "key": "k1" }));
    add(
        &mut log,
        "tool.call",
        json!({ "callId": "c4", "tool": "execute", "input": "git push", "status": "completed" }),
    );
    add(&mut log, "member.message", json!({ "text": "推上去了。" }));
    add(&mut log, "result.submitted", json!({ "summary": "完成" }));
    log.add(ev("user.message").actor("user").to("m1").data(json!({ "text": "再看看", "delivery": "prompt" })));
    add(&mut log, "member.message", json!({ "text": "好的。" }));
    let rows = rows_of(&log, false, false, "");
    assert_eq!(
        kinds(&log, &shown_rows(&rows, &none())),
        [
            "section:attempt.started+0",
            "head:folded",
            "item:approval.requested",
            "text:1:reply",
            "item:result.submitted",
            "edits:1",
            "item:user.message",
            "head:-",
            "text:1:reply"
        ]
    );
}

/// Calls that are all a turn did need no line of their own under the turn's.
#[test]
fn calls_alone_sit_under_the_turns_line() {
    let mut log = Log::default();
    add(&mut log, "tool.call", json!({ "callId": "c1", "tool": "read", "input": "a.py", "status": "completed" }));
    add(&mut log, "tool.started", json!({ "callId": "c2", "tool": "execute", "input": "pytest", "live": true }));
    assert_eq!(kinds(&log, &shown_rows(&rows_of(&log, true, true, ""), &none())), ["head:open", "activity:2:-"]);
    let summary = rows_of(&log, false, true, "");
    let head = turns::head_id(1);
    assert_eq!(kinds(&log, &shown_rows(&summary, &HashMap::from([(head, true)]))), ["head:open", "activity:2:-"]);
}

/// A file named by its path in the working directory and by its full path is one file.
#[test]
fn a_file_counts_once_whatever_its_path() {
    let mut log = Log::default();
    add(
        &mut log,
        "tool.call",
        json!({ "callId": "c1", "tool": "edit", "status": "completed", "paths": ["pay.js"],
                "diffs": [{ "path": "/w/pay.js", "old": "", "new": "x" }] }),
    );
    add(&mut log, "member.message", json!({ "text": "改好了" }));
    let evs: Vec<&Event> = log.events.iter().collect();
    assert_eq!(Stats::of(&evs, "/w").edited, 1);
}

/// An edit that failed or was cancelled changed nothing: neither the card of changed files nor the turn's line has it. A
/// file whose edit went through the second time is there once, with the lines of that one.
#[test]
fn only_edits_that_went_through_are_changes() {
    let edits = |tried: &[(&str, &str, &str)]| {
        let mut log = Log::default();
        for (i, (path, new, status)) in tried.iter().enumerate() {
            let diffs = json!([{ "path": format!("/w/{path}"), "old": "", "new": new }]);
            add(
                &mut log,
                "tool.call",
                json!({ "callId": format!("c{i}"), "tool": "edit", "status": status, "output": "x", "diffs": diffs }),
            );
        }
        add(&mut log, "member.message", json!({ "text": "改好了" }));
        let rows = rows_of(&log, false, false, "/w");
        let files: Vec<(String, usize)> = turns::edited_files(&rows).into_iter().map(|f| (f.path, f.added)).collect();
        let evs: Vec<&Event> = log.events.iter().collect();
        (files, Stats::of(&evs, "/w").edited)
    };
    assert_eq!(edits(&[("a.js", "x", "failed"), ("b.js", "x", "cancelled")]), (vec![], 0));
    let again = edits(&[("a.js", "1\n2\n3", "failed"), ("a.js", "1\n2", "completed"), ("b.js", "x", "failed")]);
    assert_eq!(again, (vec![("/w/a.js".into(), 2)], 1));
}

/// A turn's line counts what its Janus calls looked at, waited for and published, and those refused.
#[test]
fn looks_waits_and_refusals_are_counted_as_what_they_are() {
    let mut log = Log::default();
    for (id, tool) in [("c1", "janus.publish_artifact"), ("c2", "janus.read_artifact"), ("c3", "janus.status")] {
        add(&mut log, "tool.completed", json!({ "callId": id, "tool": tool, "status": "completed" }));
    }
    let mut add = |tool: &str, args: Value, status: &str| {
        log.add(
            ev("tool.completed")
                .actor("lead")
                .data(json!({ "callId": tool, "tool": tool, "args": args, "status": status })),
        );
    };
    add("janus.wait", json!({}), "completed");
    add("janus.issues", json!({}), "completed");
    add("janus.orchestrate", json!({ "subtasks": [] }), "failed");
    // What it did stands on its own line.
    add("janus.send", json!({ "to": "T1", "text": "x" }), "completed");
    let evs: Vec<&Event> = log.events.iter().collect();
    assert_eq!(
        Stats::of(&evs, "/w").text(Lang::Zh),
        "等协作者进展 1 次 · 看进展 1 次 · 看问题 1 次 · 发布 Artifact 1 次 · 其他操作 1 次 · 退回 1 次"
    );
    assert_eq!(
        Stats::of(&evs, "/w").text(Lang::En),
        "Waited for the collaborators 1 time · Checked progress 1 time · Looked at the issues 1 time · Published 1 artifact · 1 other action · Turned back 1 time"
    );
}

/// Janus's prompt that carries the person's message is part of the turn the message opened.
#[test]
fn the_prompt_carrying_a_message_stays_in_its_turn() {
    let mut log = Log::default();
    log.add(ev("user.message").actor("user").to("lead").data(json!({ "text": "接着做", "delivery": "prompt" })));
    log.add(ev("session.prompt").to("lead").data(json!({ "channel": "followup", "prompt": "继续：接着做" })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "好。" })));
    let rows = rows_of(&log, false, false, "");
    assert_eq!(
        kinds(&log, &shown_rows(&rows, &none())),
        ["item:user.message", "item:session.prompt", "head:-", "text:1:reply"]
    );
    let Row::Item { gap, .. } = &rows[1] else { panic!() };
    assert_eq!(*gap, Gap::Half, "a prompt right under the message it carries sits with it");
}

/// A turn that only says where the session stands has no work to fold: its status line stays.
#[test]
fn a_status_line_is_not_work() {
    let mut log = Log::default();
    log.add(
        ev("member.status")
            .actor("lead")
            .text("会话已打开，等待你的消息")
            .data(json!({ "status": "waiting_for_input" })),
    );
    assert_eq!(kinds(&log, &rows_of(&log, false, false, "")), ["item:member.status"]);
}

/// While a turn runs, the two levels differ at the bottom too: the summary shows its one line, no
/// call and no thought; the detail lists every one. Opened by hand, the summary lists them all
/// like the detail.
#[test]
fn the_levels_differ_where_a_running_turn_is() {
    let mut log = Log::default();
    add(&mut log, "member.thought", json!({ "text": "先看看" }));
    add(&mut log, "tool.call", json!({ "callId": "c1", "tool": "read", "input": "a.py", "status": "completed" }));
    add(&mut log, "tool.call", json!({ "callId": "c2", "tool": "execute", "input": "pytest", "status": "completed" }));
    add(&mut log, "tool.started", json!({ "callId": "c3", "tool": "execute", "input": "curl", "live": true }));
    let summary = rows_of(&log, false, true, "");
    assert_eq!(kinds(&log, &shown_rows(&summary, &none())), ["head:folded"]);
    assert_eq!(turns::in_view(&summary, &[]), [4].into(), "only the step its line names");
    assert_eq!(kinds(&log, &shown_rows(&rows_of(&log, true, true, ""), &none())), ["head:open", "activity:4:-"]);
    let Row::Head { id, .. } = &summary[0] else { panic!() };
    assert_eq!(kinds(&log, &shown_rows(&summary, &HashMap::from([(*id, true)]))), ["head:open", "activity:4:-"]);
}

/// Janus's own tools show once, by Janus's record: an agent's report of the same call is no row and no
/// count, however the agent titles it (`data.mcp` says whose it is), while its calls to another server stay,
/// Codex's included, whose input looks the same; a running call that came back shows as done.
#[test]
fn an_agents_report_of_a_janus_call_is_left_out() {
    let ask = json!({ "server": "janus", "tool": "ask" });
    let codex = "{\"arguments\":{\"question\":\"留吗\"},\"server\":\"janus\",\"tool\":\"ask\"}";
    // Title, kind and input as each agent reports it: Codex, Claude Code, Pi, Grok, OpenCode, Antigravity.
    for (title, kind, input) in [
        ("janus: ask", "execute", codex),
        ("janus: ask", "other", "{\"question\":\"留吗\"}"),
        ("mcp__janus__ask", "other", "{\"question\":\"留吗\"}"),
        ("janus__ask", "other", "{\"tool_name\":\"janus__ask\"}"),
        ("execute", "other", "{\"code\":\"return await tools.janus_r1.ask({})\"}"),
        ("MCP Tool ask", "execute", "{\"ServerName\":\"janus\"}"),
    ] {
        let mut log = Log::default();
        let own = json!({ "callId": "c1", "tool": kind, "input": input, "mcp": ask, "status": "completed" });
        log.add(ev("tool.started").actor("m1").subtask("T1").text(title).data(json!({ "callId": "c1", "tool": kind })));
        add(
            &mut log,
            "tool.completed",
            json!({ "tool": "janus.ask", "args": { "question": "留吗" }, "output": "送到" }),
        );
        log.add(ev("tool.call").actor("m1").subtask("T1").text(title).data(own));
        let evs: Vec<&Event> = log.events.iter().collect();
        let shown = turns::shown(&evs, &RunState::default(), &[]);
        assert_eq!(shown.iter().map(|e| e.seq).collect::<Vec<_>>(), [2], "{title}");
        assert_eq!(Stats::of(&shown, ""), Stats::default(), "{title}");
    }
    let mut log = Log::default();
    let other = json!({ "tool": "execute", "mcp": { "server": "notion", "tool": "search" },
        "input": "{\"arguments\":{},\"server\":\"notion\",\"tool\":\"search\"}", "callId": "c1", "status": "completed" });
    add(&mut log, "tool.call", other);
    // A library's server of the same name, reached through the router, is not Janus's.
    let routed =
        json!({ "tool": "other", "mcp": { "server": "janus", "tool": "ask", "via": "router" }, "callId": "c2" });
    add(&mut log, "tool.call", routed);
    let evs: Vec<&Event> = log.events.iter().collect();
    assert_eq!(turns::shown(&evs, &RunState::default(), &[]).len(), 2);
}

/// What sits beside the conversation (its plan) is not in it; a board tool still running is, by Janus's own
/// record, until it came back.
#[test]
fn side_facts_are_left_out() {
    let mut log = Log::default();
    log.add(ev("member.plan").actor("lead").data(json!({ "entries": [] })));
    log.add(ev("tool.started").actor("lead").data(json!({ "tool": "janus.wait", "callId": "c1" })));
    let evs: Vec<&Event> = log.events.iter().collect();
    let seqs = |evs: &[&Event]| turns::shown(evs, &RunState::default(), &[]).iter().map(|e| e.seq).collect::<Vec<_>>();
    assert_eq!(seqs(&evs), [2]);
    log.add(ev("tool.completed").actor("lead").data(json!({ "tool": "janus.wait", "callId": "c1" })));
    let evs: Vec<&Event> = log.events.iter().collect();
    assert_eq!(seqs(&evs), [3]);
}

/// A call cancelled with its turn shows only when it gave something back; one started and never
/// back is not running once its turn is over (a turn cut off before its calls were recorded, an
/// agent that died), and shows nothing then, but stays while its turn runs and in a replay.
#[test]
fn cut_off_calls_show_only_what_they_gave_back() {
    let mut log = Log::default();
    add(
        &mut log,
        "tool.call",
        json!({ "callId": "c1", "tool": "execute", "input": "make", "output": "", "status": "cancelled" }),
    );
    add(
        &mut log,
        "tool.call",
        json!({ "callId": "c2", "tool": "execute", "input": "make", "output": "building…", "status": "cancelled" }),
    );
    let evs: Vec<&Event> = log.events.iter().collect();
    let shown: Vec<i64> = turns::shown(&evs, &RunState::default(), &[]).iter().map(|e| e.seq).collect();
    assert_eq!(shown, [2]);
    let mut log = Log::default();
    add(&mut log, "tool.call", json!({ "callId": "c1", "tool": "read", "input": "a.py", "status": "completed" }));
    add(&mut log, "tool.started", json!({ "callId": "c2", "tool": "execute", "input": "pytest", "live": true }));
    assert_eq!(kinds(&log, &rows_of(&log, true, true, "")), ["head:open", "activity:2:-"], "running");
    assert_eq!(kinds(&log, &rows_of(&log, true, false, "")), ["head:open", "activity:1:-"], "over");
    let evs: Vec<&Event> = log.events.iter().collect();
    let c = counts(&log);
    let replay = turns::rows(
        &evs,
        &Options {
            unfolds: false,
            begun: &Begun::of(&evs),
            detail: true,
            busy: false,
            replaying: true,
            workdir: "",
            lang: Lang::Zh,
            counts: &c,
            st: &RunState::default(),
            words: &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC),
            asked: &AskedFold::default(),
            news: &[],
            whose: "lead",
        },
    );
    assert_eq!(kinds(&log, &replay), ["head:open", "activity:2:-"], "a replay shows it as it was then");
}

/// A library skill the agent read sits among its calls, not between groups of them.
#[test]
fn a_skill_read_sits_among_the_calls() {
    let mut log = Log::default();
    add(&mut log, "tool.call", json!({ "callId": "c1", "tool": "read", "input": "SKILL.md", "status": "completed" }));
    add(&mut log, "skill.used", json!({ "skill": "pdf" }));
    add(
        &mut log,
        "tool.call",
        json!({ "callId": "c2", "tool": "execute", "input": "pdftotext", "status": "completed" }),
    );
    add(&mut log, "member.message", json!({ "text": "好了" }));
    let rows = shown_rows(&rows_of(&log, true, false, ""), &none());
    assert_eq!(kinds(&log, &rows), ["head:open", "activity:3:-", "text:1:reply"]);
}

/// A steered message is shown where it was inserted: applying it only updates that bubble; a
/// Loop's session opens with its first wake, not with the run.
#[test]
fn a_steered_message_is_shown_once() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "loop", "workdir": "/tmp/ws" })));
    log.add(ev("loop.woke").data(json!({ "reason": "timer", "n": 3 })));
    log.add(
        ev("user.message")
            .actor("user")
            .to("lead")
            .data(json!({ "id": "m1", "text": "先看 T1", "delivery": "pending" })),
    );
    log.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "steer" })));
    log.add(ev("message.delivered").to("lead").data(json!({ "ids": ["m1"], "applied": true })));
    let st = log.state();
    let evs: Vec<&Event> = log.events.iter().collect();
    let shown: Vec<i64> = turns::shown(&evs, &st, &[]).iter().map(|e| e.seq).collect();
    assert_eq!(shown, [2, 4], "the wake, and the message where it was inserted");
}

/// The lead's rounds that only waited on the collaborators are one folded line, under the first round's
/// id, in either level; it opens to every call. A round that says something, a lone wait and the
/// running round stay as they are.
#[test]
fn rounds_that_only_wait_on_the_project_are_one_line() {
    let mut l = Log::default();
    let lead = |l: &mut Log, kind: &str, d: Value| l.add(ev(kind).actor("lead").data(d));
    let prompt = |l: &mut Log| l.add(ev("session.prompt").to("lead").data(json!({ "prompt": "看板有新进展" })));
    let wait = |l: &mut Log, n: usize| {
        lead(l, "tool.call", json!({ "callId": format!("w{n}"), "tool": "janus.wait", "status": "completed" }));
    };
    l.add(ev("user.message").actor("user").to("lead").data(json!({ "text": "开工" })));
    lead(&mut l, "member.message", json!({ "text": "派好了。" }));
    for n in 0..3 {
        prompt(&mut l);
        wait(&mut l, n);
        lead(&mut l, "tool.call", json!({ "callId": format!("b{n}"), "tool": "janus.board", "status": "completed" }));
    }
    prompt(&mut l);
    lead(&mut l, "member.message", json!({ "text": "T1 交了，接着等。" }));
    // A lone wait between two rounds that said something.
    prompt(&mut l);
    wait(&mut l, 9);
    prompt(&mut l);
    lead(&mut l, "member.message", json!({ "text": "都交了。" }));
    // The running round only waits, and is not folded into anything.
    prompt(&mut l);
    wait(&mut l, 10);

    for detail in [false, true] {
        let rows = rows_of(&l, detail, true, "");
        let heads: Vec<(i64, String, Option<bool>)> = rows
            .iter()
            .filter_map(|r| match r {
                Row::Head { turn, summary, open, .. } => Some((*turn, summary.clone(), *open)),
                _ => None,
            })
            .collect();
        let waited = heads.iter().find(|h| h.1.starts_with("等协作者进展")).expect("one line for the waits");
        assert_eq!(waited.0, 3, "under the first waiting round's id");
        assert_eq!(waited.1, "等协作者进展 · 3 轮 · 看进展 3 次");
        assert_eq!(waited.2, Some(false), "folded in both levels");
        assert_eq!(
            heads.iter().filter(|h| h.1.starts_with("等协作者进展")).count(),
            1,
            "a lone wait and the running round are not folded"
        );
        let shown = shown_rows(&rows, &HashMap::new());
        assert!(!shown.iter().any(|r| matches!(r, Row::Activity { turn: 3, .. })), "folded: none of its calls show");
        let opened = shown_rows(&rows, &HashMap::from([(turns::head_id(3), true)]));
        let calls: usize = opened
            .iter()
            .filter_map(|r| match r {
                Row::Activity { turn: 3, events, .. } => Some(events.len()),
                _ => None,
            })
            .sum();
        assert_eq!(calls, 6, "opened: every call of the three rounds");
    }
}

/// In the summary, an earlier turn's long reply shows its opening until it is opened; the newest
/// reply, a short one and every reply at the detail level show whole.
#[test]
fn an_earlier_long_reply_shows_its_opening_in_the_summary() {
    let long = format!("\n\n## 结论\n\n导出功能已经加好，测试全部通过。\n\n{}", "细节说明。".repeat(80));
    let mut l = turn();
    add(&mut l, "member.message", json!({ "text": long }));
    l.add(ev("session.prompt").to("m1").subtask("T1").data(json!({ "channel": "goal", "prompt": "再改一下" })));
    add(&mut l, "member.message", json!({ "text": long }));
    let summaries = |rows: &[Row]| -> Vec<(Option<String>, Option<bool>)> {
        rows.iter()
            .filter_map(|r| match r {
                Row::Text { reply: true, summary, open, .. } => Some((summary.clone(), *open)),
                _ => None,
            })
            .collect()
    };
    let summary = summaries(&rows_of(&l, false, false, "/w"));
    assert_eq!(summary, [(Some("导出功能已经加好，测试全部通过。".into()), Some(false)), (None, None)]);
    assert!(summaries(&rows_of(&l, true, false, "/w")).iter().all(|b| *b == (None, None)));
    // A reply about as short as its opening has nothing to fold.
    l = turn();
    l.add(ev("session.prompt").to("m1").subtask("T1").data(json!({ "channel": "goal", "prompt": "再改一下" })));
    add(&mut l, "member.message", json!({ "text": "好了。" }));
    assert!(summaries(&rows_of(&l, false, false, "/w")).iter().all(|b| *b == (None, None)));
}

/// What a client draws of the summary at first: the reply and what stays in view, not the work of
/// a folded turn; opening the turn brings its groups' lines, opening a group brings its calls.
#[test]
fn only_what_is_in_view_is_drawn_until_it_is_opened() {
    let l = turn();
    let rows = rows_of(&l, false, false, "/w");
    let seq = |kind: &str, text: &str| {
        l.events
            .iter()
            .find(|e| e.kind == kind && e.data.as_ref().is_some_and(|d| d.to_string().contains(text)))
            .unwrap()
            .seq
    };
    let (thought, test, reply) =
        (seq("member.thought", "先跑测试"), seq("tool.call", "c1"), seq("member.message", "导出加好了"));
    let head = rows.iter().find_map(|r| if let Row::Head { id, .. } = r { Some(*id) } else { None }).unwrap();
    let group = rows
        .iter()
        .find_map(
            |r| if let Row::Activity { id, events, .. } = r { events.contains(&test).then_some(*id) } else { None },
        )
        .unwrap();
    let first = turns::in_view(&rows, &[]);
    assert!(first.contains(&reply) && !first.contains(&test) && !first.contains(&thought), "{first:?}");
    let turn_open = turns::in_view(&rows, &[head]);
    assert!(!turn_open.contains(&test), "the turn's groups show their lines, not their calls");
    let group_open = turns::in_view(&rows, &[head, group]);
    assert!(group_open.contains(&test) && group_open.contains(&thought) && group_open.contains(&reply));
    // At the detail level everything is open from the start.
    let detail = rows_of(&l, true, false, "/w");
    assert!(turns::in_view(&detail, &[]).contains(&test));
}

#[test]
fn a_turn_counts_what_its_tools_did_as_each_language_writes_it() {
    let s = crate::turns::Stats { commands: 1, reads: 2, looked: 1, ..Default::default() };
    assert_eq!(s.text(Lang::Zh), "运行 1 条命令 · 读 2 个文件 · 看进展 1 次");
    assert_eq!(s.text(Lang::En), "Ran 1 command · Read 2 files · Checked progress 1 time");
}

/// What a collaborator wrote on the board stays in sight when its turn folds, as its own line; the call that
/// wrote it is no row beside it.
#[test]
fn progress_and_notes_are_lines_of_their_own() {
    let mut log = Log::default();
    log.add(ev("attempt.started").to("m1").subtask("T1").data(json!({ "agentName": "Codex", "prompt": "做 T1" })));
    add(&mut log, "tool.call", json!({ "callId": "c1", "tool": "execute", "input": "pytest", "status": "completed" }));
    for (call, kind, said) in [("7", "progress", "表头定了"), ("8", "note", "税额按行算")] {
        let args = json!({ "kind": kind, "text": said });
        add(&mut log, "tool.started", json!({ "callId": call, "tool": "janus.board_post", "args": args }));
        let d = json!({ "kind": kind, "text": said });
        log.add(ev("board.posted").actor("m1").subtask("T1").to("lead").data(d));
        add(
            &mut log,
            "tool.completed",
            json!({ "callId": call, "tool": "janus.board_post", "args": args, "status": "completed" }),
        );
    }
    add(&mut log, "member.message", json!({ "text": "做完了。" }));
    let rows = shown_rows(&rows_of(&log, false, false, ""), &none());
    assert_eq!(
        kinds(&log, &rows),
        ["section:attempt.started+0", "head:folded", "item:board.posted", "item:board.posted", "text:1:reply"]
    );
    let Row::Head { stats, .. } = &rows[1] else { panic!("no head") };
    assert_eq!(stats, "运行 1 条命令");
    let said = |lang: Lang| -> Vec<String> {
        let posts = log.events.iter().filter(|e| e.kind() == EventKind::BoardPosted);
        posts.map(|e| line_of(&crate::acts::posted(e, lang))).collect()
    };
    assert_eq!(said(Lang::Zh), ["写了进展：表头定了", "写了备注：税额按行算"]);
    assert_eq!(said(Lang::En), ["Posted progress: 表头定了", "Left a note: 税额按行算"]);
}

/// A running turn's line names the call it is on, not a look it is done with, which its counts have, nor one
/// from before what it did since.
#[test]
fn a_running_turn_names_only_what_it_is_on() {
    let step = |log: &Log| {
        let head = |r: &Row| match r {
            Row::Head { step, stats, .. } => Some((*step, stats.clone())),
            _ => None,
        };
        rows_of(log, false, true, "").iter().find_map(head).unwrap()
    };
    let mut log = Log::default();
    log.add(ev("attempt.started").to("m1").subtask("T1").data(json!({ "agentName": "Codex", "prompt": "做 T1" })));
    let look = json!({ "callId": "1", "tool": "janus.status", "args": {} });
    add(&mut log, "tool.started", look.clone());
    let at = log.events.last().unwrap().seq;
    assert_eq!(step(&log).0, Some(at), "while it looks");
    let mut back = look;
    back["status"] = json!("completed");
    add(&mut log, "tool.completed", back);
    assert_eq!(step(&log), (None, "看进展 1 次".into()));
    let run = json!({ "callId": "c1", "tool": "execute", "input": "pytest", "status": "completed" });
    add(&mut log, "tool.call", run);
    let at = log.events.last().unwrap().seq;
    assert_eq!(step(&log).0, Some(at));
    let posted =
        json!({ "callId": "2", "tool": "janus.board_post", "args": { "text": "好了" }, "status": "completed" });
    add(&mut log, "tool.completed", posted);
    assert_eq!(step(&log).0, None, "it wrote progress since");
}
