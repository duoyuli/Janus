//! Codex, started through its official ACP runtime (`codex-acp`).

use super::{Driver, InstructionChannel, RecordLayout};
use crate::agents::catalog::{Auth, Field, FieldKey, FieldType, Kind, api_key};
use crate::agents::local_config::rewrite;
use crate::agents::runtimes::RuntimeDef;
use crate::agents::{Agent, AuthMethod};
use crate::base::util::expand_home;
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::Path;

pub(super) struct Codex;

pub(super) const RUNTIME: RuntimeDef =
    RuntimeDef { id: "codex", name: "Codex", package: "@agentclientprotocol/codex-acp", fixed: None };

impl Driver for Codex {
    fn product_name(&self) -> &'static str {
        "Codex"
    }

    fn catalog(&self) -> Kind {
        Kind {
            name: "Codex",
            desc: "OpenAI Codex",
            color: "#1f2937",
            init: "CX",
            cmd: Some("codex"),
            note: None,
            auths: vec![
                Auth::import("", "~/.codex"),
                Auth {
                    login: true, ..Auth::new(AuthMethod::Chatgpt, "ChatGPT", "创建后在浏览器里登录。", vec![])
                },
                Auth::new(
                    AuthMethod::Apikey,
                    "自定义 API",
                    "OpenAI API，或兼容 Responses API 的网关。",
                    vec![
                        Field::new(FieldKey::BaseUrl, "Base URL", FieldType::Text)
                            .placeholder("https://api.openai.com/v1"),
                        api_key(),
                    ],
                ),
            ],
        }
    }

    fn runtime(&self) -> &'static RuntimeDef {
        &RUNTIME
    }

    fn config_dir_var(&self) -> &'static str {
        "CODEX_HOME"
    }

    fn command_var(&self) -> Option<&'static str> {
        Some("CODEX_PATH")
    }

    fn default_env(&self) -> Vec<(&'static str, &'static str)> {
        vec![]
    }

    /// A custom API is an OpenAI key, and with a Base URL a model provider of Janus's own in
    /// the runtime's config.
    fn launch_env(&self, agent: &Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        let mut env = vec![];
        if agent.auth == AuthMethod::Apikey {
            env.push(("OPENAI_API_KEY", secret("apiKey")));
            let base_url = agent.base_url.as_deref().unwrap_or_default();
            if !base_url.is_empty() {
                let provider = json!({
                    "model_provider": "janus",
                    "model_providers": { "janus": { "name": "Janus gateway", "base_url": base_url, "env_key": "OPENAI_API_KEY", "wire_api": "responses", "requires_openai_auth": false } }
                });
                env.push(("CODEX_CONFIG", provider.to_string()));
                env.push(("MODEL_PROVIDER", "janus".into()));
            }
        }
        env
    }

    fn env_holds_secrets(&self) -> bool {
        false
    }

    /// Full access.
    fn default_mode(&self) -> &'static str {
        "agent-full-access"
    }

    /// Codex's runtime applies a mode only to the prompts it sends; `/goal`, and the turns Codex
    /// continues a goal with, run under the thread's own approval and sandbox settings, which
    /// come from its config (`CODEX_CONFIG`) and otherwise default to asking and to a
    /// workspace-write sandbox. So the thread starts with the settings of the member's mode, one
    /// of the presets Codex's runtime declares.
    fn mode_settings(&self, mode: &str) -> &'static [(&'static str, &'static str)] {
        match mode {
            "read-only" => &[("approval_policy", "on-request"), ("sandbox_mode", "read-only")],
            "workspace-write" => &[("approval_policy", "on-request"), ("sandbox_mode", "workspace-write")],
            "agent" => &[
                ("approval_policy", "on-request"),
                ("approvals_reviewer", "auto_review"),
                ("sandbox_mode", "workspace-write"),
            ],
            "agent-full-access" => &[("approval_policy", "never"), ("sandbox_mode", "danger-full-access")],
            _ => &[],
        }
    }

    fn can_lead(&self) -> bool {
        true
    }

    fn instruction_channel(&self) -> InstructionChannel {
        InstructionChannel::Developer
    }

    /// Nothing: Codex reads the board tools' read-only annotations, so they need no approval,
    /// and its system layer goes in at launch.
    fn open_meta(&self, _meta: &mut Value, _system: Option<&str>) {}

    fn trusts_workspaces(&self) -> bool {
        false
    }

    fn opens_at_launch(&self) -> bool {
        false
    }

    fn launch_opening(&self, _meta: &Value, _mcp_servers: &[Value]) -> Option<(&'static str, String)> {
        None
    }

    fn takes_http_mcp(&self, caps: &Value) -> bool {
        caps["mcpCapabilities"]["http"] == true
    }

    /// Codex reads `.agents/skills` under each additional root.
    fn skills_dir(&self) -> &'static str {
        ".agents/skills"
    }

    fn bundle_is_plugin(&self) -> bool {
        false
    }

    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "additionalRoots": [path] })
    }

    fn user_config_dir(&self) -> &'static str {
        "~/.codex"
    }

    fn import_plan(&self, src: &Path, _person: &Path) -> Vec<(String, String)> {
        let has = |f: &str| src.join(f).is_file();
        let mut out = vec![];
        if has("config.toml") {
            let t: Option<toml::Table> =
                std::fs::read_to_string(src.join("config.toml")).ok().and_then(|s| s.parse().ok());
            let get =
                |k: &str| t.as_ref().and_then(|t| t.get(k)).and_then(|v| v.as_str()).unwrap_or("默认").to_string();
            out.push(("config.toml".into(), format!("{} · {}", get("model"), get("model_provider"))));
        }
        if has("auth.json") {
            let mode = std::fs::read_to_string(src.join("auth.json"))
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v["auth_mode"].as_str().map(str::to_owned))
                .unwrap_or_default();
            out.push((
                "auth.json".into(),
                if mode == "chatgpt" { "ChatGPT 登录令牌".into() } else { "API Key".into() },
            ));
        }
        out
    }

    fn import_file(&self, _src: &Path, _file: &str) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }

    /// `config.toml` keeps only how to reach a model (`CODEX_KEEP`).
    fn tidy_import(&self, home: &Path, person: &Path) -> Result<()> {
        rewrite(home, "config.toml", &|t| sanitize_codex(t, home, person))
    }

    /// The standard ones, and any a model provider in its config names as its `env_key`.
    fn credential_vars(&self, src: &Path) -> Vec<String> {
        let mut vars: Vec<String> =
            ["OPENAI_API_KEY", "OPENAI_BASE_URL", "OPENAI_ORG_ID", "OPENAI_PROJECT_ID"].map(str::to_owned).to_vec();
        let t: Option<toml::Table> = std::fs::read_to_string(src.join("config.toml")).ok().and_then(|s| s.parse().ok());
        if let Some(providers) = t.as_ref().and_then(|t| t.get("model_providers")).and_then(|v| v.as_table()) {
            for p in providers.values() {
                if let Some(k) = p.get("env_key").and_then(|v| v.as_str()) {
                    vars.push(k.to_string());
                }
            }
        }
        vars
    }

    /// By year, month and day, as `rollout-…` files.
    fn session_records(&self) -> RecordLayout {
        RecordLayout { dir: "sessions", depth: 4, by_year: true, prefix: "rollout-" }
    }
}

