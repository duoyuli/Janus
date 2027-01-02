//! What the person writes in an agent's environment, whatever kind it is: the values that may be
//! credentials reach its process and its editor, and nothing else.

use super::*;
use janus_agents::kinds::AgentKind;
use janus_model::chat::NewChat;
use janus_model::who::One;

const KEY: &str = "gateway-key-only-its-process-may-have";

/// Every file under `dir` that has `KEY` in it, by its bytes.
fn holding(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        match std::fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() => holding(&path, out),
            Ok(m) if m.is_file() => {
                let bytes = std::fs::read(&path).unwrap_or_default();
                if bytes.windows(KEY.len()).any(|w| w == KEY.as_bytes()) {
                    out.push(path);
                }
            }
            _ => {}
        }
    }
}

/// Saved over HTTP, checked (all at once, as agents that share an account are after a login) and chatted
/// with: the settings, the lists, the global stream, and every file of the home (the database with its
/// events, the logs) but the agent's own secrets file are without the value.
#[tokio::test(flavor = "multi_thread")]
async fn a_key_in_an_agents_environment_is_nowhere_but_in_its_secrets_file() {
    let h = harness("agent-env", &[("lead", false), ("m1", true)], json!({}));
    let base = format!("http://{}", h.app.k.cfg.addr);
    let http = crate::api::as_this_mac(&h.app.k.cfg.layout);
    let mut heard = h.app.k.changes.subscribe();
    let read = async |path: &str| http.get(format!("{base}{path}")).send().await.unwrap().text().await.unwrap();
    for kind in AgentKind::ALL {
        let id = format!("env-{}", kind.as_str());
        let text = format!("FAKE_DIR={}\nMY_GATEWAY_KEY={KEY}\nPLAIN_SWITCH=1", h.dir.join("fake").display());
        let body = json!({ "newId": id, "kind": kind.as_str(), "name": id, "auth": "apikey", "apiKey": "sk-test",
                           "api": "openai-completions", "baseUrl": "https://gateway.example.com/v1", "envText": text });
        let saved = http
            .post(format!("{base}/api/setup/agents"))
            .header("content-type", "application/json")
            .body(body.to_string())
            .send()
            .await
            .unwrap();
        let status = saved.status();
        let saved = saved.text().await.unwrap();
        assert_eq!(status, 200, "{kind:?}: {saved}");
        assert!(!saved.contains(KEY), "{kind:?}: the answer to saving it: {saved}");
        let check = http.post(format!("{base}/api/agents/{id}/check")).send().await.unwrap();
        assert_eq!(check.status(), 200);
    }
    for kind in AgentKind::ALL {
        let id = format!("env-{}", kind.as_str());
        settle(&h.app, Duration::from_secs(60), || stored_agent(&h, &id)["status"] != "checking").await;
        let checked = stored_agent(&h, &id);
        assert_eq!(checked["status"], "ok", "{kind:?}: {}", checked["check"]);

        let env: Value = serde_json::from_str(&read(&format!("/api/agents/{id}/env")).await).unwrap();
        assert_eq!(env["env"]["MY_GATEWAY_KEY"], KEY, "{kind:?}: its editor shows it");
        let new = NewChat { who: One::Agent(id.clone()), text: "你好".into(), ..NewChat::default() };
        let chat = h.app.solos.create_chat(new).await.unwrap();
        wait_until(&h.app, &chat, "the reply", |e| replied(e, "你好")).await;
    }
    let setup = read("/api/setup").await;
    let agents = serde_json::from_str::<Value>(&setup).unwrap()["agents"].clone();
    for kind in AgentKind::ALL {
        let of = agents.as_array().unwrap().iter().find(|a| a["id"] == format!("env-{}", kind.as_str())).unwrap();
        assert_eq!((&of["env"]["MY_GATEWAY_KEY"], &of["env"]["PLAIN_SWITCH"]), (&Value::Null, &json!("1")), "{kind:?}");
        assert!(of["envText"].as_str().unwrap().lines().any(|l| l == "MY_GATEWAY_KEY"), "{kind:?}: by its name");
    }
    for path in ["/api/setup", "/api/setup-status", "/api/sidebar", "/api/inbox"] {
        assert!(!read(path).await.contains(KEY), "{path}");
    }
    while let Ok(change) = heard.try_recv() {
        assert!(!format!("{change:?}").contains(KEY));
    }
    let mut files = vec![];
    holding(h.app.k.cfg.layout.home(), &mut files);
    let secrets: Vec<PathBuf> = {
        let of = |k: &AgentKind| h.app.k.cfg.layout.agent_secrets(&format!("env-{}", k.as_str()));
        AgentKind::ALL.iter().map(of).collect()
    };
    files.sort();
    let mut want = secrets;
    want.sort();
    assert_eq!(files, want, "only the secrets files have it");
}
