//! Each event of a conversation in one line, each request's card and each composer, as the app's
//! `SessionItem`, `ToolRow`, `RequestCard` and `SessionCard.mode` wrote them.

use super::super::cards::{CardKind, FieldKind};
use super::super::lines::{self, Line, Stage};
use super::super::sessions::Act;
use super::super::turns::Row;
use super::*;

fn note_of(v: &RecordView, seq: i64) -> String {
    match &v.lines[&seq] {
        Line::Note { text, .. } => text.clone(),
        other => panic!("seq {seq} is no note: {other:?}"),
    }
}

/// An attempt's header names its subtask, Agent and model; a goal's divider its title; a chat's
/// where it works.
#[test]
fn sections_say_what_they_open() {
    let mut log = goal_run();
    log.events[3].data = Some(json!({ "session": "s1", "agentName": "codex", "config": { "model": "gpt-5" } }));
    let v = log.view();
    match &v.lines[&4] {
        Line::Attempt { title, .. } => assert_eq!(title, "T1 · 尝试 1 · codex · gpt-5"),
        other => panic!("{other:?}"),
    }
    match &v.lines[&1] {
        Line::Divider { text, .. } => assert_eq!(text, "目标 · 给 divide 增加除零保护"),
        other => panic!("{other:?}"),
    }
    let chat = chat_opened().view();
    match &chat.lines[&1] {
        Line::Divider { text, sub, .. } => {
            assert!(text.starts_with("对话 · 研究员 · "), "{text}");
            assert_eq!(sub.as_deref(), Some("工作目录 ~/.janus/chats/r1 · 对话专用，删对话时一起删"));
        }
        other => panic!("{other:?}"),
    }
    // An Agent itself, in a project.
    let mut log = chat_opened();
    log.events[0].data = Some(json!({
        "kind": "chat", "workdir": "/Users/me/code/ledger", "git": false, "agent": { "id": "cx", "name": "Codex" },
        "project": { "id": "w", "name": "ledger" },
    }));
    match &log.view().lines[&1] {
        Line::Divider { text, sub, .. } => {
            assert!(text.starts_with("对话 · Codex · "), "{text}");
            assert_eq!(sub.as_deref(), Some("在 ~/code/ledger 里直接改，不另建副本 · 删对话不影响这个文件夹"));
        }
        other => panic!("{other:?}"),
    }
}

/// A tool call reads as a verb and what it worked on: a command as itself, a file by its name
/// relative to the working directory; Janus's own tools as what they did on the board.
#[test]
fn tool_calls_read_as_a_verb_and_their_object() {
    assert_eq!(
        lines::label("execute", "cargo test\n--all", "", Stage::Over, "/w", Lang::Zh),
        ("运行".into(), "cargo test".into(), true)
    );
    assert_eq!(
        lines::label("execute", "/bin/zsh -lc 'cargo test'", "", Stage::Running, "/w", Lang::En),
        ("Running".into(), "cargo test".into(), true)
    );
    assert_eq!(
        lines::label("read", "/w/src/lib.rs", "", Stage::Running, "/w", Lang::En),
        ("Reading".into(), "lib.rs".into(), true)
    );
    assert_eq!(
        lines::label("edit", "src/a.rs 10-20", "改 a.rs", Stage::Over, "/w", Lang::Zh),
        ("改".into(), "改 a.rs".into(), false)
    );
    assert_eq!(
        lines::label("other", "x", "自定义", Stage::Over, "/w", Lang::Zh),
        (String::new(), "自定义".into(), false)
    );
    assert_eq!(lines::in_workdir("/w/a/b.rs and /w/c", "/w/"), "a/b.rs and c");

    let mut log = goal_run();
    log.add(ev("tool.call").actor("researcher").subtask("T1").text("读 lib.rs").data(json!({
        "tool": "read", "input": "/tmp/x/src/lib.rs", "output": "```\nfn main() {}\n```", "callId": "c1",
    })));
    log.add(ev("tool.call").actor("lead").data(json!({
        "tool": "janus.status", "args": {}, "output": "{\"subtasks\":[]}",
    })));
    let v = log.view();
    match &v.lines[&5] {
        Line::Tool(t) => {
            assert_eq!((t.verb.as_str(), t.what.as_str(), t.mono, t.board), ("读", "lib.rs", true, false));
            assert_eq!(t.summary, "→ fn main() {}");
        }
        other => panic!("{other:?}"),
    }
    match &v.lines[&6] {
        Line::Tool(t) => {
            assert!(t.board && t.summary.is_empty(), "what came back is the agent's");
            assert_eq!((t.what.as_str(), t.icon), ("看进展", "eye"));
        }
        other => panic!("{other:?}"),
    }
}

/// A file a call named reads by its name in the working directory, else by its place; so does the
/// working directory itself, which has no name in it.
#[test]
fn a_place_a_call_named_always_reads_as_something() {
    let mut log = goal_run();
    log.add(ev("tool.call").actor("lead").data(json!({
        "tool": "search", "input": "TODO", "callId": "c1",
        "files": [{ "path": "/tmp/x" }, { "path": "/tmp/x/src/lib.rs", "line": 3 }, { "path": "/tmp/xy" }],
    })));
    let v = log.view();
    let Line::Tool(t) = &v.lines[&5] else { panic!("{:?}", v.lines[&5]) };
    let names: Vec<&str> = t.open.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["/tmp/x", "src/lib.rs", "/tmp/xy"]);
}

/// Codex titles every change "Editing files": one file changed is named, several are as titled and counted.
#[test]
fn a_change_names_the_one_file_it_is_in() {
    let mut log = goal_run();
    let edit = |id: &str, files: &[&str]| {
        let diffs: Vec<_> = files.iter().map(|f| json!({ "path": f, "old": "a\n", "new": "b\n" })).collect();
        let d =
            json!({ "tool": "edit", "input": "Editing files", "status": "completed", "callId": id, "diffs": diffs });
        ev("tool.call").actor("lead").text("Editing files").data(d)
    };
    log.add(edit("c1", &["/tmp/x/src/my ledger.py", "/tmp/x/src/my ledger.py"]));
    log.add(edit("c2", &["/tmp/x/a.py", "/tmp/x/b.py"]));
    let v = log.view();
    let says = |seq: i64| match &v.lines[&seq] {
        Line::Tool(t) => (t.what.clone(), t.mono, t.files.clone()),
        other => panic!("{other:?}"),
    };
    assert_eq!(says(5), ("my ledger.py".into(), true, String::new()));
    assert_eq!(says(6), ("Editing files".into(), false, "改了 2 个文件".into()));
}

/// A call's state, and its badge in a word: waiting for its first frame, failed, cancelled.
#[test]
fn a_call_says_how_it_ended() {
    let mut log = goal_run();
    log.add(
        ev("tool.started")
            .actor("researcher")
            .subtask("T1")
            .text("make")
            .data(json!({ "tool": "execute", "input": "make", "callId": "c1" })),
    );
    log.add(
        ev("tool.call")
            .actor("researcher")
            .subtask("T1")
            .text("make")
            .data(json!({ "tool": "execute", "input": "make", "output": "x", "status": "failed", "callId": "c2" })),
    );
    log.add(
        ev("tool.call")
            .actor("researcher")
            .subtask("T1")
            .text("make")
            .data(json!({ "tool": "execute", "input": "make", "output": "x", "status": "cancelled", "callId": "c3" })),
    );
    log.add(
        ev("tool.call")
            .actor("researcher")
            .subtask("T1")
            .text("make")
            .data(json!({ "tool": "execute", "input": "make", "status": "completed", "callId": "c4" })),
    );
    let v = log.view();
    let said: Vec<(lines::CallState, Option<String>)> = (5..=8)
        .map(|s| match &v.lines[&s] {
            Line::Tool(t) => (t.state, t.badge.as_ref().map(|b| b.text.clone())),
            other => panic!("{other:?}"),
        })
        .collect();
    use lines::CallState as S;
    assert_eq!(
        said,
        [
            (S::Waiting, Some("等待返回".into())),
            (S::Failed, Some("失败".into())),
            (S::Cancelled, Some("已取消".into())),
            (S::Done, None)
        ]
    );
}

