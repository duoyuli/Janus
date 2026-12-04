//! The personal assistant: setting it up, collecting, its wakes (with a stand-in sidecar,
//! `testdata/fake_pi.py`), and what it may and may not do to a folder.

use super::*;
use crate::db::{FolderOp, LogKind};
use crate::lang::Lang;
use crate::orchestrator::{App, test_app};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) fn dir(name: &str) -> PathBuf {
    crate::scratch::dir(&format!("assistant-{name}"))
}

/// An app with the stand-in sidecar installed.
fn app(name: &str) -> (Arc<App>, PathBuf) {
    let d = dir(name);
    let app = test_app(&d.join("home"));
    sidecar::stand_in(&app.cfg.layout, &Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/fake_pi.py"));
    (app, d)
}

/// An app set up the way the app's setup sheet leaves it: model, key, consent.
pub(super) fn ready(name: &str) -> (Arc<App>, PathBuf) {
    let (app, d) = app(name);
    app.save_assistant_settings(
        &json!({ "api": "openai", "baseUrl": "https://example.test/v1", "model": "m-1", "key": "sk-secret-key-123" }),
    )
    .unwrap();
    app.assistant_consent(&json!({ "agree": true })).unwrap();
    (app, d)
}

fn folder(app: &App, path: &Path, organize: bool) -> String {
    let v = app.add_assistant_source(&json!({ "kind": "folder", "path": path, "organize": organize })).unwrap();
    v["id"].as_str().unwrap().to_string()
}

/// What the stand-in sidecar was started with last.
fn started(app: &App) -> Value {
    serde_json::from_str(&std::fs::read_to_string(app.cfg.layout.assistant_tmp().join("start.json")).unwrap()).unwrap()
}

async fn say(app: &Arc<App>, text: &str) -> String {
    app.assistant_message(&json!({ "text": text })).await.unwrap();
    app.db.messages(0).unwrap().last().unwrap().text.clone()
}

#[test]
fn setting_up_goes_model_then_consent_then_sources_and_the_key_stays_secret() {
    let (app, _d) = app("setup");
    let step = |app: &App| app.assistant_view(Lang::Zh, None).unwrap()["setup"]["step"].clone();
    assert_eq!(step(&app), "model");
    let brief_at = |app: &App| app.assistant_view(Lang::Zh, None).unwrap()["setup"]["briefAt"].clone();
    assert_eq!(brief_at(&app), "08:30", "a brief every morning unless the person changes it");
    app.save_assistant_settings(&json!({ "model": "gpt-x", "key": "sk-very-secret-value" })).unwrap();
    assert_eq!(brief_at(&app), "08:30", "saving the model keeps the brief's time");
    assert_eq!(step(&app), "consent");
    app.assistant_consent(&json!({ "agree": true })).unwrap();
    assert_eq!(step(&app), "sources");
    folder(&app, &dir("setup-folder"), false);
    assert_eq!(step(&app), Value::Null);

    let view = app.assistant_view(Lang::Zh, None).unwrap().to_string();
    assert!(!view.contains("sk-very-secret-value"), "the view never carries the key");
    let row = app.db.get_config(crate::db::ConfigKind::Assistant, "assistant").unwrap().unwrap();
    assert!(!row.to_string().contains("sk-very-secret-value"), "nor does the database");
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(app.cfg.layout.assistant_key()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    assert!(app.save_assistant_settings(&json!({ "baseUrl": "ftp://x" })).is_err());
    assert!(app.save_assistant_settings(&json!({ "briefAt": "25:00" })).is_err());
    assert!(
        app.save_assistant_settings(&json!({ "api": "openai-compatible" })).is_err(),
        "an unknown format is refused"
    );
    app.save_assistant_settings(&json!({ "briefAt": "" })).unwrap();
    assert_eq!(brief_at(&app), "", "turned off, it stays off");
    app.save_assistant_settings(&json!({ "key": "" })).unwrap();
    assert!(!app.cfg.layout.assistant_key().exists(), "an emptied key is removed");
}

#[tokio::test]
async fn nothing_is_read_or_sent_before_the_person_consents() {
    let (app, d) = app("consent");
    app.save_assistant_settings(&json!({ "model": "m", "key": "k" })).unwrap();
    let f = d.join("docs");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("a.md"), "hello").unwrap();
    folder(&app, &f, false);
    assert!(app.collect_assistant(SourceKind::ALL).await.is_err());
    assert!(app.assistant_message(&json!({ "text": "hi" })).await.is_err());
    assert_eq!(app.db.item_counts().unwrap().len(), 0);
    assert!(!app.cfg.layout.assistant_tmp().join("start.json").exists(), "no wake happened");

    app.assistant_consent(&json!({ "agree": true })).unwrap();
    app.collect_assistant(SourceKind::ALL).await.unwrap();
    assert_eq!(app.db.item_counts().unwrap().values().sum::<i64>(), 1);
    app.assistant_consent(&json!({ "agree": false })).unwrap();
    assert!(app.collect_assistant(SourceKind::ALL).await.is_err(), "withdrawn consent stops collecting");
}

/// A look that finds nothing new still moves the time the page shows ("收集", "看过一遍"): the
/// app is told once that minute changes, or its page keeps the time of an earlier look.
#[tokio::test]
async fn a_look_with_nothing_new_tells_the_app_once_its_minute_changes() {
    let (app, d) = ready("look-minute");
    let f = d.join("notes");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("a.md"), "x").unwrap();
    let id = folder(&app, &f, false);
    app.collect_assistant(SourceKind::ALL).await.unwrap();
    app.assistant.collected.lock().unwrap().get_mut(&id).unwrap().at -= 60_000;
    let mut heard = app.changes.subscribe();
    assert_eq!(app.collect_assistant(SourceKind::ALL).await.unwrap()["new"], 0);
    assert!(matches!(heard.try_recv(), Ok(crate::orchestrator::Change::Assistant)), "the shown time moved");

    let at = |ms: i64, error: Option<&str>| sources::Collected { at: ms, error: error.map(str::to_string) };
    let minute = 29_000_000 * 60_000;
    assert!(!at(minute + 59_999, None).shows_otherwise_than(&at(minute, None)), "the same minute shows the same");
    assert!(at(minute + 60_000, None).shows_otherwise_than(&at(minute + 59_999, None)));
    assert!(at(minute, Some("gone")).shows_otherwise_than(&at(minute, None)));
}

