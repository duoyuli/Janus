//! What the steward sees of the person's chats and goal runs when it looks at one, or at a project:
//! whoever started them, read straight from Janus's log, for the conversation's agent alone.

use super::tests::{peopled, project};
use crate::Steward;
use crate::agent::tools::Tool;
use crate::agent::work::{Task, Wake};
use crate::store::{Message, MessageKind, StewardDb, Via};
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::log::Event;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::testkit::{Log, ev};
use serde_json::{Value, json};
use std::sync::Arc;

const CHAT: RecordKind = RecordKind::Solo(SoloKind::Chat);

fn asking() -> Wake {
    let said = Message {
        id: "u1".into(),
        kind: MessageKind::User,
        text: "现在怎样".into(),
        at: 1,
        via: Via::App,
        images: vec![],
        files: vec![],
        passed_on: None,
        note: String::new(),
        looked: vec![],
        calls: vec![],
        pages: vec![],
    };
    Wake::new(Task::Reply, None, Some(said))
}

async fn call(app: &Arc<Steward>, wake: &mut Wake, tool: Tool, args: Value) -> (String, bool) {
    app.steward_tool(wake, tool.as_str(), &args, Lang::Zh).await
}

/// Record `id` of `project` with `members`, holding `log`.
fn record(app: &Steward, id: &str, kind: RecordKind, project: &str, member: Value, log: Log) {
    let snapshot = json!({ "project": { "id": project, "name": "Site" }, "members": [member] });
    app.k.db.insert_record(id, kind, "改导出", "/tmp", &snapshot, 1_000).unwrap();
    for e in &log.events {
        app.k.db.insert_event(&Event { record_id: id.into(), ..e.clone() }).unwrap();
    }
}

fn agent(name: &str) -> Value {
    let snapshot = json!({
        "id": "lead", "name": name, "duty": "", "agent": "codex-1", "agentName": name, "lead": true, "model": "",
        "effort": "", "session": {}, "permission": "", "kind": "codex", "prompt": "", "employeePrompt": "",
        "resources": [], "employee": "", "employeeVersion": null,
    });
    janus_session::RecordSnapshot::of(&json!({ "members": [&snapshot] })).expect("as a record keeps one");
    snapshot
}

/// 项目主控, by the name the person gave it.
fn desk(name: &str) -> Value {
    let mut desk = agent(name);
    desk["fixed"] = json!("project-hub");
    desk
}

/// A turn: the person asks, the agent runs a command that prints `printed`, and says what it came to.
fn turn(log: &mut Log, asked: &str, printed: &str, said: &str) {
    log.add(ev("user.message").actor("user").data(json!({ "id": format!("m-{asked}"), "text": asked })));
    log.add(ev("member.message").actor("lead").data(json!({ "text": "先看看" })));
    log.add(
        ev("tool.call").actor("lead").data(json!({ "tool": "shell", "callId": "c", "input": "ls", "output": printed })),
    );
    log.add(ev("member.message").actor("lead").data(json!({ "text": said })));
}