/// A call carries its icon, how long a command took, or anything else that took long, its exit code apart from its
/// text, what the agent said it is for and the files it named; an MCP call names its server and
/// tool, a skill read is a line of its own.
#[test]
fn a_call_says_what_it_is_and_where_it_went() {
    let mut log = goal_run();
    log.add(ev("tool.call").actor("researcher").subtask("T1").text("make").data(json!({
        "tool": "execute", "input": "make", "output": "boom", "status": "failed", "callId": "c1",
        "exit": 2, "ms": 42_000, "about": "Build the project",
    })));
    log.add(ev("tool.call").actor("researcher").subtask("T1").text("grep").data(json!({
        "tool": "execute", "input": "grep x", "status": "completed", "callId": "c2", "exit": 1, "ms": 3_000,
    })));
    log.add(ev("tool.call").actor("researcher").subtask("T1").text("Read lib.rs").data(json!({
        "tool": "read", "input": "/tmp/x/src/lib.rs", "status": "completed", "callId": "c3",
        "files": [{ "path": "/tmp/x/src/lib.rs", "line": 12 }, { "path": "/Users/me/notes.md" }],
    })));
    log.add(ev("tool.call").actor("researcher").subtask("T1").text("call_tool").data(json!({
        "tool": "other", "input": "{}", "output": "no such repo", "status": "failed", "callId": "c4",
        "mcp": { "server": "github", "tool": "get_issue", "via": "router" },
    })));
    log.add(
        ev("skill.used").actor("researcher").subtask("T1").data(json!({ "skill": "pdf", "item": "i1", "revision": 1 })),
    );
    let v = log.view();
    let Line::Tool(t) = &v.lines[&5] else { panic!() };
    assert_eq!((t.icon, t.took.as_str(), t.about.as_str()), ("terminal", "用时 42 秒", "Build the project"));
    assert_eq!(t.badge.as_ref().map(|b| b.text.as_str()), Some("失败 · 退出码 2"));
    let Line::Tool(t) = &v.lines[&6] else { panic!() };
    assert_eq!(t.badge.as_ref().map(|b| (b.text.as_str(), b.tone)), Some(("退出码 1", janus_base::pill::Tone::Amber)));
    assert_eq!(t.took, "用时 3 秒", "a command always says it");
    let Line::Tool(t) = &v.lines[&7] else { panic!() };
    let open: Vec<(&str, &str, Option<u64>)> =
        t.open.iter().map(|f| (f.path.as_str(), f.name.as_str(), f.line)).collect();
    assert_eq!(open, [("/tmp/x/src/lib.rs", "src/lib.rs", Some(12)), ("/Users/me/notes.md", "~/notes.md", None)]);
    assert_eq!(t.icon, "doc.text");
    let Line::Tool(t) = &v.lines[&8] else { panic!() };
    assert_eq!((t.verb.as_str(), t.what.as_str(), t.icon), ("用", "github · get_issue", "puzzlepiece.extension"));
    assert_eq!(t.summary, "→ no such repo", "why it failed");
    assert_eq!(note_of(&v, 9), "用了 Skill：pdf");
}

/// A thought folds to how long the agent thought; one recorded before Janus timed thoughts says
/// only that it is one.
#[test]
fn a_thought_says_how_long_it_took() {
    let mut log = goal_run();
    for d in [json!({ "text": "a", "ms": 12_400 }), json!({ "text": "b", "ms": 300 }), json!({ "text": "c" })] {
        log.add(ev("member.thought").actor("researcher").subtask("T1").data(d));
    }
    let v = log.view();
    let said: Vec<String> = (5..=7)
        .map(|s| match &v.lines[&s] {
            Line::Thought { label } => label.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(said, ["想了 12 秒", "想了一下", "思考"]);
}

/// An opened call says what its record left out of a long input or output.
#[test]
fn a_long_call_says_what_its_record_left_out() {
    let mut log = goal_run();
    log.add(ev("tool.call").actor("researcher").subtask("T1").text("cargo test").data(json!({
        "tool": "execute", "input": "cargo test", "output": "ok", "callId": "c1",
        "full": { "output": "x".repeat(16_000), "outputChars": 52_311, "input": format!("{}…", "y".repeat(16_000)), "inputChars": 20_000 },
    })));
    log.add(ev("tool.call").actor("researcher").subtask("T1").text("ls").data(json!({
        "tool": "execute", "input": "ls", "output": "a", "callId": "c2", "full": { "output": "a\nb" },
    })));
    let v = log.view();
    let Line::Tool(t) = &v.lines[&5] else { panic!() };
    assert_eq!(t.cut, ["输入只保留了前 16000 字，共 20000 字", "输出只保留了最后 16000 字，共 52311 字"]);
    let Line::Tool(t) = &v.lines[&6] else { panic!() };
    assert!(t.cut.is_empty(), "nothing left out");
}

/// A message shows in its bubble with how it went in; one cut into the turn says whether the
/// agent read it yet.
#[test]
fn messages_say_how_they_went_in() {
    let mut log = goal_run();
    log.add(ev("user.message").actor("user").to("researcher").subtask("T1").text("先别改").data(json!({
        "id": "m1", "text": "先别改", "delivery": "pending",
    })));
    log.add(ev("message.routed").to("researcher").subtask("T1").data(json!({ "id": "m1", "delivery": "steer" })));
    let v = log.view();
    match &v.lines[&6] {
        Line::Bubbles { items } => {
            assert_eq!(items[0].text, "先别改");
            assert!(items[0].insert);
            assert_eq!(items[0].via, "插话 · 插话 · 已插进这一轮，做完手头这步就会读到");
        }
        other => panic!("{other:?}"),
    }
}

/// What a Loop says to a record it dispatched is under the Loop's name, not drawn as the person's.
#[test]
fn a_loops_message_is_under_its_name() {
    let mut log = goal_run();
    log.add(ev("user.message").actor("janus").to("lead").text("修好 lint").data(json!({
        "id": "m1", "text": "修好 lint", "delivery": "pending", "by": "loop", "byName": "看看 CI",
    })));
    log.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "prompt" })));
    for (lang, by) in [(Lang::Zh, "来自值班「看看 CI」"), (Lang::En, "From the Loop “看看 CI”")] {
        match &log.view_in(lang, true, &json!({})).lines[&6] {
            Line::Bubbles { items } => {
                assert_eq!(items[0].text, "修好 lint");
                assert_eq!(items[0].by.as_ref().map(|b| b.line.as_str()), Some(by));
            }
            other => panic!("{other:?}"),
        }
    }
    for (lang, by) in [(Lang::Zh, "来自已删除的值班「看看 CI」"), (Lang::En, "From the deleted Loop “看看 CI”")]
    {
        let mut words = Words::of(lang, &json!({}), jiff::tz::TimeZone::UTC);
        words.sender_deleted = true;
        match &fold(&log.events).view(true, false, &words, Layout::default()).lines[&6] {
            Line::Bubbles { items } => assert_eq!(items[0].by.as_ref().map(|b| b.line.as_str()), Some(by)),
            other => panic!("{other:?}"),
        }
    }
}

/// What the lead tells a collaborator is the lead's, by what it is there, never drawn as the person's: as it
/// goes in and while it waits to.
#[test]
fn what_the_lead_tells_a_collaborator_is_under_the_lead() {
    let snapshot = json!({ "members": [
        { "id": "lead", "name": "林一", "lead": true, "employee": "e1" }, { "id": "researcher", "name": "周然" },
    ] });
    for (lang, line, waits) in [
        (Lang::Zh, "负责人告诉周然", "负责人告诉周然 · 排队 · 这一轮结束后发送"),
        (Lang::En, "The lead told 周然", "The lead told 周然 · Queued · Sends after this turn"),
    ] {
        for how in ["steer", "prompt", "next"] {
            let mut log = goal_run();
            let of = |e: janus_model::testkit::E| e.to("researcher").subtask("T1");
            let d = json!({ "id": "m1", "text": "表头加月份", "delivery": "pending" });
            log.add(of(ev("user.message").actor("lead").text("表头加月份").data(d)));
            log.add(of(ev("message.routed").data(json!({ "id": "m1", "delivery": how }))));
            if how == "next" {
                log.add(of(ev("message.delivered").data(json!({ "ids": ["m1"] }))));
            }
            let v = log.view_in(lang, true, &snapshot);
            let rows = &v.sessions[&crate::sessions::subtask_key("T1")].rows;
            let shown: Vec<_> = rows
                .iter()
                .filter_map(|r| if let Row::Item { seq, .. } = r { v.lines.get(seq) } else { None })
                .filter_map(|l| if let Line::Bubbles { items } = l { Some(items) } else { None })
                .collect();
            let [items] = shown[..] else { panic!("{how}: {shown:?}") };
            let by = items[0].by.as_ref().expect("whose it is");
            assert_eq!((by.line.as_str(), by.back, items[0].via.as_str()), (line, false, ""), "{how}");
            assert_eq!((by.people[0].name.as_str(), by.people[0].id.as_str()), ("林一", "e1"));
        }
        let mut log = goal_run();
        let d = json!({ "id": "m1", "text": "表头加月份", "delivery": "pending" });
        log.add(ev("user.message").actor("lead").to("researcher").subtask("T1").data(d));
        log.add(ev("message.routed").to("researcher").subtask("T1").data(json!({ "id": "m1", "delivery": "queued" })));
        let v = log.view_in(lang, true, &snapshot);
        let pending = &v.sessions[&crate::sessions::subtask_key("T1")].pending;
        assert_eq!(pending.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), [waits]);
    }
}

