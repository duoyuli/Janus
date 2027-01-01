//! What sits beside a conversation (plan, controls, commands, usage, Git facts, messages on their
//! way), what its composer suggests, the live previews, and the run's documents, as the app's
//! tests had them (`SessionViewTests`, `ChatTurnsTests`, `MarkdownDocTests`, `ChatTests`).

use super::super::lines::Line;

use super::super::aside;
use super::super::docs::{DocsFold, Moved, Places, Source, mentions, top_of};
use super::super::preview::{Conversation, Previews};
use super::super::suggest::{self, Asking, Draft};
use super::*;
use janus_base::testkit::system::whole;
use janus_model::session::now::ContextRead;
use janus_session::acp::mentions::{Found, Typing};
use std::path::{Path, PathBuf};

fn subtask_events(log: &Log) -> Vec<&Event> {
    log.events.iter().collect()
}

fn add(log: &mut Log, kind: &str, d: Value) {
    log.add(ev(kind).actor("m1").subtask("T1").data(d));
}

/// The plan, controls, commands and usage beside a conversation come from its latest events.
#[test]
fn session_state_comes_from_the_latest_events() {
    let mut log = Log::default();
    add(
        &mut log,
        "session.controls",
        json!({ "model": { "id": "model", "current": "a", "options": [{ "value": "a", "name": "A" }, { "value": "b", "name": "B" }] },
                "controls": [
                    { "id": "mode", "name": "Mode", "category": "mode", "type": "select", "via": "mode", "current": "ask",
                      "options": [{ "value": "ask" }, { "value": "full" }] },
                    { "id": "ultracode", "name": "Ultracode", "category": "model_config", "type": "select", "via": "config",
                      "current": "off", "permission": false, "options": [{ "value": "on" }, { "value": "off" }] },
                    { "id": "solo", "type": "select", "current": "x", "options": [{ "value": "x" }] }] }),
    );
    add(
        &mut log,
        "member.plan",
        json!({ "entries": [{ "content": "读", "status": "completed" }, { "content": "补", "status": "skipped" },
            { "content": "跑", "status": "failed" }, { "content": "改", "status": "in_progress" }] }),
    );
    add(&mut log, "session.control", json!({ "id": "mode", "value": "full", "via": "mode" }));
    add(&mut log, "session.control", json!({ "id": "model", "failed": true }));
    add(&mut log, "session.commands", json!({ "commands": [{ "name": "compact", "description": "压缩" }] }));
    add(&mut log, "session.usage", json!({ "used": 50000, "size": 200000 }));
    add(&mut log, "session.usage", json!({ "totalTokens": 1500 }));
    let evs = subtask_events(&log);
    assert_eq!(
        aside::plan(&evs).iter().map(|s| (s.status.as_str(), s.over)).collect::<Vec<_>>(),
        [("completed", true), ("skipped", true), ("failed", true), ("in_progress", false)]
    );
    let c = aside::controls(&evs, false, Lang::Zh);
    assert_eq!(
        c.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        ["model", "mode"],
        "one choice is not offered, nor an option that is not a permission"
    );
    assert!(c[0].current == "a" && c[1].current == "full" && c[1].name == "模式" && c[1].via == "mode");
    assert_eq!(
        (c[0].value.as_str(), c[0].label.as_str()),
        ("A", "模型：A"),
        "the current choice by name, and the label"
    );
    assert_eq!(aside::controls(&evs, false, Lang::En)[1].label, "Mode: full");
    assert_eq!(aside::commands(&evs)[0].name, "compact");
    let u = aside::usage(&evs, None, Lang::Zh).unwrap();
    assert_eq!((u.percent, u.tokens), (Some(25), Some(1500)));
    assert_eq!(u.labels, "本会话 上下文 25%（50K / 200K） · 上一轮 1,500 tokens");
    assert_eq!(u.meter, "25% · 50K / 200K", "the share and the numbers behind it");
    assert_eq!(u.help, "本会话 上下文 25%（50K / 200K） · 上一轮 1,500 tokens\n本会话的数字不计入任务累计用量");
    assert_eq!(
        aside::usage(&evs, None, Lang::En).unwrap().labels,
        "Session context: 25% (50K / 200K) · Last turn: 1,500 tokens"
    );
    assert!(aside::usage(&[], None, Lang::Zh).is_none());
}

