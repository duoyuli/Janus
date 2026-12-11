//! Pi, started through `pi-acp` and Janus's launcher (docs/decisions/20261202-pi_runtime.md).
//! `pi-acp` takes no MCP server and no `_meta`, so a session's opening goes to Pi when its
//! process starts, through Janus's launcher and extension.

use super::{AccountLogin, ConfigDir, Driver, GoalClear, InstructionChannel, RecordLayout, RecordLine};
use crate::agents::agent_records::UsageRecords;
use crate::agents::catalog::{Auth, Field, FieldKey, FieldType, Kind, api_key};
use crate::agents::local_config::{keep_json, rewrite};
use crate::agents::runtimes::{Fixed, RuntimeDef, Source};
use crate::agents::{Agent, AuthMethod, ModelApi};
use anyhow::Result;
use serde_json::{Value, json};
use std::path::Path;

pub(super) struct Pi;

/// `pi-acp` starts `pi` with fixed arguments; Janus's launcher (`janus-pi`, run in its place)
/// adds the session's skills, instructions and MCP servers and runs the Pi installed beside it.
// @project-doc docs/interfaces/20261031-acp_integration.md#pi_launch
const PI: Fixed = Fixed {
    package: "pi-acp",
    version: "0.0.35-pi1.7.0-j2",
    packages: &["pi-acp@0.0.35", "@earendil-works/pi-coding-agent@1.7.0"],
    files: &[
        ("janus-pi", include_str!("janus-pi"), true),
        ("janus-pi.mjs", include_str!("janus-pi.mjs"), false),
        ("janus-pi-ext.mjs", include_str!("janus-pi-ext.mjs"), false),
        ("janus-pi-gateway.mjs", include_str!("janus-pi-gateway.mjs"), false),
    ],
    env: |dir, node| {
        vec![
            ("PI_ACP_PI_COMMAND".into(), dir.join("janus-pi").to_string_lossy().to_string()),
            ("JANUS_NODE".into(), node.to_string()),
        ]
    },
};

const RUNTIME: RuntimeDef = RuntimeDef { id: "pi", name: "Pi", source: Source::Fixed(PI) };

/// The variable Janus's launcher reads a session's opening from (`launch_opening`).
const PI_LAUNCH_VAR: &str = "JANUS_PI_LAUNCH";

/// The variable Janus's launcher reads Pi's custom API from (`launch_env`).
pub(crate) const PI_PROVIDER_VAR: &str = "JANUS_PI_PROVIDER";