/// What Janus tells the agent of a chat or a Loop is not the person's word: no bubble, not waiting to
/// go in either, while the person's own messages stay, one delivered together with it too.
#[test]
fn what_janus_tells_a_chat_is_no_bubble_of_the_persons() {
    let said = |log: &mut Log, by: &str, id: &str, text: &str| {
        let d = json!({ "id": id, "text": text, "delivery": "pending" });
        log.add(ev("user.message").actor(by).to("lead").text(text).data(d));
    };
    let routed = |log: &mut Log, id: &str, how: &str| {
        log.add(ev("message.routed").to("lead").data(json!({ "id": id, "delivery": how })));
    };
    let bubbles = |v: &RecordView| -> Vec<(i64, String)> {
        let of = |(seq, line): (&i64, &Line)| match line {
            Line::Bubbles { items } => items.iter().map(|b| (*seq, b.text.clone())).collect(),
            _ => vec![],
        };
        v.lines.iter().flat_map(of).collect()
    };
    let conv = |v: &RecordView| v.sessions["member:lead"].clone();
    let waiting = |v: &RecordView| conv(v).pending.into_iter().map(|p| p.text).collect::<Vec<_>>();

    let mut log = chat_opened();
    let (before, on_its_way) = (bubbles(&log.view()), waiting(&log.view()));
    said(&mut log, "janus", "j1", "用户已经直接决定了");
    assert_eq!(waiting(&log.view()), on_its_way, "said while no session was open");
    routed(&mut log, "j1", "next");
    let v = log.view();
    assert_eq!((waiting(&v), bubbles(&v)), (on_its_way.clone(), before.clone()));
    // It goes in with the person's next word.
    said(&mut log, "user", "m9", "再看看");
    routed(&mut log, "m9", "next");
    assert_eq!(waiting(&log.view()), [on_its_way, vec!["再看看".into()]].concat());
    log.add(ev("message.delivered").to("lead").data(json!({ "ids": ["j1", "m9"] })));
    let together = log.events.len() as i64;
    let now = bubbles(&log.view());
    assert_eq!(now.last(), Some(&(together, "再看看".to_string())));
    assert!(now.iter().all(|(_, text)| text == "你好" || text == "再看看"), "{now:?}");
    // Alone it opens a turn, which shows as the agent at work and nothing over it.
    log.add(ev("member.message").actor("lead").data(json!({ "text": "看过了" })));
    said(&mut log, "janus", "j2", "接着做");
    routed(&mut log, "j2", "prompt");
    let opened = log.events.len() as i64;
    let v = log.view();
    assert_eq!(bubbles(&v), now);
    let rows = conv(&v).rows;
    assert!(!rows.iter().any(|r| matches!(r, Row::Item { seq, .. } if *seq == opened)), "{rows:?}");
    assert!(rows.iter().any(|r| matches!(r, Row::Head { turn, running: true, .. } if *turn == opened)), "{rows:?}");
}

/// Nor is what Janus tells a team's lead, or a collaborator: what it is about has its own line in the group. The
/// turn it opens stands, with Janus's prompt folded over it.
#[test]
fn what_janus_tells_a_team_is_no_bubble_of_the_persons() {
    let mut log = goal_run();
    let bubbles = |v: &RecordView| -> Vec<String> {
        let of = |line: &Line| match line {
            Line::Bubbles { items } => items.iter().map(|b| b.text.clone()).collect(),
            _ => vec![],
        };
        v.lines.values().flat_map(of).collect()
    };
    for (id, to, subtask) in [("j1", "lead", ""), ("j2", "researcher", "T1")] {
        let text = "[Janus] 挑错结束了，把剩下的用 send 发回去";
        let said = ev("user.message").actor("janus").to(to).text(text).data(json!({ "id": id, "text": text }));
        let routed = ev("message.routed").to(to).data(json!({ "id": id, "delivery": "prompt" }));
        for e in [said, routed] {
            log.add(if subtask.is_empty() { e } else { e.subtask(subtask) });
        }
        assert_eq!(bubbles(&log.view()), Vec::<String>::new(), "to {id}");
    }
    let d = json!({ "channel": "followup", "prompt": "[Janus] 挑错结束了" });
    log.add(ev("session.prompt").to("lead").data(d));
    let prompt = log.events.len() as i64;
    let v = log.view();
    assert!(matches!(&v.lines[&prompt], Line::Prompt { .. }));
    let shown = |r: &Row| matches!(r, Row::Item { seq, .. } if *seq == prompt);
    assert!(v.sessions["member:lead"].rows.iter().any(shown), "{:?}", v.sessions["member:lead"].rows);
    // The person's own words are still a bubble.
    let d = json!({ "id": "m1", "text": "先别合并" });
    log.add(ev("user.message").actor("user").to("lead").text("先别合并").data(d));
    log.add(ev("message.routed").to("lead").data(json!({ "id": "m1", "delivery": "prompt" })));
    assert!(bubbles(&log.view()).iter().all(|b| b == "先别合并") && !bubbles(&log.view()).is_empty());
}

/// What Janus told a collaborator of the work its own builds on is a line of Janus's in its conversation, however it
/// went in, beside what others said to it and never in a bubble. The group has its own line of it.
#[test]
fn a_collaborators_conversation_says_what_janus_told_it_of_the_work_below() {
    let says = |line: &Line| match line {
        Line::Act(a) => a.spans.iter().map(|s| s.text.as_str()).chain([a.said.as_str()]).collect::<String>(),
        Line::Bubbles { items } => items.iter().map(|b| b.text.clone()).collect(),
        _ => String::new(),
    };
    let shown = |log: &Log, l: Lang, key: &str| -> Vec<String> {
        let v =
            fold(&log.events).view(true, false, &Words::of(l, &json!({}), jiff::tz::TimeZone::UTC), Layout::default());
        let seqs =
            v.sessions[key].rows.iter().filter_map(|r| if let Row::Item { seq, .. } = r { Some(*seq) } else { None });
        seqs.filter_map(|s| v.lines.get(&s)).map(says).filter(|s| !s.is_empty()).collect()
    };
    let said = |log: &mut Log, to: &str, id: &str, change: &str| {
        let up = json!({ "subtask": "T2", "change": change });
        let d = json!({ "id": id, "text": "[Janus] 用 ask 问负责人", "delivery": "pending", "upstream": up });
        log.add(ev("user.message").actor("janus").to(to).subtask("T1").data(d));
    };
    let routed = |log: &mut Log, to: &str, id: &str, how: &str| {
        log.add(ev("message.routed").to(to).subtask("T1").data(json!({ "id": id, "delivery": how })));
    };
    let redone =
        ["Janus 告诉它：上游 T2 正在返工，结果可能会变", "Janus told it: upstream T2 is being reworked and may change"];
    let revised =
        ["Janus 告诉它：上游 T2 的结论改了：共 13 处", "Janus told it: upstream T2's conclusion was revised: 共 13 处"];
    let of_janus = |log: &Log, l: Lang| -> Vec<String> {
        shown(log, l, "subtask:T1").into_iter().filter(|s| s.starts_with("Janus")).collect()
    };
    for how in ["steer", "prompt", "queued", "next"] {
        let mut log = goal_run();
        let before = shown(&log, Lang::Zh, "member:lead").len();
        said(&mut log, "researcher", "j1", "reworked");
        assert!(log.view().sessions["subtask:T1"].pending.is_empty(), "nothing of it over the composer");
        routed(&mut log, "researcher", "j1", how);
        log.add(ev("result.amended").actor("lead").subtask("T2").data(json!({ "text": "共 13 处" })));
        said(&mut log, "researcher", "j2", "amended");
        routed(&mut log, "researcher", "j2", how);
        if matches!(how, "queued" | "next") {
            assert!(of_janus(&log, Lang::Zh).is_empty(), "{how}: not told yet");
            for id in ["j1", "j2"] {
                log.add(ev("message.delivered").to("researcher").subtask("T1").data(json!({ "ids": [id] })));
            }
        }
        // Revised again later: what it was told then stays.
        log.add(ev("result.amended").actor("lead").subtask("T2").data(json!({ "text": "共 14 处" })));
        assert_eq!(of_janus(&log, Lang::Zh), [redone[0], revised[0]], "{how}");
        assert_eq!(of_janus(&log, Lang::En), [redone[1], revised[1]], "{how}");
        assert!(!shown(&log, Lang::Zh, "subtask:T1").iter().any(|s| s.contains("ask")), "{how}");
        assert_eq!(shown(&log, Lang::Zh, "member:lead").len(), before, "{how}: the group says it in its own words");
    }
    // The lead does it itself: its session is the group's.
    let mut log = goal_run();
    said(&mut log, "lead", "j1", "reworked");
    routed(&mut log, "lead", "j1", "steer");
    assert!(shown(&log, Lang::Zh, "member:lead").iter().all(|s| !s.starts_with("Janus")));
}

