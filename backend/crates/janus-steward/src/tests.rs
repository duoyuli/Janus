//! The steward: setting it up, collecting, its wakes (with a stand-in sidecar,
//! `testdata/fake_pi.py`), and what it may and may not do to a folder.

use crate::Steward;
use crate::store::wiki::FollowUpState;
use crate::store::wiki::WikiDb;
use crate::testkit::steward as test_app;
use crate::testkit::{idle, typed};
use crate::*;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::{RecordKind, SoloKind};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Each body the steward's routes take is read as its type: a field of the wrong type, or one that
/// must be there missing, is refused with 400 and changes nothing (a follow-up sent `{}` used to
/// be ticked off); the right one goes through.
#[tokio::test]
async fn a_body_of_the_wrong_shape_is_refused() {
    let (app, _d) = ready("bodies");
    say(&app, r#"call add_follow_up {"text":"回复王总"}"#).await;
    let f = app.k.db.follow_ups(0).unwrap()[0].id.clone();
    let base = janus_kernel::testkit::serve(crate::api::routes().with_state(app.clone()), app.k.clone()).await;
    let send = |method: reqwest::Method, path: &str, body: Value| {
        let req = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .request(method, format!("{base}{path}"))
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body.to_string());
        async move {
            let r = req.send().await.unwrap();
            (r.status(), r.text().await.unwrap())
        }
    };
    let before = serde_json::to_value(app.steward_settings().unwrap()).unwrap();
    use reqwest::Method as M;
    let tick = format!("/api/steward/follow-ups/{f}");
    let pass = format!("/api/steward/follow-ups/{f}/send");
    for (m, path, body) in [
        (M::PUT, "/api/steward/settings", json!({ "briefWechat": "yes" })),
        (M::PUT, "/api/steward/settings", json!({ "organizeMinutes": "30" })),
        (M::PUT, "/api/steward/settings", json!({ "revisitAt": 180 })),
        (M::PUT, "/api/steward/settings", json!({ "autoDispatch": { "ws": "always" } })),
        // The switch of what it may do in a project, gone since.
        (M::PUT, "/api/steward/settings", json!({ "projects": { "ws": true } })),
        (M::POST, "/api/steward/consent", json!({})),
        (M::POST, "/api/steward/messages", json!({ "text": 1 })),
        (M::POST, "/api/steward/sources", json!({ "kind": "mail" })),
        (M::PUT, "/api/steward/sources/s1", json!({ "enabled": "no" })),
        (M::PUT, "/api/steward/sources/s1", json!({ "every": "10m" })),
        (M::POST, "/api/steward/dispatches/d1/send", json!({ "goal": 1 })),
        (M::PUT, "/api/steward/wiki/page", json!({ "text": "x" })),
        (M::POST, "/api/steward/wiki/page/restore", json!({ "name": "我" })),
        (M::PUT, &tick, json!({})),
        (M::POST, &pass, json!({ "who": { "employee": "ada" } })),
        (M::POST, &pass, json!({ "goal": "x", "team": "ws" })),
        (M::POST, "/api/steward/dispatches/d1/send", json!({ "agent": "codex-1" })),
    ] {
        let (status, text) = send(m, path, body).await;
        assert_eq!(status, reqwest::StatusCode::BAD_REQUEST, "{path}: {text}");
        assert!(text.contains("请求体的内容不对"), "{path}: {text}");
    }
    assert_eq!(serde_json::to_value(app.steward_settings().unwrap()).unwrap(), before, "nothing changed");
    assert!(app.k.db.follow_up(&f).unwrap().unwrap().is_open(), "still open");
    let (status, text) = send(M::PUT, &tick, json!({ "state": "done" })).await;
    assert!(status.is_success(), "{text}");
    assert_eq!(app.k.db.follow_up(&f).unwrap().unwrap().state(), FollowUpState::Done);
    let (status, text) = send(M::PUT, "/api/steward/settings", json!({ "name": "小管" })).await;
    assert!(status.is_success(), "{text}");
    assert_eq!(app.steward_settings().unwrap().name, "小管");
}

/// Every follow-up row of view `view`: the open ones, then those settled.
pub(crate) fn follow_up_rows(view: &Value) -> Vec<Value> {
    let f = &view["followUps"];
    f["open"].as_array().unwrap().iter().chain(f["settled"].as_array().unwrap()).cloned().collect()
}

pub(super) fn dir(name: &str) -> PathBuf {
    janus_base::testkit::scratch::dir(&format!("steward-{name}"))
}

/// An app with the stand-in sidecar installed.
fn app(name: &str) -> (Arc<Steward>, PathBuf) {
    let d = dir(name);
    let app = test_app(&d.join("home"));
    crate::testkit::stand_in_sidecar(&app);
    (app, d)
}

/// An app set up the way the app's setup sheet leaves it: model, key, consent.
impl crate::agent::work::Wake {
    /// This wake, now doing `job`: a test calls tools of several jobs in one wake.
    fn with(&mut self, job: crate::agent::work::Job) -> &mut Self {
        if self.job() != job {
            self.task = crate::agent::work::Task::of(job);
        }
        self
    }
}

/// The record directories sessions source `id` reads.
fn records_of(app: &Steward, id: &str) -> Vec<Records> {
    match app.k.db.get::<Source>(id).unwrap().unwrap().reads {
        crate::Reads::Sessions { records, .. } => records,
        _ => panic!("not a sessions source"),
    }
}

pub(super) fn ready(name: &str) -> (Arc<Steward>, PathBuf) {
    let (app, d) = app(name);
    crate::testkit::set_up(&app, json!({}));
    (app, d)
}

/// A source's default name is not stored: the view writes it in the language asked for; a name
/// the person gives is theirs in every language.
#[test]
fn a_source_s_default_name_follows_the_language() {
    let (app, d) = ready("source-names");
    let sessions =
        app.add_steward_source(typed(json!({ "kind": "sessions" }))).unwrap()["id"].as_str().unwrap().to_string();
    let notes = d.join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    folder(&app, &notes);
    assert!(app.k.db.list::<Source>().unwrap().iter().all(|s| s.name.is_empty()), "nothing stored");
    let names = |l: Lang| -> Vec<String> {
        let v = app.steward_view(l, None).unwrap();
        v["sources"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap().to_string()).collect()
    };
    assert_eq!(names(Lang::Zh), ["Agent 会话", "notes"]);
    assert_eq!(names(Lang::En), ["Agent sessions", "notes"]);
    app.update_steward_source(&sessions, typed(json!({ "name": "我的会话" }))).unwrap();
    assert_eq!(names(Lang::En), ["我的会话", "notes"]);
}

pub(super) fn folder(app: &Steward, path: &Path) -> String {
    let v = app.add_steward_source(typed(json!({ "kind": "folder", "path": path }))).unwrap();
    v["id"].as_str().unwrap().to_string()
}

/// What the stand-in sidecar was started with last.
pub(super) fn started(app: &Steward) -> Value {
    serde_json::from_str(&std::fs::read_to_string(app.k.cfg.layout.steward_tmp().join("start.json")).unwrap()).unwrap()
}

/// Write `text` to the steward and wait for its answer and for its run to end (the answer comes
/// back as soon as it is kept): the answer.
pub(super) async fn say(app: &Arc<Steward>, text: &str) -> String {
    app.steward_message(typed(json!({ "text": text }))).await.unwrap();
    idle(app).await;
    app.k.db.messages(0).unwrap().last().unwrap().text.clone()
}

/// Wait until the steward is at `job`, in either lane.
pub(super) async fn until_doing(app: &Steward, job: crate::agent::work::Job) {
    for _ in 0..500 {
        if app.state.doing.lock().unwrap().at(job) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the steward is at {:?}, not {job:?}", app.state.doing.lock().unwrap());
}

/// The steward's settings are the one row of their kind; a row that cannot be read is an error,
/// not the defaults it would have been read as.
#[test]
fn settings_that_cannot_be_read_are_not_taken_for_the_defaults() {
    let (app, _d) = app("settings-unreadable");
    assert_eq!(app.steward_settings().unwrap().name, "", "the defaults before any save");
    app.save_steward_settings(typed(json!({ "name": "小管" }))).unwrap();
    assert_eq!(app.steward_settings().unwrap().name, "小管");
    app.k
        .db
        .conn()
        .execute_batch("UPDATE configs SET data = json_set(data, '$.name', 1) WHERE kind = 'steward'")
        .unwrap();
    assert!(app.steward_settings().is_err());
}

#[test]
fn setting_up_goes_model_then_consent_then_sources_and_the_key_stays_secret() {
    let (app, _d) = app("setup");
    let step = |app: &Steward| app.steward_view(Lang::Zh, None).unwrap()["setup"]["step"].clone();
    assert_eq!(step(&app), "model");
    let steps = app.steward_view(Lang::En, None).unwrap()["setup"]["steps"].clone();
    assert_eq!(
        steps,
        json!([
            { "id": "model", "label": "Pick a model" },
            { "id": "consent", "label": "Consent" },
            { "id": "sources", "label": "Add sources" },
        ]),
        "the steps and their words come from the server"
    );
    let brief_at = |app: &Steward| app.steward_view(Lang::Zh, None).unwrap()["setup"]["briefAt"].clone();
    assert_eq!(brief_at(&app), "08:30", "a brief every morning unless the person changes it");
    app.save_steward_settings(typed(json!({ "model": "gpt-x", "key": "sk-very-secret-value" }))).unwrap();
    assert_eq!(brief_at(&app), "08:30", "saving the model keeps the brief's time");
    assert_eq!(step(&app), "consent");
    app.steward_consent(typed(json!({ "agree": true }))).unwrap();
    assert_eq!(step(&app), "sources");
    folder(&app, &dir("setup-folder"));
    assert_eq!(step(&app), Value::Null);

    let view = app.steward_view(Lang::Zh, None).unwrap().to_string();
    assert!(!view.contains("sk-very-secret-value"), "the view never carries the key");
    let row = app.k.db.get_config(janus_store::ConfigKind::Steward, "app").unwrap().unwrap();
    assert!(!row.to_string().contains("sk-very-secret-value"), "nor does the database");
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(app.k.cfg.layout.steward_key()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    assert!(app.save_steward_settings(typed(json!({ "baseUrl": "ftp://x" }))).is_err());
    assert!(app.save_steward_settings(typed(json!({ "briefAt": "25:00" }))).is_err());
    let unknown = serde_json::from_value::<SettingsAsk>(json!({ "api": "openai-compatible" }));
    assert!(unknown.is_err(), "an unknown format is refused");
    app.save_steward_settings(typed(json!({ "briefAt": "" }))).unwrap();
    assert_eq!(brief_at(&app), "", "turned off, it stays off");
    app.save_steward_settings(typed(json!({ "key": "" }))).unwrap();
    assert!(!app.k.cfg.layout.steward_key().exists(), "an emptied key is removed");
}

#[tokio::test]
async fn nothing_is_read_or_sent_before_the_person_consents() {
    let (app, d) = app("consent");
    app.save_steward_settings(typed(json!({ "model": "m", "key": "k" }))).unwrap();
    let f = d.join("docs");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("a.md"), "hello").unwrap();
    folder(&app, &f);
    assert!(app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.is_err());
    assert!(app.steward_message(typed(json!({ "text": "hi" }))).await.is_err());
    assert_eq!(app.k.db.item_counts(0, i64::MAX).unwrap().len(), 0);
    assert!(!app.k.cfg.layout.steward_tmp().join("start.json").exists(), "no wake happened");

    app.steward_consent(typed(json!({ "agree": true }))).unwrap();
    app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    assert_eq!(app.k.db.item_counts(0, i64::MAX).unwrap().values().sum::<i64>(), 1);
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    assert!(
        app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.is_err(),
        "withdrawn consent stops collecting"
    );
}

/// A look that finds nothing new still moves the time the page shows ("收集", "看过一遍"): the
/// app is told once that minute changes, or its page keeps the time of an earlier look.
#[tokio::test]
async fn a_look_with_nothing_new_tells_the_app_once_its_minute_changes() {
    let (app, d) = ready("look-minute");
    let f = d.join("notes");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("a.md"), "x").unwrap();
    let id = folder(&app, &f);
    app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    app.state.collected.lock().unwrap().get_mut(&id).unwrap().at -= 60_000;
    let mut heard = app.k.changes.subscribe();
    assert_eq!(app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap()["new"], 0);
    assert!(matches!(heard.try_recv(), Ok(janus_kernel::Change::Steward)), "the shown time moved");

    let at = |ms: i64, error: Option<&str>| sources::Collected {
        at: ms,
        outcome: match error {
            None => sources::Outcome::Went,
            Some(e) => sources::Outcome::Failed {
                error: std::sync::Arc::new(anyhow::anyhow!("{e}")),
                fault: connectors::Fault::Down,
            },
        },
    };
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
    std::fs::write(f.join("work/plan.md"), "季度计划：先做管家").unwrap();
    std::fs::write(f.join("photo.jpg"), [0u8; 2048]).unwrap();
    std::fs::write(f.join(".secret"), "x").unwrap();
    std::fs::write(f.join("work/.hidden/a.md"), "x").unwrap();
    std::fs::write(f.join("node_modules/x/i.js"), "x").unwrap();
    let id = folder(&app, &f);
    let got = app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    assert_eq!((got["new"].as_i64(), got["note"].as_str()), (Some(2), Some("收进 2 条新内容")));
    let items = app.k.db.find_items("", None, 10).unwrap();
    let plan = items.iter().find(|i| i.key == "work/plan.md").unwrap();
    assert!(plan.body.contains("季度计划"), "a text file's beginning is kept");
    let photo = items.iter().find(|i| i.key == "photo.jpg").unwrap();
    assert!(photo.body.contains("2 KB") && !photo.body.contains('\0'));

    let again = app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    assert_eq!(
        (again["new"].as_i64(), again["note"].as_str()),
        (Some(0), Some("没有新内容")),
        "nothing changed, nothing new"
    );
    std::fs::remove_file(f.join("photo.jpg")).unwrap();
    app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    assert_eq!(app.k.db.item_keys(&id).unwrap().len(), 1, "a file gone from the folder is dropped");

    std::fs::remove_dir_all(&f).unwrap();
    app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let problem = &view["sources"][0]["problem"];
    assert!(problem["title"].as_str().unwrap().contains("不存在"), "{view}");
    assert_eq!(view["sources"][0]["line"], problem["title"], "the card's line says it too");
}

