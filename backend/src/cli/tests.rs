//! The command against a served test app, asking as it asks: the local token read from Janus home.
//! Checks and sign-ins against stand-in agents are the end-to-end scenario's (`cli`).

use super::*;
use crate::api::setup_router;
use crate::app::{App, test_app};
use std::sync::Arc;

/// A test app serving the routes that set Janus up (`api::setup_router`), and how the command
/// reaches it.
async fn served(name: &str) -> (Arc<App>, impl Fn() -> Janus) {
    let app = test_app(&janus_base::testkit::scratch::dir(&format!("cli-{name}")));
    // The default digital employees, as a start writes them.
    app.library.sync_seeds().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let service = setup_router(app.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move {
        let _ = axum::serve(listener, service).await;
    });
    let token = std::fs::read_to_string(app.k.cfg.layout.local_token()).unwrap().trim().to_string();
    (app, move || Janus::at(base.clone(), token.clone()))
}

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_string).collect()
}

fn no_env(_: &str) -> Option<String> {
    None
}

/// `janus <line>` with `stdin`: its output and exit status, or the error.
async fn janus(j: Janus, line: &str, stdin: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<(Value, i32)> {
    let (out, code) = run(Ok(j), &words(line), &mut stdin.as_bytes(), env).await?;
    Ok((serde_json::from_str(&out).unwrap_or(Value::String(out)), code))
}

#[test]
fn a_command_line_is_read_strictly() {
    let allowed = ["--name", "--no-check", "--control"];
    let line = Line::parse(&words("x --name=Codex --control a=b --control c=d --no-check"), &allowed).unwrap();
    assert_eq!(line.words, ["x"]);
    assert_eq!(line.one("--name"), Some("Codex"));
    assert_eq!(line.options["--control"], ["a=b", "c=d"]);
    assert!(line.has("--no-check"));
    for (bad, why) in [
        ("x --nope 1", "没有 --nope"),
        ("x --name", "后面要有值"),
        ("x --no-check=1", "不带值"),
        ("x --name a y", "多余的参数"),
    ] {
        let err = Line::parse(&words(bad), &allowed).unwrap_err();
        assert!(err.is::<Usage>() && err.to_string().contains(why), "{bad}: {err}");
    }
}

#[test]
fn given_environment_lines_replace_only_their_own() {
    let current = "FAKE_DIR=/a\nANTHROPIC_AUTH_TOKEN\nexport ANTHROPIC_MODEL=x";
    let merged = merge_env(current, "export ANTHROPIC_MODEL=y\n# note\n\nNEW=1");
    assert_eq!(merged, "FAKE_DIR=/a\nANTHROPIC_AUTH_TOKEN\nexport ANTHROPIC_MODEL=y\nNEW=1");
}

/// A credential comes from stdin or a variable, one place per command, never empty.
#[test]
fn credentials_come_from_stdin_or_a_variable() {
    let line = |l: &str| Line::parse(&words(l), &["--api-key-env", "--api-key-stdin", "--token-stdin"]).unwrap();
    let env = |k: &str| (k == "KEY").then(|| " sk-1 ".to_string());
    let got = secret(&line("--api-key-env KEY"), "--api-key-env", "--api-key-stdin", &mut "".as_bytes(), &env);
    assert_eq!(got.unwrap().as_deref(), Some("sk-1"));
    let missing = secret(&line("--api-key-env NOPE"), "--api-key-env", "--api-key-stdin", &mut "".as_bytes(), &env);
    assert!(missing.unwrap_err().to_string().contains("NOPE"));
    let piped = secret(&line("--api-key-stdin"), "--api-key-env", "--api-key-stdin", &mut "sk-2\n".as_bytes(), &env);
    assert_eq!(piped.unwrap().as_deref(), Some("sk-2"));
    let empty = secret(&line("--api-key-stdin"), "--api-key-env", "--api-key-stdin", &mut "\n".as_bytes(), &env);
    assert!(empty.is_err());
    let both = secret(
        &line("--api-key-env KEY --api-key-stdin"),
        "--api-key-env",
        "--api-key-stdin",
        &mut "".as_bytes(),
        &env,
    );
    assert!(both.unwrap_err().is::<Usage>());
    assert!(one_stdin(&line("--api-key-stdin --token-stdin")).unwrap_err().is::<Usage>());
}

/// Status, an agent added and changed, a digital employee bound to it, the steward's model: the
/// credentials go where Janus keeps them and never come back out.
#[tokio::test]
async fn the_command_sets_up_the_three_and_prints_no_credential() {
    let (app, j) = served("setup").await;
    let (status, code) = janus(j(), "status", "", &no_env).await.unwrap();
    assert_eq!(code, 0);
    let left = status["left"].to_string();
    assert!(left.contains("还没有通过检查的 Agent") && left.contains("管家还没有配模型"), "{left}");
    assert!(status["kinds"].as_array().unwrap().iter().any(|k| k["id"] == "pi" && k["canLead"] == false));
    assert!(status["left"].to_string().contains("招聘顾问"), "the recruiter has no agent yet");

    // An agent, its key from a variable of the command's environment.
    let env = |k: &str| (k == "MY_KEY").then(|| "sk-cli-secret-1".to_string());
    let add = "agent add codex --id cx --name Codex --auth apikey --base-url https://gw.example/v1 --api-key-env MY_KEY --no-check";
    let (agent, code) = janus(j(), add, "", &env).await.unwrap();
    assert_eq!(code, 0);
    assert_eq!((agent["id"].as_str(), agent["baseUrl"].as_str()), (Some("cx"), Some("https://gw.example/v1")));
    assert!(!agent.to_string().contains("sk-cli-secret-1"), "{agent}");
    let kept = std::fs::read_to_string(app.k.cfg.layout.agent_secrets("cx")).unwrap();
    assert!(kept.contains("sk-cli-secret-1"), "the key is in the agent's secrets file");

    // Standing instructions given in the app, which the command has no option for.
    let mut edited = app.agents.agents().unwrap().iter().map(|c| json!(c)).find(|c| c["id"] == "cx").unwrap();
    edited["prompt"] = json!("Answer in French.");
    j().send("POST", "/api/setup/agents", &edited).await.unwrap();

    // Changed: what is not given stays, the key is kept, environment lines are laid over.
    let (agent, _) =
        janus(j(), "agent set cx --name Codex2 --env-stdin --no-check", "RUST_LOG=info\nTOKEN_X=t-1", &no_env)
            .await
            .unwrap();
    assert_eq!((agent["name"].as_str(), agent["baseUrl"].as_str()), (Some("Codex2"), Some("https://gw.example/v1")));
    let kept = std::fs::read_to_string(app.k.cfg.layout.agent_secrets("cx")).unwrap();
    assert!(kept.contains("sk-cli-secret-1") && kept.contains("t-1"), "both are in the agent's secrets file");
    assert_eq!(agent["envText"], "RUST_LOG=info\nTOKEN_X", "what may be a credential by its name alone: {agent}");
    assert_eq!(agent["prompt"], "Answer in French.", "a field the command does not name is kept");

    // Bound, as a lead: Codex can lead. The app hears of it and reads the employees again.
    let mut heard = app.k.changes.subscribe();
    let (employee, code) =
        janus(j(), "employee bind recruiter --agent cx --model gpt-x --lead", "", &no_env).await.unwrap();
    assert_eq!(code, 0);
    assert!(
        std::iter::from_fn(|| heard.try_recv().ok()).any(|c| matches!(c, janus_kernel::Change::Employees)),
        "an employee bound from the command reaches the app"
    );
    assert_eq!(
        (employee["agent"].as_str(), employee["model"].as_str(), employee["lead"].as_bool()),
        (Some("cx"), Some("gpt-x"), Some(true))
    );
    // By name too, in either language; a name of the person's own is the only one it goes by.
    for named in ["招聘顾问", "Recruiter"] {
        let (bound, _) = janus(j(), &format!("employee bind {named} --model gpt-x"), "", &no_env).await.unwrap();
        assert_eq!(bound["id"], "recruiter", "{named}");
    }
    let mut renamed = json!(app.library.employee("friend").unwrap());
    renamed["name"] = json!("a/b?");
    j().send("POST", "/api/setup/employees", &renamed).await.unwrap();
    let (bound, _) = janus(j(), "employee bind a/b? --agent cx", "", &no_env).await.unwrap();
    assert_eq!(bound["id"], "friend");
    let gone = janus(j(), "employee bind 老友 --agent cx", "", &no_env).await.unwrap_err();
    assert!(gone.to_string().contains("老友"), "{gone}");
    let refused = janus(j(), "employee bind recruiter --permission x", "", &no_env).await.unwrap_err();
    assert!(refused.to_string().contains("权限选项"), "an agent without one permission control: {refused}");
    let missing = janus(j(), "employee bind nobody --agent cx", "", &no_env).await.unwrap_err();
    assert!(missing.to_string().contains("没有数字员工「nobody」"), "{missing}");

    // The steward's model, its key piped in.
    let (shown, _) =
        janus(j(), "steward set --api anthropic --model claude-x --api-key-stdin", "sk-steward-2\n", &no_env)
            .await
            .unwrap();
    assert_eq!(
        (shown["steward"]["model"].as_str(), shown["steward"]["keySet"].as_bool()),
        (Some("claude-x"), Some(true))
    );
    assert_eq!(shown["steward"]["step"], "consent", "only the person consents, in the app");
    assert!(!shown.to_string().contains("sk-steward-2"));
    assert!(shown["left"].to_string().contains("隐私说明"), "{shown}");
    let (status, _) = janus(j(), "status", "", &no_env).await.unwrap();
    let all = status.to_string();
    assert!(!["sk-cli-secret-1", "sk-steward-2", "t-1"].iter().any(|s| all.contains(s)), "no credential in the status");
}

/// Changing how an agent signs in leaves behind the variables that were its way in, such as the address
/// of Claude's custom API, which its account would go to otherwise; other variables stay with it.
#[tokio::test]
async fn another_way_to_sign_in_drops_the_variables_of_the_one_before() {
    let (app, j) = served("env-way").await;
    let gateway = "ANTHROPIC_BASE_URL=https://gw.example/v1\nANTHROPIC_AUTH_TOKEN=t-1";
    let add = "agent add claude --id cc --name cc --auth apikey --env-stdin --no-check";
    let (agent, _) = janus(j(), add, gateway, &no_env).await.unwrap();
    assert!(agent["envText"].as_str().unwrap().contains("gw.example"), "{agent}");

    let (agent, _) = janus(j(), "agent set cc --auth account --no-check", "", &no_env).await.unwrap();
    assert_eq!((agent["auth"].as_str(), agent["envText"].as_str()), (Some("account"), Some("")), "{agent}");
    let secrets = std::fs::read_to_string(app.k.cfg.layout.agent_secrets("cc")).unwrap_or_default();
    assert!(!secrets.contains("t-1"), "its token is gone too");

    janus(j(), "agent set cc --env-stdin --no-check", "HTTPS_PROXY=http://127.0.0.1:1", &no_env).await.unwrap();
    let (agent, _) = janus(j(), "agent set cc --auth oauth --token-stdin --no-check", "tok", &no_env).await.unwrap();
    assert!(agent["envText"].as_str().unwrap().contains("HTTPS_PROXY"), "{agent}");
}

/// A wrong command line exits 2 before anything is asked; a command without the local token of the
/// running Janus is refused.
#[tokio::test]
async fn usage_and_a_wrong_token_are_told_apart() {
    let (_app, j) = served("refused").await;
    for line in ["agent add codex", "agent frob", "employee bind", "steward set"] {
        let err = janus(j(), line, "", &no_env).await.unwrap_err();
        assert!(err.is::<Usage>(), "{line}: {err}");
    }
    let wrong = Janus::at(j().base, "0".repeat(64));
    let err = janus(wrong, "status", "", &no_env).await.unwrap_err();
    assert!(err.to_string().contains("本机令牌"), "{err}");
    let (guide, _) = janus(j(), "guide", "", &no_env).await.unwrap();
    assert!(guide.as_str().unwrap().starts_with("# 用命令行配置 Janus"), "in the app's language");
}

/// The command finds a Janus that is not on the configured address by the address it wrote down
/// when it started listening; without that, it says it cannot reach Janus.
#[tokio::test]
async fn janus_is_found_where_it_wrote_its_address() {
    let (app, j) = served("find").await;
    let layout = &app.k.cfg.layout;
    let closed = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().to_string();
    let err = Janus::find_in(layout, &closed).await.err().unwrap();
    assert!(err.to_string().contains("连不上 Janus"), "{err}");
    let served = j().base.trim_start_matches("http://").to_string();
    janus_base::util::write_whole(&layout.addr_file(), served.as_bytes()).unwrap();
    let found = Janus::find_in(layout, &closed).await.unwrap();
    assert_eq!(found.base, j().base);
}

/// Only an `agents` message naming the agent, or a `lagged`, sends the command to read it
/// again; the same words inside another message do not.
#[test]
fn a_stream_message_is_read_by_its_event_and_data() {
    let about = |event: &str, data: &str| format!("event: {event}\ndata: {data}\n\n");
    assert!(names_agent(&about("agents", r#"{"agent":"cx"}"#), "cx"));
    assert!(!names_agent(&about("agents", r#"{"agent":"cx2"}"#), "cx"));
    assert!(names_agent(&about("lagged", "{}"), "cx"));
    assert!(!names_agent(&about("run", r#"{"agent":"cx"}"#), "cx"), "another kind of message");
    assert!(!names_agent(&about("agents", "not json"), "cx"));
    assert!(!names_agent(": keep-alive\n\n", "cx"));
}

/// The guide and the usage name the kinds of agent from their profiles: every kind, the ones that
/// can lead and the others, with nothing left of the placeholders.
#[test]
fn the_guide_names_the_kinds_from_their_profiles() {
    let zh = guide(Lang::Zh);
    assert!(
        zh.contains("只有 Codex、Claude Code 和 Grok 能当（`canLead`），Pi、OpenCode 和 Antigravity 可以做协作者"),
        "{zh}"
    );
    assert!(zh.contains("Agent（Codex、Claude Code、Pi、OpenCode、Antigravity 或 Grok）"));
    let en = guide(Lang::En);
    assert!(en.contains("only Codex, Claude Code and Grok can lead"), "{en}");
    for text in [&zh, &en] {
        assert!(!["{", "}"].iter().any(|b| text.contains(b)), "a placeholder is left: {text}");
        assert!(text.contains("janus agent add <codex|claude|pi|opencode|antigravity|grok>"), "{text}");
    }
    assert!(usage_lines().contains("janus agent add <codex|claude|pi|opencode|antigravity|grok>"));
}

/// For every kind, the guide says how to find it on this Mac, every way it signs in with the
/// options that way takes, and the variable its key is commonly in.
#[test]
fn the_guide_covers_every_kind() {
    for text in [guide(Lang::Zh), guide(Lang::En)] {
        let look = text.lines().find(|l| l.contains(janus_base::sys::words(Lang::Zh).find_programs)).unwrap();
        for kind in AgentKind::ALL {
            let p = kind.profile();
            assert!(look.contains(&format!("`{}`", p.home)), "{kind}: {look}");
            assert!(look.split(['`', ' ']).any(|w| w == p.command), "{kind}: {look}");
            let ways = text.lines().find(|l| l.contains(&format!("`{kind}`")) && l.contains("`import`"));
            let ways = ways.unwrap_or_else(|| panic!("no ways to sign in for {kind}: {text}"));
            for auth in p.catalog.auths {
                assert!(ways.contains(&format!("`{}`", auth.id.as_str())), "{kind}: {ways}");
            }
            assert!(p.api_key_var.is_none_or(|v| text.contains(v)), "{kind}: the variable of its key");
        }
        let ways = |kind: &str| text.lines().find(|l| l.contains(&format!("`{kind}`"))).unwrap().to_string();
        assert!(ways("opencode").contains("--env-stdin") && ways("grok").contains("--api-key-*"), "{text}");
        assert!(ways("grok").contains("janus agent login") && !ways("opencode").contains("janus agent login"));
    }
}

/// Every kind can be added from the command, and one that is none is told which there are.
#[tokio::test]
async fn every_kind_is_added_from_the_command() {
    let (_app, j) = served("kinds").await;
    let env = |k: &str| (k == "MY_KEY").then(|| "sk-cli-any-kind".to_string());
    for kind in AgentKind::ALL {
        let p = kind.profile();
        let api = p.catalog.auth("apikey");
        let mut line = format!("agent add {kind} --id x-{kind} --auth apikey --no-check");
        for field in api.fields {
            line += match field.key {
                FieldKey::ApiKey => " --api-key-env MY_KEY",
                FieldKey::BaseUrl => " --base-url https://gw.example/v1",
                FieldKey::Api => " --api openai-completions",
                _ => "",
            };
        }
        let stdin = if api.env { "SOME_API_KEY=sk-cli-any-kind" } else { "" };
        line += if api.env { " --env-stdin" } else { "" };
        let (agent, code) = janus(j(), &line, stdin, &env).await.unwrap_or_else(|e| panic!("{line}: {e:#}"));
        assert_eq!((code, agent["kind"].as_str()), (0, Some(kind.as_str())), "{line}: {agent}");
        assert_eq!(agent["canLead"], p.can_lead(), "{agent}");
    }
    let err = janus(j(), "agent add --auth apikey", "", &no_env).await.unwrap_err().to_string();
    assert!(AgentKind::ALL.iter().all(|k| err.contains(k.as_str())), "{err}");
}