/// A message steered in that the agent never confirmed says it may have gone in, and to send it
/// again if it had no effect: Janus does not.
#[test]
fn an_unconfirmed_steer_says_it_may_have_gone_in() {
    let mut log = goal_run();
    log.add(ev("user.message").actor("user").to("researcher").subtask("T1").text("先别改").data(json!({
        "id": "m1", "text": "先别改", "delivery": "pending",
    })));
    log.add(
        ev("message.routed")
            .to("researcher")
            .subtask("T1")
            .data(json!({ "id": "m1", "delivery": "steer", "unconfirmed": true })),
    );
    for (lang, said) in [
        (Lang::Zh, "插话 · 没等到 Agent 确认，可能已经读到了；没生效的话再发一次"),
        (Lang::En, "Steer · The Agent didn't confirm it and may have read it; if it had no effect, send it again"),
    ] {
        match &log.view_in(lang, true, &json!({})).lines[&6] {
            Line::Bubbles { items } => assert_eq!(items[0].via, said),
            other => panic!("{other:?}"),
        }
    }
}

/// A turn the agent ended short of done says why and what to do next, in the reader's language.
#[test]
fn a_turn_stopped_short_says_what_to_do() {
    let mut log = goal_run();
    log.add(ev("turn.stopped").actor("researcher").subtask("T1").data(json!({ "reason": "max_tokens" })));
    log.add(ev("turn.stopped").actor("researcher").subtask("T1").data(json!({ "reason": "refusal" })));
    log.add(ev("turn.stopped").actor("researcher").subtask("T1").data(json!({ "reason": "max_turn_requests" })));
    let zh = log.view();
    let en = log.view_in(Lang::En, true, &json!({}));
    let said = |v: &RecordView, seq: i64| match &v.lines[&seq] {
        Line::Note { text, tone } => (text.clone(), *tone),
        other => panic!("{other:?}"),
    };
    assert_eq!(said(&zh, 5), ("⚠ 回复到了长度上限，停在半截 · 可以让它接着写".into(), Some(Tone::Amber)));
    assert_eq!(said(&zh, 6).0, "⚠ Agent 拒绝了这个请求 · 可以换个说法，或者新开一个会话");
    assert_eq!(said(&zh, 7).0, "⚠ 这一轮的步数到了上限，Agent 停下了 · 可以让它接着做");
    assert_eq!(said(&en, 5).0, "⚠ The reply hit its length limit and stopped midway · You can ask it to go on");
}

/// A notice from the agent shows in its words, coloured by its severity.
#[test]
fn an_agents_notice_is_coloured_by_its_severity() {
    let mut log = goal_run();
    log.add(ev("session.notice").actor("researcher").subtask("T1").data(json!({
        "severity": "warning", "title": "MCP server unavailable", "description": "Continuing without it.",
    })));
    log.add(
        ev("session.notice")
            .actor("researcher")
            .subtask("T1")
            .data(json!({ "severity": "error", "title": "Login expired" })),
    );
    log.add(
        ev("session.notice")
            .actor("researcher")
            .subtask("T1")
            .data(json!({ "severity": "_custom", "title": "Rerouted" })),
    );
    let v = log.view();
    let said = |seq: i64| match &v.lines[&seq] {
        Line::Note { text, tone } => (text.clone(), *tone),
        other => panic!("{other:?}"),
    };
    assert_eq!(said(5), ("⚠ MCP server unavailable · Continuing without it.".into(), Some(Tone::Amber)));
    assert_eq!(said(6), ("✕ Login expired".into(), Some(Tone::Red)));
    assert_eq!(said(7), ("ⓘ Rerouted".into(), Some(Tone::Gray)), "an unknown severity reads as plain information");
}

/// Notes from Janus carry their mark and colour; a lead's edit after delegating is a warning.
#[test]
fn notes_carry_their_mark() {
    let mut log = goal_run();
    log.add(ev("lead.edited").actor("lead").data(json!({ "paths": ["a.rs", "b.rs"] })));
    log.add(ev("subtask.succeeded").subtask("T1").actor("researcher").text("完成"));
    let v = log.view_in(Lang::En, true, &json!({ "members": [{ "id": "researcher", "name": "Ada" }] }));
    assert_eq!(note_of(&v, 5), "⚠ Edited files after handing out subtasks: a.rs, b.rs");
}

