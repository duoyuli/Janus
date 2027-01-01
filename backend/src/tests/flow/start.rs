//! Starting something (`POST /api/start`, `/api/start/draft`): who does it decides whether it is a
//! chat or a goal run, and the page is told what it would do first.

use super::*;
use janus_base::paths::Written;
use janus_kernel::records::RecordsDb;
use janus_library::project::ProjectInput;
use janus_model::record::{RecordKind, SoloKind};

/// One person is a chat, a team a goal run, a preset by the people it has now; each works in the
/// project it was started in.
#[tokio::test(flavor = "multi_thread")]
async fn who_does_it_decides_what_it_is() {
    let h = harness("start", &[("lead", false), ("m1", true)], json!({}));
    let kind_of = |started: &Value| {
        let row = h.app.k.db.record(started["id"].as_str().unwrap()).unwrap().unwrap();
        assert_eq!(row.snapshot["project"]["id"], "ws");
        (row.kind, started["owner"].as_str().unwrap().to_string())
    };
    let one = post_ok(&h, "/api/start", json!({ "project": "ws", "who": { "employee": "m1" }, "text": "你好" })).await;
    assert_eq!(kind_of(&one), (RecordKind::Solo(SoloKind::Chat), "solo".into()));
    let preset = json!({ "name": "两人", "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "m1" }] });
    let preset = post_ok(&h, "/api/setup/presets", preset).await;
    let several = json!({ "project": "ws", "who": { "preset": preset["id"] }, "text": "两步完成" });
    let several = post_ok(&h, "/api/start", several).await;
    assert_eq!(kind_of(&several), (RecordKind::Goal, "run".into()));
    let temporary = post_ok(&h, "/api/start", json!({ "who": { "agent": "fake" } })).await;
    let row = h.app.k.db.record(temporary["id"].as_str().unwrap()).unwrap().unwrap();
    assert_eq!((row.kind, &row.snapshot["project"]), (RecordKind::Solo(SoloKind::Chat), &Value::Null));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// What only a team or only one person can take is refused with the other, a team with no project
/// too, and so is a field this build does not know: nothing starts.
#[tokio::test(flavor = "multi_thread")]
async fn what_does_not_go_together_starts_nothing() {
    let h = harness("start-refused", &[("lead", false), ("m1", true)], json!({}));
    let team =
        json!({ "team": { "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "m1" }] } });
    let alone = json!({ "team": { "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }] } });
    for (body, why) in [
        (json!({ "who": team, "text": "做" }), "临时对话只能和一个人聊"),
        (json!({ "project": "ws", "who": team, "text": " " }), "目标不能为空"),
        (json!({ "project": "ws", "who": team, "text": "做", "controls": { "mode": "full" } }), "每个人用自己的"),
        (json!({ "project": "ws", "who": { "employee": "m1" }, "carry": true }), "只有交给团队时"),
        (json!({ "project": "ws", "who": alone, "text": "做" }), "至少还需要一名成员"),
        (json!({ "project": "gone", "who": { "employee": "m1" } }), "项目 gone 不存在"),
        (json!({ "project": "ws", "who": { "employee": "nobody" } }), ""),
        (json!({ "project": "ws", "who": { "employee": "m1" }, "maxCostUsd": 1 }), "maxCostUsd"),
    ] {
        let (status, said) = post(&h.app, "/api/start", body.clone()).await;
        assert_eq!(status, 400, "{body}");
        assert!(said.to_string().contains(why), "{why}: {said}");
    }
    assert!(h.app.k.db.records(RecordKind::Goal).unwrap().is_empty());
    assert!(h.app.k.db.records(RecordKind::Solo(SoloKind::Chat)).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The page is told where the work is done and how, the changes there and what else is at work,
/// for one person and for a team, by the same rule: in the folder of a clean repository, and in a copy
/// of one with uncommitted changes, which a team can bring and one person always does.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_is_told_what_starting_would_do() {
    let h = harness("start-draft", &[("lead", false), ("m1", true)], json!({}));
    let draft = async |body: Value| post_ok(&h, "/api/start/draft?lang=zh", body).await;
    let team =
        json!({ "team": { "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "m1" }] } });
    let one = json!({ "employee": "m1" });
    let branch = janus_model::worktrees::current_branch(&h.repo).unwrap();
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();

    let d = draft(json!({ "project": "ws", "who": team })).await;
    assert_eq!(d["place"]["line"], format!("直接改这个文件夹，交付时提交到 {branch}"));
    assert_eq!(d["takesOthers"], json!(true));
    assert_eq!((&d["uncommitted"], &d["warnings"]), (&Value::Null, &json!([])));
    let d = draft(json!({ "project": "ws", "who": one })).await;
    assert_eq!(d["place"]["line"], "直接改这个文件夹，你说提交才提交");
    assert_eq!(d["takesOthers"], json!(true), "others can join anyone but 项目主控");
    assert_eq!((&d["place"]["copy"], &d["uncommitted"]), (&json!(false), &Value::Null));

    std::fs::write(h.repo.join("draft.md"), "half done\n").unwrap();
    let d = draft(json!({ "project": "ws", "who": team })).await;
    assert_eq!((&d["team"], &d["whoName"], &d["controls"]), (&json!(true), &json!("临时队伍"), &json!([])));
    assert_eq!((&d["place"]["line"], &d["place"]["copy"]), (&json!("在副本里改，因为有 1 个文件没提交"), &json!(true)));
    assert_eq!((&d["uncommitted"]["files"], &d["uncommitted"]["canCarry"]), (&json!(["draft.md"]), &json!(true)));
    assert_eq!(d["problems"], json!([]));

    let d = draft(json!({ "project": "ws", "who": one })).await;
    assert_eq!((&d["team"], &d["uncommitted"]["canCarry"]), (&json!(false), &json!(false)));
    assert_eq!((&d["place"]["line"], &d["place"]["copy"]), (&json!("在副本里改，因为有 1 个文件没提交"), &json!(true)));
    assert_eq!(d["uncommitted"]["line"], "这 1 个文件也带上");
    assert_eq!(d["controls"][0]["label"], "模式：ask", "the choice of its Agent");

    // Outside Git a team works in the folder too, where a chat is open.
    let dir = h.dir.join("chats").join("notes");
    std::fs::create_dir_all(&dir).unwrap();
    let project = h
        .app
        .library
        .save_project(&ProjectInput {
            path: Some(dir.written()),
            who: Some(janus_model::who::Who::Agent("fake".into())),
            ..ProjectInput::default()
        })
        .unwrap();
    post_ok(&h, "/api/start", json!({ "project": project.id, "who": one, "text": "你好" })).await;
    let d = draft(json!({ "project": project.id, "who": team })).await;
    assert!(d["place"]["line"].as_str().unwrap().contains("不是 Git 仓库") && d["place"]["branch"].is_null(), "{d}");
    assert!(d["warnings"][0].as_str().unwrap().contains("还开着对话「你好」"), "{d}");

    // Nobody named: the project's Agent, or the one the person last chatted with.
    let d = draft(json!({ "project": project.id })).await;
    assert_eq!((&d["who"], &d["team"]), (&json!({ "agent": "fake" }), &json!(false)));
    let d = draft(json!({})).await;
    assert_eq!((&d["who"], &d["place"]), (&json!({ "agent": "fake" }), &Value::Null));

    // What keeps it from starting is said here, not only on starting it.
    let gone =
        json!({ "team": { "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }, { "employee": "x" }] } });
    let d = draft(json!({ "project": "ws", "who": gone })).await;
    assert!(d["problems"][0]["text"].as_str().unwrap().contains("已被删除"), "{d}");
    let alone = json!({ "team": { "lead": { "employee": "lead" }, "seats": [{ "employee": "lead" }] } });
    let d = draft(json!({ "project": "ws", "who": alone })).await;
    assert!(d["problems"][0]["text"].as_str().unwrap().contains("至少还需要一名成员"), "{d}");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Picking OpenCode's plan mode for a chat, in a project or not, the page says what it lets through; nothing
/// is said of its other modes or of an agent whose plan mode keeps every change back.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_says_what_a_plan_mode_lets_through() {
    let h = harness("start-draft-plan", &[("lead", false), ("m1", true)], json!({}));
    let on = |kind: &str| {
        let mut agent = h.app.k.db.get_config(ConfigKind::Agent, "fake").unwrap().unwrap();
        agent["kind"] = json!(kind);
        agent["options"]["plan"] = json!({ "control": "mode", "at": 1, "option": { "value": "plan", "name": "Plan" } });
        h.app.k.db.put_config(ConfigKind::Agent, "fake", &agent, 0).unwrap();
    };
    let warnings = async |project: &str, mode: &str, lang: &str| {
        let body = json!({ "project": project, "who": { "agent": "fake" }, "controls": { "mode": mode } });
        post_ok(&h, &format!("/api/start/draft?lang={lang}"), body).await["warnings"].clone()
    };
    on("opencode");
    let zh = json!(["OpenCode 的计划模式只拦编辑文件的工具，不拦 Shell 命令，它仍可能用命令改文件。"]);
    assert_eq!((warnings("ws", "plan", "zh").await, warnings("", "plan", "zh").await), (zh.clone(), zh));
    let en = warnings("", "plan", "en").await;
    assert!(en[0].as_str().unwrap().contains("not shell commands"), "{en}");
    assert_eq!(warnings("ws", "full", "zh").await, json!([]));
    on("claude");
    assert_eq!(warnings("ws", "plan", "zh").await, json!([]));
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// For 项目主控, who hands work out, the page says what the chat then does: it looks in the folder
/// and changes nothing, so nothing is copied or brought, and nobody else at work there is in its way.
#[tokio::test(flavor = "multi_thread")]
async fn the_page_says_the_project_hub_changes_nothing() {
    let h = harness("start-draft-hub", &[("lead", false), ("m1", true)], json!({}));
    let hub = json!({ "name": "项目主控", "agent": "fake", "seed": janus_library::testkit::seed("project-hub") });
    let hub = janus_library::testkit::test_employee("project-hub", hub);
    h.app.k.db.put_config(ConfigKind::Employee, "project-hub", &hub, now_ms()).unwrap();
    let body = json!({ "project": "ws", "who": { "employee": "project-hub" } });
    std::fs::remove_file(h.repo.join(LEFT_OPEN)).unwrap();
    let open = json!({ "project": "ws", "who": { "employee": "m1" }, "text": "改首页" });
    post_ok(&h, "/api/start", open).await;
    std::fs::write(h.repo.join("draft.md"), "half done\n").unwrap();

    let zh = post_ok(&h, "/api/start/draft?lang=zh", body.clone()).await;
    assert_eq!((&zh["place"]["line"], &zh["place"]["copy"]), (&json!("只看不改，要改的派出去"), &json!(false)));
    assert_eq!(zh["uncommitted"]["line"], "1 个文件有没提交的改动");
    assert_eq!((&zh["uncommitted"]["canCarry"], &zh["warnings"]), (&json!(false), &json!([])));
    let en = post_ok(&h, "/api/start/draft?lang=en", body.clone()).await;
    assert_eq!(en["place"]["line"], "Looks but changes nothing; what needs changing is dispatched");
    assert_eq!(en["uncommitted"]["line"], "1 file has uncommitted changes");

    let id = post_ok(&h, "/api/start", body).await["id"].as_str().unwrap().to_string();
    let began = data_of(&events(&h.app, &id), "run.created").remove(0);
    assert_eq!(began["place"]["why"], "dispatcher", "what it does is what the page said: {began}");
    let _ = std::fs::remove_dir_all(&h.dir);
}