#[tokio::test]
async fn a_folder_is_collected_file_by_file_and_follows_changes() {
    let (app, d) = ready("folder");
    let f = d.join("notes");
    std::fs::create_dir_all(f.join("work/.hidden")).unwrap();
    std::fs::create_dir_all(f.join("node_modules/x")).unwrap();
    std::fs::write(f.join("work/plan.md"), "季度计划：先做助理").unwrap();
    std::fs::write(f.join("photo.jpg"), [0u8; 2048]).unwrap();
    std::fs::write(f.join(".secret"), "x").unwrap();
    std::fs::write(f.join("work/.hidden/a.md"), "x").unwrap();
    std::fs::write(f.join("node_modules/x/i.js"), "x").unwrap();
    let id = folder(&app, &f, false);
    let got = app.collect_assistant(SourceKind::ALL).await.unwrap();
    assert_eq!((got["new"].as_i64(), got["note"].as_str()), (Some(2), Some("收进 2 条新内容")));
    let items = app.db.find_items(&[], None, 10).unwrap();
    let plan = items.iter().find(|i| i.key == "work/plan.md").unwrap();
    assert!(plan.body.contains("季度计划"), "a text file's beginning is kept");
    let photo = items.iter().find(|i| i.key == "photo.jpg").unwrap();
    assert!(photo.body.contains("2 KB") && !photo.body.contains('\0'));

    let again = app.collect_assistant(SourceKind::ALL).await.unwrap();
    assert_eq!(
        (again["new"].as_i64(), again["note"].as_str()),
        (Some(0), Some("没有新内容")),
        "nothing changed, nothing new"
    );
    std::fs::remove_file(f.join("photo.jpg")).unwrap();
    app.collect_assistant(SourceKind::ALL).await.unwrap();
    assert_eq!(app.db.item_keys(&id).unwrap().len(), 1, "a file gone from the folder is dropped");

    std::fs::remove_dir_all(&f).unwrap();
    app.collect_assistant(SourceKind::ALL).await.unwrap();
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    assert!(view["sources"][0]["error"].as_str().unwrap().contains("不存在"), "{view}");
}

#[tokio::test]
async fn sessions_keep_only_what_the_person_said() {
    let (app, d) = ready("sessions");
    let claude = d.join("claude/projects/-Users-me-shop");
    std::fs::create_dir_all(claude.join("s1/subagents")).unwrap();
    let lines = [
        json!({ "type": "user", "cwd": "/Users/me/shop", "message": { "role": "user", "content": "帮我把结账页改成两步，周五前要上线" } }),
        json!({ "type": "assistant", "message": { "role": "assistant", "content": [{ "type": "text", "text": "好的，我来改" }] } }),
        json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "tool_result", "content": "npm test passed" }] } }),
        json!({ "type": "user", "isMeta": true, "message": { "role": "user", "content": "<command-name>/clear</command-name>" } }),
        json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "text", "text": "<system-reminder>x</system-reminder>" }, { "type": "text", "text": "顺便把测试补上" }] } }),
    ];
    std::fs::write(claude.join("s1.jsonl"), lines.iter().map(|l| l.to_string()).collect::<Vec<_>>().join("\n"))
        .unwrap();
    std::fs::write(
        claude.join("s1/subagents/a.jsonl"),
        json!({ "type": "user", "message": { "role": "user", "content": "subagent prompt" } }).to_string(),
    )
    .unwrap();
    let codex = d.join("codex/sessions/2026/12/01");
    std::fs::create_dir_all(&codex).unwrap();
    let rollout = [
        json!({ "type": "session_meta", "payload": { "cwd": "/Users/me/blog" } }),
        json!({ "type": "response_item", "payload": { "type": "message", "role": "user", "content": [{ "type": "input_text", "text": "<environment_context>" }] } }),
        json!({ "type": "event_msg", "payload": { "type": "user_message", "message": "写一篇关于 Rust 异步的博客" } }),
        json!({ "type": "event_msg", "payload": { "type": "agent_message", "message": "draft" } }),
    ];
    std::fs::write(
        codex.join("rollout-2026-12-01T10-00-00-abc.jsonl"),
        rollout.iter().map(|l| l.to_string()).collect::<Vec<_>>().join("\n"),
    )
    .unwrap();
    // Pi: the first line says where the session ran; the person's words are `user` messages.
    let pi = d.join("pi/agent/sessions/--Users-me-notes--");
    std::fs::create_dir_all(&pi).unwrap();
    let session = [
        json!({ "type": "session", "version": 3, "id": "p1", "cwd": "/Users/me/notes" }),
        json!({ "type": "message", "message": { "role": "system", "content": "You are an expert coding assistant" } }),
        json!({ "type": "message", "message": { "role": "user", "content": [{ "type": "text", "text": "把周报整理成表格" }] } }),
        json!({ "type": "message", "message": { "role": "assistant", "content": [{ "type": "text", "text": "整理好了" }] } }),
        json!({ "type": "message", "message": { "role": "toolResult", "content": [{ "type": "text", "text": "wrote table.md" }] } }),
        json!({ "type": "message", "message": { "role": "user", "content": "<hc from=\"lead\">派来的任务</hc>" } }),
    ];
    std::fs::write(
        pi.join("2026-12-02T08-00-00-000Z_p1.jsonl"),
        session.iter().map(|l| l.to_string()).collect::<Vec<_>>().join("\n"),
    )
    .unwrap();
    let v = app
        .add_assistant_source(&json!({
            "kind": "sessions",
            "records": [
                { "of": "claude", "path": d.join("claude/projects") },
                { "of": "codex", "path": d.join("codex/sessions") },
                { "of": "pi", "path": d.join("pi/agent") },
            ],
        }))
        .unwrap();
    assert_eq!(v["records"][2]["path"], json!(d.join("pi/agent/sessions")), "Pi's own directory reads its sessions");
    assert_eq!(app.collect_assistant(SourceKind::ALL).await.unwrap()["new"], 3);
    let items = app.db.find_items(&[], None, 10).unwrap();
    let c = items.iter().find(|i| i.title.starts_with("Claude Code")).unwrap();
    assert!(c.body.contains("/Users/me/shop") && c.body.contains("结账页") && c.body.contains("顺便把测试补上"));
    for not in ["好的，我来改", "npm test passed", "/clear", "system-reminder", "subagent prompt"] {
        assert!(!c.body.contains(not), "{not} is not the person's words: {}", c.body);
    }
    let x = items.iter().find(|i| i.title.starts_with("Codex")).unwrap();
    assert!(x.body.contains("/Users/me/blog") && x.body.contains("Rust 异步") && !x.body.contains("draft"));
    let p = items.iter().find(|i| i.title.starts_with("Pi")).unwrap();
    assert!(p.body.contains("/Users/me/notes") && p.body.contains("周报整理成表格"), "{}", p.body);
    for not in ["expert coding assistant", "整理好了", "wrote table.md", "派来的任务"] {
        assert!(!p.body.contains(not), "{not} is not the person's words: {}", p.body);
    }
    // The app names each folder's agent and the agents a folder can be added for.
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    let agents: Vec<&str> =
        view["sources"][0]["records"].as_array().unwrap().iter().map(|r| r["agent"].as_str().unwrap()).collect();
    assert_eq!(agents, ["Claude Code", "Codex", "Pi"], "{view}");
    assert_eq!(view["sessions"]["add"], "Agent 会话（Codex、Claude Code、Pi）", "{view}");
}

