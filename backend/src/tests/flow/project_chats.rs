//! Flow tests of chats with an Agent itself and chats in a project of the person's
//! (`NewChat::agent`, `NewChat::project`, docs/domains/20261120-chats.md).

use super::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_model::record::{RecordKind, SoloKind};
use janus_solos::chat::NewChat;
use janus_solos::testkit::{chat, with_library_server};

/// A project of the person's with a file in it, outside Git. The scripted agent answers
/// as in a chat in a folder under a `chats` one.
fn project(h: &Harness) -> PathBuf {
    let dir = h.dir.join("chats").join("notes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("todo.md"), "- 买菜\n").unwrap();
    dir.canonicalize().unwrap()
}

/// An Agent itself, started with its first message in a project: it is the one member,
/// named after the Agent, with no instructions of its own but the whole library through the same
/// router as an employee; the session works in the project itself, and the message goes to it as
/// soon as it is open and titles the chat. The lists name the project. The new-chat page offers
/// the project again and says what a chat there does; deleting the chat leaves the project as it is.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_itself_works_in_a_project() {
    let h = harness("chat-project", &[("lead", false), ("m1", true)], json!({}));
    with_library_server(&h.app.library).await;
    let project = project(&h);
    let req = NewChat {
        agent: "fake".into(),
        project: project.to_string_lossy().into(),
        text: "你好".into(),
        ..NewChat::default()
    };
    let id = h.app.solos.create_chat(req).await.unwrap();
    wait_until(&h.app, &id, "the reply to the first message", |e| replied(e, "你好")).await;

    let row = h.app.k.db.record(&id).unwrap().unwrap();
    assert_eq!(row.workdir, project.to_string_lossy(), "the chat works in the person's project");
    assert_eq!(row.goal, "你好", "the first message titles it");
    assert_eq!(row.snapshot["chat"], json!({ "with": "agent", "dir": "project" }));
    let member = &row.snapshot["members"][0];
    assert_eq!((member["name"].as_str(), member["employee"].as_str()), (Some("Fake"), Some("")));
    assert_eq!(member["employeePrompt"], "", "no employee's instructions");
    let log = h.calls();
    assert!(log.contains(&format!("chat session {}", project.display())), "the session opens in the project: {log}");
    let mcp = log.lines().find(|l| l.starts_with("mcp ")).unwrap();
    assert!(mcp.contains(janus_library::MCP_ROUTER), "the library reaches it as it reaches an employee: {mcp}");
    assert!(
        !RecordKind::Solo(SoloKind::Chat).dirs(&h.app.k.cfg.layout, &id).work.exists(),
        "no directory of its own is made"
    );
    let created = events(&h.app, &id).into_iter().find(|e| e.kind.as_str() == "run.created").unwrap();
    let data = created.data.unwrap();
    assert_eq!((data["agent"]["id"].as_str(), data["employee"].is_null()), (Some("fake"), true));

    let listed = h.app.holding.listed(vec![h.app.k.db.record(&id).unwrap().unwrap()], Lang::Zh).unwrap();
    assert_eq!(listed[0].project.as_deref(), Some("notes"), "the lists name the project");
    let offered = h.app.solos.chat_projects().unwrap();
    assert_eq!(offered[0].path, project.to_string_lossy(), "the project is offered again, the most recent first");
    let note = h.app.solos.project_note(&project.to_string_lossy()).await.unwrap();
    assert!(note.line.contains("不是 Git 仓库"), "{}", note.line);
    assert!(
        note.warnings.len() == 1 && note.warnings[0].contains("还开着对话「你好」"),
        "another chat there is pointed out: {:?}",
        note.warnings
    );
    let repo = h.dir.join("repo").canonicalize().unwrap();
    std::fs::write(repo.join("draft.md"), "x\n").unwrap();
    let in_git = h.app.solos.project_note(&repo.to_string_lossy()).await.unwrap();
    assert!(in_git.line.contains("分支") && in_git.line.contains("1 个文件有没提交的改动"), "{}", in_git.line);

    // An open chat is deleted as it is, session and all.
    h.app.holding.delete_record(&id).await.unwrap();
    assert_eq!(std::fs::read_to_string(project.join("todo.md")).unwrap(), "- 买菜\n", "the project stays as it was");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat with an employee still works in a directory of its own, and its snapshot says so.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_with_an_employee_says_it_has_its_own_directory() {
    let h = harness("chat-own", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.app.solos, "m1", "你好").await;
    let row = h.app.k.db.record(&id).unwrap().unwrap();
    assert_eq!(row.snapshot["chat"], json!({ "with": "employee", "dir": "own" }));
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
        let options = h.app.solos.chat_options(req).unwrap();
        janus_view::session_controls(&options, Lang::Zh).into_iter().map(|c| c.label).collect()
    };
    let employee = NewChat { employee: "m1".into(), ..NewChat::default() };
    assert_eq!(labels(&employee), ["模型：M-A", "模式：read-only"], "the employee's own choices");
    let picks: serde_json::Map<String, Value> =
        serde_json::from_value(json!({ "model": "m-b", "mode": "full" })).unwrap();
    let picked = NewChat { employee: "m1".into(), controls: picks.clone(), ..NewChat::default() };
    assert_eq!(labels(&picked), ["模型：M-B", "模式：full"], "the picks over them");
    let unknown: serde_json::Map<String, Value> = serde_json::from_value(json!({ "model": "m-z" })).unwrap();
    let bare = NewChat { agent: "fake".into(), controls: unknown, ..NewChat::default() };
    assert_eq!(labels(&bare), ["模型：M-A", "模式：ask"], "a model the Agent does not offer is not taken");

    let mut mode_only = picks;
    mode_only.remove("model");
    let id = h
        .app
        .solos
        .create_chat(NewChat { employee: "m1".into(), controls: mode_only, ..NewChat::default() })
        .await
        .unwrap();
    let row = h.app.k.db.record(&id).unwrap().unwrap();
    assert_eq!(row.snapshot["members"][0]["session"]["mode"], "full", "the session opens with the pick");
    let employee = h.app.k.db.get_config(ConfigKind::Employee, "m1").unwrap().unwrap();
    assert_eq!(employee["session"], json!({ "mode": "read-only" }), "the employee keeps its own");
    let _ = std::fs::remove_dir_all(&h.dir);
}
