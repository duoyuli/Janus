//! A team memory: members keep memories through the `janus` tools, every session of the
//! team is handed their index, a memory never crosses to another team, only a
//! consolidation removes memories, and enough delivered runs start one. What a consolidation changed,
//! the versions of a memory and bringing them back are in `memory_history`.

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::memory::{MemoryBasis, MemoryKind};
use janus_model::record::RecordKind;
use janus_model::tools::MemoryAccess;
use janus_solos::memory::MemoryTool;
use janus_solos::memory::store::MemoryDb;
use janus_solos::memory::store::MemoryWrite;

/// A memory the lead of no run in particular wrote.
pub(super) fn write_memory(h: &Harness, team: &str, id: &str, title: &str) {
    let write = MemoryWrite {
        kind: MemoryKind::Fact,
        title,
        hook: "一句话",
        body: "正文",
        refs: &[],
        external: false,
        basis: Default::default(),
        record_id: None,
        who: janus_model::record::Actor::Lead,
        author: "负责人",
    };
    h.app.k.db.insert_memory(id, team, &write, now_ms()).unwrap();
}

pub(super) fn remember(title: &str) -> Value {
    json!({ "kind": "howto", "title": title, "hook": "跑测试之前先装依赖", "body": "先运行 just setup，再运行 just test。" })
}