#[tokio::test]
async fn session_folders_can_be_another_profiles_and_a_removed_one_takes_its_items() {
    let (app, d) = ready("profiles");
    // Nothing at the usual places: the source starts with no folder.
    let id = app.add_assistant_source(&json!({ "kind": "sessions" })).unwrap()["id"].as_str().unwrap().to_string();
    assert!(app.db.get::<Source>(&id).unwrap().unwrap().records.is_empty());
    // Where an agent keeps its sessions is there, a new source reads it.
    let pi = app.cfg.host_home.join(".pi/agent/sessions");
    std::fs::create_dir_all(&pi).unwrap();
    let usual = app.add_assistant_source(&json!({ "kind": "sessions" })).unwrap();
    assert_eq!(usual["records"], json!([{ "of": "pi", "path": pi }]), "{usual}");
    app.remove_assistant_source(usual["id"].as_str().unwrap()).unwrap();
    // A second Claude Code profile (`CLAUDE_CONFIG_DIR`), given as its own directory.
    let work = d.join("claude-work");
    std::fs::create_dir_all(work.join("projects/-site")).unwrap();
    std::fs::write(
        work.join("projects/-site/s.jsonl"),
        json!({ "type": "user", "cwd": "/site", "message": { "role": "user", "content": "工作账号：发布新版首页" } })
            .to_string(),
    )
    .unwrap();
    let codex = d.join("codex-home/sessions/2026/12/02");
    std::fs::create_dir_all(&codex).unwrap();
    std::fs::write(
        codex.join("rollout-x.jsonl"),
        json!({ "type": "event_msg", "payload": { "type": "user_message", "message": "Codex 的另一个账号" } })
            .to_string(),
    )
    .unwrap();
    let records = json!([
        { "of": "claude", "path": work },
        { "of": "claude", "path": work.join("projects") },
        { "of": "codex", "path": d.join("codex-home") },
    ]);
    app.update_assistant_source(&id, &json!({ "records": records })).unwrap();
    let s = app.db.get::<Source>(&id).unwrap().unwrap();
    assert_eq!(
        s.records,
        vec![
            Records { of: crate::agents::Runtime::Claude, path: work.join("projects").to_string_lossy().into_owned() },
            Records {
                of: crate::agents::Runtime::Codex,
                path: d.join("codex-home/sessions").to_string_lossy().into_owned()
            },
        ],
        "a profile's directory reads the records inside it, once"
    );
    assert_eq!(app.collect_assistant(SourceKind::ALL).await.unwrap()["new"], 2);

    let missing = json!({ "records": [{ "of": "claude", "path": d.join("nowhere") }] });
    let err = app.update_assistant_source(&id, &missing).unwrap_err();
    assert!(format!("{err:#}").contains("不存在"), "{err:#}");
    assert_eq!(app.db.get::<Source>(&id).unwrap().unwrap().records.len(), 2, "a refused change keeps the folders");

    app.update_assistant_source(&id, &json!({ "records": [{ "of": "codex", "path": d.join("codex-home") }] })).unwrap();
    let left = app.db.find_items(&[], None, 10).unwrap();
    assert!(left.len() == 1 && left[0].body.contains("另一个账号"), "the removed folder's items go: {left:?}");
}

#[tokio::test]
async fn a_picked_folder_finds_whose_sessions_it_holds() {
    let (app, d) = ready("picked");
    let id = app.add_assistant_source(&json!({ "kind": "sessions" })).unwrap()["id"].as_str().unwrap().to_string();
    let dirs = |p: &[&str]| p.iter().for_each(|p| std::fs::create_dir_all(d.join(p)).unwrap());
    // Each agent's root as it is on disk: Claude Code's beside its own `sessions` of files, Codex's
    // by year, Pi's root above its config folder.
    dirs(&[
        "root-claude/projects/-shop",
        "root-claude/sessions",
        "root-codex/sessions/2026/12",
        "root-pi/agent/sessions/--notes--",
    ]);
    std::fs::write(d.join("root-claude/sessions/1.json"), "{}").unwrap();
    dirs(&["records-only/sessions/2026", "new/.pi/agent/sessions", "elsewhere/notes"]);
    let picked = |paths: &[&str]| {
        let records: Vec<Value> = paths.iter().map(|p| json!({ "path": d.join(p) })).collect();
        app.update_assistant_source(&id, &json!({ "records": records }))
    };
    picked(&["root-claude", "root-codex", "root-pi", "records-only/sessions", "new/.pi"]).unwrap();
    let found: Vec<(String, String)> = app
        .db
        .get::<Source>(&id)
        .unwrap()
        .unwrap()
        .records
        .iter()
        .map(|r| (r.of.as_str().to_string(), r.path.strip_prefix(&*d.to_string_lossy()).unwrap().to_string()))
        .collect();
    let want = [
        ("claude", "/root-claude/projects"),
        ("codex", "/root-codex/sessions"),
        ("pi", "/root-pi/agent/sessions"),
        ("codex", "/records-only/sessions"),
        ("pi", "/new/.pi/agent/sessions"),
    ];
    assert_eq!(
        found,
        want.map(|(a, p)| (a.to_string(), p.to_string())),
        "each folder is worked out from what it holds"
    );

    let err = picked(&["elsewhere"]).unwrap_err();
    assert!(format!("{err:#}").contains("认不出"), "{err:#}");
    assert_eq!(app.db.get::<Source>(&id).unwrap().unwrap().records.len(), 5, "a folder of no agent's is refused");
}

#[tokio::test]
async fn the_settings_name_each_format_by_its_path_and_the_sidecar_gets_the_one_chosen() {
    let (app, _d) = ready("formats");
    let apis = app.assistant_view(Lang::Zh, None).unwrap()["setup"]["apis"].clone();
    let labels: Vec<(&str, &str)> =
        apis.as_array().unwrap().iter().map(|a| (a["api"].as_str().unwrap(), a["label"].as_str().unwrap())).collect();
    assert_eq!(
        labels,
        [
            ("openai", "OpenAI Chat Completions（/chat/completions）"),
            ("openai_responses", "OpenAI Responses（/responses）"),
            ("anthropic", "Anthropic Messages（/messages）"),
        ]
    );
    assert!(apis[1]["detail"].as_str().unwrap().contains("https://api.openai.com/v1"), "{}", apis[1]["detail"]);

    app.save_assistant_settings(&json!({ "api": "openai_responses", "baseUrl": "" })).unwrap();
    assert_eq!(say(&app, "你好").await, "收到");
    let s = started(&app);
    assert_eq!(
        (s["api"].as_str(), s["baseUrl"].as_str()),
        (Some("openai_responses"), Some("https://api.openai.com/v1")),
        "an empty address goes as the provider's own"
    );
    app.save_assistant_settings(&json!({ "api": "anthropic" })).unwrap();
    assert_eq!(say(&app, "再问").await, "收到");
    assert_eq!(started(&app)["baseUrl"], "https://api.anthropic.com");
}