/// The session's own numbers: an agent that reports 0 before it read anything shows nothing yet,
/// and one with only a last turn shows its tokens.
#[test]
fn session_usage_is_labelled_apart_from_the_run_total() {
    let mut log = Log::default();
    add(&mut log, "session.usage", json!({ "used": 0, "size": 200000 }));
    add(&mut log, "session.usage", json!({ "used": 21000, "size": 200000 }));
    let c = aside::usage(&subtask_events(&log), None, Lang::Zh).unwrap();
    assert_eq!((c.tokens, c.percent), (None, Some(10)));
    assert_eq!(c.labels, "本会话 上下文 10%（21K / 200K）");
    assert_eq!(c.meter, "10% · 21K / 200K");
    assert_eq!(c.tone, Tone::Gray, "a context far from full is not a warning");
    add(&mut log, "session.usage", json!({ "used": 160000, "size": 200000 }));
    let full = aside::usage(&subtask_events(&log), None, Lang::Zh).unwrap();
    assert_eq!((full.percent, full.tone), (Some(80), Tone::Amber), "from four fifths of the window it warns");
    let mut log = Log::default();
    add(&mut log, "session.usage", json!({ "used": 21000 }));
    let n = aside::usage(&subtask_events(&log), None, Lang::Zh).unwrap();
    assert_eq!((n.percent, n.meter.as_str()), (None, "21K tokens"), "no size, no share and no window");
    assert_eq!(n.tone, Tone::Gray, "no share, no warning");
    let mut log = Log::default();
    add(&mut log, "session.usage", json!({ "totalTokens": 700 }));
    let t = aside::usage(&subtask_events(&log), None, Lang::Zh).unwrap();
    assert_eq!((t.labels.as_str(), t.meter.as_str()), ("上一轮 700 tokens", "700 tokens"));
    // A turn told call by call: its calls together, and not the turn's before.
    let call = |n: i64| json!([{ "model": "opus", "totalTokens": n }]);
    add(&mut log, "session.usage", json!({ "models": call(200) }));
    add(&mut log, "session.usage", json!({ "models": call(300), "sameTurn": true }));
    add(&mut log, "session.usage", json!({ "reached": call(1200) }));
    assert_eq!(aside::usage(&subtask_events(&log), None, Lang::Zh).unwrap().tokens, Some(500));
}

/// An attempt's header says which session it is in and why it runs again, and where it works.
#[test]
fn an_attempt_says_how_it_started() {
    let mut log = Log::default();
    log.add(ev("attempt.started").to("m1").subtask("T1").data(json!({
        "continuation": { "loaded": true, "from": "T1" }, "reopen": { "reason": "issues", "issues": ["I1", "I3"] },
        "git": { "repo": "/src/app", "branch": "main", "head": "0123456789abcdef" } })));
    log.add(
        ev("attempt.started")
            .to("m1")
            .subtask("T2")
            .data(json!({ "continuation": { "fallback": "context_over_75pct" } })),
    );
    log.add(
        ev("run.created")
            .actor("user")
            .data(json!({ "worktree": { "repo": "/src/app", "branch": "" }, "baseRef": "" })),
    );
    let n = aside::section_note(&log.events[0], Lang::Zh).unwrap();
    assert_eq!(n.note, " · 接上原会话 · 改问题 I1、I3");
    assert_eq!(n.git.as_deref(), Some("Git 仓库 /src/app · 分支 main · 提交 01234567"));
    assert_eq!(
        aside::section_note(&log.events[1], Lang::En).unwrap().note,
        " · New session (previous one was over 75% of its context)"
    );
    assert_eq!(
        aside::section_note(&log.events[2], Lang::Zh).unwrap().git.as_deref(),
        Some("Git 仓库 /src/app · detached HEAD")
    );
    assert_eq!(
        aside::subtask_git(&subtask_events(&log), "T1", Lang::En).as_deref(),
        Some("Git repository /src/app · branch main · commit 01234567")
    );
    assert!(aside::subtask_git(&subtask_events(&log), "T2", Lang::Zh).is_none(), "outside a worktree");
    let note = |d: Value, subtask: &str| {
        let mut log = Log::default();
        log.add(ev("attempt.started").subtask(subtask).data(d));
        aside::section_note(&log.events[0], Lang::Zh).unwrap().note
    };
    assert_eq!(note(json!({ "session": "s1" }), "T1"), "");
    assert_eq!(note(json!({ "resumed": true }), "T1"), " · 接上了原会话");
    assert_eq!(note(json!({ "continuation": { "from": "T1", "loaded": true } }), "T2"), " · 接上 T1 的会话");
    assert_eq!(
        note(
            json!({ "continuation": { "from": "T4", "loaded": false, "fallback": "no_session" }, "reopen": { "reason": "lead.retry" } }),
            "T4"
        ),
        " · 新开会话（这个子任务之前没有会话）"
    );
    assert_eq!(
        note(
            json!({ "continuation": { "loaded": false, "fallback": "context_over_75pct" }, "reopen": { "reason": "lead.reassign", "member": "m2" } }),
            "V1"
        ),
        " · 新开会话（原会话上下文超过 75%） · 从别人手里接过来"
    );
}

/// The conversation's view carries all of it, the messages still on their way and the requests
/// waiting on the person.
#[test]
fn a_conversation_carries_what_sits_beside_it() {
    let mut log = goal_run();
    log.add(
        ev("approval.requested").actor("researcher").subtask("T1").data(json!({ "key": "a-1", "reason": "写文件" })),
    );
    log.add(
        ev("user.message")
            .actor("user")
            .to("researcher")
            .subtask("T1")
            .text("先别改")
            .data(json!({ "id": "m1", "text": "先别改", "delivery": "pending" })),
    );
    log.add(ev("message.routed").to("researcher").subtask("T1").data(json!({ "id": "m1", "delivery": "queued" })));
    let v = log.view();
    let s = &v.sessions["subtask:T1"];
    // Its key, and the row it is about: the request's own line, its call being unknown.
    assert_eq!(s.requests.iter().map(|w| (w.key.as_str(), w.row)).collect::<Vec<_>>(), [("a-1", Some(5))]);
    assert_eq!(
        s.pending.iter().map(|p| (p.text.as_str(), p.label.as_str(), p.tone)).collect::<Vec<_>>(),
        [("先别改", "排队 · 这一轮结束后发送", janus_base::pill::Tone::Gray)]
    );
    assert!(!s.rows.is_empty() && s.notes.contains_key(&4), "the attempt's section has its note");
    assert!(matches!(v.lines.get(&4), Some(Line::Attempt { .. })), "and its header");
}

