//! The run page's own lines and lists: the delivery folded to one line and as text to copy, what
//! the round changed, the inspector's lists, each subtask's trace and setting, the project's notes.

use super::*;

pub(super) fn page_of(log: &Log, lang: Lang) -> crate::page::Page {
    let f = fold(&log.events);
    let words = Words::of(
        lang,
        &json!({ "members": [
            { "id": "researcher", "name": "研究员", "agentName": "Codex" },
        ]}),
        jiff::tz::TimeZone::system(),
    );
    let mut view = f.view(true, false, &words, Layout::default());
    view.title = "给 divide 增加除零保护".into();
    f.page(&view, &words, None)
}

fn output(log: &mut Log, subtask: &str, kind: &str, name: &str, path: &str) {
    log.add(ev("output.created").subtask(subtask).attempt(1).data(json!({
        "name": name, "kind": kind, "path": path, "desc": "", "hash": "abc"
    })));
}

#[test]
fn a_subtask_page_has_its_trace_its_downstream_and_its_setting() {
    let mut log = goal_run();
    log.add(ev("subtask.ready").data(json!({ "unlocked": ["T2"] })));
    let p = page_of(&log, Lang::Zh);
    let t1 = &p.subtasks["T1"];
    let seqs = |rows: &[crate::page::TraceRow]| rows.iter().map(|r| r.seq).collect::<Vec<_>>();
    assert_eq!(seqs(&t1.trace), vec![3, 4], "its own events");
    let head = t1.trace[1].attempt.as_ref().expect("an attempt's start is a header");
    assert_eq!((head.title.as_str(), head.session.as_str()), ("尝试 1", "s1"));
    assert_eq!((t1.trace[0].mark.icon, t1.trace[0].who.as_str()), ("next", "Janus"));
    assert_eq!(t1.downstream, vec!["T2".to_string()]);
    assert_eq!(t1.env[0].value, "Codex", "the member's Agent when the attempt named none");
    assert_eq!(t1.env[2].value, "s1");
    assert_eq!(seqs(&p.subtasks["T2"].trace), vec![5], "an event that unlocks it names it");
    assert!(p.subtasks["T2"].downstream.is_empty());
    assert_eq!(p.progress.as_deref(), Some("子任务 0 / 2"));
}

/// The agent's own report of a call to Janus is in no trace: Janus's record of the call is the one listed.
#[test]
fn a_trace_leaves_out_an_agents_own_report_of_a_janus_call() {
    let mut log = goal_run();
    let echo =
        json!({ "tool": "other", "callId": "c1", "input": "{}", "mcp": { "server": "janus", "tool": "status" } });
    let mut add = |kind: &str, data: Value| log.add(ev(kind).actor("researcher").subtask("T1").attempt(1).data(data));
    add("tool.started", echo.clone());
    add("tool.completed", json!({ "tool": "status", "input": {} }));
    add("tool.call", echo);
    add(
        "tool.call",
        json!({ "tool": "other", "callId": "c2", "mcp": { "server": "janus", "tool": "find", "via": "router" } }),
    );
    let p = page_of(&log, Lang::Zh);
    assert_eq!(p.subtasks["T1"].trace.iter().map(|r| r.seq).collect::<Vec<_>>(), [3, 4, 6, 8]);
}

#[test]
fn the_inspector_keeps_each_subtasks_newest_and_the_whole_runs_diff_first() {
    let mut log = goal_run();
    output(&mut log, "T1", "subtask_changes", "diff", "/a/T1-1.diff");
    output(&mut log, "T1", "subtask_changes", "diff", "/a/T1-2.diff");
    output(&mut log, "T1", "report", "notes.md", "/a/notes.md");
    log.add(
        ev("output.created")
            .data(json!({ "name": "run.diff", "kind": "run_changes", "path": "/a/run.diff", "hash": "x" })),
    );
    let p = page_of(&log, Lang::Zh);
    let diffs: Vec<&str> = p.inspector.diffs.iter().map(|a| a.path.as_str()).collect();
    assert_eq!(diffs, vec!["/a/run.diff", "/a/T1-2.diff"]);
    assert_eq!(p.inspector.files.len(), 1);
}

