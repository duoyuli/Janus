//! Pi, started through `pi-acp` and Janus's launcher (docs/decisions/20261223-agent_runtimes.md#pi).
//! `pi-acp` takes no MCP server and no `_meta`, so a session's opening goes to Pi when its
//! process starts, through Janus's launcher and extension.

mod report;
mod sessions;

use super::refusal::{self, NotReopened, Refusal};
use super::{
    ApiCheck, ConfigDir, Copied, Driver, HttpMcp, InstructionChannel, Launch, Place, Profile, RecordLayout, RecordLine,
    Records, SessionFolders,
};
use crate::catalog::{API_KEY, Auth, Field, FieldKey, FieldType, Kind};
use crate::runtimes::{Fixed, RuntimeDef, Source};
use crate::{Agent, AuthMethod, ModelApi};
use anyhow::Result;
use janus_base::paths::Written;
use janus_base::sys::script;
use serde_json::{Value, json};
use std::path::Path;

struct Pi;

/// `pi-acp` starts `pi` with fixed arguments; Janus's launcher (`janus-pi`, on Windows `janus-pi.cmd`, run in its place)
/// adds the session's skills, instructions and MCP servers and runs the Pi installed beside it.
const PI: Fixed = Fixed {
    package: "pi-acp",
    version: "0.0.35-pi1.7.0-j4",
    packages: &["pi-acp@0.0.35", "@earendil-works/pi-coding-agent@1.7.0"],
    files: |assets| assets.pi,
    env: |dir, node| {
        vec![
            ("PI_ACP_PI_COMMAND".into(), dir.join(script("janus-pi")).written()),
            ("JANUS_NODE".into(), node.to_string()),
        ]
    },
};

const RUNTIME: RuntimeDef = RuntimeDef { name: "Pi", source: Source::Fixed(PI) };

/// The variable Janus's launcher reads a session's opening from (`launch_opening`).
const PI_LAUNCH_VAR: &str = "JANUS_PI_LAUNCH";

/// The variable Janus's launcher reads Pi's custom API from (`launch_env`).
pub const PI_PROVIDER_VAR: &str = "JANUS_PI_PROVIDER";

pub(super) static PROFILE: Profile = Profile {
    // Pi runs the version installed with its runtime: no command path to choose. It has no
    // `/goal`, so it cannot lead, and no permission modes.
    catalog: Kind {
        name: "Pi",
        desc: "Pi coding agent",
        color: "#4c4f9e",
        init: "PI",
        note: Some("Pi 不能担任负责人，可以做协作者、对话和值班。它没有权限模式：命令和改文件都不经批准。"),
        auths: &[
            Auth::import("复制 Pi 的登录凭据、自定义模型和默认模型，不带扩展和 Skill。"),
            // Like Codex's: an endpoint and a key. Janus's extension asks the endpoint for its
            // models when Pi starts (`janus-pi-gateway.mjs`). Not environment lines as Claude Code's:
            // Pi reads no address or model from the environment and would go on asking the maker's API.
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
    command: "pi",
    home: "~/.pi/agent",
    host_paths: &[".pi", ".agents"],
    never_linked: &[],
    driver: &Pi,
    config_dir: ConfigDir::Var("PI_CODING_AGENT_DIR"),
    command_var: None,
    default_env: &[],
    fixed_env: &[],
    // Its custom API goes in whole to Janus's launcher (`sign_in_env`).
    api_key_var: None,
    account_login: None,
    // Its sign-ins and keys, and its custom models with theirs, are files of their own.
    copied: Copied { settings: &[("settings.json", PI_KEEP)], files: &["auth.json", "models.json"] },
    api_check: ApiCheck::BaseUrlAndKey,
    default_mode: "",
    mode_settings: &[],
    lists_modes: false,
    opening_modes: &[],
    plan_unlisted: false,
    plan_review: None,
    plan_note: None,
    goal: None,
    plan_call: None,
    subagents: None,
    retrying: Some(report::retrying),
    compaction: None,
    turn_failed: Some(report::turn_failed),
    tokens_said: None,
    turn_usage: None,
    account_notice: None,
    background: None,
    instructions: InstructionChannel::System,
    launch_opening: Some(launch_opening),
    own_server: None,
    asks_mcp_with: None,
    trusts_workspaces: false,
    refuses,
    // Tried on 2027-01-01: with its session file deleted it answers as for any session, and remembers nothing.
    reopens_gone: true,
    loads_elsewhere: false,
    rewind: None,
    loads_with_options: true,
    loads_new_skills: true,
    loads_new_servers: true,
    // Its MCP servers reach it at launch, through Janus's launcher.
    http_mcp: HttpMcp::Always,
    computer_use: None,
    plan_pool: None,
    skills_dir: "skills",
    bundle_is_plugin: false,
    records: Some(Records {
        layout: RecordLayout { dir: "sessions", depth: 1, by_year: false, prefix: "" },
        line: record_line,
        reader: |_| Box::new(sessions::Reader),
        carries: false,
    }),
    session_dirs: &["sessions"],
    session_folders: Some(SessionFolders { dir: "sessions", within: project_within }),
};

/// `pi-acp` has one code for whatever is wrong with the parameters, and says what in `data`.
fn refuses(r: &Refusal) -> NotReopened {
    match r.data.as_str() {
        Some(said) if r.code == refusal::INVALID_PARAMS && said.starts_with("Unknown sessionId") => NotReopened::Gone,
        _ => refusal::as_acp(r),
    }
}

/// Whether folder `name` in `sessions` is that of `path` or of a directory below it: Pi (1.7.0) names one
/// `--<directory>--`, `-` in place of the separators and the first one left out.
fn project_within(name: &str, path: &str) -> bool {
    let of = path.trim_start_matches(['/', '\\']).replace(['/', '\\', ':'], "-");
    let Some(named) = name.strip_prefix("--").and_then(|n| n.strip_suffix("--")) else { return false };
    named.strip_prefix(&of).is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
}

/// The session's system layer, skills and MCP servers, for Janus's launcher. In a variable, not an
/// argument or a file: the servers' addresses carry the session's token. The launcher takes it out of
/// what Pi's commands see; the person's other processes can still read it in the environment `pi-acp`
/// started with, which is accepted.
fn launch_opening(opening: &Launch<'_>) -> Result<(&'static str, String)> {
    let pi = &opening.meta["pi"];
    let launch = json!({ "system": pi["system"], "skills": pi["skills"], "mcpServers": opening.mcp_servers });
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
    fn prepare_config(&self, _agent: &Agent, _place: &Place<'_>) -> Result<()> {
        Ok(())
    }
    /// `system` goes to the launcher with the rest of the opening (`launch_opening`).
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["pi"]["system"] = json!(text);
        }
    }
    fn bundle_meta(&self, path: &Path) -> Value {
        json!({ "pi": { "skills": [path.at(PROFILE.skills_dir).written()] } })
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
    fn tidy_import(&self, _home: &Path, _person: &Path) -> Result<()> {
        Ok(())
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
const PI_KEEP: &[&str] = &[
    "defaultProvider",
    "defaultModel",
    "defaultThinkingLevel",
    "modelThinkingLevels",
    "thinkingBudgets",
    "enabledModels",
];