/// The system layer a session of `subtask` (empty: the lead) of `run` was opened with.
pub(super) fn layer(h: &Harness, run: &str, subtask: Option<&str>) -> String {
    events(&h.app, run)
        .iter()
        .find(|e| {
            e.kind.as_str() == "session.prompt"
                && e.subtask.as_deref() == subtask
                && e.data.as_ref().is_some_and(|d| d["channel"] == "collaboration")
        })
        .and_then(|e| e.data.as_ref().unwrap()["prompt"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn members_keep_memories_for_later_runs_and_never_for_another_team() {
    let h = harness("memory", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go"] }));
    // A memory of another team, which no session of `ws` may read or change.
    write_memory(&h, "other", "m-other", "别的团队的事");
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 starts", |e| subtask_event(e, "attempt.started", "T1")).await;

    // The lead and a collaborator both keep memories; each says who wrote it in which run.
    let (said, err) = tool(&h.app, &run, "lead", "remember", remember("怎么跑测试")).await;
    assert!(!err, "{said}");
    let (said, err) = tool(
        &h.app,
        &run,
        "T1",
        "remember",
        json!({ "kind": "pitfall", "title": "端口被占用", "hook": "7878 常被占用", "body": "测试用随机端口。" }),
    )
    .await;
    assert!(!err, "{said}");
    let memories = h.app.k.db.memories("ws").unwrap();
    assert_eq!(memories.len(), 2);
    let lead_memory = memories.iter().find(|m| m.title == "怎么跑测试").unwrap();
    assert_eq!((lead_memory.who.as_str(), lead_memory.record_id.as_deref()), ("lead", Some(run.as_str())));
    let member_memory = memories.iter().find(|m| m.title == "端口被占用").unwrap();
    assert_eq!((member_memory.who.as_str(), member_memory.kind), ("m1", MemoryKind::Pitfall));
    assert_eq!(member_memory.author, h.app.runs.run(&run).unwrap().hub.member("m1").unwrap().name);
    assert_eq!(events(&h.app, &run).iter().filter(|e| e.kind.as_str() == "memory.remembered").count(), 2);

    // Updating by id changes that memory instead of adding one.
    let (said, err) =
        tool(&h.app, &run, "T1", "remember", json!({ "id": member_memory.id, "kind": "pitfall", "title": "端口被占用", "hook": "别用 7878", "body": "测试一律用空闲端口。" })).await;
    assert!(!err, "{said}");
    assert_eq!(h.app.k.db.memories("ws").unwrap().len(), 2);
    assert_eq!(h.app.k.db.memory(&member_memory.id).unwrap().unwrap().hook, "别用 7878");

    // The person's requests are a kind of their own.
    let (said, err) = tool(
        &h.app,
        &run,
        "lead",
        "remember",
        json!({ "kind": "preference", "basis": "said", "title": "先给用户看计划", "hook": "用户 11-30 说：动手前先给我看计划", "body": "用户在这次任务开始时说「先给我看计划」，适用于改代码之前。" }),
    )
    .await;
    assert!(!err, "{said}");
    let pref = h.app.k.db.memories("ws").unwrap().into_iter().find(|m| m.kind == MemoryKind::Preference).unwrap();

    // Each memory says what it rests on: what the person said, what was checked, or (unsaid)
    // inferred; an update that does not say keeps it, and there is no fourth kind.
    assert_eq!(pref.basis, MemoryBasis::Said);
    assert_eq!(h.app.k.db.memory(&lead_memory.id).unwrap().unwrap().basis, MemoryBasis::Inferred);
    let (said, err) = tool(&h.app, &run, "lead", "remember", json!({ "id": pref.id, "kind": "preference", "title": "先给用户看计划", "hook": "动手前先给用户看计划", "body": "改代码之前先给用户看计划。" })).await;
    assert!(!err, "{said}");
    assert_eq!(h.app.k.db.memory(&pref.id).unwrap().unwrap().basis, MemoryBasis::Said);
    let (said, err) = tool(
        &h.app,
        &run,
        "lead",
        "remember",
        json!({ "kind": "fact", "basis": "heard", "title": "x", "hook": "x", "body": "x" }),
    )
    .await;
    assert!(err && said.contains("basis"), "{said}");
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "id": pref.id })).await;
    assert!(text.contains("（用户说的；"), "{text}");
    // Once the person has written a memory, the lead and the collaborators cannot write over it:
    // they tell the person, or keep a memory of their own.
    h.app.solos.memories.edit_memory(&pref.id, &json!({ "body": "动手改代码之前先给我看计划。" })).unwrap();
    for who in ["lead", "T1"] {
        let (said, err) = tool(&h.app, &run, who, "remember", json!({ "id": pref.id, "kind": "preference", "title": "先给用户看计划", "hook": "不用先看计划", "body": "直接动手。" })).await;
        assert!(err && said.contains("用户写的，不能改写") && said.contains("告诉用户"), "{who}: {said}");
    }
    assert_eq!(h.app.k.db.memory(&pref.id).unwrap().unwrap().body, "动手改代码之前先给我看计划。");

    // A memory rests on files of the working directory; reading it says whether they changed since.
    let cwd = h.app.runs.run(&run).unwrap().hub.workdir.clone();
    std::fs::write(cwd.join("ports.md"), "测试用空闲端口\n").unwrap();
    std::fs::write(cwd.join("hosts.md"), "127.0.0.1\n").unwrap();
    let (said, err) = tool(
        &h.app,
        &run,
        "T1",
        "remember",
        json!({ "id": member_memory.id, "kind": "pitfall", "title": "端口被占用", "hook": "别用 7878", "body": "测试一律用空闲端口。", "refs": ["ports.md", "./hosts.md"] }),
    )
    .await;
    assert!(!err, "{said}");
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "id": member_memory.id })).await;
    assert!(text.contains("依据：ports.md（没变）、hosts.md（没变）"), "{text}");
    std::fs::write(cwd.join("ports.md"), "测试用 7979\n").unwrap();
    std::fs::remove_file(cwd.join("hosts.md")).unwrap();
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "id": member_memory.id })).await;
    assert!(text.contains("依据：ports.md（和写下时不一样了）、hosts.md（不在了）"), "{text}");
    for bad in [json!(["../outside.md"]), json!(["missing.md"]), json!("ports.md")] {
        let (text, err) = tool(
            &h.app,
            &run,
            "lead",
            "remember",
            json!({ "kind": "fact", "title": "t", "hook": "h", "body": "b", "refs": bad }),
        )
        .await;
        assert!(err && text.contains("refs"), "{text}");
    }
    // Updated without refs, a memory keeps the files it rested on and their hashes from then.
    let (said, err) = tool(&h.app, &run, "T1", "remember", json!({ "id": member_memory.id, "kind": "pitfall", "title": "端口被占用", "hook": "别用 7878", "body": "测试一律用空闲端口。" })).await;
    assert!(!err, "{said}");
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "id": member_memory.id })).await;
    assert!(text.contains("ports.md（和写下时不一样了）"), "{text}");
    std::fs::remove_file(cwd.join("ports.md")).unwrap();

    // A session that read the web marks what it writes after; the others do not.
    h.app.sessions.emit(
        &h.app.runs.run(&run).unwrap(),
        ev(EventKind::ToolCall, Actor::Member("m1".into()), "Fetch https://example.com")
            .subtask("T1")
            .data(json!({ "tool": "fetch", "status": "completed" })),
    );
    let (said, err) = tool(&h.app, &run, "T1", "remember", json!({ "kind": "fact", "title": "示例网站的接口", "hook": "example.com 的接口限流", "body": "每分钟 60 次。" })).await;
    assert!(!err, "{said}");
    let outside = h.app.k.db.memories("ws").unwrap().into_iter().find(|m| m.title == "示例网站的接口").unwrap();
    assert!(outside.external && !h.app.k.db.memory(&lead_memory.id).unwrap().unwrap().external);
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "id": outside.id })).await;
    assert!(text.contains("读过外部内容") && text.contains("核实后再用"), "{text}");

    // A new memory close to one already there is pointed at it, and kept all the same.
    let (said, err) = tool(&h.app, &run, "lead", "remember", json!({ "kind": "pitfall", "title": "测试端口被占用", "hook": "7878 端口被占用时测试失败", "body": "换空闲端口。" })).await;
    assert!(!err && said.contains("主题和它相近") && said.contains(&member_memory.id), "{said}");
    let near = h.app.k.db.memories("ws").unwrap().into_iter().find(|m| m.title == "测试端口被占用").unwrap();
    let (said, _) = tool(
        &h.app,
        &run,
        "lead",
        "remember",
        json!({ "kind": "decision", "title": "数据库选型", "hook": "用 SQLite", "body": "本地优先。" }),
    )
    .await;
    assert!(!said.contains("相近"), "{said}");
    let db_memory = h.app.k.db.memories("ws").unwrap().into_iter().find(|m| m.title == "数据库选型").unwrap();
    for id in [&pref.id, &outside.id, &near.id, &db_memory.id] {
        h.app.solos.memories.delete_memory(id).unwrap();
    }

    // Reading: by id, by what one wants to know (ranked, any word counts, Chinese without spaces
    // too), and the list of memories.
    let (text, err) = tool(&h.app, &run, "T1", "recall", json!({ "id": lead_memory.id })).await;
    assert!(!err && text.contains("just setup"), "{text}");
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "query": "空闲 端口" })).await;
    assert!(text.contains("端口被占用") && !text.contains("怎么跑测试"), "{text}");
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "query": "测试的端口被占用" })).await;
    assert!(
        text.find("端口被占用").unwrap() < text.find("怎么跑测试").unwrap_or(usize::MAX),
        "the better match first: {text}"
    );
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "query": "部署 回滚" })).await;
    assert!(text.contains("没有和「部署 回滚」相关的记忆"), "{text}");
    let (text, _) = tool(&h.app, &run, "T1", "recall", json!({})).await;
    assert!(text.starts_with("共 2 条记忆") && text.contains(&lead_memory.id) && text.contains("端口被占用"), "{text}");
    // What a session was handed in full is on record, the listing aside; the app says how often.
    let recalled: Vec<Event> =
        events(&h.app, &run).into_iter().filter(|e| e.kind.as_str() == "memory.recalled").collect();
    assert!(recalled.iter().all(|e| !e.data.as_ref().unwrap()["ids"].as_array().unwrap().is_empty()));
    assert!(
        recalled
            .iter()
            .any(|e| e.subtask.as_deref() == Some("T1") && e.data.as_ref().unwrap()["ids"] == json!([lead_memory.id]))
    );
    let usage = |id: &str| {
        let view = h.app.solos.memories("ws", Lang::Zh).unwrap();
        view["memories"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap()["usage"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let times = recalled
        .iter()
        .filter(|e| e.data.as_ref().unwrap()["ids"].as_array().unwrap().contains(&json!(member_memory.id)))
        .count();
    assert!(usage(&member_memory.id).starts_with(&format!("被检索 {times} 次，最近 ")), "{}", usage(&member_memory.id));

    // What a memory must not be: empty, of no known kind, or carrying a credential.
    let (text, err) =
        tool(&h.app, &run, "lead", "remember", json!({ "kind": "fact", "title": "", "hook": "h", "body": "b" })).await;
    assert!(err && text.contains("title"), "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "remember", json!({ "kind": "rumor", "title": "t", "hook": "h", "body": "b" }))
            .await;
    assert!(err && text.contains("kind"), "{text}");
    let (text, err) = tool(
        &h.app,
        &run,
        "lead",
        "remember",
        json!({ "kind": "fact", "title": "令牌", "hook": "h", "body": "GITHUB_TOKEN=ghp_abcdefghijklmnopqrstuvwxyz0123456789" }),
    )
    .await;
    assert!(err && text.contains("凭据"), "{text}");
    assert_eq!(h.app.k.db.memories("ws").unwrap().len(), 2);

    // Another team's memory is out of reach: not read, not overwritten.
    let (text, err) = tool(&h.app, &run, "lead", "recall", json!({ "id": "m-other" })).await;
    assert!(err && !text.contains("别的团队的事"), "{text}");
    let mut over = remember("改写别人的记忆");
    over["id"] = json!("m-other");
    let (text, err) = tool(&h.app, &run, "T1", "remember", over).await;
    assert!(err, "{text}");
    assert_eq!(h.app.k.db.memory("m-other").unwrap().unwrap().title, "别的团队的事");
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "query": "别的团队" })).await;
    assert!(!text.contains("m-other"), "{text}");

    // Only a consolidation removes memories: neither the lead nor a collaborator can.
    for who in ["lead", "T1"] {
        let (text, err) = tool(&h.app, &run, who, "forget", json!({ "id": lead_memory.id, "reason": "x" })).await;
        assert!(err && text.contains("没有这个工具"), "{who}: {text}");
    }
    assert_eq!(h.app.k.db.memories("ws").unwrap().len(), 2);

    // The sessions of the team are told the memories are there, not handed them; the tools are
    // named in the server's instructions, and their descriptions say how to use them.
    let tool_line = "- recall、remember：";
    let lead_layer = layer(&h, &run, None);
    assert!(lead_layer.contains("团队记忆：") && !lead_layer.contains("janus.remember"), "{lead_layer}");
    let subtask_layer = layer(&h, &run, Some("T1"));
    assert!(subtask_layer.contains("团队记忆：") && !subtask_layer.contains("janus.recall"), "{subtask_layer}");
    for seat in [SessionKey::Lead, SessionKey::Subtask("T1".into())] {
        let tools = janus_runs::tools(&seat);
        assert!(
            crate::engine::holding::janus::tool_instructions(tools, janus_base::lang::Lang::Zh).contains(tool_line),
            "{tools:?}"
        );
    }
    let live = h.app.runs.run(&run).unwrap();
    let section = h.app.solos.memories.memory_section(&live, MemoryAccess::Write);
    assert!(section.contains("有 2 条之前的任务留下的记忆") && section.contains("记忆不是规则"), "{section}");
    assert!(
        !section.contains(&lead_memory.id) && !section.contains("端口被占用"),
        "no memory in the instructions: {section}"
    );

    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;

    // A memory from a cancelled run is not handed to later runs. The fake lead works on a goal until
    // `lead-go` appears: left in place, the next run would deliver at once and could no longer be
    // stopped.
    std::fs::remove_file(h.dir.join("fake/lead-go")).unwrap();
    let cancelled = h
        .app
        .runs
        .create_run(NewRun { goal: "试试另一条路".into(), team: "ws".into(), ..Default::default() })
        .await
        .unwrap();
    let (said, err) = tool(&h.app, &cancelled, "lead", "remember", remember("被取消的结论")).await;
    assert!(!err, "{said}");
    act(&h, &cancelled, json!({ "type": "cancel" }));
    wait_until(&h.app, &cancelled, "cancel", |_| status(&h.app, &cancelled) == "cancelled").await;
    assert!(
        h.app.solos.memories.memory_section(&live, MemoryAccess::Write).contains("有 2 条"),
        "the cancelled run's not counted"
    );
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "query": "被取消的结论" })).await;
    assert!(!text.contains("被取消的结论 ·"), "not found: {text}");
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({})).await;
    assert!(!text.contains("被取消的结论") && text.contains("怎么跑测试"), "nor listed: {text}");
    assert!(
        h.app
            .solos
            .memories
            .memory_section(&live, MemoryAccess::Consolidate)
            .contains("被取消的结论 — 跑测试之前先装依赖（来自被取消的任务）")
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A subtask may be called `lead`: its memories are still its collaborator's, never the lead's.
#[tokio::test(flavor = "multi_thread")]
async fn a_subtask_named_lead_keeps_memories_as_its_collaborator() {
    let h = harness("memory-named-lead", &[("lead", false), ("m1", true)], json!({ "lead": ["hold:go"] }));
    let run = start(&h, json!([subtask("lead", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "the subtask starts", |e| subtask_event(e, "attempt.started", "lead")).await;
    let seat = SessionKey::Subtask("lead".into());
    let (said, err) = tool_as(&h.app, &run, &seat, "remember", remember("子任务记下的")).await;
    assert!(!err, "{said}");
    let memories = h.app.k.db.memories("ws").unwrap();
    assert_eq!(memories.iter().map(|m| m.who.as_str()).collect::<Vec<_>>(), ["m1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_consolidation_merges_and_prunes_memories_in_one_turn() {
    let h = harness("memory-consolidation", &[("lead", false), ("m1", true)], json!({}));
    let err = h.app.solos.consolidate("ws").await.unwrap_err();
    assert!(format!("{err:?}").contains("还没有团队记忆"), "nothing to consolidate yet");
    write_memory(&h, "ws", "m-a", "测试命令");
    write_memory(&h, "ws", "m-b", "测试命令（重复）");
    write_memory(&h, "ws", "m-c", "上周换了数据库");
    // The person's own memory, and one they deleted: neither is the consolidation's to touch.
    write_memory(&h, "ws", "m-u", "发布要先打标签");
    h.app.solos.memories.edit_memory("m-u", &json!({ "body": "发布前先打日期标签" })).unwrap();
    write_memory(&h, "ws", "m-d", "旧的部署方式");
    h.app.solos.memories.delete_memory("m-d").unwrap();
    // The lead's agent settings go along; its employee's instructions do not.
    let mut agent = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    agent["prompt"] = json!("回答用中文");
    h.app.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    let lead = janus_library::testkit::test_employee(
        "lead",
        json!({ "agent": "fake", "lead": true, "prompt": "先列计划等确认" }),
    );
    h.app.k.db.put_config(ConfigKind::Employee, "lead", &lead, now_ms()).unwrap();

    let consolidation = h.app.solos.consolidate("ws").await.unwrap();
    assert!(h.app.k.db.user_deleted_memories("ws").unwrap().is_empty(), "told once, then let go");
    let row = serde_json::to_value(h.app.k.db.record(&consolidation).unwrap().unwrap()).unwrap();
    assert_eq!((row["kind"].as_str(), row["snapshot"]["team"]["id"].as_str()), (Some("consolidation"), Some("ws")));
    let again = h.app.solos.consolidate("ws").await.unwrap_err();
    assert!(matches!(again, Refused::Conflict(_)), "one consolidation at a time");
    assert_eq!(h.app.solos.memories("ws", Lang::Zh).unwrap()["consolidation"]["running"], consolidation.as_str());

    // Its session has the memory tools and `forget`, and no board.
    let (text, err) = tool(&h.app, &consolidation, "lead", "orchestrate", json!({ "subtasks": [] })).await;
    assert!(err && text.contains("没有这个工具"), "{text}");
    let (said, err) = tool(&h.app, &consolidation, "lead", "forget", json!({ "id": "m-b" })).await;
    assert!(err && said.contains("reason"), "a removal says why: {said}");
    let (said, err) =
        tool(&h.app, &consolidation, "lead", "forget", json!({ "id": "m-b", "reason": "和 m-a 重复", "into": "m-b" }))
            .await;
    assert!(err && said.contains("into"), "not into itself: {said}");
    let (said, err) =
        tool(&h.app, &consolidation, "lead", "forget", json!({ "id": "m-b", "reason": "和 m-a 重复", "into": "m-a" }))
            .await;
    assert!(!err && said.contains("并进了 m-a"), "{said}");
    let mut merged = remember("测试命令");
    merged["id"] = json!("m-c");
    merged["title"] = json!("2026-11-16 换成了 Postgres");
    let (said, err) = tool(&h.app, &consolidation, "lead", "remember", merged).await;
    assert!(!err, "{said}");
    let mut over = remember("改写用户的记忆");
    over["id"] = json!("m-u");
    for (name, args) in [("remember", over), ("forget", json!({ "id": "m-u", "reason": "过时" }))] {
        let (said, err) = tool(&h.app, &consolidation, "lead", name, args).await;
        assert!(err && said.contains("用户改过"), "{name}: {said}");
    }
    assert_eq!(h.app.k.db.memory("m-u").unwrap().unwrap().body, "发布前先打日期标签");

    // Its layer lists every memory; its prompt says it should consolidate.
    // The session records its layer once it is open, which a slow machine may not have done yet,
    // and the instructions after the layer, each as an event of its own: wait for the last.
    let instructions = |evs: &[Event]| {
        evs.iter().find_map(|e| {
            let d =
                e.data.as_ref().filter(|d| e.kind.as_str() == "session.prompt" && d["channel"] == "instructions")?;
            Some(d["prompt"].as_str().unwrap_or_default().to_string())
        })
    };
    wait_until(&h.app, &consolidation, "the consolidation's instructions", |e| instructions(e).is_some()).await;
    let layer = layer(&h, &consolidation, None);
    assert!(layer.contains("你在整理团队记忆") && layer.contains("m-a") && layer.contains("m-c"), "{layer}");
    assert!(layer.contains("发布要先打标签 — 一句话［用户改过］ · 还没被检索过 · 写于 "), "{layer}");
    let standing = instructions(&events(&h.app, &consolidation)).unwrap();
    assert!(standing.contains("回答用中文") && !standing.contains("先列计划等确认"), "{standing}");
    let sent = events(&h.app, &consolidation).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    let prompt = sent.data.unwrap()["text"].as_str().unwrap().to_string();
    assert!(
        prompt.starts_with("现在整理团队记忆。") && prompt.ends_with("（不要再写回来）：\n- 旧的部署方式"),
        "{prompt}"
    );

    // One turn: on record with what changed, delivered, its session closed.
    release(&h, "consolidation-go", "合并了 1 条，改正了 1 条\n- m-b 并入 m-a");
    wait_until(&h.app, &consolidation, "the consolidation ends", |e| has(e, "memory.consolidated")).await;
    let done = events(&h.app, &consolidation)
        .into_iter()
        .find(|e| e.kind.as_str() == "memory.consolidated")
        .unwrap()
        .data
        .unwrap();
    assert_eq!((done["saved"].as_u64(), done["forgotten"].as_u64()), (Some(1), Some(1)));
    assert_eq!(done["summary"], "合并了 1 条，改正了 1 条");
    wait_until(&h.app, &consolidation, "it is delivered", |_| status(&h.app, &consolidation) == "delivered").await;
    let ids: Vec<String> = h.app.k.db.memories("ws").unwrap().into_iter().map(|m| m.id).collect();
    assert!(ids.contains(&"m-a".to_string()) && !ids.contains(&"m-b".to_string()) && ids.len() == 3);
    let view = h.app.solos.memories("ws", Lang::Zh).unwrap();
    assert!(view["consolidation"]["running"].is_null());
    assert_eq!(view["consolidation"]["last"]["solo"], consolidation.as_str());
    // What the clients show of the memories is written here: where each first came from, the memories
    // merged into it, and the memories taken out that can still come back.
    assert_eq!(view["status"], "3 条记忆");
    let shown = |id: &str| view["memories"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
    let (a, c, u) = (shown("m-a"), shown("m-c"), shown("m-u"));
    assert_eq!((a["kindLabel"].as_str(), a["origin"].as_str()), (Some("事实"), Some("整理时并入了 1 条")));
    assert_eq!(a["sharedContextLine"].as_str().map(|l| l.ends_with("：正文")), Some(true));
    assert!(
        c["source"].as_str().unwrap().ends_with(" · 整理团队记忆")
            && c["origin"].as_str().unwrap().starts_with("最初由 负责人写下（"),
        "{c}"
    );
    assert!(u["source"] == "你" && u["origin"].as_str().unwrap().starts_with("最初由 负责人写下（"), "{u}");
    let out = view["takenOut"].as_array().unwrap();
    assert_eq!(out.len(), 1);
    assert!(
        out[0]["id"] == "m-b"
            && out[0]["takenOut"].as_str().unwrap().ends_with("整理把它并进「测试命令」：和 m-a 重复"),
        "{}",
        out[0]
    );
    assert!(out[0]["keptUntil"].as_str().unwrap().ends_with("前可以恢复"));
    assert_eq!(h.app.solos.memories("ws", Lang::En).unwrap()["status"], "3 memories");
    // It is one turn: once its session has closed and it has left memory, it does not go on as
    // a conversation.
    assert!(
        settle(&h.app, Duration::from_secs(60), || h.app.solos.solo(&consolidation).is_none()).await,
        "it leaves memory"
    );
    assert!(h.app.runs.resume_run(&consolidation).await.is_err());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Five delivered runs since the last consolidation, and that a day ago or more, start one, even
/// when no agent kept a memory: the first memories then come from what the runs settled.
#[tokio::test(flavor = "multi_thread")]
async fn enough_delivered_runs_start_a_consolidation() {
    let h = harness("memory-due", &[("lead", false), ("m1", true)], json!({}));
    let delivered = |i: usize| {
        let id = format!("r-done-{i}");
        let config = json!({ "team": { "id": "ws", "name": "ws" } });
        h.app.k.db.insert_record(&id, RecordKind::Goal, "目标", "/tmp", &config, now_ms() - 1000).unwrap();
        h.app.k.db.set_run_status(&id, RecordStatus::Delivered).unwrap();
        id
    };
    let state = |h: &Harness| h.app.solos.memories("ws", Lang::Zh).unwrap()["consolidation"].clone();
    assert_eq!(state(&h)["canStart"], false, "no memories and no runs: nothing to consolidate");
    for i in 0..4 {
        delivered(i);
    }
    assert_eq!(state(&h)["canStart"], true, "delivered runs are enough to start one by hand");
    h.app.solos.run_delivered("r-done-3", RecordStatus::Delivered);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(state(&h)["running"].is_null(), "four runs are not enough");
    let fifth = delivered(4);
    // What was said along the way: the person's words, rework the lead asked for, a failed check.
    for e in [
        ev(EventKind::UserMessage, Actor::User, "先给我看计划").to(Actor::Lead).data(json!({ "text": "先给我看计划" })),
        ev(EventKind::UserMessage, Actor::Janus, "继续").to(Actor::Lead).data(json!({ "text": "Janus 的提醒" })),
        ev(EventKind::SubtaskReopened, Actor::Lead, "返工")
            .subtask("T1")
            .data(json!({ "description": "改用空闲端口" })),
        ev(EventKind::VerificationFailed, Actor::Janus, "T1 没有通过")
            .subtask("T1")
            .data(json!({ "failures": ["cargo test 失败"] })),
    ] {
        h.app.sessions.record(&fifth, e).unwrap();
    }
    h.app.solos.run_delivered(&fifth, RecordStatus::Delivered);
    for _ in 0..100 {
        if !state(&h)["running"].is_null() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let consolidation = state(&h)["running"].as_str().expect("the fifth starts one").to_string();
    assert_eq!(state(&h)["canStart"], false, "not while one is running");
    let sent = loop {
        if let Some(e) = events(&h.app, &consolidation).into_iter().find(|e| e.kind.as_str() == "user.message") {
            break e;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let prompt = sent.data.unwrap()["text"].as_str().unwrap().to_string();
    assert!(prompt.contains("r-done-4"), "it is told the runs since: {prompt}");
    assert!(
        prompt.contains(
            "过程中：\n  · 用户说：先给我看计划\n  · 负责人要求 子任务 T1 返工：改用空闲端口\n  · 子任务 T1 的核对没通过：cargo test 失败"
        ) && !prompt.contains("Janus 的提醒"),
        "{prompt}"
    );
    release(&h, "consolidation-go", "没有要改的");
    wait_until(&h.app, &consolidation, "it ends", |_| status(&h.app, &consolidation) == "delivered").await;
    // Another delivered run soon after does not start another: the last one is less than a day old.
    let sixth = delivered(5);
    h.app.solos.run_delivered(&sixth, RecordStatus::Delivered);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(state(&h)["running"].is_null());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The person's changes: a memory they rewrite is theirs from then on; one they delete is gone.
#[tokio::test(flavor = "multi_thread")]
async fn the_person_edits_and_deletes_memories() {
    let h = harness("memory-person", &[("lead", false)], json!({}));
    write_memory(&h, "ws", "m-a", "测试命令");
    let edited =
        h.app.solos.memories.edit_memory("m-a", &json!({ "body": "用 just test", "kind": "howto" })).unwrap().unwrap();
    assert_eq!((edited.body.as_str(), edited.kind, edited.who.as_str()), ("用 just test", MemoryKind::HowTo, "user"));
    assert_eq!(edited.basis, MemoryBasis::Said, "the person vouches for what they wrote");
    assert_eq!(edited.title, "测试命令", "what is not sent stays");
    assert!(h.app.solos.memories.edit_memory("m-a", &json!({ "title": "" })).is_err());
    assert!(h.app.solos.memories.edit_memory("m-a", &json!({ "kind": "rumor" })).is_err());
    assert!(h.app.solos.memories.edit_memory("missing", &json!({})).unwrap().is_none());
    assert!(h.app.solos.memories.delete_memory("m-a").unwrap());
    assert!(!h.app.solos.memories.delete_memory("m-a").unwrap());
    assert!(h.app.k.db.memories("ws").unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A run in English is told about its team memory in English, and so are its tools' answers; a
/// consolidation in English is asked in English.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_in_english_hears_about_its_memories_in_english() {
    let h = harness("memory-english", &[("lead", false), ("m1", true)], json!({ "T1": ["hold:go"] }));
    h.app.k.save_language(&json!({ "language": "en" })).unwrap();
    write_memory(&h, "ws", "m-a", "测试命令");
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 starts", |e| subtask_event(e, "attempt.started", "T1")).await;
    let live = h.app.runs.run(&run).unwrap();
    let section = h.app.solos.memories.memory_section(&live, MemoryAccess::Write);
    assert!(
        section.contains("Team memory: this team has 1 memories") && section.contains("Memories are not rules"),
        "{section}"
    );
    let (text, _) = tool(&h.app, &run, "lead", "recall", json!({ "query": "部署" })).await;
    assert!(text.starts_with("No memories match"), "{text}");
    let (text, _) = tool(&h.app, &run, "T1", "recall", json!({})).await;
    assert!(text.starts_with("1 memories, most recently changed first:"), "{text}");
    let (text, err) =
        tool(&h.app, &run, "lead", "remember", json!({ "kind": "rumor", "title": "t", "hook": "h", "body": "b" }))
            .await;
    assert!(err && text == "kind is one of fact, decision, pitfall, howto or preference", "{text}");
    let recall = MemoryTool::Recall.definition(live.hub.lang, false);
    let says = recall["description"].as_str().unwrap();
    assert!(says.contains("before you start") && says.contains("correct it there with its id"), "{recall}");

    std::fs::write(h.dir.join("fake/go"), "").unwrap();
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;
    let consolidation = h.app.solos.consolidate("ws").await.unwrap();
    wait_until(&h.app, &consolidation, "the consolidation's layer", |_| !layer(&h, &consolidation, None).is_empty())
        .await;
    let brief = layer(&h, &consolidation, None);
    assert!(brief.contains("You are consolidating") && brief.contains("Memory index (1):"), "{brief}");
    let sent = events(&h.app, &consolidation).into_iter().find(|e| e.kind.as_str() == "user.message").unwrap();
    assert!(sent.data.unwrap()["text"].as_str().unwrap().starts_with("Consolidate the team memory now."));
    release(&h, "consolidation-go", "Nothing to change");
    wait_until(&h.app, &consolidation, "the consolidation ends", |e| has(e, "memory.consolidated")).await;
    let _ = std::fs::remove_dir_all(&h.dir);
}