/// A draft with the caret at its end.
fn typed(before: &str) -> Draft<'_> {
    Draft { before, after: "" }
}

/// Typing `/` at the start asks for a command, `@` as the last word for a file; picking one
/// completes that word.
#[test]
fn composer_suggestions_complete_the_word_being_typed() {
    assert_eq!(suggest::asking(&typed("/re")), Some(Asking::Command("re".into())));
    assert_eq!(suggest::asking(&typed("/review now")), None);
    assert_eq!(
        suggest::asking(&typed("看看 @src/ma")),
        Some(Asking::File(Typing { at: 7, file: "src/ma".into(), over: 0 }))
    );
    assert_eq!(suggest::asking(&typed("看看 src")), None);
    let picked = |draft: &str, path: &str, outside: bool| {
        let found = |_: &str| vec![Found { path: path.into(), outside }];
        let mut offered = suggest::of_files(&typed(draft), Lang::Zh, found).rows;
        (offered.len() == 1).then(|| offered.remove(0))
    };
    let left = |draft: &str, path: &str| picked(draft, path, false).map(|r| r.completion);
    for (draft, path, after) in [
        ("看看 @src/ma", "src/main.rs", "看看 @src/main.rs "),
        ("看看@ma", "src/main.rs", "看看@src/main.rs "),
        ("看 @预", "预 算.md", "看 @\"预 算.md\" "),
        ("看 @\"预 ", "预 算.md", "看 @\"预 算.md\" "),
        // A folder is gone into; picked again as it stands, it is what is meant.
        ("看 @sr", "src/", "看 @src/"),
        ("看 @src/", "src/", "看 @src/ "),
        ("看 @我", "我的 资料/", "看 @\"我的 资料/"),
        ("看 @\"我的 资料/", "我的 资料/", "看 @\"我的 资料/\" "),
    ] {
        assert_eq!(left(draft, path).as_deref(), Some(after), "{draft}");
    }
    assert_eq!((left("me@sr", "src/"), left("/re", "src/")), (None, None), "an address, and no session to command");
    // With the caret in the middle: what is after it stays, but for the rest of the word, and the caret is
    // where the person goes on, as the apps count (`😀` is two).
    for (before, after, path, whole, caret) in [
        ("😀看@ma", "的开头", "main.rs", "😀看@main.rs 的开头", 12),
        ("看 @", "main.rs 好吗", "src/main.rs", "看 @src/main.rs 好吗", 15),
        ("看 @s", " 好吗", "src/", "看 @src/ 好吗", 7),
    ] {
        let found = |_: &str| vec![Found { path: path.into(), outside: false }];
        let row = suggest::of_files(&Draft { before, after }, Lang::Zh, found).rows.remove(0);
        assert_eq!((row.completion.as_str(), row.caret), (whole, caret));
    }
    assert_eq!(picked("@a", "a.md", false).unwrap().detail, "");
    assert_eq!(picked("@a", "a.md", true).unwrap().detail, "副本里没有，引用你文件夹里的");
}

fn cmd(name: &str, description: &str, hint: &str, skill: bool) -> aside::Command {
    aside::Command { name: name.into(), description: description.into(), hint: hint.into(), skill }
}

/// Commands rank as Lody ranks them: the name, its prefix, a word's prefix, anywhere, letters in
/// order, then only the description. Each source is a group of its own, the one holding the best
/// match first; nothing typed lists the agent's own before its skills.
#[test]
fn slash_commands_rank_by_how_they_match() {
    let mut cmds: Vec<aside::Command> =
        ["review-branch", "compact", "pr-review", "rename", "context", "mcp:review", "mcp:simple-search"]
            .iter()
            .map(|n| cmd(n, "", "", false))
            .collect();
    cmds.push(cmd("simplify", "review changed code", "", true));
    let menu = suggest::Menu { commands: cmds, said: suggest::Said::Now };
    let s = |q: &str| suggest::suggestions(&menu, &typed(&format!("/{q}")), Lang::Zh, |_| vec![]);
    let names = |q: &str| s(q).rows.iter().map(|r| r.label.trim_start_matches('/').to_string()).collect::<Vec<_>>();
    let groups = |q: &str| s(q).rows.iter().filter_map(|r| r.group.clone()).collect::<Vec<_>>();
    assert_eq!(names("review"), ["review-branch", "pr-review", "mcp:review", "simplify"]);
    assert_eq!(names("cpt"), ["compact"]);
    assert_eq!(names("co"), ["compact", "context", "simplify"], "the description (\"code\") comes last");
    assert_eq!(groups(""), ["Agent 命令", "Agent Skill", "Janus 命令"]);
    assert_eq!(names("simp"), ["simplify", "mcp:simple-search"], "the skills lead when they match best");
    assert_eq!(groups("simp"), ["Agent Skill", "Agent 命令"]);
    assert!(groups("cpt").is_empty(), "one group needs no heading");
    let first = s("").rows[0].clone();
    assert_eq!(
        (first.completion.as_str(), first.source, first.from.as_deref()),
        ("/review-branch ", Some(suggest::Source::Agent), Some("Agent"))
    );
    assert_eq!(s("").note, None, "the open session's own commands need no note");
    let files = suggest::suggestions(&menu, &typed("看 @sr"), Lang::Zh, |q| {
        assert_eq!(q, "sr");
        (0..10).map(|i| Found { path: format!("src/{i}.rs"), outside: false }).collect()
    });
    assert_eq!(files.rows.len(), 8);
    assert_eq!((files.rows[0].label.as_str(), files.rows[0].completion.as_str()), ("@src/0.rs", "看 @src/0.rs "));
}