/// An output whose kind Janus never saves is no output the page shows, as the orchestrator
/// does not take it back either.
#[test]
fn an_output_of_an_unknown_kind_is_not_shown() {
    let mut log = goal_run();
    output(&mut log, "T1", "report", "notes.md", "/a/notes.md");
    output(&mut log, "T1", "file", "other.md", "/a/other.md");
    let p = page_of(&log, Lang::Zh);
    let files: Vec<&str> = p.inspector.files.iter().map(|a| a.path.as_str()).collect();
    assert_eq!(files, vec!["/a/notes.md"]);
}

/// The 文件 page lists what the agents wrote, not what they only read; in a Git repository it
/// waits for the diffs instead of listing files as they are written.
#[test]
fn the_inspector_lists_written_documents_outside_git_only() {
    let dir = janus_base::testkit::scratch::dir("written");
    for f in ["NOTES.md", "README.md"] {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    let written = |git: bool| {
        let mut log = Log::default();
        log.add(ev("run.created").actor("user").data(json!({ "goal": "g", "workdir": dir, "git": git })));
        log.add(ev("tool.call").actor("lead").data(json!({ "input": "{\"file_path\":\"README.md\"}" })));
        log.add(ev("tool.call").actor("lead").data(json!({ "paths": ["NOTES.md"] })));
        // The view's documents, as the service reads them before the page (`Fold::docs`).
        let f = fold(&log.events);
        let words = Words::of(Lang::Zh, &json!({ "members": [] }), jiff::tz::TimeZone::system());
        let mut view = f.view(true, false, &words, Layout::default());
        view.docs = f.docs(&dir, &dir);
        let p = f.page(&view, &words, None);
        p.inspector.written.iter().map(|d| d.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(written(false), ["NOTES.md"], "the file read is not listed");
    assert!(written(true).is_empty(), "in Git the diffs show it once a subtask is done");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_delivery_folds_to_a_line_once_the_person_wrote_and_copies_as_text() {
    let mut log = goal_run();
    delivered(&mut log, json!({ "headline": "做完了", "summary": "改了 a.rs", "merge": { "note": "已合并到 main" } }));
    let p = page_of(&log, Lang::Zh);
    assert_eq!(p.review_line, None, "a delivery nothing goes on after is shown whole");
    let copy = p.summary.unwrap();
    assert!(copy.starts_with("已完成：给 divide 增加除零保护\n做完了\n"), "{copy}");
    assert!(copy.contains("\n已合并到 main\n"), "{copy}");
    assert!(copy.ends_with("\n改了 a.rs"), "{copy}");
    ask(&mut log, "再加个测试");
    let p = page_of(&log, Lang::En);
    assert_eq!(p.review_line.as_deref(), Some("The lead is working on your message."));
    delivered(&mut log, json!({ "headline": "加好了" }));
    let p = page_of(&log, Lang::Zh);
    assert!(p.summary.unwrap().contains("\n第 2 次交付\n"));
}

#[test]
fn a_run_working_in_place_has_no_branch_of_its_own() {
    let p = page_of(&goal_run(), Lang::Zh);
    assert!(p.git.is_none());
}

/// A run in the person's folder itself that waits for something else at work there says so, also when an earlier
/// delivery's changes are on the branch.
#[test]
fn changes_in_the_folder_that_wait_are_not_said_to_be_committed() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({
        "mode": "goal", "goal": "g", "git": true, "direct": { "repo": "/code/app", "branch": "main" },
        "place": { "why": "clean" },
    })));
    let to = |log: &Log| page_of(log, Lang::Zh).git.expect("in the folder").to;
    log.add(ev("run.merged").data(json!({ "branch": "main", "commit": "0123456789", "result": "0123456789" })));
    log.add(ev("run.delivered").data(json!({ "headline": "h", "merge": { "state": "merged", "note": "" } })));
    assert_eq!(to(&log), "改动已提交到 main（01234567）");
    log.add(ev("run.delivered").data(json!({ "headline": "h", "merge": { "state": "waiting", "note": "" } })));
    assert_eq!(to(&log), "改动还没提交到 main：等别的活改完这个文件夹");
}

/// A run in its own worktree says what it was made from (with the uncommitted changes it brought)
/// and where its result goes, follows the person's choice of where, and then where the last
/// merge-back put it.
#[test]
fn the_project_page_says_where_the_code_comes_from_and_goes() {
    let mut log = Log::default();
    log.add(ev("run.created").actor("user").data(json!({
        "goal": "g", "workdir": "/h/work/goals/r1", "git": true, "baseRef": "af85866d1234",
        "worktree": { "repo": "/code/app", "branch": "main", "carried": ["a.md", "b.md"] },
    })));
    let git = |log: &Log| page_of(log, Lang::Zh).git.expect("in a worktree");
    let g = git(&log);
    assert_eq!(g.from, "从分支 main 的 af85866d 切出，带上了 2 个没提交的文件");
    assert_eq!(g.to, "交付时合并回 main");
    let chosen: Vec<(String, bool)> = g.targets.iter().map(|t| (t.label.clone(), t.chosen)).collect();
    assert_eq!(chosen, [("合并回原分支 main".to_string(), true), ("放到新分支 janus/r1".to_string(), false)]);
    assert_eq!(g.targets[1].body, json!({ "type": "mergeTarget", "branch": "janus/r1" }));

    log.add(ev("run.merged").data(json!({ "branch": "main", "commit": "d2db2731", "result": "d2db2731" })));
    assert_eq!(git(&log).to, "结果已合并到 main（d2db2731）");
    // A later delivery held off the branch for work left unfinished, until the person asks for it.
    let mut held = log.clone();
    held.add(ev("run.delivered").data(json!({ "headline": "h", "merge": { "state": "held", "note": "n" } })));
    assert_eq!(git(&held).to, "结果还没放进 main：有没完成的");
    held.add(
        ev("run.merged")
            .actor("lead")
            .data(json!({ "branch": "main", "commit": "e3ec3842", "result": "e3ec3842", "note": "已合并到 main" })),
    );
    assert_eq!(git(&held).to, "结果已合并到 main（e3ec3842）");
    // The person asks for more after that: the run works again, the result is on the branch.
    held.add(ev("orchestration.accepted").actor("lead").data(json!({ "subtasks": [
        { "id": "T9", "title": "再改", "member": "m1", "deps": [], "accept": ["好"] },
    ]})));
    assert_eq!(git(&held).to, "结果已合并到 main（e3ec3842）");
    // The person has a held one put on a new branch of a name they chose: it is there, with how to
    // see it, and that branch is among the choices.
    let mut put = log.clone();
    put.add(ev("run.delivered").data(json!({ "headline": "h", "merge": { "state": "held", "note": "n" } })));
    put.add(ev("run.merge_target").actor("user").data(json!({ "branch": "pay page" })));
    put.add(
        ev("run.merged")
            .actor("lead")
            .data(json!({ "branch": "pay page", "commit": "f1f2f3f4", "result": "f1f2f3f4", "note": "在新分支上" })),
    );
    let g = git(&put);
    assert_eq!(g.to, "结果在新分支 pay page（f1f2f3f4）");
    let look = g.look.unwrap();
    assert!(look.command == "git switch 'pay page'" && look.text.contains("/code/app"), "{look:?}");
    assert_eq!(g.targets.iter().map(|t| t.chosen).collect::<Vec<_>>(), [false, false, true]);
    assert!(git(&log).look.is_none(), "the branch it started on needs no telling");
    log.add(ev("run.merge_target").actor("user").data(json!({ "branch": "janus/r1" })));
    let g = git(&log);
    assert_eq!(g.to, "交付时放到新分支 janus/r1", "the last merge-back went elsewhere");
    assert!(g.targets[1].chosen && !g.targets[0].chosen);
    assert_eq!(
        page_of(&log, Lang::En).git.unwrap().from,
        "Made from af85866d on branch main, with 2 uncommitted files"
    );
}

/// The reports a delivery lists are what the lead published from its own conversation in that
/// round, each at the version it reached; a subtask's pages and an earlier round's are not.
#[test]
fn a_delivery_lists_the_reports_the_lead_published_in_its_round() {
    let mut log = goal_run();
    let published = |artifact: &str, version: u64, title: &str| {
        ev("artifact.published").actor("lead").data(json!({
            "artifact": artifact, "version": version, "title": title, "description": "", "files": 1, "size": 10,
        }))
    };
    log.add(published("a0000000000000001", 1, "下周展望"));
    log.add(published("a0000000000000001", 2, "下周展望"));
    log.add(published("a0000000000000002", 1, "数据核对").subtask("T1"));
    delivered(&mut log, json!({ "headline": "展望写好了，见报告「下周展望」" }));
    let p = page_of(&log, Lang::Zh);
    let reports: Vec<_> =
        p.changes.reports.iter().map(|r| (r.artifact.as_str(), r.version, r.title.as_str())).collect();
    assert_eq!(reports, [("a0000000000000001", 2, "下周展望")]);
    assert!(p.changes.files.is_empty() && p.changes.diff.is_none(), "nothing but the report was delivered");
    let copy = p.summary.unwrap();
    assert!(copy.contains("\n成果：\n- 下周展望（Artifact a0000000000000001 v2）"), "{copy}");

    ask(&mut log, "补一下风险");
    log.add(published("a0000000000000003", 1, "风险补充"));
    delivered(&mut log, json!({ "headline": "补好了" }));
    let p = page_of(&log, Lang::Zh);
    let reports: Vec<_> = p.changes.reports.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(reports, ["风险补充"], "the second round's own");
    assert!(p.issues_page.is_none());

    ask(&mut log, "顺便改一下 README");
    log.add(published("a0000000000000003", 2, "风险补充"));
    delivered(&mut log, json!({ "headline": "都改好了", "changed": ["README.md"] }));
    let p = page_of(&log, Lang::Zh);
    assert!(!p.changes.reports.is_empty());
    assert_eq!(p.changes.files, "改了 1 个文件：README.md", "named: there is no diff to open");
}

/// The page Janus publishes of what a delivery leaves unresolved is no result: the delivery shows it
/// beside the line that says how much there is, and only the delivery that listed something does.
#[test]
fn the_page_of_the_unresolved_is_apart_from_the_reports() {
    let mut log = goal_run();
    log.add(ev("artifact.published").actor("janus").data(json!({
        "artifact": "a0000000000000001", "version": 1, "title": "没解决的问题", "description": "第 1 次交付", "files": 1, "size": 10,
    })));
    let issue = json!({ "id": "I1", "kind": "fault", "what": "空输入崩溃", "basis": "复现", "by": "m1" });
    delivered(&mut log, json!({ "issues": [issue] }));
    let p = page_of(&log, Lang::Zh);
    assert!(p.changes.reports.is_empty());
    let card = p.issues_page.unwrap();
    assert_eq!((card.artifact.as_str(), card.version, card.title.as_str()), ("a0000000000000001", 1, "没解决的问题"));
    let lead = serde_json::to_string(&log.view().sessions["member:lead"]).unwrap();
    assert!(!lead.contains("a0000000000000001"), "no card of its own in the conversation: {lead}");

    ask(&mut log, "改掉它");
    delivered(&mut log, json!({ "headline": "改好了" }));
    assert!(page_of(&log, Lang::Zh).issues_page.is_none(), "nothing left, nothing to open");
}

/// Where a subtask works is the path its attempt started in, the words around it in the reader's
/// language: the setting's line has the path alone, the attempt's header says what it is. A subtask
/// that never started has no path yet.
#[test]
fn a_subtasks_working_directory_is_its_path_in_the_readers_words() {
    let mut log = goal_run();
    log.add(
        ev("attempt.started")
            .to("researcher")
            .subtask("T1")
            .attempt(2)
            .data(json!({ "session": "s2", "workdir": "/w/T1" })),
    );
    for (lang, place) in [(Lang::Zh, "工作目录 /w/T1"), (Lang::En, "Working directory /w/T1")] {
        let p = page_of(&log, lang);
        let t1 = &p.subtasks["T1"];
        assert_eq!(t1.env[3].label, lang.pick("工作目录", "Working Directory"));
        assert_eq!(t1.env[3].value, "/w/T1", "the path alone: the label says what it is");
        let head = t1.trace.iter().rev().find_map(|r| r.attempt.as_ref()).expect("the attempt's header");
        assert_eq!(head.place, place);
        assert_eq!(p.subtasks["T2"].env[3].value, "—", "not started: no path yet");
    }
}

/// The page of a run of `kind` as the service shows it: `live` while it holds the run, with the
/// Loop's name as it is now when there is one.
fn page_as(log: &Log, lang: Lang, live: bool, loop_title: Option<&str>) -> crate::page::Page {
    let f = fold(&log.events);
    let mut words = Words::of(lang, &json!({}), jiff::tz::TimeZone::system());
    words.title = "列表里的标题".into();
    words.loop_title = loop_title.map(str::to_string);
    let mut view = f.view(live, false, &words, Layout::default());
    view.title = words.title.clone();
    f.page(&view, &words, None)
}

fn created(kind: &str) -> Log {
    let mut log = Log::default();
    log.add(
        ev("run.created").actor("user").data(json!({ "kind": kind, "goal": "g", "workdir": "/tmp/x", "git": false })),
    );
    log
}

/// The page's title: a goal and a chat as the lists call them; a consolidation by what it does; a
/// Loop's session by the Loop's name as it is now, or as the lists call it once the Loop is gone.
#[test]
fn the_page_title_follows_the_kind_of_run() {
    for kind in ["goal", "chat"] {
        assert_eq!(page_as(&created(kind), Lang::Zh, true, None).title, "列表里的标题", "{kind}");
    }
    let consolidation = created("consolidation");
    assert_eq!(page_as(&consolidation, Lang::Zh, true, None).title, "整理项目记忆");
    assert_eq!(page_as(&consolidation, Lang::En, true, None).title, "Consolidate Project Memory");
    let a_loop = created("loop");
    assert_eq!(page_as(&a_loop, Lang::Zh, true, Some("每日巡检")).title, "每日巡检");
    assert_eq!(page_as(&a_loop, Lang::Zh, true, None).title, "列表里的标题", "its Loop deleted");
}

/// Under the title of a stopped goal the service no longer holds: that nothing can be done in it.
/// Chats, Loops and consolidations show their own state on the page instead.
#[test]
fn only_a_read_only_goal_says_so_under_its_title() {
    let stopped = |kind: &str| {
        let mut log = created(kind);
        log.add(ev("run.cancelled").actor("user"));
        log
    };
    assert_eq!(page_as(&stopped("goal"), Lang::Zh, false, None).subtitle.as_deref(), Some("只读 · 这个任务已停止"));
    assert_eq!(
        page_as(&stopped("goal"), Lang::En, false, None).subtitle.as_deref(),
        Some("Read-only · This run was stopped")
    );
    assert_eq!(page_as(&stopped("goal"), Lang::Zh, true, None).subtitle, None, "held: not read-only");
    assert_eq!(page_as(&created("goal"), Lang::Zh, false, None).subtitle, None, "not stopped");
    for kind in ["chat", "loop", "consolidation"] {
        assert_eq!(page_as(&stopped(kind), Lang::Zh, false, None).subtitle, None, "{kind}");
    }
}

/// A consolidation that ended without finishing says so, and that the memories it changed stay; a
/// failure with the agent's words is shown as its problem under that line. One that finished or
/// is still at work, and other runs, say nothing.
#[test]
fn an_unfinished_consolidation_says_the_notes_it_changed_stay() {
    let ended = |last: E| {
        let mut log = created("consolidation");
        log.add(last);
        log
    };
    let failed = ended(ev("run.failed").data(json!({ "error": "Agent 进程已退出" })));
    assert_eq!(
        page_as(&failed, Lang::Zh, false, None).unfinished.as_deref(),
        Some("这次整理没有完成，已经改的记忆保留，可以在项目页重新整理")
    );
    assert_eq!(
        page_as(&failed, Lang::En, false, None).unfinished.as_deref(),
        Some(
            "This consolidation did not finish. The memories already changed stay; you can consolidate again from the project page"
        )
    );
    let broke_off = "这次整理没有完成：会话中断了。已经改的记忆保留，可以在项目页重新整理。";
    for last in [ev("run.failed"), ev("run.interrupted")] {
        assert_eq!(page_as(&ended(last), Lang::Zh, false, None).unfinished.as_deref(), Some(broke_off));
    }
    assert_eq!(
        page_as(&ended(ev("run.interrupted")), Lang::En, false, None).unfinished.as_deref(),
        Some(
            "This consolidation did not finish: the session broke off. The memories already changed stay; you can consolidate again from the project page."
        )
    );
    let mut done = ended(ev("memory.consolidated").data(json!({ "saved": 1, "forgotten": 0, "summary": "" })));
    done.add(ev("run.interrupted"));
    assert_eq!(page_as(&done, Lang::Zh, false, None).unfinished, None, "it finished: what it changed is said");
    assert_eq!(page_as(&created("consolidation"), Lang::Zh, true, None).unfinished, None, "at work");
    let mut goal = created("goal");
    goal.add(ev("run.interrupted"));
    assert_eq!(page_as(&goal, Lang::Zh, false, None).unfinished, None, "not a consolidation");
}

/// The delivery card's headings: once there was an earlier delivery, what it made is this round's.
#[test]
fn the_delivery_headings_name_the_round_after_the_first() {
    let mut log = goal_run();
    delivered(&mut log, json!({ "headline": "做完了" }));
    let first = page_of(&log, Lang::Zh).headings;
    assert_eq!(
        (first.result.as_str(), first.unresolved.as_str(), first.decisions.as_str()),
        ("成果", "没解决的问题", "要你决定的事")
    );
    ask(&mut log, "再改一下");
    delivered(&mut log, json!({ "headline": "又做完了" }));
    assert_eq!(page_of(&log, Lang::Zh).headings.result, "这一轮的成果");
    assert_eq!(page_of(&log, Lang::En).headings.result, "What This Round Made");
}

/// The copied delivery says what its card does: the conclusion, what it made, what is not resolved
/// with who found it and why it stays, what to decide, and the lead's report.
#[test]
fn the_copied_summary_says_what_the_card_does() {
    let mut log = goal_run();
    delivered(
        &mut log,
        json!({
            "headline": "加法做好了", "summary": "完整报告", "decisions": ["要不要支持小数？"],
            "changed": ["calc.py", "test.py"],
            "issues": [{ "id": "I1", "kind": "fault", "what": "空输入崩溃", "basis": "复现", "by": "qa", "declined": "以后再做" }],
            "notDone": [{ "subtask": "T2", "title": "文档", "status": "failed" }],
        }),
    );
    let copy = page_of(&log, Lang::Zh).summary.unwrap();
    let rest = copy.split_once('\n').unwrap().1;
    assert_eq!(
        rest,
        "加法做好了\n\n成果：\n- 改了 2 个文件：calc.py、test.py\n\n\
         没解决的问题：\n- I1 空输入崩溃（依据：复现 · qa 发现 · 负责人不改：以后再做）\n- T2「文档」：没有做成\n\n\
         要你决定的事：\n- 要不要支持小数？\n\n完整报告"
    );
}