#[tokio::test]
async fn a_folder_past_the_most_it_reads_keeps_what_it_did_not_get_to() {
    let (app, d) = ready("big-folder");
    let f = d.join("big");
    std::fs::create_dir_all(&f).unwrap();
    for n in 0..3000 {
        std::fs::write(f.join(format!("b{n:04}.txt")), "").unwrap();
    }
    let id = folder(&app, &f);
    app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    assert_eq!(app.k.db.item_keys(&id).unwrap().len(), 3000);
    // One more, first by name: the last by name is not read now, and is not taken for removed.
    std::fs::write(f.join("a.txt"), "").unwrap();
    app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    let keys = app.k.db.item_keys(&id).unwrap();
    assert_eq!(keys.len(), 3001);
    assert!(keys.contains_key("a.txt") && keys.contains_key("b2999.txt"));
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
        json!({ "type": "message", "message": { "role": "system", "content": "You are an expert coding steward" } }),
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
        .add_steward_source(typed(json!({
            "kind": "sessions",
            "records": [
                { "of": "claude", "path": d.join("claude/projects") },
                { "of": "codex", "path": d.join("codex/sessions") },
                { "of": "pi", "path": d.join("pi/agent") },
            ],
        })))
        .unwrap();
    assert_eq!(v["records"][2]["path"], json!(d.join("pi/agent/sessions")), "Pi's own directory reads its sessions");
    assert_eq!(app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap()["new"], 3);
    let items = app.k.db.find_items("", None, 10).unwrap();
    let c = items.iter().find(|i| i.title.starts_with("Claude Code")).unwrap();
    assert!(c.body.contains("/Users/me/shop") && c.body.contains("结账页") && c.body.contains("顺便把测试补上"));
    for not in ["好的，我来改", "npm test passed", "/clear", "system-reminder", "subagent prompt"] {
        assert!(!c.body.contains(not), "{not} is not the person's words: {}", c.body);
    }
    let x = items.iter().find(|i| i.title.starts_with("Codex")).unwrap();
    assert!(x.body.contains("/Users/me/blog") && x.body.contains("Rust 异步") && !x.body.contains("draft"));
    let p = items.iter().find(|i| i.title.starts_with("Pi")).unwrap();
    assert!(p.body.contains("/Users/me/notes") && p.body.contains("周报整理成表格"), "{}", p.body);
    for not in ["expert coding steward", "整理好了", "wrote table.md", "派来的任务"] {
        assert!(!p.body.contains(not), "{not} is not the person's words: {}", p.body);
    }
    // The app names each folder's agent and the agents a folder can be added for.
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let agents: Vec<&str> =
        view["sources"][0]["records"].as_array().unwrap().iter().map(|r| r["agent"].as_str().unwrap()).collect();
    assert_eq!(agents, ["Claude Code", "Codex", "Pi"], "{view}");
    // The page in four parts: this Mac holds the sessions source, whose entry in the add menu
    // takes another account's folder onto it; Apple's apps hold nothing yet and offer them all.
    let parts = view["setup"]["parts"].as_array().unwrap();
    let titles: Vec<&str> = parts.iter().map(|p| p["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["这台 Mac", "Apple 应用", "账号", "服务"]);
    let id = v["id"].as_str().unwrap();
    assert_eq!(parts[0]["sources"], json!([id]));
    let mac = &parts[0]["items"];
    let row = |i: usize| {
        (
            mac[i]["kind"].as_str().unwrap(),
            mac[i]["sub"].as_str().unwrap(),
            mac[i]["added"] == true,
            mac[i]["source"].as_str(),
        )
    };
    assert_eq!(
        [row(0), row(1)],
        [("folder", "读里面的文件", false, None), ("sessions", "加另一个账号的目录…", false, Some(id))],
        "{view}"
    );
    assert!(parts[0]["hint"].is_null(), "nothing of this Mac's is left to offer");
    let apple = &parts[1];
    assert_eq!(apple["hint"], "还没有。加");
    assert!(apple["items"].as_array().unwrap().iter().all(|i| i["suggest"] == true && i["added"] == false));
    assert_eq!(apple["items"][0]["kind"], "notifications", "notifications sit with Apple's apps");
}

#[tokio::test]
async fn session_folders_can_be_another_profiles_and_a_removed_one_takes_its_items() {
    let (app, d) = ready("profiles");
    // Nothing at the usual places: the source starts with no folder.
    let empty =
        app.add_steward_source(typed(json!({ "kind": "sessions" }))).unwrap()["id"].as_str().unwrap().to_string();
    assert!(records_of(&app, &empty).is_empty());
    // There is one sessions source: another folder is added on it, not as a second source.
    let err = app.add_steward_source(typed(json!({ "kind": "sessions" }))).unwrap_err();
    assert!(err.to_string().contains("已经有一个 Agent 会话信息源了"), "{err}");
    app.remove_steward_source(&empty).unwrap();
    // Where an agent keeps its sessions is there, a new source reads it.
    let pi = app.k.cfg.host_home.join(".pi/agent/sessions");
    std::fs::create_dir_all(&pi).unwrap();
    let usual = app.add_steward_source(typed(json!({ "kind": "sessions" }))).unwrap();
    assert_eq!(usual["records"], json!([{ "of": "pi", "path": pi }]), "{usual}");
    let id = usual["id"].as_str().unwrap().to_string();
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
    app.update_steward_source(&id, typed(json!({ "records": records }))).unwrap();
    assert_eq!(
        records_of(&app, &id),
        vec![
            Records {
                of: janus_agents::kinds::AgentKind::Claude,
                path: work.join("projects").to_string_lossy().into_owned()
            },
            Records {
                of: janus_agents::kinds::AgentKind::Codex,
                path: d.join("codex-home/sessions").to_string_lossy().into_owned()
            },
        ],
        "a profile's directory reads the records inside it, once"
    );
    assert_eq!(app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap()["new"], 2);

    let missing = json!({ "records": [{ "of": "claude", "path": d.join("nowhere") }] });
    let err = app.update_steward_source(&id, typed(missing.clone())).unwrap_err();
    assert!(format!("{err:#}").contains("不存在"), "{err:#}");
    assert_eq!(records_of(&app, &id).len(), 2, "a refused change keeps the folders");

    app.update_steward_source(&id, typed(json!({ "records": [{ "of": "codex", "path": d.join("codex-home") }] })))
        .unwrap();
    let left = app.k.db.find_items("", None, 10).unwrap();
    assert!(left.len() == 1 && left[0].body.contains("另一个账号"), "the removed folder's items go: {left:?}");
}

#[tokio::test]
async fn a_picked_folder_finds_whose_sessions_it_holds() {
    let (app, d) = ready("picked");
    let id = app.add_steward_source(typed(json!({ "kind": "sessions" }))).unwrap()["id"].as_str().unwrap().to_string();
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
        app.update_steward_source(&id, typed(json!({ "records": records })))
    };
    picked(&["root-claude", "root-codex", "root-pi", "records-only/sessions", "new/.pi"]).unwrap();
    let found: Vec<(String, String)> = records_of(&app, &id)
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
    assert_eq!(records_of(&app, &id).len(), 5, "a folder of no agent's is refused");
}

#[tokio::test]
async fn the_settings_name_each_format_by_its_path_and_the_sidecar_gets_the_one_chosen() {
    let (app, _d) = ready("formats");
    let apis = app.steward_view(Lang::Zh, None).unwrap()["setup"]["apis"].clone();
    let labels: Vec<(&str, &str)> =
        apis.as_array().unwrap().iter().map(|a| (a["api"].as_str().unwrap(), a["label"].as_str().unwrap())).collect();
    assert_eq!(
        labels,
        [
            ("openai", "OpenAI Chat Completions（/chat/completions）"),
            ("openai_responses", "OpenAI Responses（/responses）"),
            ("anthropic", "Anthropic Messages（/v1/messages）"),
        ]
    );
    assert!(apis[1]["detail"].as_str().unwrap().contains("https://api.openai.com/v1"), "{}", apis[1]["detail"]);

    app.save_steward_settings(typed(json!({ "api": "openai_responses", "baseUrl": "" }))).unwrap();
    assert_eq!(say(&app, "你好").await, "收到");
    let s = started(&app);
    assert_eq!(
        (s["api"].as_str(), s["baseUrl"].as_str()),
        (Some("openai_responses"), Some("https://api.openai.com/v1")),
        "an empty address goes as the provider's own"
    );
    app.save_steward_settings(typed(json!({ "api": "anthropic" }))).unwrap();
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
            "wiki_pages",
            "read_page",
            "wiki_search",
            "edit_page",
            "add_follow_up",
            "update_follow_up",
            "close_follow_up",
            "overview",
            "list_projects",
            "list_people",
            "run_status",
            "dispatch",
            "tell_run",
            "answer_run",
            "stop_run",
            "retry_run",
            "wake_loop",
            "shell"
        ]
    );

    say(&app, "第二句").await;
    let history = started(&app)["history"].clone();
    assert_eq!(history[0]["text"], "你好");
    assert_eq!(history[1]["role"], "assistant");

    let reply = say(&app, "call propose_folder_changes {}").await;
    assert!(reply.contains("没有这个工具"), "{reply}");
    app.steward_message(typed(json!({ "text": "fail 模型不可用" }))).await.unwrap_err();
    let failure = app.steward_view(Lang::Zh, None).unwrap()["failure"].to_string();
    assert!(failure.contains("回你的消息没做成：") && failure.contains("模型不可用"), "{failure}");
    // A brief that failed earlier is not taken for the answer that failed later, nor the other way.
    let earlier = crate::Failure {
        at: janus_base::util::now_ms() - 60_000,
        error: std::sync::Arc::new(anyhow::anyhow!("404 page not found")),
    };
    app.state.failure.lock().unwrap().insert(crate::agent::work::Job::Brief, earlier);
    let failure = app.steward_view(Lang::Zh, None).unwrap()["failure"].to_string();
    assert!(failure.contains("回你的消息没做成") && !failure.contains("404"), "the newest: {failure}");
    app.state.failure.lock().unwrap().remove(&crate::agent::work::Job::Reply);
    let failure = app.steward_view(Lang::Zh, None).unwrap()["failure"].to_string();
    assert!(failure.contains("写简报没做成：404"), "the brief's, named as the brief's: {failure}");
    // An answer that goes well writes no brief: the brief's stays until one is written.
    say(&app, "好了吗").await;
    let failure = app.steward_view(Lang::Zh, None).unwrap()["failure"].to_string();
    assert!(failure.contains("写简报没做成：404"), "{failure}");
    app.steward_brief().await.unwrap();
    assert!(app.steward_view(Lang::Zh, None).unwrap()["failure"].is_null());
    assert!(!app.steward_view(Lang::Zh, None).unwrap().to_string().contains("sk-secret-key-123"));
}