#[tokio::test]
async fn a_message_wakes_the_agent_with_the_model_the_history_and_only_its_own_tools() {
    let (app, _d) = ready("wake");
    assert_eq!(say(&app, "你好").await, "收到");
    let s = started(&app);
    assert_eq!(s["model"], "m-1");
    assert_eq!(s["baseUrl"], "https://example.test/v1");
    assert_eq!(s["key"], "sk-secret-key-123", "the key goes to the sidecar, and only there");
    let names: Vec<&str> = s["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            "search_items",
            "read_item",
            "memory",
            "remember",
            "forget",
            "add_todo",
            "list_folder",
            "propose_folder_changes"
        ]
    );

    say(&app, "第二句").await;
    let history = started(&app)["history"].clone();
    assert_eq!(history[0]["text"], "你好");
    assert_eq!(history[1]["role"], "assistant");

    let reply = say(&app, "call approve_proposal {\"id\":\"p1\"}").await;
    assert!(reply.contains("没有这个工具"), "{reply}");
    app.assistant_message(&json!({ "text": "fail 模型不可用" })).await.unwrap_err();
    assert!(app.assistant_view(Lang::Zh, None).unwrap()["failure"].as_str().unwrap().contains("模型不可用"));
    assert!(!app.assistant_view(Lang::Zh, None).unwrap().to_string().contains("sk-secret-key-123"));
}

