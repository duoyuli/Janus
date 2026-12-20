//! The library's skills and MCP servers reach the steward's conversation (`library`): only its
//! agent gets the tools, only while the person lets it; a tool runs at once and is logged under the
//! reply; a skill is read from the library, never a file outside it.

use crate::steward::agent::work::{Job, Task, Wake};
use crate::steward::store::StewardDb;
use crate::steward::store::activity::{ActivityData, UsedTool};
use crate::steward::tests::{ready, typed};
use janus_base::lang::Lang;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The fake MCP server (`testdata/fake_mcp.py`) in the library as `probe`, noting each start in
/// `starts`; and a skill `release-notes`.
async fn library(app: &crate::app::App, starts: &Path) {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/fake_mcp.py");
    let config = json!({ "mcpServers": { "probe": {
        "command": "python3", "args": [script], "env": { "FAKE_MCP_LOG": starts },
    } } });
    app.library.import_mcp_config(&config.to_string()).await.unwrap();
    app.library
        .create_skill(&json!({ "name": "release-notes", "description": "写发布说明时使用", "content": "按模板写。" }))
        .await
        .unwrap();
}

async fn tool_names(app: &Arc<crate::app::App>, job: Job) -> Vec<String> {
    let s = app.steward_settings().unwrap();
    let (_, tools) = app.steward_system(job, &s, Lang::Zh).await.unwrap();
    tools.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
}

