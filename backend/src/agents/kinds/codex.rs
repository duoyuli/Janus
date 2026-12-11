//! Codex, started through its official ACP runtime (`codex-acp`).

use super::{Driver, InstructionChannel, RecordLayout};
use crate::agents::catalog::{Auth, Field, FieldKey, FieldType, Kind, api_key};
use crate::agents::runtimes::RuntimeDef;
use crate::agents::{Agent, AuthMethod};
use serde_json::{Value, json};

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

    /// By year, month and day, as `rollout-…` files.
    fn session_records(&self) -> RecordLayout {
        RecordLayout { dir: "sessions", depth: 4, by_year: true, prefix: "rollout-" }
    }
}
