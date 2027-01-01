//! How a session of an agent is started: its ACP process, with the agent's sandbox, its
//! runtime and the variables and credentials configured on it (`Sessions::spec_for`).

use crate::Sessions;
use crate::acp::client::AgentSpec;
use anyhow::Context;
use anyhow::Result;
use janus_agents::catalog::override_env;
use janus_agents::environment::{private_env_value, read_secrets};
use janus_agents::kinds::{ConfigDir, Place};
use janus_agents::sandbox::is_sandbox_var;
use janus_base::paths::Written;

impl Sessions {
    /// How to start this agent's ACP process, with its isolated home and credentials. Read anew each
    /// time a session opens and never kept in a record's snapshot: credentials stay out of the
    /// database, and a sign-in the person fixed reaches the work already started.
    // @project-doc docs/interfaces/20261031-configuration.md#agent_env
    pub fn spec_for(&self, id: &str) -> Result<AgentSpec> {
        let c = self.agents.agent(id)?;
        // Before its credentials: saved meanwhile, what this process reports is of the account before.
        let quota = self.agents.quota_reporter(id, c.kind);
        let s = read_secrets(&self.k.cfg.layout.agent_secrets(id))?;
        let secret = |k: &str| s[k].as_str().unwrap_or("").to_string();
        let home = self.agents.agent_config(id).written();
        // Sandbox first, then the runtime's defaults and the variables configured on this agent
        // (an empty value unsets one), then its isolation and credentials, so nothing the user
        // typed can point the agent back at the host's own directories.
        let kind = c.kind;
        let mut env = self.agents.sandbox_env(id, kind)?;
        env.extend(kind.profile().default_env.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        for (k, v) in c.env.iter().filter(|(k, _)| !is_sandbox_var(k)) {
            let value = v
                .as_deref()
                .or_else(|| private_env_value(kind, &s, k))
                .with_context(|| format!("请在环境变量中重新填写 {k}"))?;
            override_env(&mut env, k, value);
        }
        for (k, v) in s["importedEnv"].as_object().into_iter().flatten().filter(|(k, _)| !is_sandbox_var(k)) {
            override_env(&mut env, k, v.as_str().unwrap_or(""));
        }
        kind.driver().prepare_config(
            &c,
            &Place {
                config: &self.agents.agent_config(id),
                home: &self.k.cfg.layout.agent_sandbox(id).home,
                mac_signed_in: self.agents.mac_signed_in(kind),
                person: &self.k.cfg.host_home,
                rules: &self.agents.hidden_from(Some(kind))?,
            },
        )?;
        if let Some(var) = kind.profile().config_dir_var() {
            env.push((var.to_string(), home.clone()));
        }
        // The runtime bundles the agent's CLI. A path chosen on the agent overrides it.
        if let (Some(b), Some(var)) = (c.configured_command(&self.k.cfg.host_home), kind.profile().command_var) {
            env.push((var.to_string(), b));
        }
        env.extend(kind.profile().launch_env(&c, &secret).into_iter().map(|(k, v)| (k.to_string(), v)));
        let (entry, version) = self.agents.runtime_entry(kind)?;
        env.extend(self.agents.runtime_env(kind, &entry));
        let runtime = kind.profile().runtime;
        let (program, mut args) = runtime.command(&entry, &self.k.cfg.node, runtime.acp_args());
        if let ConfigDir::Flag(flag) = kind.profile().config_dir {
            args.extend([flag.to_string(), home]);
        }
        // What the session runs from stays as it is while the session lives: the runtime's version,
        // and the agent's copy of the program that operates this computer.
        let pins = std::iter::once(version).chain(self.agents.hold_computer_use(id, kind)).collect();
        Ok(AgentSpec {
            id: id.to_string(),
            kind,
            name: c.name.clone(),
            program,
            args,
            env,
            pins,
            quota,
            background: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use janus_agents::kinds::AgentKind;
    use janus_base::paths::Written;
    use janus_base::testkit::input;
    use serde_json::{Value, json};
    use std::collections::HashMap;

    #[test]
    fn claude_exports_reach_the_runtime_and_private_values_round_trip_by_name() {
        let dir =
            janus_base::testkit::scratch::dir("claude_exports_reach_the_runtime_and_private_values_round_trip_by_name");
        let sessions = crate::testkit::sessions(&dir);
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
        let saved = sessions.agents.save_agent(&input(body.clone())).unwrap();
        let id = "gateway";
        assert_eq!(saved.id, id);
        assert!(sessions.credential_check(&saved).0);
        let saved = json!(saved);
        let env: HashMap<_, _> = sessions.spec_for(id).unwrap().env.into_iter().collect();
        for (k, v) in exports {
            assert_eq!(env[k], v);
        }
        assert!(!env.contains_key("ANTHROPIC_API_KEY"));
        assert_eq!(saved["env"].get("ANTHROPIC_AUTH_TOKEN"), Some(&Value::Null));
        assert_eq!(saved["env"]["ANTHROPIC_MODEL"], "deepseek-v4.1-flash");
        for value in [saved, json!(sessions.agents.agent(id).unwrap()), json!(sessions.agents.agents().unwrap())] {
            assert!(!value.to_string().contains("test-token-value"));
        }
        // The editor reads every value back, the private one included.
        let shown = sessions.agents.agent_env(id).unwrap();
        assert_eq!(shown["env"]["ANTHROPIC_AUTH_TOKEN"], "test-token-value");
        assert_eq!(shown["env"]["ANTHROPIC_MODEL"], "deepseek-v4.1-flash");
        let file = sessions.k.cfg.layout.agent_secrets("gateway");
        assert!(janus_base::testkit::system::is_owner_only(&file));
        assert_eq!(sessions.agents.redact(id, "token=test-token-value"), "token=<secret>");

        body["id"] = json!(id);
        body["envText"] = json!("ANTHROPIC_AUTH_TOKEN\nANTHROPIC_MODEL=other");
        sessions.agents.save_agent(&input(body.clone())).unwrap();
        let launched = || sessions.spec_for(id).unwrap().env.into_iter().collect::<HashMap<_, _>>();
        assert_eq!(launched()["ANTHROPIC_AUTH_TOKEN"], "test-token-value");
        body["envText"] = json!("ANTHROPIC_AUTH_TOKEN=");
        sessions.agents.save_agent(&input(body.clone())).unwrap();
        assert!(!launched().contains_key("ANTHROPIC_AUTH_TOKEN"));
        body["envText"] = json!("ANTHROPIC_AUTH_TOKEN");
        assert!(sessions.agents.save_agent(&input(body.clone())).is_err(), "an absent value cannot be retained");
        body["envText"] = json!("export ANTHROPIC_API_KEY='new-test-key'\nHOME=/outside");
        sessions.agents.save_agent(&input(body.clone())).unwrap();
        assert_eq!(launched()["ANTHROPIC_API_KEY"], "new-test-key");
        assert_ne!(launched()["HOME"], "/outside");
        body["envText"] = json!("MY_GATEWAY_SECRET=private-value");
        let saved = json!(sessions.agents.save_agent(&input(body.clone())).unwrap());
        assert!(!launched().contains_key("ANTHROPIC_API_KEY"), "deleting a line removes its value");
        assert!(!saved.to_string().contains("private-value"));
        assert!(!std::fs::read_to_string(&file).unwrap().contains("new-test-key"));
    }

    /// What Codex, Grok and Antigravity are given in variables is kept as Claude Code's is: the
    /// agent has the names, its process and its editor the values. `ANTHROPIC_API_KEY` is a variable
    /// like any other there, beside the custom API's key.
    #[test]
    fn a_key_in_any_agents_environment_is_kept_with_its_secrets() {
        let dir = janus_base::testkit::scratch::dir("a_key_in_any_agents_environment_is_kept_with_its_secrets");
        let sessions = crate::testkit::sessions(&dir);
        for kind in [AgentKind::Codex, AgentKind::Grok, AgentKind::Antigravity] {
            let id = kind.as_str();
            let mut body = json!({ "newId": id, "kind": id, "auth": "apikey", "apiKey": "sk-of-its-own",
                "envText": "GW_KEY=gateway-secret\nANTHROPIC_API_KEY=another-secret\nRUST_LOG=info\n\
                            OPENAI_BASE_URL=https://me:pass@gw.example.com/v1" });
            sessions.agents.save_agent(&input(body.clone())).unwrap();
            let secret = ["gateway-secret", "another-secret", "me:pass", "sk-of-its-own"];
            let hidden = |what: &str| {
                for value in [json!(sessions.agents.agent(id).unwrap()), json!(sessions.agents.agents().unwrap())] {
                    assert!(!secret.iter().any(|s| value.to_string().contains(s)), "{id}, {what}: {value}");
                }
            };
            hidden("as first saved");
            assert_eq!(sessions.agents.agent(id).unwrap().env["RUST_LOG"].as_deref(), Some("info"));
            let launched = || sessions.spec_for(id).unwrap().env.into_iter().collect::<HashMap<_, _>>();
            let own = kind.profile().api_key_var.unwrap();
            let env = launched();
            let of = |k: &str| env[k].as_str();
            assert_eq!((of("GW_KEY"), of("ANTHROPIC_API_KEY")), ("gateway-secret", "another-secret"), "{id}");
            assert_eq!(of(own), "sk-of-its-own", "{id}: neither took the other's place");
            assert_eq!(sessions.agents.agent_env(id).unwrap()["env"]["GW_KEY"], "gateway-secret");
            assert_eq!(sessions.agents.redact(id, "GW gateway-secret"), "GW <secret>");

            // Saved again by its names alone, and then signed in another way: the values stay.
            body["id"] = json!(id);
            body["apiKey"] = json!("");
            body["envText"] = json!("GW_KEY\nANTHROPIC_API_KEY\nRUST_LOG=info");
            sessions.agents.save_agent(&input(body.clone())).unwrap();
            assert_eq!((launched()["GW_KEY"].as_str(), launched()[own].as_str()), ("gateway-secret", "sk-of-its-own"));
            let account = kind.profile().account_login.as_ref().unwrap().auth;
            body["auth"] = json!(account);
            sessions.agents.save_agent(&input(body.clone())).unwrap();
            hidden("signed in with an account");
            let env = launched();
            assert_eq!(env["GW_KEY"], "gateway-secret");
            assert!(!env.values().any(|v| v == "sk-of-its-own"), "{id}: the custom API's key went with it");
            // A line taken out takes its value along.
            body["envText"] = json!("GW_KEY");
            sessions.agents.save_agent(&input(body.clone())).unwrap();
            let kept = std::fs::read_to_string(sessions.k.cfg.layout.agent_secrets(id)).unwrap();
            assert!(kept.contains("gateway-secret") && !kept.contains("another-secret"), "{kept}");
        }
    }

    #[test]
    fn no_agent_can_be_pointed_at_a_config_folder_of_its_own_choosing() {
        let dir = janus_base::testkit::scratch::dir("no_agent_can_be_pointed_at_a_config_folder_of_its_own_choosing");
        let sessions = crate::testkit::sessions(&dir);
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
            sessions.agents.save_agent(&input(body.clone())).unwrap();
            let spec = sessions.spec_for(&id).unwrap();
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
        let sessions = crate::testkit::sessions(&dir);
        let body = json!({ "id": "pi-gw", "kind": "pi", "auth": "apikey", "api": "anthropic-messages",
                           "baseUrl": "http://127.0.0.1:3425", "apiKey": "pi-test-key", "model": "claude-opus-5-5" });
        let saved = sessions.agents.save_agent(&input(body.clone())).unwrap();
        assert_eq!(sessions.credential_check(&saved), (true, "已保存 Base URL 和 API Key".to_string()));
        assert!(!json!(sessions.agents.agents().unwrap()).to_string().contains("pi-test-key"));
        let env: HashMap<_, _> = sessions.spec_for("pi-gw").unwrap().env.into_iter().collect();
        let provider: Value = serde_json::from_str(&env[janus_agents::kinds::PI_PROVIDER_VAR]).unwrap();
        assert_eq!(
            provider,
            json!({ "api": "anthropic-messages", "baseUrl": "http://127.0.0.1:3425", "apiKey": "pi-test-key", "model": "claude-opus-5-5" })
        );

        let refused = |change: Value| {
            let mut b = body.clone();
            b.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
            sessions.agents.save_agent(&input(b)).unwrap_err().to_string()
        };
        assert!(refused(json!({ "baseUrl": "" })).contains("Base URL"));
        assert!(refused(json!({ "api": "gemini" })).contains("接口格式"));
        assert!(refused(json!({ "envText": "ANTHROPIC_API_KEY=other" })).contains("ANTHROPIC_API_KEY"));
        // Copying this Mac's setup passes no custom API.
        let source = dir.join("pi-agent");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("models.json"), "{}").unwrap();
        let copied = json!({ "id": "pi-copy", "kind": "pi", "auth": "import", "source": source.written() });
        sessions.agents.save_agent(&input(copied)).unwrap();
        assert!(
            sessions.spec_for("pi-copy").unwrap().env.iter().all(|(k, _)| k != janus_agents::kinds::PI_PROVIDER_VAR)
        );
    }

    #[test]
    fn claude_gives_up_on_a_silent_model_request_after_two_minutes_unless_the_agent_says_otherwise() {
        let dir = janus_base::testkit::scratch::dir("claude_silent_request_timeout");
        let sessions = crate::testkit::sessions(&dir);
        let timeout = |env_text: &str| {
            let body = json!({ "id": "gateway", "kind": "claude", "auth": "apikey", "envText": env_text });
            sessions.agents.save_agent(&input(body.clone())).unwrap();
            let env: HashMap<_, _> = sessions.spec_for("gateway").unwrap().env.into_iter().collect();
            env.get("API_TIMEOUT_MS").cloned()
        };
        assert_eq!(timeout("ANTHROPIC_MODEL=m").as_deref(), Some("120000"));
        assert_eq!(timeout("API_TIMEOUT_MS=600000").as_deref(), Some("600000"));
        assert_eq!(timeout("API_TIMEOUT_MS="), None, "an empty value unsets the default");
    }
}