/// Janus's own commands list beside the Agent's, in their own group, also for `/mcp`; the draft
/// that is one says so, so sending it opens what it shows. They are always there, and never
/// make a closed session's note show alone.
#[test]
fn janus_commands_list_beside_the_agents() {
    let menu = suggest::Menu { commands: vec![cmd("mcp", "Agent 的服务器", "", false)], said: suggest::Said::Now };
    let s = |draft: &str| suggest::suggestions(&menu, &typed(draft), Lang::Zh, |_| vec![]);
    let rows = s("/mcp").rows;
    let listed: Vec<_> = rows.iter().map(|r| (r.label.as_str(), r.from.as_deref(), r.janus)).collect();
    assert_eq!(
        listed,
        [("/mcp", Some("Agent"), None), ("/janus:mcp", Some("Janus"), Some(suggest::JanusCommand::Mcp))]
    );
    assert_eq!(rows.iter().filter_map(|r| r.group.as_deref()).collect::<Vec<_>>(), ["Agent 命令", "Janus 命令"]);
    assert_eq!(s("/skills").rows[0].janus, Some(suggest::JanusCommand::Skills));
    assert_eq!((s("/janus:skills ").janus, s("/janus:skills ").blocked), (Some(suggest::JanusCommand::Skills), None));
    assert_eq!(s("/janus:mcp now").janus, None);
    assert_eq!(s("/mcp").janus, None, "the Agent's own goes to the Agent");
    let none = suggest::Menu { commands: vec![], said: suggest::Said::Before };
    let only = suggest::suggestions(&none, &typed("/"), Lang::Zh, |_| vec![]);
    assert_eq!((only.rows.len(), only.note), (2, None));
}

/// Each group lists up to its own limit, so a long list of skills does not push out the agent's
/// own commands.
#[test]
fn each_group_has_its_own_limit() {
    let skills = (0..40).map(|i| cmd(&format!("skill-{i}"), "", "", true));
    let commands = skills.chain((0..40).map(|i| cmd(&format!("cmd-{i}"), "", "", false))).collect();
    let menu = suggest::Menu { commands, said: suggest::Said::Now };
    let rows = suggest::suggestions(&menu, &typed("/"), Lang::Zh, |_| vec![]).rows;
    let count = |s| rows.iter().filter(|r| r.source == Some(s)).count();
    assert_eq!((count(suggest::Source::Agent), count(suggest::Source::Skill)), (30, 30));
    assert_eq!(rows[0].source, Some(suggest::Source::Agent));
}

/// A draft that starts with `/` but names no command cannot go; a path is not a command, a space
/// before the `/` sends it as a message, and without a list nothing is checked.
#[test]
fn a_draft_naming_no_command_is_blocked() {
    let commands = vec![cmd("review", "", "", false), cmd("simplify", "", "", true)];
    let menu = suggest::Menu { commands, said: suggest::Said::Before };
    let blocked = |draft: &str| suggest::suggestions(&menu, &typed(draft), Lang::Zh, |_| vec![]).blocked;
    assert_eq!(blocked("/nothing here").as_deref(), Some("没有这个命令，想发普通消息就在 / 前加空格"));
    assert!(blocked("/rev").is_some(), "only a whole name goes");
    for fine in ["/review main", "/simplify", "/Users/me/a.txt 看看", " /nothing", "看 /nothing", "/"] {
        assert_eq!(blocked(fine), None, "{fine}");
    }
    let empty = suggest::Menu { commands: vec![], said: suggest::Said::Now };
    assert_eq!(suggest::suggestions(&empty, &typed("/nothing"), Lang::Zh, |_| vec![]).blocked, None);
}

/// A command picked from the list shows its arguments grey until the person types on.
#[test]
fn a_picked_command_shows_its_arguments() {
    let cmds = [cmd("review", "", "branch name", false)];
    assert_eq!(suggest::argument_hint("/review ", &cmds).as_deref(), Some("branch name"));
    assert_eq!(suggest::argument_hint("/review m", &cmds), None);
    assert_eq!(suggest::argument_hint("/other ", &cmds), None);
    let menu = suggest::Menu { commands: cmds.to_vec(), said: suggest::Said::Now };
    let s = suggest::suggestions(&menu, &typed("/rev"), Lang::En, |_| vec![]);
    assert_eq!(s.rows[0].detail, "Parameters: branch name");
}

