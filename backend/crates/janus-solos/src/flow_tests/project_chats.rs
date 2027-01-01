//! Chats with an Agent itself and chats in a project (`NewChat::who`, `NewChat::project`): what a
//! chat needs to start.

use super::*;
use crate::testkit::chat;
use janus_base::sys::RealPath;
use janus_model::chat::NewChat;
use janus_model::who::One;
use janus_session::action::{ActionReply, Refused};

/// A chat names a digital employee or an Agent that is there, and a project whose folder is; otherwise
/// nothing is created.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_needs_one_to_talk_with_and_a_project_that_is_there() {
    let h = harness("chat-refused", &[("lead", false), ("m1", true)], json!({}));
    let none = NewChat::default();
    let gone = NewChat { who: One::Agent("fake".into()), project: "gone".into(), ..NewChat::default() };
    let unknown = NewChat { who: One::Agent("nobody".into()), ..NewChat::default() };
    for (req, why) in [(none, "选一名"), (gone, "项目 gone 不存在"), (unknown, "")] {
        let err = h.solos.create_chat(req).await.unwrap_err();
        assert!(format!("{err:#}").contains(why), "{err:#}");
    }
    assert!(
        h.solos.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap().is_empty(),
        "nothing was created for a refused chat"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The effort the start page offers is the picked model's (`effortByModel`, read by the check):
/// a level only another model has is not taken, and a model with none offers none.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_offers_the_effort_of_the_model_it_takes() {
    let h = harness("chat-effort", &[("lead", false), ("m1", false)], json!({}));
    let mut agent = h.solos.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    let models: Vec<Value> = ["plain", "deep"].iter().map(|v| json!({ "value": v, "name": v })).collect();
    let deep = json!({ "id": "effort", "current": "default", "options": [{ "value": "low" }, { "value": "max" }] });
    agent["options"]["model"] = json!({ "id": "model", "current": "plain", "options": models });
    agent["options"]["effortByModel"] = json!({ "plain": null, "deep": deep });
    h.solos.k.db.put_config(ConfigKind::Agent, "fake", &agent, now_ms()).unwrap();
    let chat = |picks: &Value| NewChat {
        who: One::Agent("fake".into()),
        controls: serde_json::from_value(picks.clone()).unwrap(),
        ..NewChat::default()
    };
    let effort = |picks: Value| {
        h.solos.chat_options(&chat(&picks).who, &chat(&picks).controls, &Default::default()).unwrap()["effort"].clone()
    };
    assert_eq!(effort(json!({})), Value::Null, "the default model has no levels");
    assert_eq!(effort(json!({ "model": "deep" }))["options"], deep["options"], "the picked model's levels");
    assert_eq!(effort(json!({ "model": "deep", "effort": "max" }))["current"], "max");
    assert_eq!(
        effort(json!({ "model": "deep", "effort": "high" }))["current"],
        "default",
        "a level it lacks is not taken"
    );
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Write a file where the chat works, as its agent would.
fn wrote(h: &Harness, id: &str, name: &str, text: &str) {
    let row = h.solos.k.db.record(id).unwrap().unwrap();
    std::fs::write(Path::new(&row.workdir).join(name), text).unwrap();
}

/// The reply to 「你好」 is on record before its turn is over, and a chat moves only between turns.
async fn first_turn_over(h: &Harness, id: &str) {
    let over = |e: &[Event]| e.last().and_then(|e| e.data.as_ref()).is_some_and(|d| d["status"] == "waiting_for_input");
    wait_until(&h.solos, id, "the first reply's turn over", |e| replied(e, "你好") && over(e)).await;
}

async fn put_in(h: &Harness, id: &str, project: &str) -> Result<ActionReply, Refused> {
    request(h, id, &req(json!({ "type": "project", "project": project }))).await
}

/// A temporary chat put in a project works there from then on, in the session it had, in a copy when the
/// project's folder has something not committed: the agent is told once, with the person's next message,
/// and its files are there and not in the folder.
#[tokio::test(flavor = "multi_thread")]
async fn a_temporary_chat_goes_on_in_the_project_it_is_put_in() {
    let h = harness("chat-into", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "你好").await;
    first_turn_over(&h, &id).await;
    wrote(&h, &id, "草稿.md", "写好的");
    assert!(matches!(put_in(&h, &id, "ws").await, Ok(ActionReply::Done)));
    wait_until(&h.solos, &id, "the session in the project", |_| h.calls().contains("loaded in")).await;
    let folder = h.solos.k.cfg.layout.chat_copy(&id).real_path().unwrap();
    assert!(h.calls().contains(&format!("loaded in {}", folder.display())), "{}", h.calls());
    assert_eq!(std::fs::read_to_string(folder.join("草稿.md")).unwrap(), "写好的");
    assert_eq!(std::fs::read_to_string(folder.join(LEFT_OPEN)).unwrap(), "mine\n", "with what is not committed");
    assert!(!h.repo.join("草稿.md").exists());
    wait_until(&h.solos, &id, "what it brought is on no branch", |e| {
        data_of(e, "chat.changes").last().is_some_and(|d| d["files"] == 2)
    })
    .await;
    let row = h.solos.k.db.record(&id).unwrap().unwrap();
    assert_eq!((Path::new(&row.workdir), janus_session::project_of(&row).as_deref()), (folder.as_path(), Some("ws")));

    let prompts = |e: &[Event]| -> Vec<String> {
        e.iter()
            .filter(|e| e.kind() == EventKind::SessionPrompt)
            .filter_map(|e| e.data.as_ref().filter(|d| !d["via"].is_string())?["prompt"].as_str().map(str::to_owned))
            .collect()
    };
    for text in ["接着说", "再说一句"] {
        act(&h, &id, json!({ "type": "message", "member": "lead", "text": text }));
        wait_until(&h.solos, &id, text, |e| prompts(e).iter().any(|p| p.contains(text))).await;
    }
    let told: Vec<String> = prompts(&events(&h.solos, &id)).into_iter().filter(|p| p.contains("放进了项目")).collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].contains("接着说") && told[0].contains("项目记忆"), "with the message and the memory: {}", told[0]);
    assert!(told[0].contains("你在一个副本里工作"), "and how its changes get to the branch: {}", told[0]);

    // Once in a project it stays there.
    assert!(matches!(put_in(&h, &id, "ws").await, Err(Refused::Conflict(_))));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// An agent that cannot take its session to another folder starts a new one there, told what was
