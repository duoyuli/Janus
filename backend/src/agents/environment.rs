//! Claude's manual environment. Public settings can be edited in place. Every other value is
//! write-only and represented by its name with a null value in the agent's env map.

use anyhow::Context;
use anyhow::Result;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;

/// An agent's secrets file (`Layout::agent_secrets`); none yet reads as empty.
pub(crate) fn read_secrets(file: &Path) -> Result<Value> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(Value::Object(serde_json::from_slice(&bytes).context("无法读取 Agent 凭据文件")?)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.into()),
    }
}

/// Save a secrets file (an agent's, the steward's key) as JSON, owner-only and whole, so a failed
/// write never truncates the previous credentials.
pub(crate) fn write_secrets(file: &Path, secrets: &Value) -> Result<()> {
    janus_base::util::write_private(file, &serde_json::to_vec_pretty(secrets)?)
}

/// Keep the API key in its original private slot, including after restoring an older database
/// backup. A null entry in the current agent decides whether the variable is actually set.
pub(crate) fn private_env_value<'a>(secrets: &'a Value, name: &str) -> Option<&'a str> {
    if name == "ANTHROPIC_API_KEY" { &secrets["apiKey"] } else { &secrets["env"][name] }.as_str()
}

/// An unknown variable may contain a gateway credential. Only ordinary Claude settings are
/// returned by the settings API, including an endpoint URL only if it has no embedded credentials.
fn is_public(name: &str, value: &str) -> bool {
    match name {
        "ANTHROPIC_BASE_URL" => reqwest::Url::parse(value).is_ok_and(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
        }),
        "ANTHROPIC_MODEL"
        | "ANTHROPIC_SMALL_FAST_MODEL"
        | "ANTHROPIC_DEFAULT_FABLE_MODEL"
        | "ANTHROPIC_DEFAULT_OPUS_MODEL"
        | "ANTHROPIC_DEFAULT_SONNET_MODEL"
        | "ANTHROPIC_DEFAULT_HAIKU_MODEL"
        | "CLAUDE_CODE_SUBAGENT_MODEL"
        | "CLAUDE_CODE_EFFORT_LEVEL"
        | "CLAUDE_CODE_AUTO_COMPACT_WINDOW"
        | "CLAUDE_CODE_MAX_OUTPUT_TOKENS"
        | "MAX_THINKING_TOKENS"
        | "API_TIMEOUT_MS"
        | "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"
        | "CLAUDE_CODE_DISABLE_NONSTREAMING_FALLBACK" => true,
        _ => false,
    }
}