#[tokio::test]
async fn a_follow_up_is_done_then_reported_and_can_be_taken_back() {
    let (app, _d) = ready("follow-up");
    say(&app, r#"call add_follow_up {"text":"周五前回复王总的报价","due":"2026-12-05"}"#).await;
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["followUps"]["open"][0]["text"], "周五前回复王总的报价");
    // The reply says what it kept, right under it.
    let reply = view["messages"].as_array().unwrap().iter().find(|m| m["kind"] == "reply").unwrap();
    let kept = &reply["kept"][0];
    assert!(kept["label"] == "跟进" && kept["text"] == "周五前回复王总的报价" && kept["canUndo"] == true, "{view}");
    app.undo_steward(kept["id"].as_str().unwrap()).await.unwrap();
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert!(view["followUps"]["open"].as_array().unwrap().is_empty(), "{view}");
    // Taken back, as from the follow-ups page: not one to follow up, so not noted again.
    assert_eq!(view["followUps"]["settled"][0]["closed"], "撤销了：不算跟进");
    let again = say(&app, r#"call add_follow_up {"text":"周五前回复王总的报价"}"#).await;
    assert!(again.contains("用户撤销或删掉过这一条"), "{again}");
}

/// The person ticks a follow-up off as the steward closes it, both having read it open: the one
/// that comes second finds it no longer as it read it, and changes nothing.
#[tokio::test]
async fn a_follow_up_settled_twice_at_once_keeps_the_first() {
    use crate::store::wiki::Standing;
    let (app, _d) = ready("follow-up-race");
    say(&app, r#"call add_follow_up {"text":"给王总发报价"}"#).await;
    let read = app.k.db.follow_ups(0).unwrap().remove(0);
    app.mark_follow_up(&read.id, Some(FollowUpState::Done)).unwrap();
    let closed = Standing::Closed { at: 1, why: "已经发了".into() };
    assert!(!app.k.db.settle_follow_up(&read.id, read.state(), &closed).unwrap());
    assert_eq!(app.k.db.follow_up(&read.id).unwrap().unwrap().state(), FollowUpState::Done);
    let again = say(&app, &format!(r#"call close_follow_up {{"id":"{}","why":"已经发了"}}"#, read.id)).await;
    assert!(again.contains("已经关掉了"), "{again}");
}

/// What the person settles stays settled: marked done, taken back (not one to follow up) or
/// deleted, a follow-up is not reminded of, not in the brief's materials, listed to the steward
/// as settled, and not noted again; a deleted one is in no list. One opened again is open.
#[tokio::test]
async fn what_the_person_settles_stays_settled() {
    let (app, _d) = ready("follow-up-settled");
    say(&app, "call add_follow_up {\"text\":\"给王总发报价\"}\ncall add_follow_up {\"text\":\"参加周会\"}\ncall add_follow_up {\"text\":\"回复广告邮件\"}").await;
    let id = |text: &str| app.k.db.follow_ups(0).unwrap().into_iter().find(|f| f.text == text).unwrap().id;
    let (done, dismissed, deleted) = (id("给王总发报价"), id("参加周会"), id("回复广告邮件"));
    // All three due an hour ago, after they were noted: each would be reminded of.
    let now = janus_base::util::now_ms();
    for f in [&done, &dismissed, &deleted] {
        app.k
            .db
            .conn()
            .execute(
                "UPDATE steward_follow_ups SET created_at = ?2, due = ?3 WHERE id = ?1",
                rusqlite::params![f, now - 7_200_000, now - 3_600_000],
            )
            .unwrap();
    }
    assert!(app.brief_materials(0, Lang::Zh).unwrap().contains("记了：给王总发报价"), "noted, so far");

    app.mark_follow_up(&done, Some(FollowUpState::Done)).unwrap();
    app.mark_follow_up(&dismissed, Some(FollowUpState::Dismissed)).unwrap();
    app.mark_follow_up(&deleted, None).unwrap();
    assert!(app.mark_follow_up(&done, Some(FollowUpState::Closed)).is_err(), "the steward's to close");
    assert!(app.mark_follow_up(&deleted, Some(FollowUpState::Open)).is_err(), "deleted is gone");

    app.remind_due_follow_ups().unwrap();
    assert!(app.k.db.messages(0).unwrap().iter().all(|m| m.kind != crate::store::MessageKind::Due), "no reminder");
    let materials = app.brief_materials(0, Lang::Zh).unwrap();
    for text in ["给王总发报价", "参加周会", "回复广告邮件"] {
        assert!(!materials.contains(text), "{text} is not brought up: {materials}");
    }

    let view = app.steward_view(Lang::Zh, None).unwrap();
    let f = &view["followUps"];
    assert!(f["open"].as_array().unwrap().is_empty() && f["line"] == "没有要跟进的", "{f}");
    let settled: Vec<(&str, &str)> = f["settled"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["text"].as_str().unwrap(), r["state"].as_str().unwrap()))
        .collect();
    assert_eq!(settled.len(), 2, "the deleted one is in no list: {settled:?}");
    assert!(settled.contains(&("给王总发报价", "done")) && settled.contains(&("参加周会", "dismissed")), "{settled:?}");

    // The steward sees what the person settled, and cannot note it again.
    say(&app, "你好").await;
    let system = started(&app)["system"].as_str().unwrap().to_string();
    assert!(
        system.contains("最近处理过的跟进")
            && system.contains("- 参加周会（用户撤销了，不算跟进）")
            && system.contains("- 回复广告邮件（用户删掉了）"),
        "{system}"
    );
    for text in ["参加周会", "回复广告邮件", "给王总发报价"] {
        let again = say(&app, &format!("call add_follow_up {{\"text\":\"{text}\"}}")).await;
        assert!(again.contains("不要再记"), "{text}: {again}");
    }
    assert_eq!(app.k.db.follow_ups(0).unwrap().len(), 2, "nothing new noted");

    // Opened again, it is open: listed and on the button's line.
    app.mark_follow_up(&dismissed, Some(FollowUpState::Open)).unwrap();
    let f = app.steward_view(Lang::Zh, None).unwrap()["followUps"].clone();
    assert!(f["open"][0]["text"] == "参加周会" && f["open"][0]["closed"].is_null(), "{f}");
    assert_eq!(f["line"], "1 条要跟进 · 1 条过期");
}

/// What came in later keeps the follow-ups true: the steward closes one that is done and changes
/// one whose time moved, each with its grounds, shown and undone like what it noted.
#[tokio::test]
async fn the_steward_closes_and_changes_follow_ups_and_both_undo() {
    let (app, _d) = ready("follow-up-keep");
    say(&app, "call add_follow_up {\"text\":\"周五前回复王总的报价\"}\ncall add_follow_up {\"text\":\"周三前把接口文档发给小李\",\"due\":\"2099-01-07\"}").await;
    let rows = |app: &Steward| follow_up_rows(&app.steward_view(Lang::Zh, None).unwrap());
    let id = |app: &Steward, text: &str| {
        rows(app).iter().find(|f| f["text"] == text).unwrap()["id"].as_str().unwrap().to_string()
    };
    let (quote, docs) = (id(&app, "周五前回复王总的报价"), id(&app, "周三前把接口文档发给小李"));
    // Every wake that may keep them sees them all, with their ids.
    say(&app, "你好").await;
    let system = started(&app)["system"].as_str().unwrap().to_string();
    assert!(
        system.contains(&format!("- {quote}：周五前回复王总的报价")) && system.contains("close_follow_up"),
        "{system}"
    );

    let refused = say(&app, &format!("call close_follow_up {{\"id\":\"{quote}\"}}")).await;
    assert!(refused.contains("why 要写"), "grounds are required: {refused}");
    say(&app, &format!("call close_follow_up {{\"id\":\"{quote}\",\"why\":\"用户说报价昨天已经回了\"}}")).await;
    say(&app, "call update_follow_up {\"id\":\"周三前把接口文档发给小李\",\"text\":\"周五前把接口文档发给小李\",\"due\":\"none\",\"why\":\"小李说周五前给就行\"}").await;
    let closed = rows(&app).into_iter().find(|f| f["id"] == quote.as_str()).unwrap();
    assert!(closed["state"] == "closed" && closed["closed"] == "管家关掉：用户说报价昨天已经回了", "{closed}");
    let changed = rows(&app).into_iter().find(|f| f["id"] == docs.as_str()).unwrap();
    assert!(changed["text"] == "周五前把接口文档发给小李" && changed["due"].is_null(), "{changed}");
    let again = say(&app, &format!("call close_follow_up {{\"id\":\"{quote}\",\"why\":\"x\"}}")).await;
    assert!(again.contains("已经关掉了"), "{again}");

    let view = app.steward_view(Lang::Zh, None).unwrap();
    let kept: Vec<Value> = view["messages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|m| m["kept"].as_array().cloned().unwrap_or_default())
        .collect();
    let find =
        |text: &str| kept.iter().find(|k| k["text"] == text).unwrap_or_else(|| panic!("{text}: {kept:?}")).clone();
    let (close_row, change_row) = (find("关掉：周五前回复王总的报价"), find("改了：周五前把接口文档发给小李"));
    assert!(close_row["canUndo"] == true && change_row["canUndo"] == true && close_row["label"] == "跟进");
    let log = view["activity"].to_string();
    assert!(log.contains("关掉了跟进「周五前回复王总的报价」：用户说报价昨天已经回了"), "{log}");

    app.undo_steward(close_row["id"].as_str().unwrap()).await.unwrap();
    app.undo_steward(change_row["id"].as_str().unwrap()).await.unwrap();
    let back: Vec<(String, bool, Value)> = rows(&app)
        .iter()
        .map(|f| (f["text"].as_str().unwrap().to_string(), f["state"] != "open", f["closed"].clone()))
        .collect();
    assert!(back.contains(&("周五前回复王总的报价".into(), false, Value::Null)), "open again: {back:?}");
    assert!(back.iter().any(|(t, done, _)| t == "周三前把接口文档发给小李" && !done), "the words put back: {back:?}");
    assert!(rows(&app).iter().any(|f| f["due"].is_string()), "and its due time");
    // The person marks it done: theirs, not the steward's.
    app.mark_follow_up(&quote, Some(FollowUpState::Done)).unwrap();
    let done = rows(&app).into_iter().find(|f| f["id"] == quote.as_str()).unwrap();
    assert!(done["state"] == "done" && done["closed"].as_str().unwrap().starts_with("完成于"), "{done}");
}

#[tokio::test]
async fn the_brief_comes_at_its_time_once_a_day() {
    let (app, d) = ready("brief");
    let f = d.join("inbox");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("meeting.md"), "周三 15:00 和设计评审").unwrap();
    folder(&app, &f);
    app.save_steward_settings(typed(json!({ "briefAt": "" }))).unwrap();
    app.steward_tick_done().await.unwrap();
    assert!(app.k.db.brief_before(i64::MAX).unwrap().is_none(), "turned off, no brief");
    app.save_steward_settings(typed(json!({ "briefAt": "00:00" }))).unwrap();
    app.steward_tick_done().await.unwrap();
    janus_base::testkit::until("the brief", || app.k.db.brief_before(i64::MAX).unwrap().is_some()).await;
    let brief = app.k.db.brief_before(i64::MAX).unwrap().unwrap();
    assert!(brief.text.starts_with("今日简报：") && brief.text.contains("meeting.md"), "{}", brief.text);
    app.steward_tick_done().await.unwrap();
    assert_eq!(app.k.db.messages(0).unwrap().len(), 1, "once a day");

    // Deleted, it is gone from the list but not written again today; the activity still says it was.
    assert!(app.drop_steward_brief(&brief.id).unwrap());
    assert!(!app.drop_steward_brief(&brief.id).unwrap(), "no brief to delete twice");
    app.steward_tick_done().await.unwrap();
    assert!(app.k.db.brief_before(i64::MAX).unwrap().is_none(), "a deleted brief is not written again the same day");
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert!(view["briefs"].as_array().unwrap().is_empty(), "{view}");
    let row = &view["activity"][0]["rows"][0];
    assert!(row["line"].as_str().unwrap().ends_with("（已删除）") && row["action"].is_null(), "{row}");
}

/// A brief that failed (no network in the morning) is not asked for again every minute, nor after
/// each answer that goes well, but once when Janus is opened again that day; failed then too, it
/// waits for tomorrow, however often Janus is opened. The page says which. The person writing one
/// by hand is never held back.
#[tokio::test]
async fn a_brief_that_failed_is_made_up_for_once_when_janus_opens() {
    let (app, _d) = ready("brief-again");
    let brief_at = |at: &str| app.save_steward_settings(typed(json!({ "briefAt": at }))).unwrap();
    let written = || app.k.db.brief_before(i64::MAX).unwrap().is_some();
    let asked = || app.k.db.last_tried(crate::store::activity::Timed::Brief).unwrap();
    let fix = |l| app.steward_view(l, None).unwrap()["failure"]["fix"].as_str().unwrap().to_string();
    // The runtime cannot start, as without a network: the brief comes to nothing.
    let sidecar =
        app.k.cfg.layout.steward_sidecar().join(crate::sidecar::version(&app.k.assets.sidecar)).join("sidecar.mjs");
    let runs = std::fs::read(&sidecar).unwrap();
    std::fs::write(&sidecar, "raise SystemExit(1)").unwrap();
    brief_at("00:00");
    app.k.opened();
    let failing = || async {
        app.steward_tick_done().await.unwrap();
        janus_base::testkit::until("the brief's try is over", || !app.state.briefing.is_up()).await;
    };
    // Janus was open at its time.
    janus_kernel::testkit::time_passes(&app.k, 2 * 24 * 3600 * 1000);
    failing().await;
    let first = asked().unwrap();
    assert!(!first.made_up && !written());
    assert!(fix(Lang::Zh).contains("下次打开 Janus") && fix(Lang::Zh).contains("补写一次"), "{}", fix(Lang::Zh));
    assert!(fix(Lang::En).contains("once more the next time you open Janus"), "{}", fix(Lang::En));
    failing().await;
    assert_eq!(asked().unwrap(), first, "not every minute");

    restart(&app);
    failing().await;
    let second = asked().unwrap();
    assert!(second.made_up && second.at > first.at && !written(), "once more: {second:?}");
    assert!(fix(Lang::Zh).contains("明天 00:00 照常写"), "{}", fix(Lang::Zh));
    for _ in 0..3 {
        restart(&app);
        failing().await;
    }
    assert_eq!(asked().unwrap(), second, "and no more, however often Janus opens");

    // By hand it is written all the same, and it is today's.
    std::fs::write(&sidecar, &runs).unwrap();
    say(&app, "好了吗").await;
    failing().await;
    assert!(!written(), "an answer does not start it");
    app.steward_brief().await.unwrap();
    assert!(written());
}

/// Back online and Janus opened again: the day's brief comes, once.
#[tokio::test]
async fn a_brief_missed_or_failed_comes_when_janus_opens() {
    use crate::store::activity::Timed;
    let (app, _d) = ready("brief-back");
    app.save_steward_settings(typed(json!({ "briefAt": "00:00" }))).unwrap();
    let midnight = app.k.clock().today().0;
    // It was tried at its time and Janus was killed half way.
    let cut_off = janus_kernel::when::Try { slot: midnight, at: midnight + 1, made_up: false };
    app.k.db.note_tried(Timed::Brief, &cut_off).unwrap();
    for _ in 0..3 {
        restart(&app);
        app.steward_tick_done().await.unwrap();
        janus_base::testkit::until("the brief", || app.k.db.brief_before(i64::MAX).unwrap().is_some()).await;
    }
    assert_eq!(app.k.db.messages(0).unwrap().len(), 1, "once");
    // The consent withdrawn, nothing is made up for.
    app.k.db.note_tried(Timed::Brief, &cut_off).unwrap();
    let brief = app.k.db.brief_before(i64::MAX).unwrap().unwrap();
    app.k.db.conn().execute("DELETE FROM steward_activity WHERE kind = 'brief'", []).unwrap();
    app.k.db.drop_brief(&brief.id).unwrap();
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    restart(&app);
    app.steward_tick_done().await.unwrap();
    assert!(app.k.db.brief_before(i64::MAX).unwrap().is_none());
}

/// How many looks over what came in went well.
fn looks(app: &Steward) -> usize {
    use crate::store::activity::ActivityKind;
    app.k.db.activity_between(0, i64::MAX).unwrap().iter().filter(|e| e.kind() == ActivityKind::Organized).count()
}

/// An app with a folder holding one item, and no brief to write.
fn with_an_item(name: &str, text: &str) -> (Arc<Steward>, PathBuf) {
    let (app, d) = ready(name);
    let f = d.join("inbox");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("note.md"), text).unwrap();
    folder(&app, &f);
    app.save_steward_settings(typed(json!({ "briefAt": "" }))).unwrap();
    (app, d)
}

/// `m` minutes go by: what the steward made and tried is that much older.
fn minutes_pass(app: &Steward, m: i64) {
    let ms = m * 60 * 1000;
    let made =
        "UPDATE steward_activity SET at = at - ?1 WHERE kind IN ('organized', 'nothing_new', 'revisited', 'tried')";
    app.k.db.conn().execute(made, rusqlite::params![ms]).unwrap();
    let slots = "UPDATE steward_activity SET data = json_set(data, '$.slot', json_extract(data, '$.slot') - ?1) WHERE kind = 'tried'";
    app.k.db.conn().execute(slots, rusqlite::params![ms]).unwrap();
    janus_kernel::testkit::time_passes(&app.k, ms);
}

/// Janus starts again, as far as what is due goes: what is on record stays. A moment later, as a
/// real one is.
fn restart(app: &Steward) {
    std::thread::sleep(std::time::Duration::from_millis(3));
    app.k.opened();
}

/// When the next look is due, in whole minutes from now; none for at once.
fn next_in(app: &Steward) -> Option<i64> {
    let s = app.steward_settings().unwrap();
    app.next_look(&s).unwrap().map(|at| (at - janus_base::util::now_ms() + 30_000).div_euclid(60_000))
}

/// The minute's check and what it queued, done: whether it woke the model.
async fn tick_wakes(app: &Arc<Steward>) -> bool {
    let start = app.k.cfg.layout.steward_tmp().join("start.json");
    let _ = std::fs::remove_file(&start);
    app.steward_tick_done().await.unwrap();
    start.exists()
}

/// The next look has a time of its own, an interval after the last: a restart does not move it,
/// and the page says it. Missed while Janus was down, once or many times, it is made up for once.
#[tokio::test]
async fn a_restart_does_not_move_the_next_look_and_a_missed_one_is_made_up_for_once() {
    let (app, d) = with_an_item("look-restart", "值得记下的一条");
    app.save_steward_settings(typed(json!({ "organizeMinutes": 1440 }))).unwrap();
    assert!(tick_wakes(&app).await, "the first comes at once");
    let line = |app: &Arc<Steward>| {
        let view = app.steward_view(Lang::Zh, None).unwrap();
        view["wiki"]["status"]["line"].as_str().unwrap().to_string()
    };
    std::fs::write(d.join("inbox/new.md"), "周五前回复王总的报价").unwrap();
    minutes_pass(&app, 23 * 60);
    let before = line(&app);
    assert_eq!(next_in(&app), Some(60));
    for _ in 0..3 {
        restart(&app);
        assert!(!tick_wakes(&app).await, "not due yet");
        assert_eq!((next_in(&app), line(&app)), (Some(60), before.clone()), "and the restart did not move it");
    }

    // Down over the time, and over three of them: due at once, made once.
    for days in [1, 3] {
        std::fs::write(d.join(format!("inbox/{days}.md")), format!("停机 {days} 天里来的")).unwrap();
        minutes_pass(&app, days * 24 * 60 + 5);
        restart(&app);
        assert!(line(&app).ends_with("马上归纳"), "{}", line(&app));
        let had = looks(&app);
        assert!(tick_wakes(&app).await, "{days}: made up for");
        assert!(!tick_wakes(&app).await, "{days}: once");
        assert_eq!((looks(&app), next_in(&app)), (had + 1, Some(24 * 60)));
    }
}

/// A look cut off half way is made again once Janus starts, once, however often it starts.
#[tokio::test]
async fn a_look_cut_off_is_made_again_after_a_restart() {
    let (app, d) = with_an_item("look-cut-off", "值得记下的一条");
    assert!(tick_wakes(&app).await);
    std::fs::write(d.join("inbox/new.md"), "周五前回复王总的报价").unwrap();
    minutes_pass(&app, 31);
    // It began, and Janus was killed before it ended; so was the one that made up for it.
    let s = app.steward_settings().unwrap();
    for once_more in [true, false] {
        let due = app.look_due(&s).unwrap().unwrap();
        app.k.db.note_tried(crate::store::activity::Timed::Organize, &due).unwrap();
        assert!(!tick_wakes(&app).await, "not again while Janus runs");
        restart(&app);
        assert_eq!(app.look_due(&s).unwrap().is_some(), once_more);
    }
    // Then at its next time.
    minutes_pass(&app, 31);
    assert!(tick_wakes(&app).await);
    assert_eq!(looks(&app), 2);
}

/// A look that found nothing was made all the same: the next is an interval after it, over a
/// restart too. The activity page does not list it, and only the newest is kept.
#[tokio::test]
async fn a_look_that_found_nothing_counts() {
    let (app, _d) = with_an_item("look-nothing", "值得记下的一条");
    assert!(tick_wakes(&app).await);
    let listed = |app: &Arc<Steward>| app.steward_view(Lang::Zh, None).unwrap()["activity"].to_string();
    let before = listed(&app);
    for _ in 0..3 {
        minutes_pass(&app, 31);
        restart(&app);
        assert!(!tick_wakes(&app).await, "nothing new, no model");
        restart(&app);
        assert_eq!(next_in(&app), Some(30));
    }
    let kinds = app.k.db.activity_between(0, i64::MAX).unwrap();
    let empty = kinds.iter().filter(|e| e.kind() == crate::store::activity::ActivityKind::NothingNew).count();
    assert_eq!((empty, looks(&app)), (1, 1));
    assert_eq!(listed(&app), before);
}

/// A look that failed is tried again an interval after it began, not each minute, or before that
/// once when Janus starts again. It is not one made, so the next still reads what it did not.
#[tokio::test]
async fn a_failed_look_is_tried_again_at_the_interval() {
    let (app, d) = with_an_item("look-failed", "值得记下的一条");
    assert!(tick_wakes(&app).await);
    // The stand-in fails a look with an item called this.
    let bad = d.join("inbox/归纳不了.md");
    std::fs::write(&bad, "周五前回复王总的报价").unwrap();
    minutes_pass(&app, 31);
    assert!(tick_wakes(&app).await, "it tried");
    assert_eq!(looks(&app), 1, "and failed");
    assert_eq!(next_in(&app), Some(30));
    minutes_pass(&app, 5);
    assert!(!tick_wakes(&app).await, "not each minute");
    restart(&app);
    assert!(tick_wakes(&app).await, "once more after a restart");
    assert!(!tick_wakes(&app).await);
    minutes_pass(&app, 31);
    std::fs::rename(&bad, d.join("inbox/归纳得了.md")).unwrap();
    assert!(tick_wakes(&app).await, "an interval later");
    assert_eq!(looks(&app), 2);
}

/// A changed interval counts from the last look, whoever asked for that one.
#[tokio::test]
async fn a_changed_interval_counts_from_the_last_look() {
    let (app, d) = with_an_item("look-interval", "值得记下的一条");
    app.steward_organize_now().unwrap();
    app.back_done().await;
    assert_eq!(next_in(&app), Some(30), "from the one the person asked for");
    minutes_pass(&app, 20);
    std::fs::write(d.join("inbox/new.md"), "周五前回复王总的报价").unwrap();
    for (minutes, left) in [(1440, 1420), (60, 40), (15, -5)] {
        app.save_steward_settings(typed(json!({ "organizeMinutes": minutes }))).unwrap();
        assert_eq!(next_in(&app), Some(left), "{minutes}");
        assert_eq!(tick_wakes(&app).await, left < 0, "{minutes}");
    }
}

/// The minute's check queues the background's work and is back at once, a wake under way or
/// not: the brief and the follow-ups due are not held up by it.
#[tokio::test]
async fn the_minute_s_check_does_not_wait_for_the_background() {
    let (app, _d) = with_an_item("tick-queues", "值得记下的一条");
    let under_way = app.state.busy.lock().await;
    tokio::time::timeout(std::time::Duration::from_secs(5), app.steward_tick())
        .await
        .expect("not held up by the wake under way")
        .unwrap();
    assert!(!app.back_idle(), "the look waits its turn");
    drop(under_way);
    app.back_done().await;
    assert_eq!(looks(&app), 1);
}

/// 「现在归纳」 asked twice, and the minute's check meanwhile: one look reads the items, the others
/// are not queued beside it.
#[tokio::test]
async fn looks_asked_for_at_once_read_the_items_once() {
    let (app, _d) = with_an_item("organize-twice", "值得记下的一条");
    let under_way = app.state.busy.lock().await;
    app.steward_organize_now().unwrap();
    app.steward_organize_now().unwrap();
    app.steward_tick().await.unwrap();
    drop(under_way);
    app.back_done().await;
    assert_eq!(looks(&app), 1, "one look");
}

/// The consent withdrawn while a look's wake runs: the wake stops, and the look leaves no
/// `Organized` row, so nothing says it looked.
#[tokio::test]
async fn a_look_stopped_by_a_withdrawal_keeps_nothing() {
    let (app, d) = ready("organize-stopped");
    let go = d.join("go");
    let f = d.join("inbox");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("a.md"), "call wiki_pages {}").unwrap();
    std::fs::write(f.join("b.md"), format!("wait {}", go.display())).unwrap();
    folder(&app, &f);
    app.save_steward_settings(typed(json!({ "briefAt": "" }))).unwrap();
    app.steward_organize_now().unwrap();
    janus_base::testkit::until("the look's wake runs", || {
        app.state.doing.lock().unwrap().back == Some(crate::agent::work::Job::Organize)
    })
    .await;
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    std::fs::write(&go, "").unwrap();
    app.back_done().await;
    assert_eq!(looks(&app), 0);
}

#[tokio::test]
async fn it_looks_over_what_came_in_at_the_interval_chosen() {
    let (app, d) = ready("organize-every");
    let f = d.join("inbox");
    std::fs::create_dir_all(&f).unwrap();
    let old = std::fs::File::create(f.join("old.md")).unwrap();
    old.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(5 * 3600)).unwrap();
    folder(&app, &f);
    app.save_steward_settings(typed(json!({ "briefAt": "" }))).unwrap();
    let start = app.k.cfg.layout.steward_tmp().join("start.json");
    // A look went well before (the old file was in it): the next reads on from it, not the
    // month back (`wiki::tests`).
    app.collect_steward(crate::SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    app.k
        .db
        .add_activity(&crate::store::activity::Activity::new(
            crate::store::activity::ActivityData::Organized(crate::store::activity::OrganizedLog {
                since: 0,
                until: janus_base::util::now_ms(),
                count: 1,
            }),
            None,
            janus_base::util::now_ms(),
        ))
        .unwrap();

    // Half an hour by default: not before.
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["setup"]["organizeMinutes"], 30);
    let labels: Vec<&str> =
        view["setup"]["organizeChoices"].as_array().unwrap().iter().map(|c| c["label"].as_str().unwrap()).collect();
    assert_eq!(
        labels,
        [
            "每 15 分钟",
            "每 30 分钟",
            "每小时",
            "每 2 小时",
            "每 4 小时",
            "每 6 小时",
            "每 8 小时",
            "每 12 小时",
            "每 24 小时"
        ]
    );
    minutes_pass(&app, 29);
    app.steward_tick_done().await.unwrap();
    assert!(!start.exists(), "not before half an hour");
    for refused in [0, 5, 10, 300, 2880] {
        assert!(
            app.save_steward_settings(typed(json!({ "organizeMinutes": refused }))).is_err(),
            "{refused}: only the listed choices"
        );
    }
    // The new interval counts from the last look, and it is over already: with nothing new since,
    // what came in is collected, but no model called.
    app.save_steward_settings(typed(json!({ "organizeMinutes": 15 }))).unwrap();
    app.steward_tick_done().await.unwrap();
    assert!(!start.exists(), "nothing new, no wake");
    // Something new: it looks it over, and writes no brief.
    std::fs::write(f.join("new.md"), "周五前回复王总的报价").unwrap();
    minutes_pass(&app, 16);
    app.steward_tick_done().await.unwrap();
    let prompt = started(&app)["prompt"].as_str().unwrap().to_string();
    assert!(prompt.starts_with("归纳新收进的内容") && prompt.contains("不写简报"), "{prompt}");
    assert!(prompt.contains("new.md") && !prompt.contains("old.md"), "what came in is listed: {prompt}");
    assert!(app.k.db.messages(0).unwrap().is_empty(), "no brief, no message");
    std::fs::remove_file(&start).unwrap();
    app.steward_tick_done().await.unwrap();
    assert!(!start.exists(), "not again before the next interval");

    // The next reads on from where the last look began: nothing is skipped.
    std::fs::write(f.join("later.md"), "下周一交方案").unwrap();
    minutes_pass(&app, 16);
    app.steward_tick_done().await.unwrap();
    let prompt = started(&app)["prompt"].as_str().unwrap().to_string();
    assert!(prompt.contains("later.md") && !prompt.contains("new.md"), "{prompt}");
    std::fs::remove_file(&start).unwrap();

    // A file copied in with an old date is new all the same.
    let copied = f.join("copied.md");
    std::fs::write(&copied, "旧合同").unwrap();
    std::fs::File::options()
        .write(true)
        .open(&copied)
        .unwrap()
        .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(90 * 24 * 3600))
        .unwrap();
    minutes_pass(&app, 16);
    app.steward_tick_done().await.unwrap();
    assert!(started(&app)["prompt"].as_str().unwrap().contains("copied.md"));
    std::fs::remove_file(&start).unwrap();

    // A failed look does not hold back the day's brief.
    app.state.failure.lock().unwrap().insert(
        crate::agent::work::Job::Organize,
        crate::Failure { at: 0, error: std::sync::Arc::new(anyhow::anyhow!("模型不可用")) },
    );
    app.save_steward_settings(typed(json!({ "briefAt": "00:00" }))).unwrap();
    app.steward_tick_done().await.unwrap();
    janus_base::testkit::until("the brief is written after a failed look", || {
        app.k.db.brief_before(i64::MAX).unwrap().is_some()
    })
    .await;
}

