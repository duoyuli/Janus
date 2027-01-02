//! The steward's shell (`shell`): only the conversation's agent gets it, and always; a command
//! runs in the person's home and login shell, is logged under the reply without its output, and
//! stops at its time limit or when the conversation ends.

use crate::ConsentAsk;
use crate::agent::work::{Job, Task, Wake};
use crate::store::StewardDb;
use crate::store::activity::{ActivityData, RanEnd, RanLog};
use crate::tests::ready;
use janus_base::lang::Lang;
use janus_base::sys::{Os, RealPath};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

/// What the tests run, in the shell of this system.
struct Commands {
    /// Say the home folder and the folder it is in, and something wrong.
    where_it_is: &'static str,
    env: &'static str,
    fails: &'static str,
    long: &'static str,
    /// Leave the file `began` in the home folder, then go on for ten minutes in a process of its own.
    waits: &'static str,
}

const RUN: Commands = match Os::HERE {
    Os::Macos => Commands {
        where_it_is: "echo \"$HOME\"; pwd -P; echo 出错了 >&2",
        env: "env",
        fails: "sh -c 'exit 3'",
        long: "echo 开头; seq 1 20000; echo 结尾",
        waits: "touch began; sleep 600",
    },
    Os::Windows => Commands {
        where_it_is: "\"$HOME\"; \"in $((Get-Location).Path)\"; [Console]::Error.WriteLine('出错了')",
        env: "Get-ChildItem env: | % { \"$($_.Name)=$($_.Value)\" }",
        fails: "cmd /c 'exit 3'",
        long: "'开头'; 1..20000; '结尾'",
        waits: "New-Item began | Out-Null; ping -n 600 127.0.0.1",
    },
};

async fn tool_names(app: &Arc<crate::Steward>, job: Job) -> Vec<String> {
    let s = app.steward_settings().unwrap();
    let (_, tools) = app.steward_system(job, &s, Lang::Zh).await.unwrap();
    tools.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
}

fn ran(app: &crate::Steward) -> Vec<(Option<String>, RanLog)> {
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
async fn the_conversation_alone_gets_the_shell() {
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
    // A skill's commands are run with it.
    let s = app.steward_settings().unwrap();
    let (_, tools) = app.steward_system(Job::Reply, &s, Lang::Zh).await.unwrap();
    assert!(about(&tools, "read_skill").contains("用 shell 运行"), "{}", about(&tools, "read_skill"));
    assert!(about(&tools, "shell").contains("一调用就执行"), "{}", about(&tools, "shell"));
    // The model is told which shell it writes for.
    let not_bash = about(&tools, "shell").contains("PowerShell，不是 bash");
    assert_eq!(not_bash, Os::HERE == Os::Windows, "{}", about(&tools, "shell"));

    // A look over what came in may not run one, whatever the model was told.
    let mut look = Wake::new(Task::Organize { first_look: false }, None, None);
    let (text, error) = app.steward_tool(&mut look, "shell", &json!({ "command": "echo hi" }), Lang::Zh).await;
    assert!(error && text.contains("shell") && !text.lines().any(|line| line == "hi"), "{text}");

    // It has no switch, nor has the library or the other runs' news: a client that still sends one
    // is refused, not told it is off.
    for gone in ["shell", "library", "otherRuns"] {
        let ask = serde_json::from_value::<crate::SettingsAsk>(json!({ gone: false }));
        assert!(ask.is_err_and(|e| e.to_string().contains(gone)), "{gone}");
    }

    // The person reads what it may do before they consent; without the consent no command runs.
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let acts = view["setup"]["actsNote"].as_str().unwrap();
    assert!(acts.contains("运行命令") && acts.contains("资源库") && acts.contains("不能撤销"), "{acts}");
    assert!(acts.contains("能读里面的内容") && acts.contains("不管是谁开的"), "{acts}");
    app.steward_consent(ConsentAsk { agree: false }).unwrap();
    let mut w = Wake::new(Task::Reply, None, None);
    let (text, error) = app.steward_tool(&mut w, "shell", &json!({ "command": "echo hi" }), Lang::Zh).await;
    assert!(error && text.contains("同意已经撤回"), "{text}");
    assert!(ran(&app).is_empty(), "nothing ran");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_command_runs_in_the_persons_home_and_is_logged_under_the_reply() {
    let (app, _d) = ready("shell-run");
    let home = &app.k.cfg.host_home;
    std::fs::create_dir_all(home).unwrap();
    let mut w = Wake::new(Task::Reply, Some("m1".into()), None);
    let (text, error) = app.steward_tool(&mut w, "shell", &json!({ "command": RUN.where_it_is }), Lang::Zh).await;
    // PowerShell says the folder as it was given, not with its links resolved.
    let real = if Os::HERE == Os::Windows { home.clone() } else { home.real_path().unwrap() };
    assert!(!error && text.starts_with("退出码 0"), "{text}");
    assert!(text.contains(&home.display().to_string()) && text.contains(&real.display().to_string()), "{text}");
    // bash run interactively without a terminal says so on stderr first (Linux CI).
    assert!(text.split_once("[stderr]\n").is_some_and(|(_, err)| err.contains("出错了")), "{text}");
    // Janus's own variables stay behind; the person's shell sets up the rest.
    let (text, _) = app.steward_tool(&mut w, "shell", &json!({ "command": RUN.env }), Lang::Zh).await;
    assert!(text.contains("TERM=dumb") && !text.contains("CARGO_MANIFEST_DIR"), "{text}");
    let (text, error) = app.steward_tool(&mut w, "shell", &json!({ "command": RUN.fails }), Lang::Zh).await;
    assert!(error && text.starts_with("退出码 3"), "{text}");

    let rows = ran(&app);
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|(by, _)| by.as_deref() == Some("m1")), "under the reply: {rows:?}");
    assert_eq!(rows[2].1.command, RUN.fails);
    assert_eq!(rows[2].1.end, Some(RanEnd::Exited { code: 3 }));
    // The output is the model's; the activity keeps only the command.
    let view = app.steward_view(Lang::Zh, None).unwrap();
    let lines: Vec<String> = view["activity"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|d| d["rows"].as_array().unwrap().iter().map(|r| r["line"].as_str().unwrap().to_string()))
        .collect();
    let failed = format!("运行了 {}：退出码 3", RUN.fails);
    assert!(lines.iter().any(|l| l.starts_with(&failed)), "{lines:?}");
    assert!(!lines.iter().any(|l| l.contains(&real.display().to_string())), "no output kept: {lines:?}");

    // A long output keeps its start and its end.
    let (text, _) = app.steward_tool(&mut w, "shell", &json!({ "command": RUN.long }), Lang::Zh).await;
    assert!(text.contains("开头") && text.contains("结尾") && text.contains("中间省略"), "{}", text.len());
}