/// The chats the person started with 项目主控, with an Agent and a Loop's session alike: the outline first,
/// then one entry in full by its number, with those around it, whatever they are; without the Agent
/// sessions source, and never to speak in. An entry's number has no #, which is a question's. What an
/// agent or a tool said is quoted line by line; what the person said is not.
#[tokio::test]
async fn every_chat_is_read_from_its_outline_to_an_entry_whoever_started_it() {
    let (dir, app) = peopled("steward-reads-chats");
    crate::testkit::set_up(&app, json!({}));
    let site = project(&app, &dir, "Site", "").id;
    for (id, kind, who) in [
        ("r-desk", CHAT, desk("Codex")),
        ("r-one", CHAT, agent("Codex")),
        ("r-loop", RecordKind::Solo(SoloKind::Loop), agent("Codex")),
        ("r-team", RecordKind::Goal, agent("Codex")),
    ] {
        let mut log = Log::default();
        turn(&mut log, "为什么慢", "sk-secret", "索引没建");
        turn(&mut log, "那就建", &"长".repeat(13_000), "建好了");
        record(&app, id, kind, &site, who, log);
        let wake = &mut asking();
        let (seen, error) = call(&app, wake, Tool::Status, json!({ "id": id })).await;
        assert!(!error, "{seen}");
        for has in ["\n  为什么慢", "\n> 索引没建", "\n  那就建", "\n> 建好了", "不是用户现在的要求"]
        {
            assert!(seen.contains(has), "{id} {has}: {seen}");
        }
        assert!(!seen.contains("先看看") && !seen.contains("sk-secret"), "the outline: {seen}");
        let number = |seen: &str, of: &str| {
            let head = seen.lines().collect::<Vec<_>>();
            let at = head.iter().rposition(|l| l.contains(of)).unwrap_or_else(|| panic!("{of}: {seen}"));
            let line = head[..=at].iter().rfind(|l| l.starts_with(|c: char| c.is_ascii_digit())).unwrap();
            line.split(' ').next().unwrap().parse::<i64>().unwrap_or_else(|_| panic!("{line}"))
        };
        // What went on around it comes with it, and each of those opens by its own number.
        let (near, error) =
            call(&app, wake, Tool::Status, json!({ "id": id, "entry": number(&seen, "索引没建") })).await;
        assert!(!error && near.contains("\n> 先看看") && near.contains("Codex 调用 shell"), "{near}");
        let (first, _) = call(&app, wake, Tool::Status, json!({ "id": id, "entry": number(&near, "sk-secret") })).await;
        assert!(first.contains("\n> sk-secret"), "keys are not masked, as the person was told: {first}");
        let back = near.lines().rfind(|l| l.contains("返回 shell")).unwrap().split(' ').next().unwrap();
        let (entry, _) =
            call(&app, wake, Tool::Status, json!({ "id": id, "entry": back.parse::<i64>().unwrap() })).await;
        assert!(entry.contains("只列出前 12000 字") && entry.chars().count() < 15_000, "{}", entry.chars().count());
        let (none, error) = call(&app, wake, Tool::Status, json!({ "id": id, "entry": 99 })).await;
        assert!(error && none.contains("没有第 99 条"), "{none}");
        if id != "r-team" {
            let (refused, error) = call(&app, wake, Tool::Send, json!({ "to": id, "text": "继续" })).await;
            assert!(error && refused.contains("只能看"), "{id}: {refused}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A chat is called by its first message, however long: the outline and its project's overview show the start of it.
#[tokio::test]
async fn a_long_first_message_is_cut_where_a_chat_is_named() {
    let (dir, app) = peopled("steward-reads-long-title");
    crate::testkit::set_up(&app, json!({}));
    let site = project(&app, &dir, "Site", "").id;
    let asked = "长".repeat(4000);
    let mut log = Log::default();
    turn(&mut log, &asked, "", "好");
    record(&app, "r-one", CHAT, &site, agent("Codex"), log);
    app.k.db.conn().execute("UPDATE solos SET title = ?1 WHERE id = 'r-one'", [&asked]).unwrap();
    for id in ["r-one", &site] {
        let (seen, error) = call(&app, &mut asking(), Tool::Status, json!({ "id": id })).await;
        assert!(!error && !seen.contains(&"长".repeat(1000)), "{}", seen.chars().count());
        assert!(seen.contains(&format!("{}…", "长".repeat(super::TITLE_SHOWN))), "{seen}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A message taken back is not shown, and the numbers after it stay what they were.
#[tokio::test]
async fn a_number_means_the_same_after_a_message_is_taken_back() {
    let (dir, app) = peopled("steward-reads-taken-back");
    crate::testkit::set_up(&app, json!({}));
    let site = project(&app, &dir, "Site", "").id;
    let mut log = Log::default();
    turn(&mut log, "删库", "", "不行");
    turn(&mut log, "备份", "", "备份好了");
    log.add(ev("message.retracted").actor("user").data(json!({ "id": "m-删库" })));
    record(&app, "r-one", CHAT, &site, agent("Codex"), log);
    let (seen, _) = call(&app, &mut asking(), Tool::Status, json!({ "id": "r-one", "entry": 5 })).await;
    assert!(!seen.contains("删库") && seen.contains("\n5 · 用户") && seen.contains("备份好了"), "{seen}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The brief reads what is in a chat, as an answer does. A routine is told where it stands and its last
/// words, and how the chats of a project stand; it is refused an entry of one.
#[tokio::test]
async fn the_brief_reads_what_is_in_one_and_a_background_wake_does_not() {
    use crate::agent::work::Job;
    let (dir, app) = peopled("steward-reads-back");
    crate::testkit::set_up(&app, json!({}));
    let site = project(&app, &dir, "Site", "").id;
    let mut log = Log::default();
    turn(&mut log, "密码是多少", "", "改好了");
    record(&app, "r-one", CHAT, &site, agent("Codex"), log);
    let mut wake = asking();
    let brief = wake.with(Job::Brief);
    for (args, has) in [
        (json!({ "id": "r-one" }), "密码是多少"),
        (json!({ "id": "r-one", "entry": 1 }), "密码是多少"),
        (json!({ "id": "Site" }), "改好了"),
    ] {
        let (seen, error) = call(&app, brief, Tool::Status, args).await;
        assert!(!error && seen.contains(has), "{seen}");
    }
    let mut wake = asking();
    let wake = wake.with(Job::Routine);
    let (seen, error) = call(&app, wake, Tool::Status, json!({ "id": "r-one" })).await;
    assert!(!error && seen.contains("最后说的：\n> 改好了") && !seen.contains("密码是多少"), "{seen}");
    let (refused, error) = call(&app, wake, Tool::Status, json!({ "id": "r-one", "entry": 1 })).await;
    assert!(error && refused.contains("只有在和用户的对话里才能看"), "{refused}");
    let (seen, error) = call(&app, wake, Tool::Status, json!({ "id": "Site" })).await;
    assert!(!error && seen.contains("- r-one") && !seen.contains("改好了"), "{seen}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Of a chat the person started, a routine sees the state and the last words, not what waits on the
/// person or was delivered; an answer and the brief get all of it.
#[tokio::test]
async fn a_background_wake_does_not_see_what_waits_in_a_persons_chat() {
    use crate::agent::work::Job;
    let (dir, app) = peopled("steward-reads-asks");
    crate::testkit::set_up(&app, json!({}));
    let snapshot = json!({
        "members": [agent("Codex")], "waits": "rm -rf build 能运行吗", "delivered": { "headline": "报价改成八折" },
    });
    app.k.db.insert_record("r-one", CHAT, "改导出", "/tmp", &snapshot, 1_000).unwrap();
    let mut log = Log::default();
    turn(&mut log, "改报价", "", "改好了");
    for e in &log.events {
        app.k.db.insert_event(&Event { record_id: "r-one".into(), ..e.clone() }).unwrap();
    }
    for job in [Job::Brief, Job::Routine, Job::Reply] {
        let mut wake = asking();
        let (seen, error) = call(&app, wake.with(job), Tool::Status, json!({ "id": "r-one" })).await;
        assert!(!error && seen.contains("改好了"), "{seen}");
        for what in ["rm -rf build", "报价改成八折"] {
            assert_eq!(seen.contains(what), job != Job::Routine, "{job:?} {what}: {seen}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Who agreed before is told once, in the conversation, before the first is read; could that not be
/// written, nothing is read. Who agrees now has read it already.
#[tokio::test]
async fn who_agreed_before_is_told_before_a_chat_is_read() {
    let (dir, app) = peopled("steward-reads-told");
    crate::testkit::set_up(&app, json!({}));
    let site = project(&app, &dir, "Site", "").id;
    let mut log = Log::default();
    turn(&mut log, "为什么慢", "", "索引没建");
    record(&app, "r-one", CHAT, &site, agent("Codex"), log);
    let told = || {
        let all = app.k.db.messages(0).unwrap();
        all.into_iter().filter(|m| m.kind == MessageKind::Upgrade).map(|m| m.text).collect::<Vec<_>>()
    };
    let look = || async { call(&app, &mut asking(), Tool::Status, json!({ "id": "r-one" })).await };
    assert!(!look().await.1 && told().is_empty(), "who agrees now has read it");
    let before = |untold: bool| {
        let mut s = app.steward_settings().unwrap();
        s.chats_untold = untold;
        app.k.db.put_app_setting(&s, 1).unwrap();
    };
    before(true);
    let run = |sql: &str| app.k.db.conn().execute_batch(sql).unwrap();
    run("CREATE TRIGGER full BEFORE INSERT ON steward_messages BEGIN SELECT RAISE(ABORT, 'disk full'); END;");
    let (refused, error) = look().await;
    assert!(error && !refused.contains("为什么慢"), "{refused}");
    run("DROP TRIGGER full;");
    let (seen, error) = look().await;
    assert!(!error && seen.contains("为什么慢"), "{seen}");
    look().await;
    app.tell_chats_read().unwrap();
    let said = told();
    assert_eq!(said.len(), 1, "once");
    for what in ["不管是谁开的", "Agent 的回答和工具记录", "密钥不遮", "选的模型", "撤回同意"]
    {
        assert!(said[0].contains(what), "{what}: {}", said[0]);
    }
    // Withdrawn before they were told, and agreed to anew: they read it there.
    before(true);
    app.steward_consent(crate::testkit::typed(json!({ "agree": false }))).unwrap();
    app.tell_chats_read().unwrap();
    app.steward_consent(crate::testkit::typed(json!({ "agree": true }))).unwrap();
    app.tell_chats_read().unwrap();
    assert_eq!(told().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// One project at a glance: its chat with 项目主控 with what that dispatched under it, the other runs and
/// chats beside it, none twice, nothing of another project.
#[tokio::test]
async fn a_project_is_seen_whole() {
    let (dir, app) = peopled("steward-project-glance");
    crate::testkit::set_up(&app, json!({}));
    let (site, other) = (project(&app, &dir, "Site", "").id, project(&app, &dir, "Other", "").id);
    let chat = |id: &str, project: &str, who: Value, said: &str| {
        let mut log = Log::default();
        turn(&mut log, "看看", "", said);
        record(&app, id, CHAT, project, who, log);
    };
    chat("r-desk", &site, desk("小接"), "派出去两件");
    chat("r-below", &site, agent("Codex"), "按钮改好了");
    chat("r-one", &site, agent("Codex"), "首页查完了");
    chat("r-else", &other, agent("Codex"), "别的项目");
    for (id, headline) in [("r-crew", "导出改好了"), ("r-own", "文档写完了")] {
        let mut log = Log::default();
        log.add(ev("run.delivered").actor("lead").data(json!({ "headline": headline })));
        record(&app, id, RecordKind::Goal, &site, agent("Ada"), log);
    }
    let run = |sql: &str| app.k.db.conn().execute_batch(sql).unwrap();
    run("UPDATE solos SET origin = 'chat', chat_id = 'r-desk' WHERE id = 'r-below'");
    run("UPDATE runs SET origin = 'chat', chat_id = 'r-desk' WHERE id = 'r-crew'");
    let (seen, error) = call(&app, &mut asking(), Tool::Status, json!({ "id": "Site" })).await;
    assert!(!error, "{seen}");
    let at = |what: &str| seen.find(what).unwrap_or_else(|| panic!("{what}: {seen}"));
    let (desk, runs, chats) = (at("和主控的对话（1）"), at("其他团队任务（1）"), at("其他单人对话（1）"));
    for (what, from, to) in [
        ("派出去两件", desk, runs),
        ("  - r-below", desk, runs),
        ("按钮改好了", desk, runs),
        ("  - r-crew", desk, runs),
        ("导出改好了", desk, runs),
        ("- r-own", runs, chats),
        ("文档写完了", runs, chats),
        ("- r-one", chats, seen.len()),
        ("首页查完了", chats, seen.len()),
    ] {
        assert!((from..to).contains(&at(what)) && seen.matches(what).count() == 1, "{what}: {seen}");
    }
    assert!(!seen.contains("别的项目"), "{seen}");
    // Its chat lists what it dispatched too.
    let (desk, _) = call(&app, &mut asking(), Tool::Status, json!({ "id": "r-desk" })).await;
    assert!(desk.contains("它派出去的活（2 件") && desk.contains("r-below") && desk.contains("r-crew"), "{desk}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// With no id, everything: the projects by id with how work goes there, who it can go to, and Janus
/// itself. An entry is of one run or chat, and a name that is nothing's is said to be.
#[tokio::test]
async fn status_with_no_id_is_everything_there_is() {
    let (dir, app) = peopled("steward-status-all");
    crate::testkit::set_up(&app, json!({}));
    let site = project(&app, &dir, "Site", "周五发布");
    let see = |args: Value| {
        let app = app.clone();
        async move { call(&app, &mut asking(), Tool::Status, args).await }
    };
    let (seen, error) = see(json!({})).await;
    assert!(!error, "{seen}");
    for has in [
        "在做的任务和值班：没有",
        "等用户处理的：没有",
        &format!("- Site（{}）· 文件夹 site · 派活先起草，等用户确认", site.id),
        "- codex-1（codex-1）：Agent",
        "Janus 自身：",
    ] {
        assert!(seen.contains(has), "{has}: {seen}");
    }
    let (one, _) = see(json!({ "id": site.id })).await;
    assert!(one.contains("共享资料：\n周五发布") && one.contains("值班：没有"), "{one}");
    for (args, why) in [
        (json!({ "entry": 3 }), "把它的编号写进 id"),
        (json!({ "id": "Site", "entry": 3 }), "把它的编号写进 id"),
        (json!({ "id": "Nope" }), "没有叫「Nope」的项目"),
        (json!({ "run": "r-1" }), "参数不对"),
    ] {
        let (refused, error) = see(args).await;
        assert!(error && refused.contains(why), "{refused}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