/// The person's "write the brief now" whose request went away before the brief was written: the
/// brief is still written, and another may be asked for once it is.
#[tokio::test]
async fn a_brief_asked_for_by_a_request_that_went_away_does_not_hold_the_next() {
    let (app, _d) = ready("brief-cancelled");
    let asked = {
        let app = app.clone();
        tokio::spawn(async move { app.steward_brief().await })
    };
    janus_base::testkit::until("the brief is asked for", || app.state.briefing.is_up()).await;
    asked.abort();
    janus_base::testkit::until("the brief is written", || app.k.db.brief_before(i64::MAX).unwrap().is_some()).await;
    janus_base::testkit::until("another may be asked for", || !app.state.briefing.is_up()).await;
    app.steward_brief().await.unwrap();
}

#[tokio::test]
async fn clearing_the_conversation_leaves_what_it_kept_and_sends_no_history() {
    let (app, _d) = ready("clear");
    say(&app, r#"call edit_page {"page":"我","kind":"me","add":[{"section":"习惯","text":"周五去上海"}]}"#).await;
    app.steward_brief().await.unwrap();
    say(&app, "第二句").await;
    assert_eq!(
        started(&app)["history"].as_array().unwrap().len(),
        4,
        "the earlier message, its reply, the ask for the brief and the brief"
    );

    app.clear_steward_messages().unwrap();
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert!(view["messages"].as_array().unwrap().is_empty(), "{view}");
    assert_eq!(view["briefs"].as_array().unwrap().len(), 1, "briefs are not the conversation");
    assert_eq!(app.wiki().names(), ["我"], "what it kept stays");
    say(&app, "重新开始").await;
    let history = started(&app)["history"].clone();
    assert!(
        history.as_array().unwrap().iter().all(|m| !m["text"].as_str().unwrap().contains("第二句")),
        "the cleared conversation is not sent again: {history}"
    );
    assert!(!history.to_string().contains("今日简报"), "nor the brief from before the clear: {history}");
}

#[tokio::test]
async fn forgetting_the_steward_removes_everything_it_keeps() {
    let (app, d) = ready("forget");
    let f = d.join("docs");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("a.md"), "a").unwrap();
    folder(&app, &f);
    app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    say(&app, r#"call edit_page {"page":"我","kind":"me","summary":"x"}"#).await;
    say(&app, r#"call add_follow_up {"text":"回复王总"}"#).await;
    assert!(app.wiki().exists());
    app.forget_steward().unwrap();
    assert!(!app.k.cfg.layout.steward_key().exists());
    assert!(app.k.db.list::<Source>().unwrap().is_empty());
    assert!(app.k.db.item_counts(0, i64::MAX).unwrap().is_empty() && app.k.db.follow_ups(0).unwrap().is_empty());
    assert!(!app.k.cfg.layout.steward_wiki().exists(), "the wiki's files and history go too");
    assert!(app.k.db.messages(0).unwrap().is_empty() && app.k.db.activity(10).unwrap().is_empty());
    assert_eq!(app.steward_view(Lang::Zh, None).unwrap()["setup"]["step"], "model");
}

/// Forgetting everything while the brief's ask waits behind an answer: it is not answered, and it
/// does not hold the next brief back.
#[tokio::test]
async fn forgetting_the_steward_empties_the_conversation_s_line() {
    let (app, d) = ready("forget-line");
    let go = d.join("go");
    let a = app.clone();
    let slow = format!("wait {}", go.display());
    let answering =
        tokio::spawn(async move { a.steward_message(crate::MessageAsk { text: slow, images: vec![] }).await });
    janus_base::testkit::until("it answers", || app.state.doing.lock().unwrap().front.is_some()).await;
    let b = app.clone();
    let brief = tokio::spawn(async move { b.steward_brief().await });
    janus_base::testkit::until("the brief is asked for", || app.state.briefing.is_up()).await;
    app.forget_steward().unwrap();
    std::fs::write(&go, "").unwrap();
    let _ = answering.await.unwrap();
    let brief = brief.await.unwrap();
    assert!(!brief.as_ref().is_ok_and(|v| !v["id"].is_null()), "not answered: {brief:?}");
    assert!(app.k.db.brief_before(i64::MAX).unwrap().is_none());
    janus_base::testkit::until("the next may be asked for", || !app.state.briefing.is_up()).await;
}

/// A key that could not be removed is not said to be gone: forgetting the steward, or saving an
/// empty key, fails and the key stays; once it can be removed, doing it again goes through.
#[tokio::test]
async fn a_key_that_cannot_be_removed_is_not_said_gone() {
    use std::os::unix::fs::PermissionsExt;
    let (app, _) = ready("forget-stuck");
    let key = app.k.cfg.layout.steward_key();
    let dir = key.parent().unwrap();
    let lock = |mode| std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
    lock(0o555);
    let emptied = app.save_steward_settings(typed(json!({ "key": "" })));
    let forgot = app.forget_steward();
    lock(0o755);
    assert!(emptied.unwrap_err().to_string().contains("删不掉"));
    assert!(forgot.unwrap_err().to_string().contains("删不掉"));
    assert!(key.exists());
    app.forget_steward().unwrap();
    assert!(!key.exists());
}

#[tokio::test]
async fn every_brief_is_kept_with_what_it_did_and_what_happened_after() {
    let (app, d) = ready("review");
    let f = d.join("notes");
    std::fs::create_dir_all(&f).unwrap();
    std::fs::write(f.join("promise.md"), "答应小李周五前回复接口文档").unwrap();
    folder(&app, &f);
    app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    app.steward_brief().await.unwrap();
    let first = app.k.db.brief_before(i64::MAX).unwrap().unwrap();

    let view = app.steward_view(Lang::Zh, None).unwrap();
    let b = &view["brief"];
    assert!(b["id"] == first.id.as_str() && b["title"] == "今天的简报", "{b}");
    assert_eq!(b["result"], "这份简报记了 1 条跟进", "{b}");
    assert!(b["meta"].as_str().unwrap().contains("收进了 notes 1 条"), "{b}");
    let line = &view["messages"].as_array().unwrap()[0];
    assert_eq!((line["kind"].as_str(), line["text"].as_str()), (Some("brief"), Some("写了今天的简报")), "{line}");
    assert_eq!(line["parts"]["brief"], first.id.as_str(), "the conversation has a line that opens it");

    // After it: the person tells it something in the conversation and ticks the follow-up off.
    say(&app, r#"call edit_page {"page":"我","kind":"me","add":[{"section":"习惯","text":"下周三到周五在上海出差"}]}"#)
        .await;
    let f = app.k.db.follow_ups(0).unwrap()[0].id.clone();
    app.mark_follow_up(&f, Some(FollowUpState::Done)).unwrap();
    let brief = app.steward_view(Lang::Zh, None).unwrap()["brief"].clone();
    let after: Vec<&str> = brief["after"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()).collect();
    assert_eq!(
        after,
        ["跟进：记了 1 条，完成 1 条、交出去 0 条、还开着 0 条", "你在对话里告诉它的，它写进了 Wiki 1 次"]
    );
    // Janus lists what changed in the wiki under it, who did it.
    let changes = brief["changes"].as_array().unwrap();
    assert!(changes.iter().any(|c| c["page"] == "我" && c["who"] == "你（经管家）"), "{brief}");

    // Written again the same day: it takes the first one's place, in the list, the activity and the
    // conversation's line; a day has one brief.
    std::thread::sleep(std::time::Duration::from_millis(5));
    app.steward_brief().await.unwrap();
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let briefs = view["briefs"].as_array().unwrap();
    assert_eq!(briefs.len(), 1, "{briefs:?}");
    assert_ne!(view["brief"]["id"], first.id.as_str(), "the one written again");
    assert!(view["brief"]["meta"].as_str().unwrap().contains("收进了 notes 1 条"), "counted from before today, again");
    let logged: Vec<&Value> =
        view["activity"][0]["rows"].as_array().unwrap().iter().filter(|r| r["action"] == "brief").collect();
    assert!(
        logged.len() == 1 && logged[0]["target"] == view["brief"]["id"],
        "one activity row, the new brief's: {logged:?}"
    );
    let lines: Vec<&Value> = view["messages"].as_array().unwrap().iter().filter(|m| m["kind"] == "brief").collect();
    assert!(lines.len() == 1 && lines[0]["parts"]["brief"] == view["brief"]["id"], "{lines:?}");
}

/// The conversation shows only what its own agent is at and what failed there; the background's
/// work and failures show where they land, and 「现在收一遍」 is greyed, saying what holds it.
#[tokio::test]
async fn the_conversation_shows_its_own_work_and_the_background_shows_elsewhere() {
    use crate::agent::work::Job;
    let (app, _d) = ready("lanes");
    let doing = |front: Option<Job>, back| {
        let front = front.map(|job| crate::agent::work::Begun { job, at: 1_000 });
        *app.state.doing.lock().unwrap() = crate::agent::work::Doing { front, back };
    };
    let view = || app.steward_view(Lang::Zh, None).unwrap();
    let look = |v: &Value| (v["look"]["label"].as_str().unwrap().to_string(), v["look"]["busy"].as_bool().unwrap());

    doing(None, Some(Job::Collect));
    let v = view();
    assert!(
        v["working"].is_null() && v["workingSince"].is_null(),
        "an account collected is not the conversation's: {}",
        v["working"]
    );
    assert_eq!(look(&v), ("正在收…".into(), true));
    doing(None, Some(Job::Organize));
    let v = view();
    assert!(v["working"].is_null());
    assert_eq!(look(&v), ("归纳中".into(), true));
    assert_eq!(v["wiki"]["status"]["line"], "正在归纳新内容…", "it shows on the wiki's line");
    doing(Some(Job::Reply), None);
    let v = view();
    assert_eq!(v["working"], "正在想…");
    assert_eq!(v["workingSince"], 1_000, "since when it has been at it, for the page to count");
    assert_eq!(look(&v), ("现在收一遍".into(), false));
    doing(None, None);

    // A look that failed is said on the wiki's line, not in the conversation.
    app.note_failure(Job::Organize, Some(&anyhow::anyhow!("模型不可用")));
    let v = view();
    assert!(v["failure"].is_null(), "{}", v["failure"]);
    assert!(
        v["wiki"]["status"]["failure"]["title"].as_str().unwrap().ends_with("归纳新内容没做成：模型不可用"),
        "{}",
        v["wiki"]["status"]
    );
    app.note_failure(Job::Reply, Some(&anyhow::anyhow!("超时")));
    assert!(view()["failure"]["title"].as_str().unwrap().contains("回你的消息没做成"));

    // The person's look: one at a time, the button back once it is done.
    let first = app.state.collecting_now.raise().unwrap();
    assert_eq!(look(&view()), ("正在收…".into(), true));
    assert!(app.collect_steward_now().await.is_err(), "a second waits for the first");
    drop(first);
    app.collect_steward_now().await.unwrap();
    assert_eq!(look(&view()), ("现在收一遍".into(), false));
}

#[tokio::test]
async fn trying_the_model_says_how_long_it_took() {
    let (app, _d) = ready("try");
    let r = app.test_steward().await.unwrap();
    let took = r["took"].as_str().unwrap();
    assert!(took.starts_with("用时 ") && took.ends_with(" 秒") && took.contains('.'), "{r}");
    assert!(!r["reply"].as_str().unwrap().is_empty(), "{r}");
}

#[tokio::test]
async fn the_steward_is_called_janus_until_the_person_names_it() {
    let (app, _d) = ready("name");
    let name = |app: &Steward| app.steward_view(Lang::Zh, None).unwrap()["name"].clone();
    assert_eq!(name(&app), "Janus");
    app.save_steward_settings(typed(json!({ "name": "  小周 " }))).unwrap();
    assert_eq!(name(&app), "小周");
    assert_eq!(app.steward_view(Lang::Zh, None).unwrap()["setup"]["name"], "小周", "the form gets what was saved");
    say(&app, "你好").await;
    assert!(started(&app)["system"].as_str().unwrap().contains("名字叫 小周"), "it knows its name");
    assert!(app.save_steward_settings(typed(json!({ "name": "一".repeat(21) }))).is_err(), "too long");
    app.save_steward_settings(typed(json!({ "name": "" }))).unwrap();
    assert_eq!(name(&app), "Janus", "emptied, it is Janus again");
}

/// The conversation's agent has one set of tools whatever it answers (the person or the ask for
/// the brief), changing only with what the person allows; each background wake has what its end
/// needs, in code: a look keeps follow-ups and the wiki and proposes a plan for a folder, the
/// nightly revisit keeps the wiki and the open follow-ups, and only the conversation hands work
/// off, to a team or a chat, and only as it answers the person.
#[tokio::test]
async fn the_conversation_has_one_set_of_tools_and_each_wake_its_own() {
    use crate::agent::tools::definitions;
    use crate::agent::work::Job;
    let names = |job, looks, folders| -> Vec<String> {
        definitions(Lang::Zh, job, looks, folders)
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    };
    let read = ["search_items", "read_item", "wiki_pages", "read_page", "wiki_search"];
    let front: Vec<String> = read
        .iter()
        .chain(&["edit_page", "add_follow_up", "update_follow_up", "close_follow_up"])
        .chain(&["overview", "list_projects", "list_people", "run_status", "dispatch", "tell_run", "answer_run"])
        .chain(&["stop_run", "retry_run", "wake_loop"])
        .map(|s| s.to_string())
        .collect();
    assert_eq!(names(Job::Reply, false, false), front);
    // The ask for the brief is answered with the same tools as the person, whatever is allowed.
    for (lk, f) in [(false, false), (true, true)] {
        assert_eq!(names(Job::Brief, lk, f), names(Job::Reply, lk, f));
    }
    let all = names(Job::Reply, true, true);
    assert_eq!(all.len(), front.len() + 2 + 2, "{all:?}");
    assert!(!all.iter().any(|n| n == "skip_page" || n == "resolve_conflicts"));
    assert_eq!(
        names(Job::Organize, false, false),
        read.iter()
            .chain(&["edit_page", "skip_page", "add_follow_up", "update_follow_up", "close_follow_up"])
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    );
    // A look proposes a plan for a folder once one may be tidied, and never hands work off.
    let look = names(Job::Organize, false, true);
    assert!(look.contains(&"propose_tidy".to_string()) && !look.contains(&"dispatch".to_string()), "{look:?}");
    assert_eq!(
        names(Job::Revisit, true, true),
        read.iter()
            .chain(&["edit_page", "update_follow_up", "close_follow_up"])
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    );
    assert_eq!(names(Job::Merge, true, true), [&read[..], &["resolve_conflicts"]].concat());
    // A collection's tools are its own (`connectors::collect`), none of these.
    assert!(names(Job::Collect, true, true).is_empty());

    // A tool outside the job is refused whatever the model was told, and nothing is kept.
    let (app, _d) = ready("purposes");
    let mut w = crate::agent::work::Wake::new(crate::agent::work::Task::Reply, None, None);
    let (text, error) =
        app.steward_tool(w.with(Job::Revisit), "add_follow_up", &json!({ "text": "回复王总" }), Lang::Zh).await;
    assert!(error && text.contains("add_follow_up"), "{text}");
    assert!(app.k.db.follow_ups(0).unwrap().is_empty(), "nothing noted");
    let (_, error) =
        app.steward_tool(w.with(Job::Brief), "add_follow_up", &json!({ "text": "回复王总" }), Lang::Zh).await;
    assert!(!error, "the brief notes follow-ups");
    let (text, error) =
        app.steward_tool(w.with(Job::Brief), "add_follow_up", &json!({ "text": "回复王总。" }), Lang::Zh).await;
    assert!(error && text.contains("已经记着"), "the same one is not noted twice: {text}");
    // Handing work off and moving a run on need the person's message this turn: the brief's ask is
    // not one, whatever the run, with a project whose work goes without asking too, and nothing is
    // done or logged.
    let who = janus_model::who::Who::Agent("codex-1".into());
    let ws = janus_library::project::Project { id: "ws".into(), name: "ws".into(), who, ..Default::default() };
    app.k.db.put(&ws, 0).unwrap();
    app.save_steward_settings(typed(json!({ "autoDispatch": { "ws": true } }))).unwrap();
    let before = app.k.db.activity(100).unwrap().len();
    let handoff = json!({ "project": "ws", "goal": "做点什么" });
    for job in [Job::Organize, Job::Revisit] {
        let (text, error) = app.steward_tool(w.with(job), "dispatch", &handoff, Lang::Zh).await;
        assert!(error && text.contains("不能用 dispatch"), "{text}");
    }
    for (tool, args) in [
        ("dispatch", handoff),
        ("tell_run", json!({ "run": "r-x", "text": "停下" })),
        ("answer_run", json!({ "n": 1, "choice": "A" })),
        ("stop_run", json!({ "run": "r-x" })),
        ("retry_run", json!({ "run": "r-x" })),
        ("wake_loop", json!({ "loop": "l-x" })),
    ] {
        let (text, error) = app.steward_tool(w.with(Job::Brief), tool, &args, Lang::Zh).await;
        assert!(error && text.contains("只有回答用户的消息时"), "{tool}: {text}");
    }
    assert_eq!(app.k.db.activity(100).unwrap().len(), before);
    use crate::store::projects::StewardProjectsDb;
    assert!(app.k.db.dispatches(0).unwrap().is_empty());
}

/// A wake may look and keep as much as its work needs: no count holds it back. Only a call that
/// gives the same answer again and again is refused, and a run that keeps at it ends.
#[tokio::test]
async fn a_wake_looks_as_much_as_it_needs_and_only_going_round_in_circles_ends_it() {
    use crate::agent::work::Job;
    let (app, _d) = ready("lookups");
    let mut w = crate::agent::work::Wake::new(crate::agent::work::Task::Reply, None, None);
    // Far past the 16 lookups and 40 calls a run once had.
    for i in 0..60 {
        let (text, error) = app
            .steward_tool(w.with(Job::Reply), "search_items", &json!({ "words": format!("报价 {i}") }), Lang::Zh)
            .await;
        assert!(!error, "{text}");
    }
    assert!(!app.steward_tool(w.with(Job::Reply), "add_follow_up", &json!({ "text": "调研 Gmail" }), Lang::Zh).await.1);

    let circles = "call wiki_pages {}\n".repeat(20);
    let e = app.steward_message(typed(json!({ "text": circles }))).await.unwrap_err();
    assert!(format!("{e:#}").contains("反复用同样的参数调用同一个工具"), "{e:#}");
    let failure = app.steward_view(Lang::Zh, None).unwrap()["failure"].to_string();
    assert!(failure.contains("反复用同样的参数调用同一个工具"), "{failure}");
}

/// Janus's own chats and goal runs are read from Janus's records, first in a sessions source:
/// what the person said (a run's goal, then their messages), not what Janus told the agents, not
/// what they took back. Leaving one out takes its items with it.
#[tokio::test]
async fn janus_chats_and_runs_are_read_from_janus_records() {
    use janus_model::record::log::Event;
    let (app, _d) = ready("janus-records");
    let said = |run: &str, seq: i64, actor: &str, kind: &str, data: Value| {
        let e = Event {
            owner: janus_model::record::LogOwner::Run,
            record_id: run.into(),
            seq,
            ts: 1_000 + seq,
            kind: kind.into(),
            actor: actor.into(),
            to: Some("lead".into()),
            subtask: None,
            attempt: None,
            text: String::new(),
            data: Some(data),
        };
        app.k.db.insert_event(&e).unwrap();
    };
    app.k.db.insert_record("c1", RecordKind::Solo(SoloKind::Chat), "周报怎么写", "/tmp/chat", &json!({}), 900).unwrap();
    said("c1", 1, "user", "user.message", json!({ "id": "m1", "text": "周报怎么写" }));
    said("c1", 2, "user", "user.message", json!({ "id": "m2", "text": "我习惯用表格，别写长段落" }));
    said("c1", 3, "user", "user.message", json!({ "id": "m3", "text": "删掉的那句" }));
    said("c1", 4, "user", "message.retracted", json!({ "id": "m3" }));
    let project = json!({ "project": { "id": "w1", "name": "官网" } });
    app.k
        .db
        .insert_record("g1", RecordKind::Goal, "把结账页改成两步，周五前上线", "/work/site", &project, 800)
        .unwrap();
    said("g1", 1, "user", "user.message", json!({ "id": "m4", "text": "/goal 把结账页改成两步（Janus 的包装）" }));
    said("g1", 2, "janus", "user.message", json!({ "id": "m5", "text": "Janus 给负责人的说明" }));
    said("g1", 3, "user", "user.message", json!({ "id": "m6", "text": "顺便把测试补上" }));

    let v = app.add_steward_source(typed(json!({ "kind": "sessions", "records": [] }))).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    assert_eq!(v["janus"], json!(["chats", "runs"]), "a new sessions source reads both");
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let rows = &view["sources"][0]["janus"];
    assert_eq!(
        (rows[0]["label"].as_str(), rows[1]["label"].as_str(), rows[0]["on"].as_bool()),
        (Some("Janus 对话"), Some("Janus 任务"), Some(true))
    );
    // They are not folders: the row is marked as Janus's own database and says what of it is read.
    assert_eq!(
        (rows[0]["tag"].as_str(), rows[0]["reads"].as_str()),
        (Some("Janus 数据库"), Some("你在对话里发的消息"))
    );
    assert_eq!(rows[1]["path"], json!(app.k.cfg.layout.db()));
    assert_eq!(app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap()["new"], 2);
    let items = app.k.db.find_items("", None, 10).unwrap();
    let chat = items.iter().find(|i| i.title.starts_with("Janus 对话")).unwrap();
    assert!(chat.body.contains("我习惯用表格") && chat.body.contains("/tmp/chat"), "{}", chat.body);
    assert!(!chat.body.contains("删掉的那句"), "taken back: {}", chat.body);
    let goal = items.iter().find(|i| i.title.starts_with("Janus 任务")).unwrap();
    assert_eq!(goal.title, "Janus 任务 · 把结账页改成两步，周五前上线");
    assert!(goal.body.starts_with("Janus 任务 · 官网") && goal.body.contains("顺便把测试补上"), "{}", goal.body);
    for not in ["Janus 的包装", "Janus 给负责人的说明"] {
        assert!(!goal.body.contains(not), "{not} is not the person's words: {}", goal.body);
    }
    assert_eq!(
        app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap()["new"],
        0,
        "nothing new, nothing written"
    );
    said("c1", 5, "user", "user.message", json!({ "id": "m7", "text": "再加一张图" }));
    assert_eq!(
        app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap()["new"],
        1,
        "the chat with something new"
    );

    // Leaving the chats out takes their items; added back, they are listed first again.
    app.update_steward_source(&id, typed(json!({ "janus": ["runs"] }))).unwrap();
    let left = app.k.db.find_items("", None, 10).unwrap();
    assert_eq!(
        left.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(),
        ["Janus 任务 · 把结账页改成两步，周五前上线"]
    );
    let v = app.update_steward_source(&id, typed(json!({ "janus": ["runs", "chats"] }))).unwrap().unwrap();
    assert_eq!(v["janus"], json!(["chats", "runs"]));
    let mail = serde_json::from_value::<SourceEdit>(json!({ "janus": ["mail"] }));
    assert!(mail.is_err(), "only Janus's own");
}

/// Left out while a collection of the source is under way, Janus's chats stay out: the change
/// waits for the collection, which read them before, and takes what it kept.
#[tokio::test]
async fn janus_chats_left_out_during_a_collection_stay_out() {
    let (app, _d) = ready("janus-left-out");
    app.k.db.insert_record("c1", RecordKind::Solo(SoloKind::Chat), "周报怎么写", "/tmp/chat", &json!({}), 900).unwrap();
    let e = janus_model::record::log::Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: "c1".into(),
        seq: 1,
        ts: 1_001,
        kind: "user.message".into(),
        actor: "user".into(),
        to: Some("lead".into()),
        subtask: None,
        attempt: None,
        text: String::new(),
        data: Some(json!({ "id": "m1", "text": "周报怎么写" })),
    };
    app.k.db.insert_event(&e).unwrap();
    let v = app.add_steward_source(typed(json!({ "kind": "sessions", "records": [] }))).unwrap();
    let id = v["id"].as_str().unwrap().to_string();
    app.collect_steward(SourceKind::ALL, crate::sources::Pace::Now).await.unwrap();
    let read = app.k.db.find_items("", None, 10).unwrap();
    assert_eq!(read.len(), 1);

    // A collection under way: it read the chat while it was in, and keeps it once it is done.
    let collecting = app.state.sources.hold(&id);
    let leaving = {
        let (app, id) = (app.clone(), id.clone());
        std::thread::spawn(move || app.update_steward_source(&id, typed(json!({ "janus": [] }))).unwrap().is_some())
    };
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!leaving.is_finished(), "the change waits for the collection under way");
    app.k.db.keep_items(&id, &read, &[]).unwrap();
    drop(collecting);
    assert!(leaving.join().unwrap());
    assert!(app.k.db.find_items("", None, 10).unwrap().is_empty(), "what it kept goes with the chats");
}

/// Saving the settings while the consent is withdrawn: the save reads and writes under `acting`
/// as the withdrawal does, so it never writes back the consent read before.
#[test]
fn a_save_does_not_bring_back_a_withdrawn_consent() {
    let (app, _d) = ready("save-consent");
    let held = app.state.acting.lock().unwrap();
    let saving = {
        let app = app.clone();
        std::thread::spawn(move || app.save_steward_settings(typed(json!({ "name": "小周" }))).is_ok())
    };
    let withdrawing = {
        let app = app.clone();
        std::thread::spawn(move || app.steward_consent(typed(json!({ "agree": false }))).is_ok())
    };
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!saving.is_finished() && !withdrawing.is_finished(), "both wait for the tool at work");
    drop(held);
    assert!(saving.join().unwrap() && withdrawing.join().unwrap());
    let s = app.steward_settings().unwrap();
    assert!(s.consented_at.is_none() && s.name == "小周", "the name is saved and the consent stays withdrawn");
}