// @project-doc docs/operations/20261031-security.md#secrets
pub(crate) fn protect_claude_env(env: &mut BTreeMap<String, Option<String>>, secrets: &mut Value) {
    let mut private = Map::new();
    for (name, value) in env {
        if let Some(s) = value.as_deref()
            && !s.is_empty()
            && !is_public(name, s)
        {
            let s = json!(value.take());
            if name == "ANTHROPIC_API_KEY" {
                secrets["apiKey"] = s;
            } else {
                private.insert(name.clone(), s);
            }
        }
    }
    if !private.is_empty() {
        secrets["env"] = Value::Object(private);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::kinds::AgentKind;
    use janus_base::testkit::input;
    use std::collections::HashMap;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn claude_exports_reach_the_runtime_and_private_values_round_trip_by_name() {
        let dir =
            janus_base::testkit::scratch::dir("claude_exports_reach_the_runtime_and_private_values_round_trip_by_name");
        let app = crate::app::test_app(&dir);
        let exports = [
            ("ANTHROPIC_BASE_URL", "https://gateway.example.com"),
            ("ANTHROPIC_AUTH_TOKEN", "test-token-value"),
            ("ANTHROPIC_MODEL", "deepseek-v4.1-flash"),
            ("ANTHROPIC_DEFAULT_OPUS_MODEL", "deepseek-v4.1-flash"),
            ("ANTHROPIC_DEFAULT_SONNET_MODEL", "deepseek-v4.1-flash"),
            ("ANTHROPIC_DEFAULT_HAIKU_MODEL", "deepseek-v4.1-flash"),
            ("CLAUDE_CODE_SUBAGENT_MODEL", "deepseek-v4.1-flash"),
            ("CLAUDE_CODE_EFFORT_LEVEL", "max"),
            ("CLAUDE_CODE_AUTO_COMPACT_WINDOW", "786432"),
        ];
        let mut body = json!({ "kind":"claude", "auth":"apikey", "newId":"gateway",
            "envText":exports.map(|(k,v)| format!("export {k}={v}")).join("\n") });
        let saved = app.save_agent(&input(body.clone())).unwrap();
        let id = "gateway";
        assert_eq!(saved.id, id);
        assert!(app.credential_check(&saved).0);
        let saved = json!(saved);
        let env: HashMap<_, _> = app.spec_for(id).unwrap().env.into_iter().collect();
        for (k, v) in exports {
            assert_eq!(env[k], v);
        }
        assert!(!env.contains_key("ANTHROPIC_API_KEY"));
        assert_eq!(saved["env"].get("ANTHROPIC_AUTH_TOKEN"), Some(&Value::Null));
        assert_eq!(saved["env"]["ANTHROPIC_MODEL"], "deepseek-v4.1-flash");
        for value in [saved, json!(app.agent(id).unwrap()), json!(app.agents().unwrap())] {
            assert!(!value.to_string().contains("test-token-value"));
        }
        // The editor reads every value back, the private one included.
        let shown = app.agent_env(id).unwrap();
        assert_eq!(shown["env"]["ANTHROPIC_AUTH_TOKEN"], "test-token-value");
        assert_eq!(shown["env"]["ANTHROPIC_MODEL"], "deepseek-v4.1-flash");
        let file = app.k.cfg.layout.agent_secrets("gateway");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(app.redact(id, "token=test-token-value"), "token=<secret>");

        body["id"] = json!(id);
        body["envText"] = json!("ANTHROPIC_AUTH_TOKEN\nANTHROPIC_MODEL=other");
        app.save_agent(&input(body.clone())).unwrap();
        let launched = || app.spec_for(id).unwrap().env.into_iter().collect::<HashMap<_, _>>();
        assert_eq!(launched()["ANTHROPIC_AUTH_TOKEN"], "test-token-value");
        body["envText"] = json!("ANTHROPIC_AUTH_TOKEN=");
        app.save_agent(&input(body.clone())).unwrap();
        assert!(!launched().contains_key("ANTHROPIC_AUTH_TOKEN"));
        body["envText"] = json!("ANTHROPIC_AUTH_TOKEN");
        assert!(app.save_agent(&input(body.clone())).is_err(), "an absent value cannot be retained");
        body["envText"] = json!("export ANTHROPIC_API_KEY='new-test-key'\nHOME=/outside");
        app.save_agent(&input(body.clone())).unwrap();
        assert_eq!(launched()["ANTHROPIC_API_KEY"], "new-test-key");
        assert_ne!(launched()["HOME"], "/outside");
        body["envText"] = json!("MY_GATEWAY_SECRET=private-value");
        let saved = json!(app.save_agent(&input(body.clone())).unwrap());
        assert!(!launched().contains_key("ANTHROPIC_API_KEY"), "deleting a line removes its value");
        assert!(!saved.to_string().contains("private-value"));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("new-test-key"));
    }

    #[test]
    fn no_agent_can_be_pointed_at_a_config_folder_of_its_own_choosing() {
        let dir = janus_base::testkit::scratch::dir("no_agent_can_be_pointed_at_a_config_folder_of_its_own_choosing");
        let app = crate::app::test_app(&dir);
        // Every agent's config folder variable, set on every kind of agent: none gets through.
        let text: Vec<String> = AgentKind::ALL
            .iter()
            .filter_map(|r| r.profile().config_dir_var())
            .map(|v| format!("{v}=/outside"))
            .collect();
        for kind in AgentKind::ALL {
            let id = format!("own-{}", kind.as_str());
            // Each with the credential it asks for, as the e2e tests' agents have.
            let key = match kind {
                AgentKind::Codex => "",
                AgentKind::Claude => "\nANTHROPIC_AUTH_TOKEN=test-token",
                AgentKind::Pi | AgentKind::Opencode | AgentKind::Antigravity | AgentKind::Grok => "",
            };
            let env_text = text.join("\n") + "\nOWN=mine" + key;
            let body = json!({ "id": id, "kind": kind.as_str(), "auth": "apikey", "apiKey": "sk-test", "envText": env_text,
                               "api": "openai-completions", "baseUrl": "https://gateway.example.com/v1" });
            app.save_agent(&input(body.clone())).unwrap();
            let spec = app.spec_for(&id).unwrap();
            assert!(!spec.args.iter().any(|a| a == "/outside"), "{kind:?}: its config folder is its own");
            let env = spec.env;
            assert!(env.iter().any(|(k, v)| k == "OWN" && v == "mine"), "{kind:?}: its own variables still go");
            let outside: Vec<&String> = env.iter().filter(|(_, v)| v == "/outside").map(|(k, _)| k).collect();
            assert!(outside.is_empty(), "{kind:?} launched with {outside:?} pointing outside");
        }
    }

    /// Pi's custom API reaches its launcher as one variable, the key with it; the key stays out of
    /// the stored agent. Its fields are checked as they are saved.
    #[test]
    fn pi_custom_api_reaches_the_launcher() {
        let dir = janus_base::testkit::scratch::dir("pi_custom_api_reaches_the_launcher");
        let app = crate::app::test_app(&dir);
        let body = json!({ "id": "pi-gw", "kind": "pi", "auth": "apikey", "api": "anthropic-messages",
                           "baseUrl": "http://127.0.0.1:3425", "apiKey": "pi-test-key", "model": "claude-opus-5-5" });
        let saved = app.save_agent(&input(body.clone())).unwrap();
        assert_eq!(app.credential_check(&saved), (true, "已保存 Base URL 和 API Key".to_string()));
        assert!(!json!(app.agents().unwrap()).to_string().contains("pi-test-key"));
        let env: HashMap<_, _> = app.spec_for("pi-gw").unwrap().env.into_iter().collect();
        let provider: Value = serde_json::from_str(&env[crate::agents::kinds::PI_PROVIDER_VAR]).unwrap();
        assert_eq!(
            provider,
            json!({ "api": "anthropic-messages", "baseUrl": "http://127.0.0.1:3425", "apiKey": "pi-test-key", "model": "claude-opus-5-5" })
        );

        let refused = |change: Value| {
            let mut b = body.clone();
            b.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
            app.save_agent(&input(b)).unwrap_err().to_string()
        };
        assert!(refused(json!({ "baseUrl": "" })).contains("Base URL"));
        assert!(refused(json!({ "api": "gemini" })).contains("接口格式"));
        assert!(refused(json!({ "envText": "ANTHROPIC_API_KEY=other" })).contains("ANTHROPIC_API_KEY"));
        // Copying this Mac's setup passes no custom API.
        let source = dir.join("pi-agent");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("models.json"), "{}").unwrap();
        let copied = json!({ "id": "pi-copy", "kind": "pi", "auth": "import", "source": source.to_string_lossy() });
        app.save_agent(&input(copied)).unwrap();
        assert!(app.spec_for("pi-copy").unwrap().env.iter().all(|(k, _)| k != crate::agents::kinds::PI_PROVIDER_VAR));
    }

    #[test]
    fn claude_gives_up_on_a_silent_model_request_after_two_minutes_unless_the_agent_says_otherwise() {
        let dir = janus_base::testkit::scratch::dir("claude_silent_request_timeout");
        let app = crate::app::test_app(&dir);
        let timeout = |env_text: &str| {
            let body = json!({ "id": "gateway", "kind": "claude", "auth": "apikey", "envText": env_text });
            app.save_agent(&input(body.clone())).unwrap();
            let env: HashMap<_, _> = app.spec_for("gateway").unwrap().env.into_iter().collect();
            env.get("API_TIMEOUT_MS").cloned()
        };
        assert_eq!(timeout("ANTHROPIC_MODEL=m").as_deref(), Some("120000"));
        assert_eq!(timeout("API_TIMEOUT_MS=600000").as_deref(), Some("600000"));
        assert_eq!(timeout("API_TIMEOUT_MS="), None, "an empty value unsets the default");
    }
}
