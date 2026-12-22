//! Flow tests of chats with an Agent itself and chats in a project (`NewChat::who`,
//! `NewChat::project`, docs/domains/20261120-chats.md).

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_library::project::{Project, ProjectInput};
use janus_model::chat::NewChat;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::who::{One, Who};
use janus_solos::memory::store::MemoryDb;
use janus_solos::testkit::{chat, remember, with_library_server};

/// A second project, 「笔记」, with a file in it, outside Git. The scripted agent answers
/// as in a chat in a folder under a `chats` one.
fn notes(h: &Harness) -> Project {
    let dir = h.dir.join("chats").join("notes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("todo.md"), "- 买菜\n").unwrap();
    h.app
        .library
        .save_project(&ProjectInput {
            name: Some("笔记".into()),
            path: Some(dir.to_string_lossy().into()),
            who: Some(Who::Agent("fake".into())),
            shared_context: Some("- 一行一件事".into()),
            ..ProjectInput::default()
        })
        .unwrap()
}

/// A chat that changes files answers and waits for the person: nobody is brought in to find fault
/// with it, as a team's result is before it is delivered.
#[tokio::test(flavor = "multi_thread")]
async fn what_a_chat_changes_is_not_critiqued() {
    let h = harness("chat-no-critique", &[("lead", false), ("m1", true)], json!({}));
    let project = notes(&h);
    let req = NewChat {
        who: One::Agent("fake".into()),
        project: project.id.clone(),
        text: "记一笔 [write extra.md]".into(),
        ..NewChat::default()
    };
    let id = h.app.solos.create_chat(req).await.unwrap();
    wait_until(&h.app, &id, "the reply", |e| replied(e, "记一笔")).await;
    assert!(Path::new(&project.path).join("extra.md").exists());
    let evs = events(&h.app, &id);
    assert!(has(&evs, "tool.call") && !has(&evs, "critique.opened"), "{evs:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An Agent itself, started with its first message in a project: it is the one member,
/// named after the Agent, with no instructions of its own but the whole library through the same
/// router as an employee; the session works in the project's folder itself, and the message goes to
/// it as soon as it is open and titles the chat. The lists name the project. Deleting the chat leaves the folder as it is.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_itself_works_in_a_project() {
    let h = harness("chat-project", &[("lead", false), ("m1", true)], json!({}));
    with_library_server(&h.app.library).await;
    let project = notes(&h);
    let req = NewChat {
        who: One::Agent("fake".into()),
        project: project.id.clone(),
        text: "你好".into(),
        ..NewChat::default()
    };
    let id = h.app.solos.create_chat(req).await.unwrap();
    wait_until(&h.app, &id, "the reply to the first message", |e| replied(e, "你好")).await;

    let row = h.app.k.db.record(&id).unwrap().unwrap();
    assert_eq!(row.workdir, project.path, "the chat works in the project's folder");
    assert_eq!(row.goal, "你好", "the first message titles it");
    assert_eq!(row.snapshot["project"]["id"], json!(project.id));
    let member = &row.snapshot["members"][0];
    assert_eq!((member["name"].as_str(), member["employee"].as_str()), (Some("Fake"), Some("")));
    assert_eq!(member["employeePrompt"], "", "no employee's instructions");
    let log = h.calls();
    assert!(log.contains(&format!("chat session {}", project.path)), "the session opens in the project: {log}");
    let mcp = log.lines().find(|l| l.starts_with("mcp ")).unwrap();
    assert!(mcp.contains(janus_library::MCP_ROUTER), "the library reaches it as it reaches an employee: {mcp}");
    assert!(
        !RecordKind::Solo(SoloKind::Chat).dirs(&h.app.k.cfg.layout, &id).work.exists(),
        "no directory of its own is made"
    );
    let created = events(&h.app, &id).into_iter().find(|e| e.kind.as_str() == "run.created").unwrap();
    let data = created.data.unwrap();
    assert_eq!((data["agent"]["id"].as_str(), data["employee"].is_null()), (Some("fake"), true));
    assert_eq!(data["project"], json!({ "id": project.id, "name": "笔记" }));

    let listed = h.app.holding.listed(vec![h.app.k.db.record(&id).unwrap().unwrap()], Lang::Zh).unwrap();
    assert_eq!(
        (listed[0].project.as_deref(), listed[0].project_name.as_deref()),
        (Some(project.id.as_str()), Some("笔记")),
        "the lists name the project"
    );

    // An open chat is deleted as it is, session and all.
    h.app.holding.delete_record(&id).await.unwrap();
    let kept = std::fs::read_to_string(std::path::Path::new(&project.path).join("todo.md")).unwrap();
    assert_eq!(kept, "- 买菜\n", "the folder stays as it was");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat in a project works with what belongs to the project, as a team's run there does: its
/// session gets the shared context and is told of the memory, and what it remembers is the
/// project's. One outside every project has neither.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_in_a_project_reads_and_keeps_what_the_project_knows() {
    let h = harness("chat-knows", &[("lead", false), ("m1", true)], json!({}));
    let project = notes(&h);
    let start = |project: String| NewChat {
        who: One::Employee("m1".into()),
        project,
        text: "你好".into(),
        ..NewChat::default()
    };
    let id = h.app.solos.create_chat(start(project.id.clone())).await.unwrap();
    wait_until(&h.app, &id, "the reply to the first message", |e| replied(e, "你好")).await;
    let layer_of = |id: &str| layer(&h.app, id, None);
    let told = layer_of(&id);
    assert!(told.contains("- 一行一件事") && told.contains("项目记忆："), "{told}");

    let (text, err) = tool(&h.app, &id, "lead", "remember", remember("买菜前先看清单")).await;
    assert!(!err, "{text}");
    let kept = h.app.solos.memories(&project.id, Lang::Zh).unwrap();
    assert_eq!(kept["memories"][0]["title"], "买菜前先看清单");
    let elsewhere = h.app.solos.memories("ws", Lang::Zh).unwrap();
    assert_eq!(elsewhere["memories"], json!([]), "another project's memory is not touched");

    let alone = h.app.solos.create_chat(start(String::new())).await.unwrap();
    wait_until(&h.app, &alone, "the reply outside a project", |e| replied(e, "你好")).await;
    let told = layer_of(&alone);
    assert!(!told.contains("一行一件事") && !told.contains("项目记忆："), "{told}");
    let (text, err) = tool(&h.app, &alone, "lead", "remember", remember("没处可记")).await;
    assert!(err, "a chat outside every project has no memory to keep: {text}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Removing a project takes its memory with it, also from a session still open in it: what that one
/// would keep then belongs to nothing. The chat and the folder with the person's files stay.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_projects_open_chat_keeps_nothing_for_it() {
    let h = harness("chat-removed", &[("lead", false), ("m1", true)], json!({}));
    let project = notes(&h);
    let req = NewChat {
        who: One::Employee("m1".into()),
        project: project.id.clone(),
        text: "你好".into(),
        ..NewChat::default()
    };
    let id = h.app.solos.create_chat(req).await.unwrap();
    wait_until(&h.app, &id, "the reply to the first message", |e| replied(e, "你好")).await;
    let (text, err) = tool(&h.app, &id, "lead", "remember", remember("买菜前先看清单")).await;
    assert!(!err, "{text}");
    h.app.library.delete_project(&project.id).unwrap();
    for (name, args) in [("remember", remember("清单在冰箱上")), ("recall", json!({}))] {
        let (text, err) = tool(&h.app, &id, "lead", name, args).await;
        assert!(err && text.contains("已经移除这个项目"), "{name}: {text}");
    }
    assert!(h.app.k.db.memories(&project.id).unwrap().is_empty());
    assert!(std::path::Path::new(&project.path).join("todo.md").is_file(), "the person's files stay");
    let removed = h.app.holding.sidebar(Lang::Zh).unwrap().removed;
    assert_eq!((removed[0].name.as_str(), removed[0].records[0].row.id.as_str()), ("笔记", id.as_str()));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat outside every project works in a directory of its own, and the lists give it no project.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_outside_a_project_has_its_own_directory() {
    let h = harness("chat-own", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "你好").await;
    let row = h.app.k.db.record(&id).unwrap().unwrap();
    assert_eq!(row.snapshot["project"], Value::Null);
    let own = RecordKind::Solo(SoloKind::Chat).dirs(&h.app.k.cfg.layout, &id).work;
    assert_eq!(PathBuf::from(&row.workdir), own.canonicalize().unwrap());
    let listed = h.app.holding.listed(vec![row], Lang::Zh).unwrap();
    assert_eq!(listed[0].project, None);
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The new-chat page offers the Agent's controls at the values the chat would take (the
/// employee's, then the picks), labelled as a session's; a chat started with picks opens its
/// session with them, and the employee keeps its own choices.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_starts_with_the_controls_picked_for_it() {
    let h = harness("chat-controls", &[("lead", false), ("m1", false)], json!({}));
    let mut agent = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    let models: Vec<Value> = ["m-a", "m-b"].iter().map(|v| json!({ "value": v, "name": v.to_uppercase() })).collect();
    agent["options"]["model"] = json!({ "id": "model", "current": "m-a", "options": models });
    h.app.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    let labels = |req: &NewChat| -> Vec<String> {
        let options = h.app.solos.chat_options(&req.who, &req.controls, &req.swap).unwrap();
        janus_view::session_controls(&options, Lang::Zh).into_iter().map(|c| c.label).collect()
    };
    let employee = NewChat { who: One::Employee("m1".into()), ..NewChat::default() };
    assert_eq!(labels(&employee), ["模型：M-A", "模式：read-only"], "the employee's own choices");
    let picks: serde_json::Map<String, Value> =
        serde_json::from_value(json!({ "model": "m-b", "mode": "full" })).unwrap();
    let picked = NewChat { who: One::Employee("m1".into()), controls: picks.clone(), ..NewChat::default() };
    assert_eq!(labels(&picked), ["模型：M-B", "模式：full"], "the picks over them");
    let unknown: serde_json::Map<String, Value> = serde_json::from_value(json!({ "model": "m-z" })).unwrap();
    let bare = NewChat { who: One::Agent("fake".into()), controls: unknown, ..NewChat::default() };
    assert_eq!(labels(&bare), ["模型：M-A", "模式：ask"], "a model the Agent does not offer is not taken");

    let mut mode_only = picks;
    mode_only.remove("model");
    let id = h
        .app
        .solos
        .create_chat(NewChat { who: One::Employee("m1".into()), controls: mode_only, ..NewChat::default() })
        .await
        .unwrap();
    let row = h.app.k.db.record(&id).unwrap().unwrap();
    assert_eq!(row.snapshot["members"][0]["session"]["mode"], "full", "the session opens with the pick");
    let employee = h.app.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    assert_eq!(employee["session"], json!({ "mode": "read-only" }), "the employee keeps its own");
    let _ = std::fs::remove_dir_all(&h.dir);
}