/// A tool its wake was stopped too late to stop: withdrawing consent or forgetting the steward
/// waits for the tool at work, and a tool called after finds the consent gone and keeps nothing.
#[tokio::test]
async fn a_tool_after_the_consent_went_keeps_nothing() {
    use crate::agent::work::Job;
    let (app, _d) = ready("acting");
    let mut w = crate::agent::work::Wake::new(crate::agent::work::Task::Reply, None, None);
    let held = app.state.acting.lock().unwrap();
    let forgetting = {
        let app = app.clone();
        std::thread::spawn(move || app.forget_steward().is_ok())
    };
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!forgetting.is_finished(), "forgetting waits for the tool at work");
    drop(held);
    assert!(forgetting.join().unwrap());
    let (text, error) =
        app.steward_tool(w.with(Job::Reply), "add_follow_up", &json!({ "text": "回复王总" }), Lang::Zh).await;
    assert!(error && text.contains("同意已经撤回"), "{text}");
    assert!(app.k.db.follow_ups(0).unwrap().is_empty(), "nothing kept after the steward was forgotten");

    let (app, _d) = ready("acting-consent");
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    let (_, error) = app
        .steward_tool(
            w.with(Job::Reply),
            "edit_page",
            &json!({ "page": "我", "kind": "me", "summary": "早上开会" }),
            Lang::Zh,
        )
        .await;
    assert!(error);
    assert!(!app.wiki().exists(), "nothing kept after the consent was withdrawn");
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
        app.steward_message(typed(json!({ "text": "看看", "images": [{ "data": data }, { "data": not_png }] }))).await;
    assert!(refused.unwrap_err().to_string().contains("第 2 张"));
    assert!(app.k.db.messages(0).unwrap().is_empty() && !app.k.cfg.layout.steward_images().exists());

    // A picture alone is a message; the model is shown it, the prompt says it came.
    app.steward_message(typed(json!({ "text": "", "images": [{ "data": data, "name": "截图.png" }] }))).await.unwrap();
    let s = started(&app);
    assert_eq!(s["images"], json!([{ "type": "image", "mimeType": "image/png", "data": data }]));
    assert_eq!(s["prompt"], "[图片 1 张]");
    let said = app.k.db.messages(0).unwrap()[0].clone();
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(
        view["messages"][0]["images"],
        json!([{ "url": format!("/api/steward/images/{}/1", said.id), "mimeType": "image/png", "size": png.len() }])
    );
    assert_eq!(app.steward_image(&said.id, 1).unwrap(), Some(("image/png", png)));
    assert_eq!(app.steward_image(&said.id, 2).unwrap(), None, "only the pictures the message has");
    assert_eq!(app.steward_image(&said.id, 0).unwrap(), None);
    assert_eq!(app.steward_image("u-none", 1).unwrap(), None);

    // The next answer names it in the history and does not send it again.
    say(&app, "它是什么").await;
    let s = started(&app);
    assert_eq!(s["images"], json!([]));
    assert!(s["history"].to_string().contains("[图片 1 张]"), "{}", s["history"]);

    app.clear_steward_messages().unwrap();
    assert!(!app.k.cfg.layout.steward_images().exists(), "cleared with the conversation");
    assert_eq!(app.steward_image(&said.id, 1).unwrap(), None);
}