/// Commands that are not the open session's own say so over the list: a closed session's last
/// ones, or (none of the conversation's yet) the newest its Agent offered elsewhere.
#[test]
fn commands_not_from_the_open_session_say_so() {
    let commands = vec![cmd("review", "", "", false)];
    let note = |said| {
        let menu = suggest::Menu { commands: commands.clone(), said };
        suggest::suggestions(&menu, &typed("/"), Lang::Zh, |_| vec![]).note
    };
    assert_eq!(note(suggest::Said::Before).as_deref(), Some("上次会话的命令，接上后可能有变"));
    assert_eq!(note(suggest::Said::Elsewhere).as_deref(), Some("这个 Agent 上次会话的命令，会话打开后可能有变"));
    let menu = suggest::Menu { commands, said: suggest::Said::Before };
    assert_eq!(suggest::suggestions(&menu, &typed("/nothing"), Lang::Zh, |_| vec![]).note, None, "no list, no note");
}

/// A preview shows only what the records do not hold yet: a frame older than the newest recorded
/// text is dropped, a newer record clears it, a finished call drops its frame, and the end of the
/// turn drops the rest. Each change names the conversations it touched.
#[test]
fn live_previews_give_way_to_the_record() {
    let mut p = Previews::default();
    let mut log = Log::default();
    add(&mut log, "member.message", json!({ "text": "前半句" }));
    p.recorded(&log.events[0]);
    let say = |seq: i64, text: &str| json!({ "kind": "say", "actor": "m1", "subtask": "T1", "seq": seq, "text": text, "thought": "" });
    assert!(
        p.apply(&say(0, "前半")).is_empty() && p.of(&Conversation::Subtask("T1".into())).is_none(),
        "made before the record"
    );
    assert_eq!(p.apply(&say(1, "后半句")), [Conversation::Subtask("T1".into()), Conversation::Member("m1".into())]);
    assert_eq!(p.of(&Conversation::Subtask("T1".into())).unwrap().text, "后半句");
    assert_eq!(p.of(&Conversation::Member("m1".into())).unwrap().text, "后半句");
    let tool = json!({ "kind": "tool", "actor": "m1", "subtask": "T1", "seq": 1, "callId": "c9", "title": "pytest",
                       "tool": "execute", "input": "pytest", "output": "1 passed", "status": "in_progress" });
    p.apply(&tool);
    assert_eq!(p.of(&Conversation::Subtask("T1".into())).unwrap().tools["c9"].output, "1 passed");
    add(&mut log, "member.message", json!({ "text": "后半句" }));
    assert_eq!(p.recorded(&log.events[1]), [Conversation::Subtask("T1".into()), Conversation::Member("m1".into())]);
    assert_eq!(
        p.of(&Conversation::Subtask("T1".into())).unwrap().text,
        "",
        "the record took over; the call still runs"
    );
    add(&mut log, "tool.call", json!({ "callId": "c9", "tool": "execute", "status": "completed" }));
    p.recorded(&log.events[2]);
    assert!(p.of(&Conversation::Subtask("T1".into())).is_none());
    assert_eq!(
        p.frame(&[Conversation::Subtask("T1".into())], 3).unwrap(),
        json!({ "previews": { "subtask:T1": null }, "seq": 3 })
    );
    assert!(p.apply(&tool).is_empty(), "a late frame of a finished call");
    let again = json!({ "kind": "tool", "actor": "m1", "subtask": "T1", "seq": 4, "callId": "c9", "title": "pytest -x", "tool": "execute" });
    assert!(!p.apply(&again).is_empty(), "the same id in a later turn is another call");
    p.apply(&json!({ "kind": "end", "actor": "m1", "subtask": "T1" }));
    p.apply(&say(3, "还在写"));
    p.apply(&json!({ "kind": "end", "actor": "m1", "subtask": "T1", "seq": 3 }));
    assert!(p.of(&Conversation::Subtask("T1".into())).is_none());
}