/// Long enough for a stop on a busy machine, and far from the ten minutes of what is stopped.
const STOPPED_WITHIN: Duration = Duration::from_secs(60);

#[tokio::test(flavor = "multi_thread")]
async fn a_command_stops_at_its_time_and_with_the_conversation() {
    let (app, _d) = ready("shell-stop");
    let home = app.k.cfg.host_home.clone();
    std::fs::create_dir_all(&home).unwrap();
    let mut w = Wake::new(Task::Reply, None, None);
    let args = json!({ "command": RUN.waits, "timeout_secs": 1 });
    let ran_out = tokio::time::timeout(STOPPED_WITHIN, app.steward_tool(&mut w, "shell", &args, Lang::Zh));
    let (text, error) = ran_out.await.expect("ended at its time");
    assert!(error && text.contains("超过 1 秒"), "{text}");

    // One under way when the conversation is cleared, and when the consent is withdrawn.
    for stop in ["cleared", "withdrawn"] {
        let _ = std::fs::remove_file(home.join("began"));
        let running = {
            let app = app.clone();
            tokio::spawn(async move {
                let mut w = Wake::new(Task::Reply, None, None);
                w.era = app.state.talking.stops.times();
                app.steward_tool(&mut w, "shell", &json!({ "command": RUN.waits }), Lang::Zh).await
            })
        };
        let began = async {
            while !home.join("began").exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(STOPPED_WITHIN, began).await.expect("the command began");
        if stop == "cleared" {
            app.clear_steward_messages().unwrap();
        } else {
            app.steward_consent(ConsentAsk { agree: false }).unwrap();
        }
        let (text, error) = tokio::time::timeout(STOPPED_WITHIN, running).await.expect("stopped").unwrap();
        assert!(error && text.contains("停掉了"), "{stop}: {text}");
    }
    // How the one the withdrawal stopped ended is not logged: nothing more is kept once the consent is gone.
    let ends: Vec<RanEnd> = ran(&app).into_iter().filter_map(|(_, r)| r.end).collect();
    assert_eq!(ends, [RanEnd::TimedOut, RanEnd::Stopped]);
}

/// A stop that came before the command listens for it is not missed: the command does not run.
#[tokio::test(flavor = "multi_thread")]
async fn a_command_of_a_run_stopped_before_it_starts_does_not_run() {
    let (app, _d) = ready("shell-stopped-first");
    let home = app.k.cfg.host_home.clone();
    std::fs::create_dir_all(&home).unwrap();
    let mut w = Wake::new(Task::Reply, None, None);
    w.era = app.state.talking.stops.times();
    app.end_steward_conversation();
    let args = json!({ "command": RUN.waits, "timeout_secs": 5 });
    let (text, error) = app.steward_tool(&mut w, "shell", &args, Lang::Zh).await;
    assert!(error && text.contains("没有运行"), "{text}");
    assert!(!home.join("began").exists());
}