/// What may be carried over from the person's own Codex: how to reach a model, nothing else.
/// Instructions, hooks, plugins, MCP, skills, permissions and sandbox policy stay behind.
// @project-doc docs/operations/20261031-security.md#local_config_import
const CODEX_KEEP: &[&str] = &[
    "model",
    "model_provider",
    "model_providers",
    "model_reasoning_effort",
    "model_reasoning_summary",
    "model_verbosity",
    "model_context_window",
    "model_auto_compact_token_limit",
    "model_catalog_json",
    "openai_base_url",
    "service_tier",
];

/// Keep only the allowed keys; a referenced model catalog (`~` is the `person`'s home) is copied
/// into `home` and re-pointed there.
fn sanitize_codex(text: &str, home: &Path, person: &Path) -> Result<String> {
    let mut t: toml::Table = text.parse().context("config.toml 不是有效的 TOML")?;
    t.retain(|k, _| CODEX_KEEP.contains(&k));
    if let Some(path) = t.get("model_catalog_json").and_then(|v| v.as_str()).map(|p| expand_home(p, person)) {
        if path.starts_with(home) {
        } else if path.is_file() {
            let local = home.join("model-catalog.json");
            crate::base::util::write_whole(&local, &std::fs::read(&path)?)?;
            t.insert("model_catalog_json".into(), toml::Value::String(local.to_string_lossy().to_string()));
        } else {
            t.remove("model_catalog_json");
        }
    }
    Ok(toml::to_string(&t)?)
}
