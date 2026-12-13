//! Pi, started through `pi-acp` and Janus's launcher (docs/decisions/20261202-pi_runtime.md).
//! `pi-acp` takes no MCP server and no `_meta`, so a session's opening goes to Pi when its
//! process starts, through Janus's launcher and extension.

use super::{ApiCheck, ConfigDir, Driver, HttpMcp, InstructionChannel, Profile, RecordLayout, RecordLine, Records};
use crate::agents::catalog::{API_KEY, Auth, Field, FieldKey, FieldType, Kind};
use crate::agents::local_config::{keep_json, rewrite};
use crate::agents::runtimes::{Fixed, RuntimeDef, Source};
use crate::agents::{Agent, AuthMethod, ModelApi};
use anyhow::Result;
use serde_json::{Value, json};
use std::path::Path;

struct Pi;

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

pub(super) static PROFILE: Profile = Profile {
    // Pi runs the version installed with its runtime: no command path to choose. It has no
    // `/goal`, so it cannot lead, and no permission modes.
    catalog: Kind {
        name: "Pi",
        desc: "Pi coding agent",
        color: "#4c4f9e",
        init: "PI",
        cmd: None,
        note: Some("Pi 不能担任负责人，只做协作者和对话。它没有权限模式：命令和改文件都不经批准。"),
        auths: &[
            Auth::import("复制 Pi 的登录凭据、自定义模型和默认模型，不带扩展和 Skill。"),
            // Like Codex's: an endpoint and a key. Janus's extension asks the endpoint for its
            // models when Pi starts (`janus-pi-gateway.mjs`).
            // @project-doc docs/interfaces/20261031-acp_integration.md#pi_gateway
            Auth::new(
                AuthMethod::Apikey,
                "自定义 API",
                "模型厂商的 API，或兼容的网关。Pi 启动时从这个地址拉取模型列表。",
                &[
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
                    API_KEY,
                    Field::new(FieldKey::Model, "默认模型", FieldType::Text)
                        .placeholder("留空用列表里的第一个对话模型"),
                ],
            ),
        ],
    },
    runtime: &RUNTIME,
    home: "~/.pi/agent",
    driver: &Pi,
    config_dir: ConfigDir::Var("PI_CODING_AGENT_DIR"),
    command_var: None,
    default_env: &[],
    fixed_env: &[],
    // Its custom API goes in whole to Janus's launcher (`sign_in_env`).
    api_key_var: None,
    env_holds_secrets: true,
    account_login: None,
    api_check: ApiCheck::BaseUrlAndKey,
    default_mode: "",
    mode_settings: &[],
    goal: None,
    instructions: InstructionChannel::System,
    // @project-doc docs/interfaces/20261031-acp_integration.md#pi_launch
    launch_opening: Some(launch_opening),
    trusts_workspaces: false,
    // Its MCP servers reach it at launch, through Janus's launcher.
    http_mcp: HttpMcp::Always,
    skills_dir: "skills",
    bundle_is_plugin: false,
    records: Some(Records {
        layout: RecordLayout { dir: "sessions", depth: 1, by_year: false, prefix: "" },
        line: record_line,
        usage: None,
    }),
    session_dirs: &["sessions"],
};

/// The session's system layer, skills and MCP servers, for Janus's launcher.
fn launch_opening(meta: &Value, mcp_servers: &[Value], _scratch: &Path) -> Result<(&'static str, String)> {
    let pi = &meta["pi"];
    let launch = json!({ "system": pi["system"], "skills": pi["skills"], "mcpServers": mcp_servers });
    Ok((PI_LAUNCH_VAR, launch.to_string()))
}

fn record_line(v: &Value) -> RecordLine<'_> {
    if v["type"] == "session" {
        RecordLine { cwd: v["cwd"].as_str(), said: None }
    } else if v["type"] == "message" && v["message"]["role"] == "user" {
        RecordLine { cwd: None, said: Some(&v["message"]["content"]) }
    } else {
        RecordLine::default()
    }
}

impl Driver for Pi {
    /// A custom API reaches Janus's launcher, which takes it out of the environment and hands it
    /// to Janus's extension: that asks the endpoint for its models.
    // @project-doc docs/interfaces/20261031-acp_integration.md#pi_gateway
    fn sign_in_env(&self, agent: &Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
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
    fn prepare_config(&self, _agent: &Agent, _config: &Path, _home: &Path, _person: &Path) -> Result<()> {
        Ok(())
    }
    /// `system` goes to the launcher with the rest of the opening (`launch_opening`).
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["pi"]["system"] = json!(text);
        }
    }
    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "pi": { "skills": [format!("{path}/{}", PROFILE.skills_dir)] } })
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