/// A waiting approval is a card with the agent's own options; once answered it is one line.
#[test]
fn a_waiting_request_has_its_card() {
    let mut log = goal_run();
    // The words of an event written before they were worked out in the view: never read.
    log.add(ev("approval.requested").actor("researcher").subtask("T1").text("请求批准：旧的写法").data(json!({
        "key": "a-1", "title": "写 a.rs", "command": "touch /tmp/x/a.rs", "policy": "旧的原因", "impact": "旧的影响",
        "options": [{ "optionId": "y", "name": "允许", "kind": "allow_once" }, { "optionId": "n", "name": "拒绝", "kind": "reject_once" }],
    })));
    let v = log.view();
    match &v.lines[&5] {
        Line::Asked(a) => {
            assert_eq!((a.key.as_str(), a.you, a.line.as_str()), ("a-1", true, "researcher 请你审批"));
            assert!(a.options.is_empty(), "the card it is answered with has them: {:?}", a.options);
            assert_eq!(
                (a.text.as_str(), a.command.as_str(), a.state.text.as_str()),
                ("写 a.rs", "touch a.rs", "等你审批")
            );
        }
        other => panic!("{other:?}"),
    }
    let served = serde_json::to_string(&v.lines[&5]).unwrap();
    assert!(served.contains(r#""kind":"asked""#) && served.matches(r#""kind":"#).count() == 1, "{served}");
    let c = v.cards.iter().find(|c| c.key == "a-1").expect("its card");
    assert_eq!(c.kind, CardKind::Approval);
    assert_eq!(c.title, "「researcher」等你拍板：写 a.rs");
    assert_eq!(c.command, "$ touch a.rs");
    assert_eq!(c.facts[1], ("原因".to_string(), "researcher 的权限模式要求这一步由你决定".to_string()));
    assert_eq!(c.impact, "Agent 在等你选择；选项由 Agent 提供，按它自己的含义生效。");
    assert_eq!(c.actions.len(), 2);
    assert!(c.actions[0].prominent && !c.actions[1].prominent);
    assert!(!c.actions[0].deny && c.actions[1].deny, "the plain refusal is the deny-once");
    assert!(c.warning.is_empty());
    // The same card in English: every word of Janus's own is the view's, none the event's.
    let en = log.view_in(Lang::En, true, &json!({}));
    let c = en.cards.iter().find(|c| c.key == "a-1").unwrap();
    assert_eq!(c.facts[1].1, "researcher's permission mode leaves this step to you");
    assert!(c.impact.starts_with("The Agent waits for your choice"), "{}", c.impact);
    match &en.lines[&5] {
        Line::Asked(a) => assert_eq!(a.line, "researcher asks you for approval"),
        other => panic!("{other:?}"),
    }
}

/// A command is shown to the letter wherever it is asked about, however long: nothing in it is a mark, and
/// the folder in it stays. Its title is said apart only where it says something else.
#[test]
fn a_command_to_approve_is_shown_to_the_letter() {
    let command = format!(r#"rm -rf /tmp/x/ *_old*.csv && python3 -c "print(__name__)" `pwd` {}"#, "a_b ".repeat(80));
    let read = |title: &str, with: Option<&str>| {
        let mut log = goal_run();
        let mut d = json!({
            "key": "a-1", "title": title, "command": janus_base::text::clip(&command, 240),
            "rawInput": { "command": command },
            "options": [{ "optionId": "y", "name": "允许", "kind": "allow_once" }],
        });
        if let Some(name) = with {
            d["firstAsked"] = json!({ "name": name });
        }
        log.add(ev("approval.requested").actor("researcher").subtask("T1").data(d));
        let v = log.view();
        let card = v.cards.iter().find(|c| c.key == "a-1").map(|c| c.command.clone());
        match &v.lines[&5] {
            Line::Asked(a) => (a.text.clone(), a.markdown, a.command.clone(), card),
            other => panic!("{other:?}"),
        }
    };
    for with in [None, Some("项目主控")] {
        for title in [command.clone(), format!("`{command}`")] {
            let (text, _, shown, _) = read(&title, with);
            assert_eq!((text.as_str(), shown.as_str()), ("", command.as_str()), "{with:?}: said once");
        }
        let (text, markdown, shown, card) = read("清掉 __old__ 的导出", with);
        assert_eq!((text.as_str(), markdown, shown.as_str()), ("清掉 __old__ 的导出", false, command.as_str()));
        assert!(card.is_none_or(|c| c == format!("$ {command}")), "the card it is answered with");
    }
}

/// What the dispatcher said along with its decision is a message of the work's own conversation: its card there
/// does not say it again. The card in the dispatcher's does, and so does a collaborator's, which has no such
/// message.
#[test]
fn what_is_said_with_a_decision_stands_once() {
    let read = |by: &str, subtask: Option<&str>, kind: &str| {
        let mut log = goal_run();
        let of = |e: janus_model::testkit::E| match subtask {
            Some(t) => e.actor("researcher").subtask(t),
            None => e.actor("lead"),
        };
        let (asked, ended) = match kind {
            "approval" => ("approval.requested", "approval.denied"),
            _ => ("question.escalated", "question.answered"),
        };
        log.add(of(ev(asked)).data(json!({ "key": "k", "title": "Bash", "command": "ls", "question": "要不要？" })));
        let seq = log.events.len() as i64;
        let said = json!({ "key": "k", "by": by, "note": "旧的先留着" });
        log.add(of(ev(ended)).data(said));
        let v = log.view();
        let Line::Asked(own) = &v.lines[&seq] else { panic!("{:?}", v.lines[&seq]) };
        let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system());
        let there = fold(&log.events).asked_elsewhere("k", &words).unwrap();
        (own.note.clone(), there.note)
    };
    let kept = "旧的先留着".to_string();
    for by in ["chat", "loop"] {
        assert_eq!(read(by, None, "approval"), (String::new(), kept.clone()), "{by}");
        assert_eq!(read(by, None, "question"), (kept.clone(), kept.clone()), "{by}: an answer is no message");
    }
    assert_eq!(read("lead", Some("T1"), "approval").0, kept, "nothing else says it to the person");
}

/// An approval names the call it asks about: that call's line says it waits for the person, and
/// the composer's request points at its row. What the agent says of the request (AIR's title,
/// description and default answer) leads the card.
#[test]
fn an_approval_names_its_call_and_says_what_the_agent_suggests() {
    let mut log = goal_run();
    log.add(
        ev("tool.started")
            .actor("researcher")
            .subtask("T1")
            .attempt(1)
            .text("Bash")
            .data(json!({ "callId": "c1", "tool": "execute", "input": "rm -rf build", "live": true })),
    );
    log.add(ev("approval.requested").actor("researcher").subtask("T1").attempt(1).data(json!({
        "key": "a-1", "title": "Bash", "command": "rm -rf build", "toolCallId": "c1",
        "meta": { "jetbrains": { "air": { "permission": {
            "version": 1, "title": "删除构建目录", "description": "会删掉 build/ 下的所有文件", "defaultToNo": true,
        } } } },
        "options": [
            { "optionId": "always", "name": "Always", "kind": "allow_always" },
            { "optionId": "once", "name": "Yes", "kind": "allow_once" },
            { "optionId": "no-always", "name": "Never", "kind": "reject_always" },
            { "optionId": "no", "name": "No", "kind": "reject_once" },
        ],
    })));
    let v = log.view();
    match &v.lines[&5] {
        Line::Tool(t) => assert_eq!(t.asks, "等你审批"),
        other => panic!("{other:?}"),
    }
    let c = v.cards.iter().find(|c| c.key == "a-1").unwrap();
    assert_eq!(c.title, "「researcher」等你拍板：删除构建目录");
    assert_eq!(c.text, "会删掉 build/ 下的所有文件");
    // In the agent's order; refusing once is suggested, never an "always".
    let kinds: Vec<_> = c.actions.iter().map(|a| a.kind.unwrap().as_str()).collect();
    assert_eq!(kinds, ["allow_always", "allow_once", "reject_always", "reject_once"]);
    assert_eq!(c.actions.iter().filter(|a| a.prominent).map(|a| a.body["option"].clone()).collect::<Vec<_>>(), ["no"]);
    assert_eq!(c.actions.iter().filter(|a| a.deny).map(|a| a.body["option"].clone()).collect::<Vec<_>>(), ["no"]);
    // In the summary the running turn is folded, its calls with it: the request points at its own line.
    let s = &v.sessions["subtask:T1"];
    assert_eq!(s.requests[0].row, Some(6), "{:?}", s.rows);
    let detail = fold(&log.events).view(
        true,
        false,
        &Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system()),
        Layout { detail: true, ..Layout::default() },
    );
    let s = &detail.sessions["subtask:T1"];
    let row = s.requests[0].row.unwrap();
    assert!(
        s.rows.iter().any(
            |r| matches!(r, super::super::turns::Row::Activity { id, events, .. } if *id == row && events.contains(&5))
        ),
        "at the detail level the request points at the group its call is in: {:?}",
        s.rows
    );

    // Answered, the call is no longer waiting.
    log.add(ev("approval.denied").actor("user").to("researcher").subtask("T1").data(json!({ "key": "a-1" })));
    match &log.view().lines[&5] {
        Line::Tool(t) => assert!(t.asks.is_empty()),
        other => panic!("{other:?}"),
    }
}

/// An approval whose command, path or edit holds characters that do not show says so, spells
/// them out and turns "always allow" off, on its card and in the inbox alike.
#[test]
fn hidden_characters_in_an_approval_are_shown_and_always_allow_is_off() {
    let mut log = goal_run();
    log.add(ev("approval.requested").actor("researcher").subtask("T1").data(json!({
        "key": "a-1", "title": "Bash", "command": "cat notes\u{202E}txt.sh",
        "content": [{ "type": "diff", "path": "/tmp/x/a\u{200B}.rs", "oldText": "a", "newText": "b\u{2066}" }],
        "options": [
            { "optionId": "once", "name": "Yes", "kind": "allow_once" },
            { "optionId": "always", "name": "Always", "kind": "allow_always" },
            { "optionId": "no", "name": "No", "kind": "reject_once" },
        ],
    })));
    let v = log.view();
    let c = v.cards.iter().find(|c| c.key == "a-1").unwrap();
    assert_eq!(c.command, "$ cat notes<U+202E>txt.sh");
    assert!(c.warning.starts_with("命令、路径或改动里有看不见的字符"), "{}", c.warning);
    let always = c.actions.iter().find(|a| a.body["option"] == "always").unwrap();
    assert!(always.disabled && !always.prominent && always.help.contains("看不见的字符"));
    assert!(c.actions.iter().filter(|a| a.body["option"] != "always").all(|a| !a.disabled));
    assert!(c.always.is_empty(), "no line on what a disabled option would do");
    let diff = &v.diffs[&5][0];
    assert_eq!(diff.path, "/tmp/x/a<U+200B>.rs");
    assert!(diff.lines.iter().any(|m| m.text == "b<U+2066>"), "{:?}", diff.lines);
    let open = v.board.pending.iter().find(|o| o.decision == "a-1").unwrap();
    assert_eq!(open.text, "cat notes<U+202E>txt.sh");
    assert!(open.actions.iter().any(|a| a.disabled), "the inbox's buttons follow the card's");

    // Plain text is left alone and nothing is turned off.
    let mut log = goal_run();
    log.add(ev("approval.requested").actor("researcher").subtask("T1").data(json!({
        "key": "a-1", "title": "Bash", "command": "cargo test · 运行测试",
        "options": [{ "optionId": "always", "name": "Always", "kind": "allow_always" }],
    })));
    let c = log.view().cards.into_iter().next().unwrap();
    assert!(c.warning.is_empty() && !c.actions[0].disabled && !c.always.is_empty());
}

/// An attempt that failed and a form are worded by the view in the reader's language, not as the
/// event's text was written.
#[test]
fn failures_and_forms_are_worded_in_the_readers_language() {
    let mut log = goal_run();
    log.add(ev("attempt.failed").subtask("T1").attempt(1).text("T1 第 1 次尝试失败").data(json!({ "error": "崩了" })));
    log.add(ev("input.requested").actor("researcher").subtask("T1").text("请你填写：账号").data(json!({
        "key": "i-1", "message": "账号", "schema": { "type": "object" },
    })));
    let zh = log.view();
    assert_eq!(note_of(&zh, 5), "✕ Janus：T1 第 1 次尝试失败");
    let en = log.view_in(Lang::En, true, &json!({}));
    assert_eq!(note_of(&en, 5), "✕ Janus: T1: attempt 1 failed");
    match &en.lines[&6] {
        Line::Asked(a) => {
            assert_eq!((a.line.as_str(), a.text.as_str()), ("researcher asks you to fill in a form", "账号"))
        }
        other => panic!("{other:?}"),
    }
}

/// A form's schema becomes its fields: choices with their labels, the person's own answer beside
/// them, and which ones are required.
#[test]
fn a_form_is_read_into_fields() {
    let mut log = goal_run();
    log.add(ev("input.requested").actor("researcher").subtask("T1").data(json!({
        "key": "f-1", "message": "选一个环境",
        "schema": {
            "required": ["env"],
            "properties": {
                "env": { "type": "string", "title": "环境", "oneOf": [
                    { "const": "test", "title": "测试 — 先试试" }, { "const": "prod", "title": "生产" },
                ] },
                "env_custom": { "type": "string", "description": "别的环境" },
                "count": { "type": "integer" },
            },
        },
    })));
    let v = log.view();
    let c = v.cards.iter().find(|c| c.key == "f-1").expect("its card");
    assert_eq!(c.kind, CardKind::Form);
    assert_eq!(c.fields.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), ["count", "env"]);
    let env = &c.fields[1];
    assert!(env.required && env.kind == FieldKind::Choice);
    assert_eq!((env.choices[0].label.as_str(), env.choices[0].desc.as_str()), ("测试", "先试试"));
    assert_eq!(env.custom.as_ref().map(|c| c.placeholder.as_str()), Some("别的环境"));
    assert_eq!(c.fields[0].kind, FieldKind::Number);
    // Its reply: accepted with the values put under `content`, and the required field must be filled.
    let reply = c.reply.as_ref().expect("a form is answered");
    assert_eq!(
        reply.body,
        json!({ "type": "input", "key": "f-1", "subtask": "T1", "member": "researcher", "action": "accept", "content": {} })
    );
    assert_eq!(reply.form, "content");
    let needs: Vec<(String, &str)> = reply.needs.iter().map(|n| (n.at.join("/"), n.title.as_str())).collect();
    assert_eq!(needs, [("content/env".to_string(), "环境")]);
}