impl Driver for Pi {
    fn product_name(&self) -> &'static str {
        "Pi"
    }

    fn catalog(&self) -> Kind {
        // Pi runs the version installed with its runtime: no command path to choose. It cannot
        // lead a goal (`AgentKind::can_lead`), and has no permission modes.
        Kind {
            name: "Pi",
            desc: "Pi coding agent",
            color: "#4c4f9e",
            init: "PI",
            cmd: None,
            note: Some("Pi 不能担任负责人，只做协作者和对话。它没有权限模式：命令和改文件都不经批准。"),
            auths: vec![
                Auth::import("复制 Pi 的登录凭据、自定义模型和默认模型，不带扩展和 Skill。", "~/.pi/agent"),
                // Like Codex's: an endpoint and a key. Janus's extension asks the endpoint for its
                // models when Pi starts (`janus-pi-gateway.mjs`).
                // @project-doc docs/interfaces/20261031-acp_integration.md#pi_gateway
                Auth::new(
                    AuthMethod::Apikey,
                    "自定义 API",
                    "模型厂商的 API，或兼容的网关。Pi 启动时从这个地址拉取模型列表。",
                    vec![
                        Field {
                            help: Some(
                                "DeepSeek、Kimi、智谱、OpenRouter 和多数网关用 OpenAI Chat Completions；Anthropic 官方或 Claude 网关选 Anthropic Messages。",
                            ),
                            options: &[
                                ("openai-completions", "OpenAI Chat Completions"),
                                ("anthropic-messages", "Anthropic Messages"),
                                ("openai-responses", "OpenAI Responses"),
                            ],
                            ..Field::new(FieldKey::Api, "接口格式", FieldType::Select).required()
                        },
                        Field::new(FieldKey::BaseUrl, "Base URL", FieldType::Text)
                            .required()
                            .placeholder("https://api.deepseek.com/v1"),
                        api_key(),
                        Field::new(FieldKey::Model, "默认模型", FieldType::Text)
                            .placeholder("留空用列表里的第一个对话模型"),
                    ],
                ),
            ],
        }
    }

    fn runtime(&self) -> &'static RuntimeDef {
        &RUNTIME
    }

    fn config_dir(&self) -> ConfigDir {
        ConfigDir::Var("PI_CODING_AGENT_DIR")
    }

    /// None: Pi always runs the version installed with its runtime, the one Janus tested.
    fn command_var(&self) -> Option<&'static str> {
        None
    }

    fn default_env(&self) -> Vec<(&'static str, &'static str)> {
        vec![]
    }

    /// A custom API reaches Janus's launcher, which takes it out of the environment and hands it
    /// to Janus's extension: that asks the endpoint for its models.
    // @project-doc docs/interfaces/20261031-acp_integration.md#pi_gateway
    fn launch_env(&self, agent: &Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        if agent.auth != AuthMethod::Apikey {
            return vec![];
        }
        let provider = json!({
            "api": agent.api.unwrap_or(ModelApi::OpenaiCompletions).as_str(),
            "baseUrl": agent.base_url.as_deref().unwrap_or_default(),
            "apiKey": secret("apiKey"),
            "model": agent.model.as_deref().unwrap_or_default(),
        });
        vec![(PI_PROVIDER_VAR, provider.to_string())]
    }

    fn prepare_config(&self, _agent: &Agent, _config: &Path) -> Result<()> {
        Ok(())
    }

    /// Its built-in providers read their keys from the environment.
    fn env_holds_secrets(&self) -> bool {
        true
    }

    fn account_login(&self, _auth: AuthMethod) -> Option<AccountLogin> {
        None
    }

    /// An endpoint and a key; whether the endpoint answers with models shows when the session
    /// opens.
    fn api_check(&self, agent: &Agent, has: &dyn Fn(&str) -> bool) -> (bool, String) {
        if agent.base_url.as_deref().unwrap_or_default().is_empty() {
            (false, "没有填写 Base URL".into())
        } else if !has("apiKey") {
            (false, "没有填写 API Key".into())
        } else {
            (true, "已保存 Base URL 和 API Key".into())
        }
    }

    /// None: Pi has no permission modes, it never asks.
    fn default_mode(&self) -> &'static str {
        ""
    }

    fn mode_settings(&self, _mode: &str) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    /// Pi has no `/goal`.
    fn can_lead(&self) -> bool {
        false
    }

    /// None: Pi has no `/goal`.
    fn goal_report<'a>(&self, _update: &'a Value) -> Option<&'a Value> {
        None
    }

    fn goal_after_turn(&self) -> bool {
        false
    }

    fn goal_clear(&self) -> GoalClear {
        GoalClear::Method
    }

    fn session_update<'a>(&self, method: &str, params: &'a Value) -> Option<&'a Value> {
        super::acp_update(method, params)
    }

    /// Its `--append-system-prompt`, which Janus's launcher adds.
    fn instruction_channel(&self) -> InstructionChannel {
        InstructionChannel::System
    }

    /// `system` goes to the launcher with the rest of the opening (`launch_opening`).
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["pi"]["system"] = json!(text);
        }
    }

    fn trusts_workspaces(&self) -> bool {
        false
    }

    // @project-doc docs/interfaces/20261031-acp_integration.md#pi_launch
    fn opens_at_launch(&self) -> bool {
        true
    }

    /// The system layer, the skill folders and the MCP servers, as Janus's launcher reads them.
    fn launch_opening(
        &self,
        meta: &Value,
        mcp_servers: &[Value],
        _scratch: &Path,
    ) -> Result<Option<(&'static str, String)>> {
        let pi = &meta["pi"];
        let launch = json!({ "system": pi["system"], "skills": pi["skills"], "mcpServers": mcp_servers });
        Ok(Some((PI_LAUNCH_VAR, launch.to_string())))
    }

    /// Always: Janus's extension registers them with Pi's own MCP support, whatever `pi-acp`
    /// declares.
    fn takes_http_mcp(&self, _caps: &Value) -> bool {
        true
    }

    /// Pi takes the folder with `--skill`.
    fn skills_dir(&self) -> &'static str {
        "skills"
    }

    fn bundle_is_plugin(&self) -> bool {
        false
    }

    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "pi": { "skills": [format!("{path}/{}", self.skills_dir())] } })
    }

    fn user_config_dir(&self) -> &'static str {
        "~/.pi/agent"
    }

    fn import_plan(&self, src: &Path, _person: &Path) -> Vec<(String, String)> {
        [("auth.json", "登录凭据和 API Key"), ("models.json", "自定义的模型和接入点"), ("settings.json", "默认模型")]
            .into_iter()
            .filter(|(f, _)| src.join(f).is_file())
            .map(|(f, note)| (f.to_string(), note.to_string()))
            .collect()
    }

    fn import_file(&self, _src: &Path, _file: &str) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }

    /// `settings.json` keeps which model it starts with (`PI_KEEP`).
    fn tidy_import(&self, home: &Path, _person: &Path) -> Result<()> {
        rewrite(home, "settings.json", &|t| Ok(serde_json::to_string_pretty(&keep_json(t, PI_KEEP, "settings.json")?)?))
    }

    /// The keys Pi reads for its built-in providers.
    fn credential_vars(&self, _src: &Path) -> Vec<String> {
        [
            "AI_GATEWAY_API_KEY",
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_OAUTH_TOKEN",
            "CEREBRAS_API_KEY",
            "COPILOT_GITHUB_TOKEN",
            "DEEPSEEK_API_KEY",
            "FIREWORKS_API_KEY",
            "GEMINI_API_KEY",
            "GROQ_API_KEY",
            "HF_TOKEN",
            "KIMI_API_KEY",
            "MINIMAX_API_KEY",
            "MISTRAL_API_KEY",
            "MOONSHOT_API_KEY",
            "OPENAI_API_KEY",
            "OPENROUTER_API_KEY",
            "TOGETHER_API_KEY",
            "XAI_API_KEY",
            "ZAI_API_KEY",
        ]
        .map(str::to_owned)
        .to_vec()
    }

    /// One folder per project.
    fn session_records(&self) -> Option<RecordLayout> {
        Some(RecordLayout { dir: "sessions", depth: 1, by_year: false, prefix: "" })
    }

    fn session_dirs(&self) -> &'static [&'static str] {
        &["sessions"]
    }

    /// None: Janus does not read Pi's session files for usage; its usage is what its runtime
    /// reports.
    fn usage_records(&self) -> Option<Box<dyn UsageRecords>> {
        None
    }

    /// The first line says where the session ran; a tool's output is a `toolResult`, not the
    /// person's.
    fn record_line<'a>(&self, v: &'a Value) -> RecordLine<'a> {
        if v["type"] == "session" {
            RecordLine { cwd: v["cwd"].as_str(), said: None }
        } else if v["type"] == "message" && v["message"]["role"] == "user" {
            RecordLine { cwd: None, said: Some(&v["message"]["content"]) }
        } else {
            RecordLine::default()
        }
    }
}

/// Pi's `settings.json`: which model it starts with. Packages, extensions, skills and project
/// trust stay behind.
// @project-doc docs/operations/20261031-security.md#local_config_import
const PI_KEEP: &[&str] = &[
    "defaultProvider",
    "defaultModel",
    "defaultThinkingLevel",
    "modelThinkingLevels",
    "thinkingBudgets",
    "enabledModels",
];