/// The run's documents: deliverables, outputs and mentions, newest first in each, only those
/// that exist; Janus's own prompts are not read for them.
#[test]
fn run_documents_come_from_deliverables_outputs_and_mentions() {
    let mut log = Log::default();
    log.add(ev("session.prompt").actor("lead").data(json!({ "prompt": format!("参考 {}", whole("/w/IGNORED.md")) })));
    log.add(
        ev("board.posted")
            .actor("lead")
            .text(&format!("R1 已完成，交付 {}（134 行）", whole("/w/R1_MARKET_RESEARCH.md"))),
    );
    log.add(ev("output.created").actor("lead").data(json!({ "path": whole("/j/outputs/R1-a1-report.md") })));
    log.add(
        ev("tool.call").actor("lead").data(json!({ "input": json!({ "file_path": whole("/w/PRD.md") }).to_string() })),
    );
    log.add(
        ev("member.message")
            .actor("lead")
            .text("现在创建 `PRD.md` 与README.md，见 docs/设计说明.md 和 README.md/PRD.md"),
    );
    log.add(
        ev("run.delivered")
            .actor("lead")
            .data(json!({ "deliverables": [{ "name": "PRD", "path": whole("/w/PRD.md") }] })),
    );
    log.add(ev("member.message").actor("lead").text("改了 src/app.js，没有文档"));
    let mut docs = DocsFold::default();
    for e in &log.events {
        docs.apply(e, e.data.as_ref().unwrap_or(&Value::Null));
    }
    let exist = [
        whole("/w/R1_MARKET_RESEARCH.md"),
        whole("/j/outputs/R1-a1-report.md"),
        whole("/w/PRD.md"),
        whole("/w/README.md"),
        whole("/w/docs/设计说明.md"),
        whole("/w/IGNORED.md"),
    ];
    let found = docs.existing(places(&whole("/w")), |p| exist.iter().any(|e| e == p));
    assert_eq!(
        found.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(),
        [
            whole("/w/PRD.md"),
            whole("/j/outputs/R1-a1-report.md"),
            whole("/w/README.md"),
            whole("/w/docs/设计说明.md"),
            whole("/w/R1_MARKET_RESEARCH.md")
        ]
    );
    assert!(found[0].source == Source::Deliverable && found[0].seq == 6);
    assert_eq!((found[3].label.as_str(), found[3].name.as_str()), ("docs/设计说明.md", "设计说明.md"));
    assert_eq!(found[1].label, whole("/j/outputs/R1-a1-report.md"));
}

/// A delivery in a folder without Git delivers no diff: the documents the round changed are its
/// deliverables, relative to the run's folder.
/// The paths written in a text, as the fold reads them.
fn paths_in(text: &str) -> Vec<String> {
    mentions(text).into_iter().map(|m| m.path).collect()
}

/// A name read off the end of a longer path stands for that path: when the path is there, a file
/// of the same name in the run's folder (an older report from an earlier run) is not listed,
/// unless an agent also wrote the bare name on its own.
#[test]
fn a_name_read_off_a_longer_path_does_not_pick_an_older_file() {
    let mut log = Log::default();
    log.add(ev("tool.call").actor("lead").data(json!({ "input": "写好了 南山铝业/FINAL_REPORT.md" })));
    log.add(ev("tool.call").actor("lead").data(json!({ "input": "改 南山铝业/BRIEF.md" })));
    log.add(ev("tool.call").actor("lead").data(json!({ "input": "head BRIEF.md" })));
    log.add(
        ev("tool.call")
            .actor("lead")
            .data(json!({ "input": format!("cd {} && python3 check.py FACTS.md", whole("/w/南山铝业")) })),
    );
    let mut docs = DocsFold::default();
    for e in &log.events {
        docs.apply(e, e.data.as_ref().unwrap());
    }
    let exist = [
        whole("/w/南山铝业/FINAL_REPORT.md"),
        whole("/w/FINAL_REPORT.md"),
        whole("/w/南山铝业/BRIEF.md"),
        whole("/w/BRIEF.md"),
        whole("/w/南山铝业/FACTS.md"),
        whole("/w/FACTS.md"),
    ];
    let mut found: Vec<_> =
        docs.existing(places(&whole("/w")), |p| exist.iter().any(|e| e == p)).into_iter().map(|d| d.path).collect();
    found.sort();
    // `head BRIEF.md` named the folder's own BRIEF.md; `cd … && … FACTS.md` the one it went to.
    assert_eq!(
        found,
        [
            whole("/w/BRIEF.md"),
            whole("/w/南山铝业/BRIEF.md"),
            whole("/w/南山铝业/FACTS.md"),
            whole("/w/南山铝业/FINAL_REPORT.md")
        ]
    );
    // The full path is not there: the name it ends in is the guess, as for 「生成README.md」.
    let found: Vec<_> =
        docs.existing(places(&whole("/w")), |p| p == whole("/w/FINAL_REPORT.md")).into_iter().map(|d| d.path).collect();
    assert_eq!(found, [whole("/w/FINAL_REPORT.md")]);
}

#[test]
fn the_files_a_delivery_changed_are_its_deliverables() {
    let mut log = Log::default();
    log.add(
        ev("run.delivered")
            .data(json!({ "deliverables": [], "changed": ["FINAL_REPORT.md", "data/raw/README.md", "calc.py"] })),
    );
    let mut docs = DocsFold::default();
    docs.apply(&log.events[0], log.events[0].data.as_ref().unwrap());
    let found = docs.existing(places(&whole("/w")), |_| true);
    assert_eq!(
        found.iter().map(|d| d.path.as_str()).collect::<Vec<_>>(),
        [whole("/w/FINAL_REPORT.md"), whole("/w/data/raw/README.md")]
    );
    assert!(found.iter().all(|d| d.source == Source::Deliverable));
}