/// A question's card says how it is answered: the option picked goes to `answer` and must be
/// there, the text is a note; the lead's decision also takes the text alone as its answer. An
/// approval's answers are its actions.
#[test]
fn cards_say_how_they_are_answered() {
    let mut log = goal_run();
    log.add(
        ev("question.asked")
            .actor("researcher")
            .subtask("T1")
            .data(json!({ "key": "q1", "question": "上限多少？", "options": ["1 万", "不限"] })),
    );
    log.add(ev("question.escalated").actor("lead").subtask("T1").data(json!({ "key": "q1", "reason": "改接口行为" })));
    log.add(ev("question.escalated").actor("lead").data(json!({ "key": "d1", "question": "中文还是英文？" })));
    log.add(
        ev("approval.requested").actor("researcher").subtask("T1").data(json!({ "key": "a-1", "title": "写 a.rs" })),
    );
    let v = log.view();
    let q = v.cards.iter().find(|c| c.key == "q1").and_then(|c| c.reply.as_ref()).expect("the question's reply");
    assert_eq!(q.body, json!({ "type": "answer", "key": "q1", "subtask": "T1", "answer": "", "note": "" }));
    assert_eq!(
        (q.pick.as_str(), q.text.as_str(), q.free.as_str()),
        ("answer", "note", "answer"),
        "written alone, the text is the answer"
    );
    assert_eq!(q.needs.iter().map(|n| n.at.clone()).collect::<Vec<_>>(), [vec!["answer".to_string()]]);
    let d = v.cards.iter().find(|c| c.key == "d1").expect("the decision's card");
    assert_eq!(d.kind, CardKind::Decision);
    let d = d.reply.as_ref().expect("the decision's reply");
    assert_eq!(d.body["subtask"], "", "the lead's decision belongs to no subtask");
    assert_eq!((d.pick.as_str(), d.text.as_str(), d.free.as_str()), ("answer", "note", "answer"));
    let a = v.cards.iter().find(|c| c.key == "a-1").expect("the approval's card");
    assert!(a.reply.is_none() && !a.actions.is_empty(), "an approval is answered with its actions");

    // A session that waits on the person takes the text as a message to that session.
    log.add(ev("session.taken_over").actor("user").to("lead"));
    log.add(ev("member.status").actor("lead").data(json!({ "status": "waiting_for_input" })));
    let v = log.view();
    let s = v.cards.iter().find(|c| c.kind == CardKind::Session).and_then(|c| c.reply.as_ref()).expect("its reply");
    assert_eq!(s.body, json!({ "type": "message", "subtask": "", "member": "lead", "text": "" }));
    assert_eq!((s.text.as_str(), s.needs[0].at.clone()), ("text", vec!["text".to_string()]));
}

/// Whether a card can be answered now is the service's to say: every card of a run it holds; only
/// the lead's decision of one it does not, since answering that brings the run back; none at a
/// past position.
#[test]
fn cards_say_whether_they_can_be_answered_now() {
    let mut log = goal_run();
    log.add(ev("question.escalated").actor("lead").data(json!({ "key": "d1", "question": "中文还是英文？" })));
    log.add(
        ev("approval.requested").actor("researcher").subtask("T1").data(json!({ "key": "a-1", "title": "写 a.rs" })),
    );
    let answerable = |v: &RecordView| -> Vec<(String, bool)> {
        let mut all: Vec<(String, bool)> = v.cards.iter().map(|c| (c.key.clone(), c.answerable)).collect();
        all.sort();
        all
    };
    let held = log.view_in(Lang::Zh, true, &json!({}));
    assert_eq!(answerable(&held), [("a-1".to_string(), true), ("d1".to_string(), true)]);
    let stored = log.view_in(Lang::Zh, false, &json!({}));
    assert_eq!(
        answerable(&stored),
        [("a-1".to_string(), false), ("d1".to_string(), true)],
        "the lead's decision outlives the session that asked"
    );
    let words = Words::of(Lang::Zh, &json!({}), jiff::tz::TimeZone::system());
    let past = fold(&log.events).view(true, true, &words, Layout::default());
    assert!(past.cards.iter().all(|c| !c.answerable), "nothing is sent from a past position");
}

/// The composer of a chat waiting for the next message sends plainly; of a subtask at work cuts in.
#[test]
fn composers_offer_what_the_session_takes() {
    let chat = chat_opened().view();
    let m = &chat.sessions["member:lead"].mode;
    assert_eq!(m.state, "等你回话");
    assert_eq!(m.buttons.iter().map(|b| b.act).collect::<Vec<_>>(), [Act::Message]);
    assert!(m.enabled);

    let subtask = goal_run().view();
    let m = &subtask.sessions["subtask:T1"].mode;
    assert_eq!(m.state, "托管中 · Agent 自主推进");
    assert_eq!(m.buttons.iter().map(|b| b.act).collect::<Vec<_>>(), [Act::Interrupt, Act::TakeOver, Act::Message]);
    assert!(m.buttons[0].danger && m.buttons[2].primary);
}

/// A Loop's session marks each wake: which one, when and why; then when it ended, how long it took
/// and when the next one is.
#[test]
fn a_loops_session_marks_when_each_wake_starts_and_ends() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "loop", "workdir": "/tmp/ws", "git": false })));
    log.add(ev("loop.woke").data(json!({ "reason": "timer", "n": 3 })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "看过了" })));
    log.add(ev("loop.slept").data(json!({ "until": 9_000_000, "reason": "self", "summary": "看过了" })));
    log.add(ev("loop.woke").data(json!({ "reason": "manual", "n": 4 })));
    log.add(ev("loop.slept").data(json!({ "until": null, "reason": null, "summary": "" })));
    let v = log.view();
    match &v.lines[&2] {
        Line::Divider { text, .. } => {
            assert!(text.starts_with("第 3 次开工 · ") && text.ends_with(" · 按时间表"), "{text}")
        }
        other => panic!("{other:?}"),
    }
    let slept = note_of(&v, 4);
    assert!(slept.contains("收工（2 秒）· 下次开工：") && slept.ends_with("（它约的）"), "{slept}");
    // No time ahead: it waits to be called.
    assert!(note_of(&v, 6).ends_with("收工（1 秒）· 下次等你叫它"), "{}", note_of(&v, 6));
    // Inside a phrase a day near now is in lower case.
    let now = jiff::Timestamp::now().as_millisecond();
    log.add(ev("loop.woke").data(json!({ "reason": "manual", "n": 5 })));
    log.add(ev("loop.slept").data(json!({ "until": now, "reason": "self", "summary": "" })));
    let slept = note_of(&log.view_in(Lang::En, true, &json!({})), 8);
    assert!(slept.contains("next wake: today at "), "{slept}");
}