/// said; a project that is gone moves nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_whose_agent_stays_in_its_folder_starts_anew_in_the_project() {
    let h = harness("chat-into-new", &[("lead", false), ("m1", true)], json!({}));
    let mut c = h.solos.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
    c["kind"] = json!("grok");
    h.solos.k.db.put_config(ConfigKind::Agent, "fake", &c, now_ms()).unwrap();
    let id = chat(&h.solos, "m1", "你好").await;
    first_turn_over(&h, &id).await;
    wrote(&h, &id, "草稿.md", "写好的");
    assert!(matches!(put_in(&h, &id, "gone").await, Err(Refused::Invalid(_))));
    assert!(h.solos.solo(&id).unwrap().project.is_none() && !h.repo.join("草稿.md").exists());

    assert!(matches!(put_in(&h, &id, "ws").await, Ok(ActionReply::Done)));
    let history = |e: &[Event]| {
        let said = |e: &&Event| e.data.as_ref().is_some_and(|d| d["channel"] == "history");
        e.iter().rfind(said).and_then(|e| e.data.as_ref()?["prompt"].as_str().map(str::to_owned))
    };
    wait_until(&h.solos, &id, "a new session", |e| history(e).is_some()).await;
    let evs = events(&h.solos, &id);
    assert!(history(&evs).unwrap().contains("你好"));
    assert!(!h.calls().contains("loaded in"), "its old session was not loaded: {}", h.calls());
    let why = data_of(&evs, "session.replaced");
    assert!(why.len() == 1 && why[0]["why"] == "moved", "the person is told why: {why:?}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The service stopped while a chat's files were moving, the chat not in the project yet: they are
/// back in its own directory when it starts again, and what else is in the project stays.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_the_service_stopped_in_is_taken_back() {
    let h = harness("chat-into-stopped", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "你好").await;
    wait_until(&h.solos, &id, "the first reply", |e| replied(e, "你好")).await;
    let row = h.solos.k.db.record(&id).unwrap().unwrap();
    let own = Path::new(&row.workdir);
    crate::testkit::restart(&h.solos, &id).await;
    std::fs::write(h.repo.join("草稿.md"), "项目的").unwrap();
    std::fs::write(h.repo.join("草稿 2.md"), "写好的").unwrap();
    let journal = row.kind.dirs(&h.solos.k.cfg.layout, &id).data.join("moving.jsonl");
    let lines = [
        json!({ "own": own, "folder": h.repo }),
        json!({ "name": "草稿.md", "to": "草稿 2.md", "what": "file", "copied": false }),
    ];
    std::fs::create_dir_all(journal.parent().unwrap()).unwrap();
    std::fs::write(&journal, lines.map(|l| format!("{l}\n")).concat()).unwrap();

    h.solos.recover().unwrap();
    assert_eq!(std::fs::read_to_string(own.join("草稿.md")).unwrap(), "写好的");
    assert_eq!(std::fs::read_to_string(h.repo.join("草稿.md")).unwrap(), "项目的");
    assert!(!h.repo.join("草稿 2.md").exists() && !journal.exists());
    assert_eq!(count(&events(&h.solos, &id), "run.in_project"), 0, "it is the temporary chat it was");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The service stopped once the chat was the project's, before its log said so: the log says it
/// when the service starts again, once.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_the_service_stopped_after_is_finished() {
    let h = harness("chat-into-finished", &[("lead", false), ("m1", true)], json!({}));
    let id = chat(&h.solos, "m1", "你好").await;
    first_turn_over(&h, &id).await;
    wrote(&h, &id, "草稿.md", "写好的");
    let stopped = "CREATE TRIGGER stopped BEFORE INSERT ON events WHEN NEW.type = 'run.in_project'
         BEGIN SELECT RAISE(ABORT, 'stopped'); END";
    h.solos.k.db.conn().execute_batch(stopped).unwrap();
    assert!(put_in(&h, &id, "ws").await.is_err());
    h.solos.k.db.conn().execute_batch("DROP TRIGGER stopped").unwrap();
    for _ in 0..2 {
        h.solos.recover().unwrap();
    }
    let evs = events(&h.solos, &id);
    let moved: Vec<&Event> = evs.iter().filter(|e| e.kind() == EventKind::RunInProject).collect();
    assert_eq!(moved.len(), 1, "said once");
    let d = moved[0].data.as_ref().unwrap();
    assert_eq!(d["project"]["id"], "ws");
    assert_eq!(d["files"], json!([{ "name": "草稿.md", "to": "草稿.md", "what": "file" }]));
    let copy = h.solos.k.cfg.layout.chat_copy(&id);
    assert_eq!(std::fs::read_to_string(copy.join("草稿.md")).unwrap(), "写好的");
    assert_eq!(d["worktree"]["carried"], json!([LEFT_OPEN]), "and where it works: {d}");
    let data = RecordKind::Solo(SoloKind::Chat).dirs(&h.solos.k.cfg.layout, &id).data;
    assert!(!data.join("moving.jsonl").exists());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// A chat in a turn is not moved from under its agent.
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_at_work_is_not_put_in_a_project() {
    let h = harness("chat-into-busy", &[("lead", false), ("m1", true)], json!({}));
    std::fs::write(h.dir.join("fake").join("start-hold"), "").unwrap();
    let id = chat(&h.solos, "m1", "你好").await;
    assert!(matches!(put_in(&h, &id, "ws").await, Err(Refused::Conflict(_))));
    std::fs::remove_file(h.dir.join("fake").join("start-hold")).unwrap();
    let _ = std::fs::remove_dir_all(&h.dir);
}