/// The steward's page lists how the runs it dispatched stand, so their status changes tell the
/// stream the steward changed (its `Listener`); a run the person started does not. No run is
/// at work here, so nothing else moves on the stream.
#[tokio::test]
async fn the_runs_it_dispatched_change_its_view() {
    use janus_kernel::told::Happened;
    use janus_model::record::LogOwner;
    use janus_model::record::status::{RecordStatus, RunOrigin};
    let dir = janus_base::testkit::scratch::dir("steward-sent");
    let app = test_app(&dir);
    for (id, origin) in [("sent", RunOrigin::Steward), ("own", RunOrigin::User)] {
        app.k.db.insert_record(id, RecordKind::Goal, "修 A", "/tmp/x", &json!({}), 0).unwrap();
        let set = "UPDATE runs SET origin = ?2 WHERE id = ?1";
        app.k.db.conn().execute(set, rusqlite::params![id, origin.as_str()]).unwrap();
    }
    let mut rx = app.k.changes.subscribe();
    let mut told = |id: &str| {
        app.k.tell(Happened::Status { id, owner: LogOwner::Run, status: RecordStatus::Running });
        let mut seen = vec![];
        while let Ok(c) = rx.try_recv() {
            seen.push(matches!(c, janus_kernel::Change::Steward));
        }
        seen
    };
    // Goal runs tell of the run's own change; the steward, here alone, only of its own.
    assert_eq!(told("sent"), [true], "the steward's change");
    assert_eq!(told("own"), Vec::<bool>::new(), "nothing of the steward's");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Items are searched by the terms of a phrase (a Chinese one without spaces too), best first: a
/// term in the title before one in the text; an item changed since is found by its new words, and
/// one gone is not found.
#[tokio::test]
async fn items_are_searched_by_terms_best_first_and_follow_changes() {
    use crate::store::Item;
    let (app, _d) = ready("item-search");
    let v = app.add_steward_source(typed(json!({ "kind": "sessions", "records": [] }))).unwrap();
    let source = v["id"].as_str().unwrap().to_string();
    let item = |key: &str, title: &str, body: &str, at: i64| Item {
        id: format!("it-{key}"),
        source: source.clone(),
        key: key.into(),
        title: title.into(),
        body: body.into(),
        summary: String::new(),
        at,
        link: String::new(),
        place: crate::store::Place::Whole,
    };
    let items = [
        item("a", "周会纪要", "下周三发布新版本，测试端口改成 9000", 3),
        item("b", "测试端口被占用", "7878 一直被开发服务占着", 2),
        item("c", "Lunch", "Order the oat latte", 1),
    ];
    app.k.db.keep_items(&source, &items, &[]).unwrap();
    let ids = |q: &str| app.k.db.find_items(q, None, 10).unwrap().into_iter().map(|i| i.key).collect::<Vec<_>>();
    assert_eq!(ids("端口被占用"), ["b", "a"], "the title first, then the text");
    assert_eq!(ids("LATTE"), ["c"]);
    assert!(ids("数据库").is_empty());
    assert_eq!(ids(""), ["a", "b", "c"], "no words: the newest first");
    assert_eq!(app.k.db.find_items("端口", Some(3), 10).unwrap().len(), 1, "since keeps the later ones");

    app.k.db.keep_items(&source, &[item("c", "Lunch", "Order the matcha", 1)], &[]).unwrap();
    assert!(ids("latte").is_empty(), "found by its words now");
    assert_eq!(ids("matcha"), ["c"]);
    app.k.db.drop_items(&source, &["b".into()]).unwrap();
    assert_eq!(ids("端口被占用"), ["a"]);
}

/// A source is stored as it always was, every kind's fields side by side, and read back by its
/// kind: a folder's tidying stays with a folder, an account's connector with an account.
#[test]
fn a_source_is_stored_flat_and_read_by_its_kind() {
    let row = json!({ "id": "s1", "kind": "folder", "name": "", "enabled": true, "path": "/tmp/dl",
        "records": [], "janus": [], "apps": [], "connector": null, "tidy": "daily", "createdAt": 5 });
    let s: Source = serde_json::from_value(row.clone()).unwrap();
    assert!(
        matches!(&s.reads, crate::Reads::Folder { path, tidy } if path == "/tmp/dl" && *tidy == crate::TidyEvery::Daily)
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), row);
    // A notifications source keeps its database; a connector source needs its connector.
    let notified = json!({ "id": "s2", "kind": "notifications", "name": "", "enabled": true, "path": "/db",
        "records": [], "janus": [], "apps": ["com.tinyspeck.slackmacgap"], "connector": null, "tidy": "off", "createdAt": 5 });
    let s: Source = serde_json::from_value(notified.clone()).unwrap();
    assert_eq!((s.kind(), s.collected_apps().count()), (SourceKind::Notifications, 1));
    assert_eq!(serde_json::to_value(&s).unwrap(), notified);
    let bare = json!({ "id": "s3", "kind": "connector", "name": "", "enabled": true, "path": "",
        "records": [], "janus": [], "apps": [], "connector": null, "tidy": "off", "createdAt": 5 });
    assert!(serde_json::from_value::<Source>(bare).is_err());
}