/// A chat's conversation is marked where it went on: put in a project, then taken on by a team, from
/// where it is a goal run.
#[test]
fn a_chats_conversation_marks_where_it_went_on() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "kind": "chat", "workdir": "/own", "git": false })));
    log.add(ev("run.in_project").actor("user").to("lead").data(json!({
        "project": { "id": "p", "name": "账本" }, "from": "/own", "workdir": "/ledger",
        "files": [{ "name": "a.md", "to": "a.md", "what": "file" }],
    })));
    log.add(ev("run.crew").actor("user").to("lead").data(json!({
        "was": "Claude Code", "kept": true, "workdir": "/ledger",
        "members": [
            { "id": "lead", "name": "Claude Code", "lead": true }, { "id": "m1", "name": "测试", "lead": false },
            { "id": "m2", "name": "前端", "lead": false },
        ],
    })));
    let v = log.view();
    let marked = |seq: i64| match &v.lines[&seq] {
        Line::Divider { text, sub, .. } => format!("{text} | {}", sub.as_deref().unwrap_or_default()),
        other => panic!("{other:?}"),
    };
    let put = marked(2);
    assert!(put.starts_with("放进项目「账本」 · ") && put.ends_with("，1 个文件一起搬了过来"), "{put}");
    let crew = marked(3);
    assert!(crew.starts_with("拉人进来 · "), "{crew}");
    assert!(crew.ends_with("Claude Code 接着当负责人，和测试、前端一起做完 · 前面的对话都保留"), "{crew}");
    assert_eq!(v.state.run.kind, RecordKind::Goal);
}

/// A team changed while the run is under way: who came and went, and that the lead hands work to who
/// came. Before the start there is nobody to bring in: the lead plans with them from the first.
#[test]
fn a_changed_team_is_one_line() {
    let one = |id: &str, name: &str| json!({ "id": id, "name": name });
    let crew = |joined: Value, left: Value| {
        ev("run.crew_changed").actor("user").to("lead").data(json!({ "joined": joined, "left": left }))
    };
    let mut log = Log::default();
    log.add(ev("run.queued").actor("user").data(json!({ "goal": "g" })));
    log.add(crew(json!([one("m1", "前端")]), json!([])));
    log.add(ev("run.starting").actor("janus"));
    log.add(ev("run.created").actor("user").data(json!({ "mode": "goal", "goal": "g", "workdir": "/tmp/x" })));
    log.add(crew(json!([one("m2", "测试")]), json!([one("m1", "前端")])));
    log.add(crew(json!([]), json!([one("m2", "测试")])));
    let read = |lang: Lang| {
        let v = log.view_in(lang, true, &json!({ "members": [] }));
        [2, 5, 6].map(|seq| match &v.lines[&seq] {
            Line::Divider { text, sub, .. } => (text.clone(), sub.clone().unwrap()),
            other => panic!("{other:?}"),
        })
    };
    let zh = read(Lang::Zh);
    assert!(zh.iter().all(|(text, _)| text.starts_with("队伍改了 · ")), "{zh:?}");
    assert_eq!(zh[0].1, "前端加入");
    assert!(zh[1].1.contains("测试加入") && zh[1].1.contains("前端离开"), "{zh:?}");
    assert!(zh[1].1.ends_with("负责人会把新人排进来") && !zh[2].1.contains("新人"), "{zh:?}");
    assert!(read(Lang::En)[1].1.ends_with("the lead will bring the new people in"));
}

/// What Janus says of a session (`member.status` with `data.note`) reads in the reader's language,
/// with the seat count where it has one; an agent's own status keeps its words.
#[test]
fn janus_status_reads_in_the_readers_language() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({ "mode": "goal", "goal": "g", "workdir": "/tmp/x" })));
    log.add(
        ev("member.status")
            .actor("lead")
            .text("目标已完成，可以继续对话或设置新的目标")
            .data(json!({ "status": "waiting_for_input", "note": "goal_done" })),
    );
    let done = log.events.len() as i64;
    // Written before notes were typed: shown as it was written.
    log.add(
        ev("member.status")
            .actor("lead")
            .text("这一轮已结束，等待你的消息")
            .data(json!({ "status": "waiting_for_input" })),
    );
    let plain = log.events.len() as i64;

    let zh = log.view();
    assert_eq!(note_of(&zh, done), "◌ 目标已完成，可以继续对话或设置新的目标");
    let en = log.view_in(Lang::En, true, &json!({}));
    assert_eq!(note_of(&en, done), "◌ Goal done: keep talking or set a new goal");
    assert_eq!(note_of(&en, plain), "◌ 这一轮已结束，等待你的消息", "a status without a note keeps its words");
    use janus_model::session::status::StatusNote;
    assert_eq!(StatusNote::SeatsFull.text(Lang::En, 12), "All 12 agent seats are taken, waiting for one");
    assert_eq!(StatusNote::SeatsFull.text(Lang::Zh, 12), "同时开着的 Agent 已满（12 个），等空位");
    // Every note Janus writes has both languages.
    for n in StatusNote::ALL {
        assert!(n.text(Lang::En, 3).is_ascii() && !n.text(Lang::Zh, 3).is_ascii(), "{n}");
    }
}

/// A switched session option and a Loop that could not start read in the reader's language, from
/// their data; the reason stays as the system gave it.
#[test]
fn session_switches_and_loop_failures_read_in_the_readers_language() {
    let mut log = chat_opened();
    let add = |log: &mut Log, text: &str, d: Value| {
        log.add(ev("session.control").actor("lead").to("lead").text(text).data(d));
        log.events.len() as i64
    };
    let agent = add(&mut log, "模式切换为 plan", json!({ "id": "mode", "value": "plan", "via": "mode" }));
    let mode =
        add(&mut log, "你把模式切换为 ask", json!({ "id": "mode", "value": "ask", "via": "mode", "by": "user" }));
    let option = add(
        &mut log,
        "你把 model 切换为 opus",
        json!({ "id": "model", "value": "opus", "via": "config", "by": "user" }),
    );
    let failed = add(&mut log, "切换 model 没有成功：busy", json!({ "id": "model", "failed": true, "error": "busy" }));
    let old = add(&mut log, "切换 model 没有成功：旧的", json!({ "id": "model", "failed": true }));
    log.add(ev("loop.failed").actor("janus").text("值班没能开工：no agent").data(json!({ "error": "no agent" })));
    let loop_failed = log.events.len() as i64;

    let zh = log.view();
    assert_eq!(note_of(&zh, agent), "↺ 模式切换为 plan");
    assert_eq!(note_of(&zh, option), "↺ 你把 model 切换为 opus");
    let en = log.view_in(Lang::En, true, &json!({}));
    assert_eq!(note_of(&en, agent), "↺ Mode switched to plan");
    assert_eq!(note_of(&en, mode), "↺ You switched the mode to ask");
    assert_eq!(note_of(&en, option), "↺ You set model to opus");
    assert_eq!(note_of(&en, failed), "⚠ Couldn't switch model: busy");
    assert_eq!(note_of(&en, old), "⚠ 切换 model 没有成功：旧的", "written before the reason was kept apart");
    assert!(note_of(&en, loop_failed).ends_with("The Loop couldn't start: no agent"), "{}", note_of(&en, loop_failed));
}

/// Why a Loop's session is a new one, or goes on with another model, reads in the reader's language
/// from its data; one from before it said why reads as written.
#[test]
fn a_loops_changed_watcher_reads_in_the_readers_language() {
    use janus_model::loops::{HandedOver, HandedOverFor, Retuned, WatcherSetting};
    use janus_model::record::log::Ev;
    use janus_model::who::One;
    let (by, name) = (One::Employee("li".into()), "李雷".to_string());
    // As the orchestrator records it.
    let said = |e: Ev| ev(e.kind.as_str()).actor(e.actor.as_str()).text(&e.text).data(e.data.unwrap());
    let handed = |why| said(HandedOver { by: by.clone(), name: name.clone(), why }.event());
    let changed = vec![WatcherSetting::Model, WatcherSetting::Effort];
    let mut log = chat_opened();
    let first = log.events.len() as i64 + 1;
    log.add(handed(HandedOverFor::Settings(vec![WatcherSetting::Agent, WatcherSetting::Instructions])));
    log.add(said(Retuned { by: by.clone(), name: name.clone(), changed }.event()));
    let both = vec![WatcherSetting::Model, WatcherSetting::Skills, WatcherSetting::Servers];
    log.add(said(Retuned { by: by.clone(), name: name.clone(), changed: vec![WatcherSetting::Skills] }.event()));
    log.add(handed(HandedOverFor::Settings(both)));
    log.add(handed(HandedOverFor::Watcher));
    log.add(handed(HandedOverFor::Dispatches));
    log.add(ev("loop.handed_over").actor("user").text("改由 李雷 值班").data(json!({ "name": "李雷" })));

    let (zh, en) = (log.view(), log.view_in(Lang::En, true, &json!({})));
    let read = |v: &RecordView| (first..first + 7).map(|seq| note_of(v, seq)).collect::<Vec<_>>();
    assert_eq!(
        read(&zh),
        [
            "↪ Janus：李雷的设置改过（Agent、指令），用新的会话，带上之前的对话",
            "↪ Janus：李雷的设置改过（模型、推理强度），接着原来的会话用新的",
            "↪ Janus：资源库里给李雷用的变了（Skill），接着原来的会话用新的",
            "↪ Janus：李雷的设置改过（模型），资源库里给这位用的也变了（Skill、MCP 服务器），用新的会话，带上之前的对话",
            "↪ 你：改由李雷值班，用新的会话，带上之前的对话",
            "↪ 你：改了怎么派活，用新的会话，带上之前的对话",
            "↪ 你：改由 李雷 值班",
        ]
    );
    assert_eq!(
        read(&en),
        [
            "↪ Janus: 李雷's settings changed (Agent, instructions): a new session, told what was said before",
            "↪ Janus: 李雷's settings changed (model, effort): the same session goes on with them",
            "↪ Janus: The library changed for 李雷 (skills): the same session goes on with them",
            "↪ Janus: 李雷's settings changed (model), and so did the library (skills, MCP servers): a new session, told what was said before",
            "↪ You: 李雷 watches from now on, in a new session told what was said before",
            "↪ You: How it hands work out changed: a new session, told what was said before",
            "↪ You: 改由 李雷 值班",
        ]
    );
}

