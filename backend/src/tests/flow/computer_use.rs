//! A Codex agent's sessions operate this computer:
//! OpenAI's program is a server of each session of a run, a chat and a Loop, given when the session
//! opens; other agents, a Codex agent without a copy yet and a consolidation go without. The
//! program and Codex are stand-ins: nothing here is started.

use super::*;
use janus_agents::testkit::stand_in_computer_use;
use janus_base::sys::Os;
use janus_solos::testkit::{chat, cron, new_loop, restart, write_memory};

/// The scene's two employees run on Codex agent `cx`; with a copy of the program when `copy`.
fn on_codex(name: &str, copy: bool) -> Harness {
    let h = harness(name, &[("lead", false), ("m1", true)], json!({}));
    account(&h, "cx", "codex");
    for employee in ["lead", "m1"] {
        on_agent(&h, employee, "cx");
    }
    if copy {
        stand_in_computer_use(&h.app.k.cfg.layout, "cx");
    }
    h
}

/// For each session opened or loaded so far, the server of the program it was given.
fn given(h: &Harness) -> Vec<Option<Value>> {
    let calls = h.calls();
    let opened = calls.lines().filter_map(|l| l.strip_prefix("mcp "));
    opened
        .map(|l| {
            let servers: Vec<Value> = serde_json::from_str(l).unwrap();
            let mut its: Vec<Value> = servers.into_iter().filter(|s| s["name"] == "computer-use").collect();
            assert!(its.len() < 2, "never twice: {its:?}");
            its.pop()
        })
        .collect()
}

/// The agent's line on the settings page.
async fn line(h: &Harness, id: &str, lang: &str) -> Value {
    let (status, setup) = get(&h.app, &format!("/api/setup?lang={lang}")).await;
    assert_eq!(status, 200, "{setup}");
    let setup: Value = serde_json::from_str(&setup).unwrap();
    setup["agents"].as_array().unwrap().iter().find(|a| a["id"] == id).unwrap()["computerUse"].clone()
}