#[tokio::test]
async fn it_keeps_its_memory_by_itself_and_every_change_can_be_restored() {
    let (app, _d) = ready("memory");
    say(&app, r#"call remember {"topic":"工作","text":"在做一个叫 Janus 的多 Agent 工具"}"#).await;
    let m = app.db.assistant_memory().unwrap();
    assert_eq!(m.len(), 1);
    say(&app, &format!(r#"call remember {{"id":"{}","topic":"工作","text":"Janus 的负责人，主要写 Rust"}}"#, m[0].id))
        .await;
    assert_eq!(app.db.assistant_memory().unwrap()[0].text, "Janus 的负责人，主要写 Rust");
    let refused =
        say(&app, r#"call remember {"topic":"密钥","text":"OpenAI key sk-abcdefghijklmnopqrstuvwxyz0123456789"}"#)
            .await;
    assert!(refused.contains("密钥"), "{refused}");

    let log = app.db.log(10).unwrap();
    let rewrite = log.iter().find(|e| e.kind == LogKind::Memory).unwrap();
    app.undo_assistant(&rewrite.id).await.unwrap();
    assert_eq!(app.db.assistant_memory().unwrap()[0].text, "在做一个叫 Janus 的多 Agent 工具", "restored");
    assert!(app.undo_assistant(&rewrite.id).await.is_err(), "once");

    let id = app.db.assistant_memory().unwrap()[0].id.clone();
    app.edit_assistant_memory(&id, None).unwrap();
    assert!(app.db.assistant_memory().unwrap().is_empty());
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    let row = &view["log"][0]["rows"][0];
    assert!(row["line"].as_str().unwrap().starts_with("你删了") && row["kind"] == "另一个我", "{view}");
    assert_eq!(row["action"], "undo");
    app.undo_assistant(row["target"].as_str().unwrap()).await.unwrap();
    assert_eq!(app.db.assistant_memory().unwrap().len(), 1, "the person's own change can be restored too");

    // 另一个我: by topic, where each came from, and what changed today.
    let page = &app.assistant_view(Lang::Zh, None).unwrap()["memory"];
    let entry = &page["topics"][0]["entries"][0];
    assert_eq!(page["topics"][0]["topic"], "工作");
    assert_eq!(entry["from"], "你说的", "{page}");
    assert_eq!(entry["tag"], "今天", "{page}");
    assert!(page["line"].as_str().unwrap().contains("今天新记 1 条"), "{page}");

    // The person writes one of their own.
    app.add_assistant_memory(&json!({ "topic": "偏好", "text": "简报要短" })).unwrap();
    assert!(app.add_assistant_memory(&json!({ "text": " " })).is_err());
    let page = &app.assistant_view(Lang::Zh, None).unwrap()["memory"];
    let mine = page["topics"].as_array().unwrap().iter().find(|t| t["topic"] == "偏好").unwrap();
    assert_eq!(mine["entries"][0]["text"], "简报要短", "{page}");

    // The context page's cards: what it remembers, and what it did today (each change, the
    // person's undo included, is one).
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    let today = view["log"][0]["rows"].as_array().unwrap().len();
    assert_eq!(view["context"]["memory"], "2 条", "{}", view["context"]);
    assert_eq!(view["context"]["log"], format!("今天 {today} 次"), "{}", view["context"]);
    assert_eq!(app.assistant_view(Lang::En, None).unwrap()["context"]["memory"], "2 entries");
}

#[tokio::test]
async fn a_todo_is_done_then_reported_and_can_be_taken_back() {
    let (app, _d) = ready("todo");
    say(&app, r#"call add_todo {"text":"周五前回复王总的报价","due":"2026-12-05"}"#).await;
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    assert_eq!(view["today"]["todos"][0]["text"], "周五前回复王总的报价");
    // The reply says what it kept, right under it.
    let reply = view["messages"].as_array().unwrap().iter().find(|m| m["kind"] == "reply").unwrap();
    let kept = &reply["kept"][0];
    assert!(kept["label"] == "待办" && kept["text"] == "周五前回复王总的报价" && kept["canUndo"] == true, "{view}");
    app.undo_assistant(kept["id"].as_str().unwrap()).await.unwrap();
    assert!(app.assistant_view(Lang::Zh, None).unwrap()["today"]["todos"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn folder_changes_wait_for_approval_and_only_the_approved_ones_are_made() {
    let (app, d) = ready("organize");
    let f = d.join("downloads");
    std::fs::create_dir_all(&f).unwrap();
    for n in ["invoice-1.pdf", "invoice-2.pdf", "notes.txt"] {
        std::fs::write(f.join(n), n).unwrap();
    }
    let read_only = folder(&app, &f, false);
    let propose = |source: &str| {
        format!(
            r#"call propose_folder_changes {{"source":"{source}","title":"把发票放进一个文件夹","why":"下载目录里有两张发票","changes":[{{"op":"mkdir","path":"发票"}},{{"op":"move","from":"invoice-1.pdf","to":"发票/invoice-1.pdf"}},{{"op":"move","from":"invoice-2.pdf","to":"发票/invoice-2.pdf"}}]}}"#
        )
    };
    let refused = say(&app, &propose(&read_only)).await;
    assert!(refused.contains("没有允许整理"), "{refused}");
    app.update_assistant_source(&read_only, &json!({ "organize": true })).unwrap();
    say(&app, &propose(&read_only)).await;

    let view = app.assistant_view(Lang::Zh, None).unwrap();
    let card = &view["today"]["proposals"][0];
    let lines: Vec<&str> = card["changes"].as_array().unwrap().iter().map(|c| c["line"].as_str().unwrap()).collect();
    assert_eq!(lines, ["新建文件夹 发票/", "invoice-1.pdf → 发票/invoice-1.pdf", "invoice-2.pdf → 发票/invoice-2.pdf"]);
    assert!(card["keeps"].as_array().unwrap().iter().any(|k| k == "不删除任何文件"));
    assert!(f.join("invoice-1.pdf").exists() && !f.join("发票").exists(), "nothing changes before approval");

    let id = card["id"].as_str().unwrap();
    // The new folder left out: the moves into it cannot be made.
    assert!(app.approve_proposal(id, &json!({ "changes": [1] })).is_err());
    assert!(f.join("invoice-1.pdf").exists());
    let r = app.approve_proposal(id, &json!({ "changes": [0, 1] })).unwrap();
    assert_eq!(r["done"], 2);
    assert!(f.join("发票/invoice-1.pdf").exists() && f.join("invoice-2.pdf").exists(), "only the approved ones");
    assert!(app.approve_proposal(id, &json!({})).is_err(), "a proposal is approved once");

    let view = app.assistant_view(Lang::Zh, None).unwrap();
    let rows = view["log"][0]["rows"].as_array().unwrap();
    let applied = rows.iter().find(|e| e["kind"] == "整理文件夹").unwrap().clone();
    assert!(applied["action"] == "undo", "{applied}");
    assert!(
        rows.iter().all(|e| e["kind"] != "整理方案" || e["action"].is_null()),
        "a decided proposal has nothing to open"
    );
    app.undo_assistant(applied["target"].as_str().unwrap()).await.unwrap();
    assert!(
        f.join("invoice-1.pdf").exists() && !f.join("发票").exists(),
        "undone: moved back, the folder made is gone"
    );
}

#[test]
fn a_change_never_leaves_the_folder_deletes_or_overwrites() {
    let root = dir("changes");
    std::fs::create_dir_all(root.join("a")).unwrap();
    std::fs::write(root.join("a/x.txt"), "x").unwrap();
    std::fs::write(root.join("y.txt"), "y").unwrap();
    let outside = dir("changes-outside");
    std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
    let mv = |from: &str, to: &str| FolderOp::Move { from: from.into(), to: to.into() };
    for (ops, why) in [
        (vec![mv("y.txt", "../y.txt")], "不在这个文件夹里"),
        (vec![mv("/etc/hosts", "h")], "不在这个文件夹里"),
        (vec![mv("y.txt", "a/x.txt")], "不会覆盖"),
        (vec![mv("y.txt", "link/y.txt")], "文件夹外面"),
        (vec![mv("missing", "z")], "不存在"),
        (vec![mv("a", "a/inner")], "自己里面"),
        (vec![FolderOp::Mkdir { path: "a".into() }], "已经存在"),
        (vec![FolderOp::Mkdir { path: "n/m".into() }], "上一级文件夹不存在"),
        (vec![], "没有要改的"),
    ] {
        let err = format!("{:#}", changes::check(&root, &ops).unwrap_err());
        assert!(err.contains(why), "{ops:?}: {err}");
    }
    // Later changes count the earlier ones: a folder made, then moved into, then renamed.
    let ok = vec![FolderOp::Mkdir { path: "b".into() }, mv("y.txt", "b/y.txt"), mv("b", "c")];
    changes::check(&root, &ok).unwrap();
    let (done, err) = changes::apply(&root, &ok);
    assert!(err.is_none() && done.len() == 3);
    assert!(root.join("c/y.txt").exists());
    assert!(std::fs::read_dir(&outside).unwrap().next().is_none(), "nothing went outside");

    // A file put in the made folder since: undo leaves the folder and says so.
    std::fs::write(root.join("c/new.txt"), "n").unwrap();
    let left = changes::undo(&root, &done);
    assert!(root.join("y.txt").exists(), "{left:?}");
    assert_eq!(left.len(), 1, "{left:?}");
}

#[tokio::test]
async fn the_brief_comes_at_its_time_once_a_day() {
    let (app, d) = ready("brief");
    let f = d.join("inbox");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("meeting.md"), "周三 15:00 和设计评审").unwrap();
    folder(&app, &f, false);
    app.save_assistant_settings(&json!({ "briefAt": "" })).unwrap();
    app.assistant_tick().await.unwrap();
    assert!(app.db.latest_brief().unwrap().is_none(), "turned off, no brief");
    app.save_assistant_settings(&json!({ "briefAt": "00:00" })).unwrap();
    app.assistant_tick().await.unwrap();
    let brief = app.db.latest_brief().unwrap().unwrap();
    assert!(brief.text.starts_with("今日简报：") && brief.text.contains("meeting.md"), "{}", brief.text);
    app.assistant_tick().await.unwrap();
    assert_eq!(app.db.messages(0).unwrap().len(), 1, "once a day");

    // Deleted, it is gone from the list but not written again today; the log still says it was.
    assert!(app.drop_assistant_brief(&brief.id).unwrap());
    assert!(!app.drop_assistant_brief(&brief.id).unwrap(), "no brief to delete twice");
    app.assistant_tick().await.unwrap();
    assert!(app.db.latest_brief().unwrap().is_none(), "a deleted brief is not written again the same day");
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    assert!(view["briefs"].as_array().unwrap().is_empty(), "{view}");
    let row = &view["log"][0]["rows"][0];
    assert!(row["line"].as_str().unwrap().ends_with("（已删除）") && row["action"].is_null(), "{row}");
}

#[tokio::test]
async fn it_looks_over_what_came_in_at_the_interval_chosen() {
    let (app, d) = ready("organize-every");
    let f = d.join("inbox");
    std::fs::create_dir_all(&f).unwrap();
    let old = std::fs::File::create(f.join("old.md")).unwrap();
    old.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(5 * 3600)).unwrap();
    folder(&app, &f, false);
    app.save_assistant_settings(&json!({ "briefAt": "" })).unwrap();
    let start = app.cfg.layout.assistant_tmp().join("start.json");
    let minutes_ago = |m: i64| *app.assistant.organized.lock().unwrap() = Some(crate::util::now_ms() - m * 60 * 1000);

    // A day by default: not before.
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    assert_eq!(view["setup"]["organizeMinutes"], 1440);
    let labels: Vec<&str> =
        view["setup"]["organizeChoices"].as_array().unwrap().iter().map(|c| c["label"].as_str().unwrap()).collect();
    assert_eq!(
        labels,
        ["每 5 分钟", "每 10 分钟", "每 30 分钟", "每小时", "每 2 小时", "每 4 小时", "每 8 小时", "每天"]
    );
    minutes_ago(23 * 60);
    app.assistant_tick().await.unwrap();
    assert!(!start.exists(), "not before a day");
    for refused in [0, 3, 12, 2880] {
        assert!(
            app.save_assistant_settings(&json!({ "organizeMinutes": refused })).is_err(),
            "{refused}: only the listed choices"
        );
    }
    app.save_assistant_settings(&json!({ "organizeMinutes": 5 })).unwrap();
    app.assistant_tick().await.unwrap();
    assert!(!start.exists(), "the first wake is a whole interval after choosing it");

    // An interval later with nothing new since: collected, but no model call.
    minutes_ago(6);
    app.assistant_tick().await.unwrap();
    assert!(!start.exists(), "nothing new, no wake");
    // Something new: it looks it over, and writes no brief.
    std::fs::write(f.join("new.md"), "周五前回复王总的报价").unwrap();
    minutes_ago(6);
    app.assistant_tick().await.unwrap();
    let prompt = started(&app)["prompt"].as_str().unwrap().to_string();
    assert!(prompt.starts_with("整理一下新内容") && prompt.contains("不用写简报"), "{prompt}");
    assert!(app.db.messages(0).unwrap().is_empty(), "no brief, no message");
    std::fs::remove_file(&start).unwrap();
    app.assistant_tick().await.unwrap();
    assert!(!start.exists(), "not again before the next interval");

    // A failed look does not hold back the day's brief.
    app.assistant.failure.lock().unwrap().insert(super::work::Job::Organize, "模型不可用".into());
    app.save_assistant_settings(&json!({ "briefAt": "00:00" })).unwrap();
    app.assistant_tick().await.unwrap();
    assert!(app.db.latest_brief().unwrap().is_some(), "the brief is written after a failed look");
}

#[tokio::test]
async fn clearing_the_conversation_leaves_what_it_kept_and_sends_no_history() {
    let (app, _d) = ready("clear");
    say(&app, r#"call remember {"topic":"日程","text":"周五去上海"}"#).await;
    app.assistant_brief().await.unwrap();
    say(&app, "第二句").await;
    assert_eq!(started(&app)["history"].as_array().unwrap().len(), 3, "the earlier message, its reply and the brief");

    app.clear_assistant_messages().unwrap();
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    assert!(view["messages"].as_array().unwrap().is_empty(), "{view}");
    assert_eq!(view["briefs"].as_array().unwrap().len(), 1, "briefs are not the conversation");
    assert_eq!(app.db.assistant_memory().unwrap().len(), 1, "what it kept stays");
    say(&app, "重新开始").await;
    let history = started(&app)["history"].clone();
    assert!(
        history.as_array().unwrap().iter().all(|m| !m["text"].as_str().unwrap().contains("第二句")),
        "the cleared conversation is not sent again: {history}"
    );
}

#[tokio::test]
async fn forgetting_the_assistant_removes_everything_it_keeps() {
    let (app, d) = ready("forget");
    let f = d.join("docs");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("a.md"), "a").unwrap();
    folder(&app, &f, false);
    app.collect_assistant(SourceKind::ALL).await.unwrap();
    say(&app, r#"call remember {"topic":"t","text":"x"}"#).await;
    app.forget_assistant().unwrap();
    assert!(!app.cfg.layout.assistant_key().exists());
    assert!(app.db.list::<Source>().unwrap().is_empty());
    assert!(app.db.item_counts().unwrap().is_empty() && app.db.assistant_memory().unwrap().is_empty());
    assert!(app.db.messages(0).unwrap().is_empty() && app.db.log(10).unwrap().is_empty());
    assert_eq!(app.assistant_view(Lang::Zh, None).unwrap()["setup"]["step"], "model");
}

#[tokio::test]
async fn every_brief_is_kept_with_what_it_did_and_what_happened_after() {
    let (app, d) = ready("review");
    let f = d.join("notes");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("promise.md"), "答应小李周五前回复接口文档").unwrap();
    folder(&app, &f, false);
    app.assistant_brief().await.unwrap();
    let first = app.db.latest_brief().unwrap().unwrap();

    let view = app.assistant_view(Lang::Zh, None).unwrap();
    let b = &view["brief"];
    assert!(b["id"] == first.id.as_str() && b["title"] == "今天的简报", "{b}");
    assert_eq!(b["result"], "这份简报记了 1 条待办", "{b}");
    assert!(b["meta"].as_str().unwrap().contains("收进了 notes 1 条"), "{b}");
    assert!(view["messages"].as_array().unwrap().iter().all(|m| m["kind"] != "brief"), "briefs have their own place");

    // After it: the person adds something in the conversation and ticks the todo off.
    say(&app, r#"call remember {"topic":"日程","text":"下周三到周五在上海出差"}"#).await;
    let todo = app.db.todos(0).unwrap()[0].id.clone();
    app.edit_assistant_todo(&todo, Some(&json!({ "done": true }))).unwrap();
    let after = app.assistant_view(Lang::Zh, None).unwrap()["brief"]["after"].clone();
    let after: Vec<&str> = after.as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    assert_eq!(after, ["待办：记了 1 条，完成 1 条、还开着 0 条", "你在对话里补充了 1 件事：下周三到周五在上海出差"]);

    // A second brief: the list keeps both, and the first is still there to look back at.
    std::thread::sleep(std::time::Duration::from_millis(5));
    app.assistant_brief().await.unwrap();
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    assert_eq!(view["briefs"].as_array().unwrap().len(), 2);
    assert_ne!(view["brief"]["id"], first.id.as_str(), "the latest shows by default");
    let back = app.assistant_view(Lang::Zh, Some(&first.id)).unwrap()["brief"].clone();
    assert_eq!(back["id"], first.id.as_str(), "{back}");
    assert!(
        view["log"][0]["rows"].as_array().unwrap().iter().any(|r| r["action"] == "brief"),
        "the log names its briefs"
    );
}

#[tokio::test]
async fn trying_the_model_says_how_long_it_took() {
    let (app, _d) = ready("try");
    let r = app.test_assistant().await.unwrap();
    let took = r["took"].as_str().unwrap();
    assert!(took.starts_with("用时 ") && took.ends_with(" 秒") && took.contains('.'), "{r}");
    assert!(!r["reply"].as_str().unwrap().is_empty(), "{r}");
}

#[tokio::test]
async fn the_assistant_is_called_janus_until_the_person_names_it() {
    let (app, _d) = ready("name");
    let name = |app: &App| app.assistant_view(Lang::Zh, None).unwrap()["name"].clone();
    assert_eq!(name(&app), "Janus");
    app.save_assistant_settings(&json!({ "name": "  小周 " })).unwrap();
    assert_eq!(name(&app), "小周");
    assert_eq!(app.assistant_view(Lang::Zh, None).unwrap()["setup"]["name"], "小周", "the form gets what was saved");
    say(&app, "你好").await;
    assert!(started(&app)["system"].as_str().unwrap().contains("名字叫 小周"), "it knows its name");
    assert!(app.save_assistant_settings(&json!({ "name": "一".repeat(21) })).is_err(), "too long");
    app.save_assistant_settings(&json!({ "name": "" })).unwrap();
    assert_eq!(name(&app), "Janus", "emptied, it is Janus again");
}

/// The brief and organizing have different ends, and the tools each gets say so in code: the
/// brief reads and notes todos, organizing reads, keeps memory and proposes folder changes.
#[tokio::test]
async fn the_brief_finds_todos_and_organizing_keeps_memory() {
    use super::tools::definitions;
    use super::work::Job;
    let names = |job| -> Vec<String> {
        definitions(Lang::Zh, job, false)
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(Job::Brief), ["search_items", "read_item", "memory", "add_todo", "list_folder"]);
    assert_eq!(
        names(Job::Organize),
        ["search_items", "read_item", "memory", "remember", "forget", "list_folder", "propose_folder_changes"]
    );
    assert_eq!(names(Job::Reply).len(), 8);
    assert!(names(Job::Test).is_empty());
    // Only an answer to the person reaches the teams, even with a team it may see.
    let with_teams = |job| definitions(Lang::Zh, job, true).as_array().unwrap().len();
    assert_eq!(with_teams(Job::Reply), 14);
    assert_eq!(with_teams(Job::Brief), names(Job::Brief).len());
    assert_eq!(with_teams(Job::Organize), names(Job::Organize).len());
    assert_eq!(with_teams(Job::Judge), 0);

    // A tool outside the job is refused whatever the model was told, and nothing is kept.
    let (app, _d) = ready("purposes");
    let mut lookups = 0;
    let (text, error) = app
        .assistant_tool(
            Job::Brief,
            &mut lookups,
            "remember",
            &json!({ "topic": "偏好", "text": "喜欢早上开会" }),
            Lang::Zh,
        )
        .await;
    assert!(error && text.contains("remember"), "{text}");
    assert!(app.db.assistant_memory().unwrap().is_empty());
    let (_, error) =
        app.assistant_tool(Job::Organize, &mut lookups, "add_todo", &json!({ "text": "回复王总" }), Lang::Zh).await;
    assert!(error, "organizing notes no todos");
    let (_, error) =
        app.assistant_tool(Job::Brief, &mut lookups, "add_todo", &json!({ "text": "回复王总" }), Lang::Zh).await;
    assert!(!error, "the brief notes todos");

    // Writing the brief is not organizing: the next organizing wake keeps its time.
    *app.assistant.organized.lock().unwrap() = Some(1000);
    app.assistant_brief().await.unwrap();
    assert_eq!(*app.assistant.organized.lock().unwrap(), Some(1000));
}

/// Looking is limited, keeping is not: once a wake has looked its fill, it is told to keep what it
/// found, and keeping still works (it used to be blocked with the lookups, so nothing was kept).
#[tokio::test]
async fn a_wake_that_looked_its_fill_can_still_keep_what_it_found() {
    use super::work::Job;
    let (app, _d) = ready("lookups");
    let mut lookups = 0;
    for _ in 0..16 {
        assert!(!app.assistant_tool(Job::Reply, &mut lookups, "memory", &json!({}), Lang::Zh).await.1);
    }
    let (text, error) =
        app.assistant_tool(Job::Reply, &mut lookups, "search_items", &json!({ "words": "报价" }), Lang::Zh).await;
    assert!(error && text.contains("不要再查"), "{text}");
    for _ in 0..3 {
        let (text, error) = app
            .assistant_tool(
                Job::Reply,
                &mut lookups,
                "remember",
                &json!({ "topic": "身份", "text": "Janus 的作者" }),
                Lang::Zh,
            )
            .await;
        assert!(!error, "{text}");
    }
    assert!(
        !app.assistant_tool(Job::Reply, &mut lookups, "add_todo", &json!({ "text": "调研 Gmail" }), Lang::Zh).await.1
    );
}

/// Janus's own chats and team runs are read from Janus's records, first in a sessions source:
/// what the person said (a team's goal, then their messages), not what Janus told the agents, not
/// what they took back. Leaving one out takes its items with it.
#[tokio::test]
async fn janus_chats_and_teams_are_read_from_janus_records() {
    use crate::db::Event;
    use crate::status::RunKind;
    let (app, _d) = ready("janus-records");
    let said = |run: &str, seq: i64, actor: &str, kind: &str, data: Value| {
        let e = Event {
            run_id: run.into(),
            seq,
            ts: 1_000 + seq,
            kind: kind.into(),
            actor: actor.into(),
            to: Some("lead".into()),
            task: None,
            attempt: None,
            text: String::new(),
            data: Some(data),
        };
        app.db.insert_event(&e).unwrap();
    };
    app.db.insert_run("c1", RunKind::Chat, "周报怎么写", "/tmp/chat", &json!({}), 900).unwrap();
    said("c1", 1, "user", "user.message", json!({ "id": "m1", "text": "周报怎么写" }));
    said("c1", 2, "user", "user.message", json!({ "id": "m2", "text": "我习惯用表格，别写长段落" }));
    said("c1", 3, "user", "user.message", json!({ "id": "m3", "text": "删掉的那句" }));
    said("c1", 4, "user", "message.retracted", json!({ "id": "m3" }));
    let team = json!({ "workspace": { "id": "w1", "name": "官网" } });
    app.db.insert_run("g1", RunKind::Goal, "把结账页改成两步，周五前上线", "/work/site", &team, 800).unwrap();
    said("g1", 1, "user", "user.message", json!({ "id": "m4", "text": "/goal 把结账页改成两步（Janus 的包装）" }));
    said("g1", 2, "janus", "user.message", json!({ "id": "m5", "text": "Janus 给负责人的说明" }));
    said("g1", 3, "user", "user.message", json!({ "id": "m6", "text": "顺便把测试补上" }));

    let v = app.add_assistant_source(&json!({ "kind": "sessions", "records": [] })).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    assert_eq!(v["janus"], json!(["chats", "teams"]), "a new sessions source reads both");
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    let rows = &view["sources"][0]["janus"];
    assert_eq!(
        (rows[0]["label"].as_str(), rows[1]["label"].as_str(), rows[0]["on"].as_bool()),
        (Some("Janus 对话"), Some("Janus 团队"), Some(true))
    );
    assert_eq!(app.collect_assistant(SourceKind::ALL).await.unwrap()["new"], 2);
    let items = app.db.find_items(&[], None, 10).unwrap();
    let chat = items.iter().find(|i| i.title.starts_with("Janus 对话")).unwrap();
    assert!(chat.body.contains("我习惯用表格") && chat.body.contains("/tmp/chat"), "{}", chat.body);
    assert!(!chat.body.contains("删掉的那句"), "taken back: {}", chat.body);
    let goal = items.iter().find(|i| i.title.starts_with("Janus 团队")).unwrap();
    assert_eq!(goal.title, "Janus 团队 · 把结账页改成两步，周五前上线");
    assert!(goal.body.starts_with("Janus 团队 · 官网") && goal.body.contains("顺便把测试补上"), "{}", goal.body);
    for not in ["Janus 的包装", "Janus 给负责人的说明"] {
        assert!(!goal.body.contains(not), "{not} is not the person's words: {}", goal.body);
    }
    assert_eq!(app.collect_assistant(SourceKind::ALL).await.unwrap()["new"], 0, "nothing new, nothing written");
    said("c1", 5, "user", "user.message", json!({ "id": "m7", "text": "再加一张图" }));
    assert_eq!(app.collect_assistant(SourceKind::ALL).await.unwrap()["new"], 1, "the chat with something new");

    // Leaving the chats out takes their items; added back, they are listed first again.
    app.update_assistant_source(&id, &json!({ "janus": ["teams"] })).unwrap();
    let left = app.db.find_items(&[], None, 10).unwrap();
    assert_eq!(
        left.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
        ["Janus 团队 · 把结账页改成两步，周五前上线"]
    );
    let v = app.update_assistant_source(&id, &json!({ "janus": ["teams", "chats"] })).unwrap().unwrap();
    assert_eq!(v["janus"], json!(["chats", "teams"]));
    assert!(app.update_assistant_source(&id, &json!({ "janus": ["mail"] })).is_err(), "only Janus's own");
}

/// Saving the settings while the consent is withdrawn: the save reads and writes under `acting`
/// as the withdrawal does, so it never writes back the consent read before.
#[test]
fn a_save_does_not_bring_back_a_withdrawn_consent() {
    let (app, _d) = ready("save-consent");
    let held = app.assistant.acting.lock().unwrap();
    let saving = {
        let app = app.clone();
        std::thread::spawn(move || app.save_assistant_settings(&json!({ "name": "小周" })).is_ok())
    };
    let withdrawing = {
        let app = app.clone();
        std::thread::spawn(move || app.assistant_consent(&json!({ "agree": false })).is_ok())
    };
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!saving.is_finished() && !withdrawing.is_finished(), "both wait for the tool at work");
    drop(held);
    assert!(saving.join().unwrap() && withdrawing.join().unwrap());
    let s = app.assistant_settings().unwrap();
    assert!(s.consented_at.is_none() && s.name == "小周", "the name is saved and the consent stays withdrawn");
}

/// A tool its wake was stopped too late to stop: withdrawing consent or forgetting the assistant
/// waits for the tool at work, and a tool called after finds the consent gone and keeps nothing.
#[tokio::test]
async fn a_tool_after_the_consent_went_keeps_nothing() {
    use super::work::Job;
    let (app, _d) = ready("acting");
    let mut lookups = 0;
    let held = app.assistant.acting.lock().unwrap();
    let forgetting = {
        let app = app.clone();
        std::thread::spawn(move || app.forget_assistant().is_ok())
    };
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!forgetting.is_finished(), "forgetting waits for the tool at work");
    drop(held);
    assert!(forgetting.join().unwrap());
    let (text, error) =
        app.assistant_tool(Job::Reply, &mut lookups, "add_todo", &json!({ "text": "回复王总" }), Lang::Zh).await;
    assert!(error && text.contains("同意已经撤回"), "{text}");
    assert!(app.db.todos(0).unwrap().is_empty(), "nothing kept after the assistant was forgotten");

    let (app, _d) = ready("acting-consent");
    app.assistant_consent(&json!({ "agree": false })).unwrap();
    let (_, error) = app
        .assistant_tool(Job::Reply, &mut lookups, "remember", &json!({ "topic": "偏好", "text": "早上开会" }), Lang::Zh)
        .await;
    assert!(error);
    assert!(app.db.assistant_memory().unwrap().is_empty(), "nothing kept after the consent was withdrawn");
}

#[tokio::test]
async fn a_picture_goes_with_its_own_message_only_and_stays_until_the_conversation_is_cleared() {
    use base64::Engine;
    let (app, _d) = ready("pictures");
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    let data = base64::engine::general_purpose::STANDARD.encode(&png);
    let not_png = base64::engine::general_purpose::STANDARD.encode(b"hello");

    // One picture refused refuses the message: nothing kept, no wake.
    let refused =
        app.assistant_message(&json!({ "text": "看看", "images": [{ "data": data }, { "data": not_png }] })).await;
    assert!(refused.unwrap_err().to_string().contains("第 2 张"));
    assert!(app.db.messages(0).unwrap().is_empty() && !app.cfg.layout.assistant_images().exists());

    // A picture alone is a message; the model is shown it, the prompt says it came.
    app.assistant_message(&json!({ "text": "", "images": [{ "data": data, "name": "截图.png" }] })).await.unwrap();
    let s = started(&app);
    assert_eq!(s["images"], json!([{ "type": "image", "mimeType": "image/png", "data": data }]));
    assert_eq!(s["prompt"], "[图片 1 张]");
    let said = app.db.messages(0).unwrap()[0].clone();
    let view = app.assistant_view(Lang::Zh, None).unwrap();
    assert_eq!(
        view["messages"][0]["images"],
        json!([{ "url": format!("/api/assistant/images/{}/1", said.id), "mimeType": "image/png", "size": png.len() }])
    );
    assert_eq!(app.assistant_image(&said.id, 1).unwrap(), Some(("image/png", png)));
    assert_eq!(app.assistant_image(&said.id, 2).unwrap(), None, "only the pictures the message has");
    assert_eq!(app.assistant_image(&said.id, 0).unwrap(), None);
    assert_eq!(app.assistant_image("u-none", 1).unwrap(), None);

    // The next answer names it in the history and does not send it again.
    say(&app, "它是什么").await;
    let s = started(&app);
    assert_eq!(s["images"], json!([]));
    assert!(s["history"].to_string().contains("[图片 1 张]"), "{}", s["history"]);

    app.clear_assistant_messages().unwrap();
    assert!(!app.cfg.layout.assistant_images().exists(), "cleared with the conversation");
    assert_eq!(app.assistant_image(&said.id, 1).unwrap(), None);
}