/// What a wake does is one value with what only it keeps: a collection has its own tools
/// (`CollectTool`) and none of the others, whatever the model calls.
#[tokio::test]
async fn a_collection_is_refused_the_other_jobs_tools() {
    let (app, _) = ready("collect-may-use");
    let collecting = crate::connectors::collect::Collecting { reading: vec![] };
    let mut w = crate::agent::work::Wake::new(crate::agent::work::Task::Collect(collecting), None, None);
    assert_eq!(w.job(), crate::agent::work::Job::Collect);
    let (text, error) = app
        .steward_tool(
            &mut w,
            "edit_page",
            &json!({ "page": "我", "add": [{ "section": "偏好", "text": "早睡" }] }),
            Lang::Zh,
        )
        .await;
    assert!(error && text.contains("没有这个工具：edit_page"), "{text}");
    assert!(app.wiki().read("我").unwrap().is_none());
}

/// Changing a sessions source drops only what came from a place it no longer reads, by the place
/// each item came from: an item of a Janus conversation older than the newest it reads stays.
#[test]
fn changing_a_sessions_source_keeps_what_it_still_reads_however_old() {
    let (app, d) = ready("session-places");
    let id = app.add_steward_source(typed(json!({ "kind": "sessions", "records": [] }))).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let dir = d.join("claude-home/projects");
    std::fs::create_dir_all(&dir).unwrap();
    let item = |key: &str, place: crate::store::Place| crate::store::Item {
        id: format!("i-{key}"),
        source: id.clone(),
        key: key.into(),
        title: key.into(),
        body: "说过的话".into(),
        summary: String::new(),
        at: 1,
        link: String::new(),
        place,
    };
    let old = item("janus:chats:r-long-ago", crate::store::Place::Janus(JanusRecords::Chats));
    let file = item("/elsewhere/x.jsonl", crate::store::Place::Records("/elsewhere".into()));
    app.k.db.keep_items(&id, &[old, file], &[]).unwrap();
    let keys = |app: &Steward| {
        let mut k: Vec<String> = app.k.db.item_keys(&id).unwrap().into_keys().collect();
        k.sort();
        k
    };
    // Its directories changed: the file under one it no longer reads goes; the old chat stays.
    app.update_steward_source(&id, typed(json!({ "records": [{ "of": "claude", "path": dir }] }))).unwrap();
    assert_eq!(keys(&app), ["janus:chats:r-long-ago"]);
    // The chats no longer read: their items go.
    app.update_steward_source(&id, typed(json!({ "janus": ["runs"] }))).unwrap();
    assert!(keys(&app).is_empty());
}