/// A link leads to the whole file it names, however its spaces and brackets are written, and to no other: the end of
/// the name is no file of its own, and a name with spaces said without a link stays unread.
#[test]
fn a_link_to_a_file_with_spaces_in_its_name_is_read_whole() {
    let there = ["a b.md", "b.md", "20b.md", "周报/第 1 周(终稿).md", "没有 链接.md", "c d.txt", "图 1.md"]
        .map(|f| whole(&format!("/w/{f}")));
    let found = |text: &str| -> Vec<String> {
        let mut docs = DocsFold::default();
        let mut log = Log::default();
        log.add(ev("post.added").actor("lead").text(text));
        docs.apply(&log.events[0], &json!({}));
        docs.existing(places(&whole("/w")), |p| there.iter().any(|t| t == p)).into_iter().map(|d| d.path).collect()
    };
    for text in [
        "写好了 [稿子](a b.md)",
        "[稿子](<a b.md>)",
        "[稿子](a%20b.md)",
        "[稿子](a b.md:12)",
        "[稿子](./a%20b.md#结论)",
    ] {
        assert_eq!(found(text), [whole("/w/a b.md")], "{text}");
    }
    assert_eq!(found(&format!("[稿子](<{}>)", whole("/w/a b.md"))), [whole("/w/a b.md")]);
    for text in ["[x](周报/第 1 周(终稿).md)", "[x](%E5%91%A8%E6%8A%A5/第%201%20周%28终稿%29.md)"] {
        assert_eq!(found(text), [whole("/w/周报/第 1 周(终稿).md")], "{text}");
    }
    assert_eq!(found("[一](a b.md)、[二](b.md)，另见 图 1.md"), [whole("/w/a b.md"), whole("/w/b.md")]);
    for text in ["看 没有 链接.md", "[x](c d.txt)", "[x](https://example.com/a b.md)", "[x](../w2/a b.md)"] {
        assert!(!found(text).iter().any(|p| p.contains(' ')), "{text}: {:?}", found(text));
    }
}

/// A run whose files are all in `dir`, where its sessions start.
fn places(dir: &str) -> Places<'_> {
    Places { workdir: dir, top: dir, home: Path::new("/h"), moved: None }
}

/// A document on another computer that an agent only named is never looked for: asking whether it is there would
/// sign the person in to that computer. One where the run itself works is.
#[cfg(windows)]
#[test]
fn a_document_on_another_computer_is_not_looked_for() {
    let mut log = Log::default();
    log.add(ev("member.message").actor("lead").text(r"见 `\\server\share\notes.md` 和 `C:\w\plan.md`"));
    let mut docs = DocsFold::default();
    docs.apply(&log.events[0], &Value::Null);
    let looked = std::cell::RefCell::new(Vec::new());
    let look = |p: &str| {
        looked.borrow_mut().push(p.to_owned());
        true
    };
    let found = |dir| docs.existing(places(dir), look).into_iter().map(|d| d.path).collect::<Vec<_>>();
    assert_eq!(found(r"C:\w"), [r"C:\w\plan.md"]);
    assert!(looked.borrow().iter().all(|p| !p.starts_with(r"\\")), "{looked:?}");
    assert!(found(r"\\server\share").contains(&r"\\server\share\notes.md".to_owned()));
}

#[test]
fn a_path_reads_as_people_write_it_on_its_system() {
    use crate::docs::tilde;
    assert_eq!(tilde("/Users/me/work/a.md"), "~/work/a.md");
    assert_eq!(tilde(r"C:\Users\me\work\a.md"), r"C:\Users\me\work\a.md");
}

/// A delivery lists its files from the top of the worktree, also when the project is a folder in it:
/// each is the file there, and none is taken for one of the same name in the project's folder.
#[test]
fn documents_a_delivery_lists_are_found_from_the_worktrees_top() {
    let (work, workdir) = (&*PathBuf::from(whole("/j/goals/r1")), whole("/j/goals/r1/apps/client"));
    let changed = json!({ "summary": "见 notes.md", "changed": ["apps/client/new.md", "lib/README.md", "lib/a.py"] });
    let mut log = Log::default();
    log.add(ev("run.delivered").data(changed.clone()));
    let mut docs = DocsFold::default();
    docs.apply(&log.events[0], &changed);
    let top = top_of(&workdir, work);
    assert_eq!(top, whole("/j/goals/r1"));
    let there = Places { workdir: &workdir, top: &top, home: Path::new("/h"), moved: None };
    let found = docs.existing(there, |_| true);
    let found: Vec<(String, Source)> = found.into_iter().map(|d| (d.path, d.source)).collect();
    assert_eq!(
        found,
        [
            (whole("/j/goals/r1/apps/client/new.md"), Source::Deliverable),
            (whole("/j/goals/r1/lib/README.md"), Source::Deliverable),
            (whole("/j/goals/r1/apps/client/notes.md"), Source::Mentioned),
        ]
    );
    // Working in place, a run's files are counted from its own folder.
    assert_eq!(top_of(&whole("/Users/me/docs"), work), whole("/Users/me/docs"));
}