fn starts_in(log: &Path) -> usize {
    std::fs::read_to_string(log).unwrap_or_default().lines().filter(|l| l.trim() == "start").count()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_conversation_alone_gets_the_library_while_the_person_lets_it() {
    let (app, d) = ready("library-tools");
    library(&app, &d.join("starts.log")).await;
    let library = ["find_tools", "call_tool", "run_code", "find_skills", "read_skill"];
    for job in [Job::Reply, Job::Brief] {
        let names = tool_names(&app, job).await;
        assert!(library.iter().all(|n| names.iter().any(|m| m == n)), "{job:?}: {names:?}");
    }
    for job in [Job::Organize, Job::Revisit, Job::Merge] {
        let names = tool_names(&app, job).await;
        assert!(!names.iter().any(|n| library.contains(&n.as_str())), "{job:?}: {names:?}");
    }
    // `find_tools` names each server for the model; `find_skills` each skill.
    let s = app.steward_settings().unwrap();
    let (_, tools) = app.steward_system(Job::Reply, &s, Lang::Zh).await.unwrap();
    let about = |name: &str| -> String {
        let t = tools.as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        assert!(t["parameters"].is_object(), "{t}");
        t["description"].as_str().unwrap().to_string()
    };
    assert!(about("find_tools").contains("probe"), "{}", about("find_tools"));
    assert!(about("find_skills").contains("release-notes"), "{}", about("find_skills"));

    // A look over what came in may not use them, whatever the model was told.
    let mut look = Wake::new(Task::Organize { first_look: false }, None, None);
    let (text, error) = app.steward_tool(&mut look, "find_skills", &json!({}), Lang::Zh).await;
    assert!(error && text.contains("find_skills"), "{text}");

    // Turned off, the conversation has none of them, and a call is refused.
    app.save_steward_settings(typed(json!({ "library": false }))).unwrap();
    let names = tool_names(&app, Job::Reply).await;
    assert!(!names.iter().any(|n| library.contains(&n.as_str())), "{names:?}");
    let mut w = Wake::new(Task::Reply, None, None);
    let (text, error) = app.steward_tool(&mut w, "find_tools", &json!({}), Lang::Zh).await;
    assert!(error && text.contains("关掉了资源库"), "{text}");
    // The setting is the server's to word.
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["setup"]["library"]["on"], json!(false), "{}", view["setup"]["library"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_library_tool_runs_at_once_and_is_logged_under_the_reply() {
    let (app, d) = ready("library-call");
    let starts = d.join("starts.log");
    library(&app, &starts).await;
    let mut w = Wake::new(Task::Reply, Some("m1".into()), None);

    let (text, error) = app.steward_tool(&mut w, "find_tools", &json!({ "query": "echo" }), Lang::Zh).await;
    assert!(!error && text.contains("probe__echo"), "{text}");
    let (text, error) = app
        .steward_tool(&mut w, "call_tool", &json!({ "name": "probe__echo", "arguments": { "text": "你好" } }), Lang::Zh)
        .await;
    assert!(!error && text.contains("你好"), "{text}");
    let (_, error) = app
        .steward_tool(&mut w, "call_tool", &json!({ "name": "probe__echo", "arguments": { "text": "再来" } }), Lang::Zh)
        .await;
    assert!(!error);
    // Each call of the agent's is a row under its reply; finding a tool is not.
    let used: Vec<(Option<String>, Vec<UsedTool>)> = app
        .k
        .db
        .activity(10)
        .unwrap()
        .into_iter()
        .filter_map(|a| match a.data {
            ActivityData::Used(u) => Some((a.by, u.tools)),
            _ => None,
        })
        .collect();
    let echo = UsedTool { server: "probe".into(), tool: "echo".into(), count: 1, failed: 0 };
    assert_eq!(used, vec![(Some("m1".into()), vec![echo.clone()]), (Some("m1".into()), vec![echo])]);
    assert_eq!(starts_in(&starts), 1, "one process serves the calls");

    // Turning the library off stops its servers; on again, the next call starts one.
    app.save_steward_settings(typed(json!({ "library": false }))).unwrap();
    app.save_steward_settings(typed(json!({ "library": true }))).unwrap();
    let (_, error) = app
        .steward_tool(&mut w, "call_tool", &json!({ "name": "probe__echo", "arguments": { "text": "又来" } }), Lang::Zh)
        .await;
    assert!(!error);
    assert_eq!(starts_in(&starts), 2, "a new process after the library was turned off");

    // A tool no server has is the tool's error, which the model can act on; nothing is logged.
    let rows = app.k.db.activity(100).unwrap().len();
    let (text, error) = app.steward_tool(&mut w, "call_tool", &json!({ "name": "probe__nope" }), Lang::Zh).await;
    assert!(error && !text.is_empty(), "{text}");
    assert_eq!(app.k.db.activity(100).unwrap().len(), rows);

    // Clearing the conversation stops them too.
    app.end_steward_conversation();
    let (_, error) = app
        .steward_tool(
            &mut w,
            "call_tool",
            &json!({ "name": "probe__echo", "arguments": { "text": "清空后" } }),
            Lang::Zh,
        )
        .await;
    assert!(!error);
    assert_eq!(starts_in(&starts), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_skill_is_found_and_read_from_the_library_only() {
    let (app, d) = ready("library-skills");
    library(&app, &d.join("starts.log")).await;
    let call = |name: &'static str, args: Value| {
        let app = app.clone();
        async move { app.steward_tool(&mut Wake::new(Task::Reply, None, None), name, &args, Lang::Zh).await }
    };

    let (text, error) = call("find_skills", json!({})).await;
    assert!(!error && text.contains("release-notes") && text.contains("写发布说明"), "{text}");
    let (text, _) = call("find_skills", json!({ "words": "发布" })).await;
    assert!(text.contains("release-notes"), "{text}");
    let (text, _) = call("find_skills", json!({ "words": "天气" })).await;
    assert!(!text.contains("release-notes"), "{text}");

    let (text, error) = call("read_skill", json!({ "name": "release-notes" })).await;
    assert!(!error && text.contains("name: release-notes") && text.contains("按模板写"), "{text}");
    let (text, error) = call("read_skill", json!({ "name": "nope" })).await;
    assert!(error && text.contains("nope"), "{text}");
    // Only a file the skill holds: a path out of it is no file of the skill's.
    std::fs::write(d.join("secret.txt"), "机密内容").unwrap();
    for file in ["../../secret.txt", "/etc/hosts", "missing.md"] {
        let (text, error) = call("read_skill", json!({ "name": "release-notes", "file": file })).await;
        assert!(error && !text.contains("机密内容") && text.contains("没有文件"), "{file}: {text}");
    }
}