/// A chat has it when it opens and when it is picked up again; its calls say how the program
/// stands, and the settings page tells, in the person's language.
#[tokio::test(flavor = "multi_thread")]
async fn a_codex_chat_operates_the_computer_and_shows_how_that_goes() {
    let h = on_codex("computer-chat", true);
    let id = chat(&h.app.solos, "m1", "[computer:works] 看看计算器").await;
    wait_until(&h.app, &id, "the reply", |e| replied(e, "[computer:works] 看看计算器")).await;
    let server = given(&h)[0].clone().expect("given when the session opens");
    let config = h.app.k.cfg.layout.agent_config("cx");
    match Os::HERE {
        Os::Macos => {
            let words: Vec<&str> = std::iter::once(&server["command"])
                .chain(server["args"].as_array().unwrap())
                .map(|w| w.as_str().unwrap())
                .collect();
            let own = Path::new(words[0]).starts_with(config.join("computer-use"));
            assert!(own && words[1..] == ["mcp"], "the agent's own copy: {words:?}");
            let env = |name: &str| {
                let of = server["env"].as_array().unwrap().iter().find(|e| e["name"] == name);
                of.unwrap()["value"].as_str().unwrap().to_string()
            };
            assert_eq!(Path::new(&env("CODEX_HOME")), config, "where the program finds itself");
            let path = env("PATH");
            assert!(Path::new(path.split(':').next().unwrap()).join("codex").is_file(), "the runtime's codex: {path}");
        }
        // Janus is the server, and answers only the session whose token the address has.
        Os::Windows => {
            let url = server["url"].as_str().unwrap();
            let ask = |url: String| async move {
                let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
                let answer = reqwest::Client::new().post(url).json(&list).send().await.unwrap();
                (answer.status().as_u16(), answer.text().await.unwrap())
            };
            let (status, said) = ask(url.to_string()).await;
            assert!(status == 200 && said.contains("get_window_state"), "{status} {said}");
            let token = url.split('/').rev().nth(2).unwrap();
            let other = janus_session::mcp::random_token().unwrap();
            assert_eq!(ask(url.replace(token, &other)).await.0, 403, "another token");
            assert_eq!(ask(url.replace(&id, "rnone")).await.0, 403, "another chat");
        }
    }
    // On Windows Janus writes the sandbox there (`kinds::codex`), and nothing else.
    let written = std::fs::read_to_string(config.join("config.toml")).unwrap_or_default();
    assert!(
        !written.contains("mcp_servers") && !written.contains("computer-use"),
        "in the agent's configuration: {written}"
    );
    assert_eq!(line(&h, "cx", "zh").await["state"], "ready");

    let say = |text: &str| act(&h, &id, json!({ "type": "message", "member": "lead", "text": text }));
    say("[computer:denied] 再看一次");
    wait_until(&h.app, &id, "the second reply", |e| replied(e, "[computer:denied] 再看一次")).await;
    let (zh, en) = (line(&h, "cx", "zh").await, line(&h, "cx", "en").await);
    assert_eq!((&zh["state"], &en["state"]), (&json!("notPermitted"), &json!("notPermitted")));
    assert!(zh["note"].as_str().unwrap().contains("屏幕录制"), "{zh}");
    assert!(en["note"].as_str().unwrap().contains("Screen Recording"), "{en}");

    say("[computer:down] 第三次");
    wait_until(&h.app, &id, "the chat goes on without it", |e| replied(e, "[computer:down] 第三次")).await;
    let down = line(&h, "cx", "zh").await;
    assert_eq!(down["state"], "notStarted", "{down}");
    assert!(down["problem"].to_string().contains("it exited"), "Codex's own words: {down}");

    restart(&h.app.solos, &id).await;
    let again = json!({ "type": "message", "member": "lead", "text": "[computer:works] 还在吗" });
    h.app.holding.request_action(&id, &req(again)).await.unwrap();
    wait_until(&h.app, &id, "the reply after reopening", |e| replied(e, "[computer:works] 还在吗")).await;
    assert!(h.calls().contains("\nload "), "the session was loaded");
    // Janus's own address has another token for each start of Janus.
    let name = |s: &Option<Value>| s.as_ref().map(|s| (s["name"].clone(), s["command"].clone()));
    let again: Vec<_> = given(&h).iter().map(name).collect();
    assert_eq!(again, [name(&Some(server.clone())), name(&Some(server))], "given again when it is loaded");
    assert_eq!(line(&h, "cx", "zh").await["state"], "ready", "it works again");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The lead, a collaborator and a Loop have it; a consolidation, which nobody follows, does not.
#[tokio::test(flavor = "multi_thread")]
async fn a_runs_and_a_loops_sessions_have_it_and_a_consolidation_does_not() {
    let h = on_codex("computer-run", true);
    let run = start(&h, json!([subtask("T1", "m1", json!({}))])).await;
    wait_until(&h.app, &run, "T1 running", |e| subtask_event(e, "attempt.started", "T1")).await;
    wait_logged(&h, "submit T1 taken").await;
    let sessions = given(&h);
    assert!(sessions.len() >= 2 && sessions.iter().all(Option::is_some), "the lead and T1: {sessions:?}");
    finish_lead(&h);
    wait_delivered(&h.app, &run).await;

    let before = given(&h).len();
    let (_, watch) = new_loop(&h.app.solos, "看看有什么新 issue", cron("0 * * * *"), true).await;
    wait_until(&h.app, &watch, "the first wake ends", |e| has(e, "loop.slept")).await;
    assert!(given(&h)[before..].iter().all(Option::is_some) && given(&h).len() > before, "a Loop");

    let before = given(&h).len();
    write_memory(&h.app.k.db, "ws", "m-a", "测试命令");
    h.app.solos.consolidate("ws").await.unwrap();
    eventually("the consolidation is at work", || h.calls().contains("consolidation prompt")).await;
    assert_eq!(given(&h)[before..], [None], "a consolidation");
    release(&h, "consolidation-go", "整理好了");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// Another kind of agent has none and no line about it; a Codex agent without a copy yet works
/// without it.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_opens_without_it_when_there_is_none() {
    let h = on_codex("computer-none", false);
    account(&h, "other", "claude");
    stand_in_computer_use(&h.app.k.cfg.layout, "other");
    on_agent(&h, "lead", "other");
    for who in ["m1", "lead"] {
        let id = chat(&h.app.solos, who, "你好").await;
        wait_until(&h.app, &id, "the reply", |e| replied(e, "你好")).await;
    }
    assert_eq!(given(&h), [None, None]);
    assert_eq!(line(&h, "other", "zh").await, Value::Null);
    assert_eq!(line(&h, "cx", "zh").await["state"], "preparing");
    let _ = std::fs::remove_dir_all(&h.dir);
}

/// The same program added to the library by the person is not given a second time: the session
/// says why, and the router does not offer it. Without a copy of its own the session has the
/// library's, as before.
#[tokio::test(flavor = "multi_thread")]
async fn the_librarys_copy_is_not_given_beside_the_agents_own() {
    let h = on_codex("computer-library", true);
    h.app.k.save_language(&json!({ "language": "en" })).unwrap();
    account(&h, "bare", "codex");
    on_agent(&h, "lead", "bare");
    let program = "/nowhere/Codex Computer Use.app/Contents/MacOS/SkyComputerUseClient";
    let config = json!({ "mcpServers": { "mine": { "command": program, "args": ["mcp"] } } });
    h.app.library.import_mcp_config(&config.to_string()).await.unwrap();
    for (who, note, routed) in [
        ("m1", Some("Not given to this session: this agent already comes with the same program"), false),
        ("lead", None, true),
    ] {
        let id = chat(&h.app.solos, who, "Hello").await;
        wait_until(&h.app, &id, "the reply", |e| replied(e, "Hello")).await;
        let (_, resources) = get(&h.app, &format!("/api/solos/{id}/resources?key=member:lead&lang=en")).await;
        let resources: Value = serde_json::from_str(&resources).unwrap();
        assert_eq!(resources["mcp"]["rows"][0]["note"].as_str(), note, "{resources}");
        let calls = h.calls();
        let opened = calls.lines().rfind(|l| l.starts_with("mcp ")).unwrap();
        assert_eq!(opened.contains("janus-mcp-router"), routed, "the only server behind the router: {opened}");
    }
    let _ = std::fs::remove_dir_all(&h.dir);
}