/// Files in a worktree that is gone are found where accepting brought them (FL-19).
#[test]
fn documents_of_a_gone_worktree_are_read_in_the_repository() {
    let workdir = whole("/Users/me/.janus/work/goals/r1/apps/client");
    let work = PathBuf::from(whole("/Users/me/.janus/work/goals/r1"));
    let work = work.as_path();
    let top = top_of(&workdir, work);
    let moved = Moved::of(&top, &whole("/Users/me/src/app"), |_| false).unwrap();
    assert_eq!(moved, Moved { from: whole("/Users/me/.janus/work/goals/r1"), to: whole("/Users/me/src/app") });
    let mut log = Log::default();
    log.add(ev("member.message").actor("lead").text("写好了 docs/manual.md"));
    let mut docs = DocsFold::default();
    docs.apply(&log.events[0], &Value::Null);
    let changed = json!({ "changed": ["apps/client/new.md", "lib/guide.md"] });
    log.add(ev("run.delivered").data(changed.clone()));
    docs.apply(&log.events[1], &changed);
    let gone = Places { workdir: &workdir, top: &top, home: Path::new("/h"), moved: Some(&moved) };
    let found: Vec<String> = docs.existing(gone, |_| true).into_iter().map(|d| d.path).collect();
    let at = |p: &str| whole(&format!("/Users/me/src/app/{p}"));
    assert_eq!(found, [at("apps/client/new.md"), at("lib/guide.md"), at("apps/client/docs/manual.md")]);
    assert!(Moved::of(&top, &whole("/Users/me/src/app"), |_| true).is_none(), "a worktree still there is read as is");
}

/// What a chat named in its own directory is found where putting it in a project moved it, under
/// its new name there; a file named after that is the project's own.
#[test]
fn documents_of_a_chat_put_in_a_project_are_read_where_they_went() {
    let mut log = Log::default();
    log.add(ev("member.message").actor("lead").text(&format!("写好了 a.md，还有 {}", whole("/own/notes/b.md"))));
    log.add(ev("run.in_project").data(json!({ "from": whole("/own"), "workdir": whole("/p"), "files": [
        { "name": "a.md", "to": "a 2.md", "what": "file" }, { "name": "notes", "to": "notes", "what": "folder" },
    ] })));
    log.add(ev("member.message").actor("lead").text("项目里的 README.md 也改了"));
    let mut docs = DocsFold::default();
    for e in &log.events {
        docs.apply(e, e.data.as_ref().unwrap_or(&Value::Null));
    }
    let mut found: Vec<String> = docs.existing(places(&whole("/p")), |_| true).into_iter().map(|d| d.path).collect();
    found.sort();
    assert_eq!(found, [whole("/p/README.md"), whole("/p/a 2.md"), whole("/p/notes/b.md")]);
}

/// A name is taken from the folder it was said in, one that begins with `~` too; only `~/` is the home folder.
#[test]
fn a_name_is_taken_from_its_folder() {
    let at = |path: &str| super::super::docs::normalize(path, &whole("/w"), Path::new(&whole("/h")));
    assert_eq!(at("~$草稿.md"), whole("/w/~$草稿.md"));
    assert_eq!(at("~/a/../b.md"), whole("/h/b.md"));
    assert_eq!(at(&whole("/x/b.md")), whole("/x/b.md"));
}

/// Paths are found in prose the way people write them.
#[test]
fn markdown_paths_are_found_in_prose() {
    assert_eq!(paths_in("生成README.md"), ["生成README.md", "README.md"]);
    assert_eq!(paths_in("见 ~/notes/a.md。"), ["~/notes/a.md"]);
    assert_eq!(paths_in("a.md/b.md"), ["a.md/b.md", "a.md", "b.md"]);
    assert_eq!(paths_in("guide.markdown, x.mdx"), ["guide.markdown"]);
    assert!(paths_in("没有文档").is_empty());
    assert_eq!(paths_in("写好了 南山铝业/FINAL_REPORT.md"), ["南山铝业/FINAL_REPORT.md", "FINAL_REPORT.md"]);
    assert_eq!(paths_in("cd docs; cat a.md /x/b.md"), ["/x/b.md", "docs/a.md"]);
}

/// A lead's goal being confirmed shows what it says besides the marker, as it is written.
#[test]
fn a_preview_has_no_marker_of_a_done_goal() {
    let mut p = Previews::default();
    let lead = Conversation::Member("lead".into());
    let mut says = |actor: &str, text: &str| {
        p.apply(&json!({ "kind": "say", "actor": actor, "text": text, "seq": 1 }));
        p.of(&Conversation::Member(actor.into())).map(|s| s.text.clone())
    };
    assert_eq!(says("lead", "GOAL_"), None);
    assert_eq!(says("lead", "GOAL_DONE\n\n加好").as_deref(), Some("加好"));
    assert_eq!(says("m1", "GOAL_DONE").as_deref(), Some("GOAL_DONE"), "only a lead confirms one");
    assert!(p.of(&lead).is_some());
}

/// An open session's newest context reading stands over the one on record, which a page shows once it is closed.
#[test]
fn an_open_sessions_context_is_what_it_said_last() {
    let mut log = Log::default();
    add(&mut log, "session.usage", json!({ "used": 50000, "size": 200000 }));
    add(&mut log, "session.usage", json!({ "totalTokens": 1500 }));
    let now = ContextRead { used: Some(90_000), size: Some(200_000), at: 1 };
    let meter = |now: Option<ContextRead>| aside::usage(&subtask_events(&log), now, Lang::Zh).unwrap();
    assert_eq!((meter(Some(now)).percent, meter(Some(now)).tokens), (Some(45), Some(1500)));
    assert_eq!(meter(None).percent, Some(25));
    assert_eq!(meter(Some(ContextRead::default())).percent, Some(25), "it has said nothing yet");
    assert_eq!(aside::usage(&[], Some(now), Lang::Zh).unwrap().percent, Some(45), "nothing on record yet");
}
