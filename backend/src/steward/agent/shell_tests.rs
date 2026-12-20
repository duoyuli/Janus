//! The steward's shell (`shell`): only the conversation's agent gets it, only while the person lets
//! it; a command runs in the person's home and login shell, is logged under the reply without its
//! output, and stops at its time limit, when the shell is turned off or the conversation ends.

use crate::steward::agent::work::{Job, Task, Wake};
use crate::steward::store::StewardDb;
use crate::steward::store::activity::{ActivityData, RanEnd, RanLog};
use crate::steward::tests::{ready, typed};
use janus_base::lang::Lang;
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

async fn tool_names(app: &Arc<crate::app::App>, job: Job) -> Vec<String> {
    let s = app.steward_settings().unwrap();
    let (_, tools) = app.steward_system(job, &s, Lang::Zh).await.unwrap();
    tools.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
}

fn ran(app: &crate::app::App) -> Vec<(Option<String>, RanLog)> {
    let mut rows: Vec<(Option<String>, RanLog)> = app
        .k
        .db
        .activity(50)
        .unwrap()
        .into_iter()
        .filter_map(|a| match a.data {
            ActivityData::Ran(r) => Some((a.by, r)),
            _ => None,
        })
        .collect();
    rows.reverse();
    rows
}

#[tokio::test(flavor = "multi_thread")]
async fn the_conversation_alone_gets_the_shell_while_the_person_lets_it() {
    let (app, _d) = ready("shell-tools");
    app.library
        .create_skill(&json!({ "name": "notes", "description": "记笔记时使用", "content": "先运行 notes init。" }))
        .await
        .unwrap();
    let about = |tools: &serde_json::Value, name: &str| -> String {
        let t = tools.as_array().unwrap().iter().find(|t| t["name"] == name).unwrap();
        t["description"].as_str().unwrap().to_string()
    };
    for job in [Job::Reply, Job::Brief] {
        assert!(tool_names(&app, job).await.iter().any(|n| n == "shell"), "{job:?}");
    }
    for job in [Job::Organize, Job::Revisit, Job::Collect, Job::Merge] {
        assert!(!tool_names(&app, job).await.iter().any(|n| n == "shell"), "{job:?}");
    }
    // With the shell, a skill's commands are run with it.
    let s = app.steward_settings().unwrap();
    let (_, tools) = app.steward_system(Job::Reply, &s, Lang::Zh).await.unwrap();
    assert!(about(&tools, "read_skill").contains("用 shell 运行"), "{}", about(&tools, "read_skill"));
    assert!(about(&tools, "shell").contains("一调用就执行"), "{}", about(&tools, "shell"));

    // A look over what came in may not run one, whatever the model was told.
    let mut look = Wake::new(Task::Organize { first_look: false }, None, None);
    let (text, error) = app.steward_tool(&mut look, "shell", &json!({ "command": "echo hi" }), Lang::Zh).await;
    assert!(error && text.contains("shell") && !text.contains("hi\n"), "{text}");

    // Turned off, the conversation has no shell, a call is refused and a skill says it cannot run.
    app.save_steward_settings(typed(json!({ "shell": false }))).unwrap();
    let s = app.steward_settings().unwrap();
    let (_, tools) = app.steward_system(Job::Reply, &s, Lang::Zh).await.unwrap();
    assert!(!tools.as_array().unwrap().iter().any(|t| t["name"] == "shell"));
    assert!(about(&tools, "read_skill").contains("不能运行命令"), "{}", about(&tools, "read_skill"));
    let mut w = Wake::new(Task::Reply, None, None);
    let (text, error) = app.steward_tool(&mut w, "shell", &json!({ "command": "echo hi" }), Lang::Zh).await;
    assert!(error && text.contains("关掉了 shell"), "{text}");
    assert!(ran(&app).is_empty(), "nothing ran");
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["setup"]["shell"]["on"], json!(false), "{}", view["setup"]["shell"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_runs_in_the_persons_home_and_is_logged_under_the_reply() {
    let (app, _d) = ready("shell-run");
    let home = &app.k.cfg.host_home;
    std::fs::create_dir_all(home).unwrap();
    let mut w = Wake::new(Task::Reply, Some("m1".into()), None);
    let (text, error) = app
        .steward_tool(&mut w, "shell", &json!({ "command": "echo \"$HOME\"; pwd -P; echo 出错了 >&2" }), Lang::Zh)
        .await;
    let real = home.canonicalize().unwrap();
    assert!(!error && text.starts_with("退出码 0"), "{text}");
    assert!(text.contains(&home.display().to_string()) && text.contains(&real.display().to_string()), "{text}");
    // bash run interactively without a terminal says so on stderr first (Linux CI).
    assert!(text.split_once("[stderr]\n").is_some_and(|(_, err)| err.contains("出错了")), "{text}");
    // Janus's own variables stay behind; the person's shell sets up the rest.
    let (text, _) = app.steward_tool(&mut w, "shell", &json!({ "command": "env" }), Lang::Zh).await;
    assert!(text.contains("TERM=dumb") && !text.contains("CARGO_MANIFEST_DIR"), "{text}");
    let (text, error) = app.steward_tool(&mut w, "shell", &json!({ "command": "sh -c 'exit 3'" }), Lang::Zh).await;
    assert!(error && text.starts_with("退出码 3"), "{text}");

    let rows = ran(&app);
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|(by, _)| by.as_deref() == Some("m1")), "under the reply: {rows:?}");
    assert_eq!(rows[2].1.command, "sh -c 'exit 3'");
    assert_eq!(rows[2].1.end, RanEnd::Exited { code: 3 });
    // The output is the model's; the activity keeps only the command.
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let lines: Vec<String> = view["activity"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|d| d["rows"].as_array().unwrap().iter().map(|r| r["line"].as_str().unwrap().to_string()))
        .collect();
    assert!(lines.iter().any(|l| l.starts_with("运行了 sh -c 'exit 3'：退出码 3")), "{lines:?}");
    assert!(!lines.iter().any(|l| l.contains(&real.display().to_string())), "no output kept: {lines:?}");

    // A long output keeps its start and its end.
    let (text, _) =
        app.steward_tool(&mut w, "shell", &json!({ "command": "echo 开头; seq 1 20000; echo 结尾" }), Lang::Zh).await;
    assert!(text.contains("开头") && text.contains("结尾") && text.contains("中间省略"), "{}", text.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_stops_at_its_time_when_turned_off_and_with_the_conversation() {
    let (app, _d) = ready("shell-stop");
    std::fs::create_dir_all(&app.k.cfg.host_home).unwrap();
    let mut w = Wake::new(Task::Reply, None, None);
    let started = Instant::now();
    let (text, error) =
        app.steward_tool(&mut w, "shell", &json!({ "command": "sleep 30", "timeout_secs": 1 }), Lang::Zh).await;
    assert!(error && text.contains("超过 1 秒"), "{text}");
    assert!(started.elapsed() < Duration::from_secs(15), "{:?}", started.elapsed());

    // Long commands under way, then the shell turned off, or the conversation ended.
    for stop in [0, 1] {
        let running = {
            let app = app.clone();
            tokio::spawn(async move {
                let mut w = Wake::new(Task::Reply, None, None);
                app.steward_tool(&mut w, "shell", &json!({ "command": "sleep 30" }), Lang::Zh).await
            })
        };
        tokio::time::sleep(Duration::from_millis(500)).await;
        if stop == 0 {
            app.save_steward_settings(typed(json!({ "shell": false }))).unwrap();
        } else {
            app.end_steward_conversation();
        }
        let (text, error) = tokio::time::timeout(Duration::from_secs(15), running).await.unwrap().unwrap();
        assert!(error && text.contains("停掉了"), "{stop}: {text}");
        app.save_steward_settings(typed(json!({ "shell": true }))).unwrap();
    }
    let ends: Vec<RanEnd> = ran(&app).into_iter().map(|(_, r)| r.end).collect();
    assert_eq!(ends, [RanEnd::TimedOut, RanEnd::Stopped, RanEnd::Stopped]);
}