/// A switch names the control and its choice as the session offered them, else by their ids.
#[test]
fn a_switch_names_what_the_session_offered() {
    let mut log = chat_opened();
    let add = |log: &mut Log, kind: &str, d: Value| {
        log.add(ev(kind).actor("lead").to("lead").data(d));
        log.events.len() as i64
    };
    let early =
        add(&mut log, "session.control", json!({ "id": "model", "value": "opus", "via": "config", "by": "user" }));
    add(
        &mut log,
        "session.controls",
        json!({ "model": { "id": "model", "current": "a", "options": [{ "value": "opus", "name": "Claude Opus" }, { "value": "b" }] },
                "controls": [{ "id": "mode", "category": "mode", "type": "select", "via": "mode", "current": "ask",
                               "options": [{ "value": "ask", "name": "Ask" }, { "value": "plan", "name": "Plan Mode" }] }] }),
    );
    let model =
        add(&mut log, "session.control", json!({ "id": "model", "value": "opus", "via": "config", "by": "user" }));
    let mode = add(&mut log, "session.control", json!({ "id": "mode", "value": "plan", "via": "mode" }));
    let failed = add(&mut log, "session.control", json!({ "id": "model", "failed": true, "error": "busy" }));
    let v = log.view();
    assert_eq!(note_of(&v, early), "↺ 你把 model 切换为 opus", "nothing offered yet: by its ids");
    assert_eq!(note_of(&v, model), "↺ 你把模型切换为 Claude Opus");
    assert_eq!(note_of(&v, mode), "↺ 模式切换为 Plan Mode");
    assert_eq!(note_of(&v, failed), "⚠ 切换模型没有成功：busy");
    let en = log.view_in(Lang::En, true, &json!({}));
    assert_eq!(note_of(&en, model), "↺ You set Model to Claude Opus");
}

/// Switched to a plan mode that does not keep every change back, the line says so; to another mode, or in the
/// plan mode of an agent that does, it says the switch alone.
#[test]
fn a_switch_to_opencodes_plan_mode_says_what_it_lets_through() {
    let switched = |kind: &str, value: &str, l: Lang| {
        let mut log = chat_opened();
        let data = json!({ "id": "mode", "value": value, "via": "mode", "by": "user" });
        log.add(ev("session.control").actor("lead").to("lead").data(data));
        let snapshot = json!({ "members": [{ "id": "lead", "name": "小开", "lead": true, "kind": kind }] });
        note_of(&log.view_in(l, true, &snapshot), log.events.len() as i64)
    };
    assert_eq!(
        switched("opencode", "plan", Lang::Zh),
        "↺ 你把模式切换为 plan。OpenCode 的计划模式只拦编辑文件的工具，不拦 Shell 命令，它仍可能用命令改文件。"
    );
    assert_eq!(
        switched("opencode", "plan", Lang::En),
        "↺ You switched the mode to plan. OpenCode's plan mode holds back its edit tools but not shell commands, so it may still change files with one."
    );
    assert_eq!(switched("opencode", "build", Lang::Zh), "↺ 你把模式切换为 build");
    assert_eq!(switched("claude", "plan", Lang::Zh), "↺ 你把模式切换为 plan");
}

/// Reports of the mode a session already ran in, recorded before Janus stopped recording them,
/// are not in its conversation: the mode Janus set at opening, the same report twice, the agent
/// echoing the person's switch. Switches to another mode are.
#[test]
fn reports_of_the_mode_a_session_ran_in_are_not_shown() {
    let mut log = chat_opened();
    let add = |log: &mut Log, kind: &str, d: Value| {
        log.add(ev(kind).actor("lead").to("lead").data(d));
        log.events.len() as i64
    };
    let options = |current: &str| {
        json!({ "controls": [{ "id": "mode", "name": "Mode", "category": "mode", "type": "select", "via": "config", "current": current,
                               "options": [{ "value": "default", "name": "Manual" }, { "value": "bypassPermissions", "name": "Bypass permissions" }] }] })
    };
    let reported = |v: &str| json!({ "id": "mode", "value": v, "via": "mode" });
    add(&mut log, "session.controls", options("bypassPermissions"));
    let opening = [
        add(&mut log, "session.control", reported("bypassPermissions")),
        add(&mut log, "session.control", reported("bypassPermissions")),
    ];
    add(&mut log, "session.controls", options("bypassPermissions"));
    let switched = add(&mut log, "session.control", reported("default"));
    let again = add(&mut log, "session.control", reported("default"));
    let user = add(
        &mut log,
        "session.control",
        json!({ "id": "mode", "value": "bypassPermissions", "via": "config", "by": "user" }),
    );
    let echo = add(&mut log, "session.control", reported("bypassPermissions"));
    let back = add(&mut log, "session.control", reported("default"));
    let v = log.view();
    let shown: Vec<i64> = v.sessions["member:lead"]
        .rows
        .iter()
        .filter_map(|r| match r {
            super::super::turns::Row::Item { seq, .. } => Some(*seq),
            _ => None,
        })
        .filter(|seq| (opening[0]..=back).contains(seq))
        .collect();
    assert_eq!(shown, [switched, user, back], "not {opening:?}, {again} or {echo}");
    assert_eq!(note_of(&v, switched), "↺ 模式切换为 Manual");
    // A loaded session that returned no options takes the mode on record.
    let mut kept = janus_agents::session_options::ModeTrack::on_record(&log.events, "lead", None);
    assert!(!kept.follow(&reported("default")) && kept.follow(&reported("bypassPermissions")));
}

/// What Janus sends a session reads by its channel: an employee's instructions, the run kind's
/// own working rules, earlier messages, or the prompt that started or nudged a turn.
#[test]
fn a_prompt_is_named_by_what_it_carries() {
    let prompt = |log: &mut Log, channel: &str, via: &str| {
        log.add(ev("session.prompt").to("researcher").data(json!({ "channel": channel, "via": via, "text": "…" })));
        match &log.view().lines[&(log.events.len() as i64)] {
            Line::Prompt { label, hint } => (label.clone(), hint.clone()),
            other => panic!("{other:?}"),
        }
    };
    let mut goal = goal_run();
    let (label, hint) = prompt(&mut goal, "instructions", "developer");
    assert_eq!(label, "数字员工的指令 · 开发者指令");
    assert!(hint.starts_with("数字员工的指令 + Agent 的自定义提示词"), "{hint}");
    assert_eq!(prompt(&mut goal, "collaboration", "system").0, "团队协作说明 · 系统提示");
    assert_eq!(prompt(&mut goal, "history", "system").0, "之前的对话 · 系统提示");
    let named = [
        ("goal", "目标提示"),
        ("followup", "继续提示"),
        ("fix", "提醒交结果 · 这一轮结束了还没交"),
        ("board", "看板推送 · 插入正在进行的这一轮"),
        ("goal_check", "目标确认 · 负责人停了，但目标还没完成"),
        ("resume", "恢复会话 · 从中断处接着推进目标"),
        ("", "Janus 提示"),
    ];
    for (channel, label) in named {
        assert_eq!(prompt(&mut goal, channel, ""), (label.to_string(), "Janus 发给 Agent".to_string()), "{channel}");
    }
    for (kind, label) in [("loop", "值班的工作方式 · 系统提示"), ("consolidation", "怎么整理项目记忆 · 系统提示")]
    {
        let mut log = goal_run();
        log.events[0].data.as_mut().unwrap()["kind"] = json!(kind);
        assert_eq!(prompt(&mut log, "collaboration", "system").0, label, "{kind}");
    }
}
