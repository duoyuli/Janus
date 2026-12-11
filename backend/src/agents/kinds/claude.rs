//! Claude Code, started through its official ACP runtime (`claude-agent-acp`).

use super::{Driver, InstructionChannel, RecordLayout};
use crate::agents::catalog::{Auth, Field, FieldKey, FieldType, Kind};
use crate::agents::local_config::{keep_json, rewrite};
use crate::agents::runtimes::RuntimeDef;
use crate::agents::{Agent, AuthMethod};
use crate::base::util::expand_home;
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::Path;

pub(super) struct Claude;

pub(super) const RUNTIME: RuntimeDef =
    RuntimeDef { id: "claude", name: "Claude Code", package: "@agentclientprotocol/claude-agent-acp", fixed: None };

impl Driver for Claude {
    fn product_name(&self) -> &'static str {
        "Claude Code"
    }

    fn catalog(&self) -> Kind {
        Kind {
            name: "Claude",
            desc: "Anthropic Claude Code",
            color: "#b4532a",
            init: "CC",
            cmd: Some("claude"),
            note: None,
            auths: vec![
                Auth::import("", "~/.claude"),
                Auth::new(
                    AuthMethod::Oauth,
                    "Claude 订阅",
                    "在终端运行 claude setup-token，把生成的 token 粘贴到这里。",
                    vec![
                        Field::new(FieldKey::Token, "OAuth Token", FieldType::Secret)
                            .required()
                            .placeholder("sk-ant-oat01-..."),
                    ],
                ),
                Auth {
                    env: true,
                    template: Some(CLAUDE_API_TEMPLATE),
                    placeholder: Some(
                        "export ANTHROPIC_BASE_URL=https://api.example.com\nexport ANTHROPIC_AUTH_TOKEN=…\nexport ANTHROPIC_MODEL=…",
                    ),
                    ..Auth::new(
                        AuthMethod::Apikey,
                        "自定义 API",
                        "Anthropic API，或兼容 Anthropic API 的网关：用环境变量设置地址、令牌和模型。",
                        vec![],
                    )
                },
            ],
        }
    }

    fn runtime(&self) -> &'static RuntimeDef {
        &RUNTIME
    }

    fn config_dir_var(&self) -> &'static str {
        "CLAUDE_CONFIG_DIR"
    }

    fn command_var(&self) -> Option<&'static str> {
        Some("CLAUDE_CODE_EXECUTABLE")
    }

    /// Claude Code waits 10 minutes for a model response by default. A gateway that took the
    /// request and never answers would hold the session that long before a retry.
    fn default_env(&self) -> Vec<(&'static str, &'static str)> {
        vec![("API_TIMEOUT_MS", "120000")]
    }

    fn launch_env(&self, agent: &Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        // Janus reads a returned turn as the agent's answer. A command or subagent Claude Code
        // sends to the background would end the turn before the work is done.
        // @project-doc docs/interfaces/20261031-acp_integration.md#background_tasks
        let mut env = vec![("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1".into())];
        // Its own memory would be kept per working directory, and every run and chat has its
        // own: what a run learns goes to the team memory instead.
        // @project-doc docs/domains/20261123-team_memory.md#native_memory
        env.push(("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1".into()));
        if agent.auth == AuthMethod::Oauth {
            env.push(("CLAUDE_CODE_OAUTH_TOKEN", secret("token")));
        }
        env
    }

    /// Its custom API is set as environment lines.
    fn env_holds_secrets(&self) -> bool {
        true
    }

    /// Bypass permissions.
    fn default_mode(&self) -> &'static str {
        "bypassPermissions"
    }

    /// None: Claude Code applies its mode to the whole session.
    fn mode_settings(&self, _mode: &str) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    fn can_lead(&self) -> bool {
        true
    }

    fn instruction_channel(&self) -> InstructionChannel {
        InstructionChannel::System
    }

    /// Janus's own board tools need no approval, and `system` is appended to Claude Code's own
    /// system prompt.
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        // Janus's own board tools only read and write this run's board; in its default mode
        // Claude Code would ask the person every time a collaborator posts progress. Nothing
        // else changes what the employee's mode allows.
        meta["claudeCode"]["options"]["settings"] = json!({ "permissions": { "allow": ["mcp__janus"] } });
        if let Some(text) = system {
            // Appended to Claude Code's own system prompt, never replacing it.
            meta["systemPrompt"] = json!({ "append": text });
        }
    }

    /// It runs `/goal` only in a workspace its config trusts.
    fn trusts_workspaces(&self) -> bool {
        true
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

    /// Claude Code loads the bundle as a local plugin.
    fn skills_dir(&self) -> &'static str {
        "skills"
    }

    fn bundle_is_plugin(&self) -> bool {
        true
    }

    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "claudeCode": { "options": { "plugins": [{ "type": "local", "path": path }] } } })
    }

    fn user_config_dir(&self) -> &'static str {
        "~/.claude"
    }

    /// Its settings, its account (beside `.claude`, where Claude Code keeps it), and its sign-in,
    /// from the keychain when the folder is the person's own.
    fn import_plan(&self, src: &Path, person: &Path) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        if src.join("settings.json").is_file() {
            out.push(("settings.json".into(), "模型与接入点变量".into()));
        }
        if account_file(src).is_file() {
            out.push((".claude.json".into(), "账号信息".into()));
        }
        if src.join(".credentials.json").is_file() {
            out.push((".credentials.json".into(), "登录令牌".into()));
        } else if cfg!(target_os = "macos")
            && src == expand_home(self.user_config_dir(), person)
            && keychain_credentials().is_some()
        {
            out.push((".credentials.json".into(), "登录令牌（来自钥匙串）".into()));
        }
        out
    }

    /// The account without its history; the sign-in from the keychain when there is no file.
    fn import_file(&self, src: &Path, file: &str) -> Result<Option<Vec<u8>>> {
        match file {
            ".claude.json" => {
                let v: Value = serde_json::from_str(&std::fs::read_to_string(account_file(src))?)?;
                let mut keep = serde_json::Map::new();
                for k in ["hasCompletedOnboarding", "lastOnboardingVersion", "oauthAccount", "userID", "firstStartTime"]
                {
                    if let Some(x) = v.get(k) {
                        keep.insert(k.into(), x.clone());
                    }
                }
                Ok(Some(serde_json::to_vec_pretty(&keep)?))
            }
            ".credentials.json" if !src.join(file).is_file() => {
                Ok(Some(keychain_credentials().context("无法从钥匙串读取 Claude 登录令牌")?.into_bytes()))
            }
            _ => Ok(None),
        }
    }

    /// `settings.json` keeps the model and the variables that reach it.
    fn tidy_import(&self, home: &Path, _person: &Path) -> Result<()> {
        rewrite(home, "settings.json", &|t| {
            let mut v = keep_json(t, &["env", "model"], "settings.json")?;
            if let Some(env) = v.get_mut("env").and_then(|e| e.as_object_mut()) {
                env.retain(|k, _| env_kept(k));
            }
            Ok(serde_json::to_string_pretty(&v)?)
        })
    }

    fn credential_vars(&self, _src: &Path) -> Vec<String> {
        [
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_BASE_URL",
            "ANTHROPIC_MODEL",
            "ANTHROPIC_SMALL_FAST_MODEL",
            "ANTHROPIC_DEFAULT_OPUS_MODEL",
            "ANTHROPIC_DEFAULT_SONNET_MODEL",
            "ANTHROPIC_DEFAULT_HAIKU_MODEL",
            "ANTHROPIC_CUSTOM_HEADERS",
            "CLAUDE_CODE_OAUTH_TOKEN",
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_USE_VERTEX",
            "AWS_REGION",
            "AWS_PROFILE",
            "ANTHROPIC_VERTEX_PROJECT_ID",
            "CLOUD_ML_REGION",
        ]
        .map(str::to_owned)
        .to_vec()
    }

    /// One folder per project.
    fn session_records(&self) -> RecordLayout {
        RecordLayout { dir: "projects", depth: 1, by_year: false, prefix: "" }
    }
}

/// The environment of Claude's custom API, as a gateway in front of another model expects it.
const CLAUDE_API_TEMPLATE: &str = "export ANTHROPIC_BASE_URL=https://xxx.xxx.com
export ANTHROPIC_AUTH_TOKEN=sk-xxx
export ANTHROPIC_MODEL=deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_FABLE_MODEL=deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_OPUS_MODEL=deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_SONNET_MODEL=deepseek-v4.1-flash
export ANTHROPIC_DEFAULT_HAIKU_MODEL=deepseek-v4.1-flash
export CLAUDE_CODE_SUBAGENT_MODEL=deepseek-v4.1-flash
export CLAUDE_CODE_EFFORT_LEVEL=max
export CLAUDE_CODE_AUTO_COMPACT_WINDOW=786432";

/// Where Claude Code keeps its account: beside its `.claude` folder, or inside another one.
fn account_file(src: &Path) -> std::path::PathBuf {
    src.parent()
        .map(|p| p.join(".claude.json"))
        .filter(|p| p.is_file() && src.ends_with(".claude"))
        .unwrap_or_else(|| src.join(".claude.json"))
}

/// `settings.json` env entries that configure the model endpoint; anything else is the person's
/// preference.
// @project-doc docs/operations/20261031-security.md#local_config_import
fn env_kept(k: &str) -> bool {
    k.starts_with("ANTHROPIC_")
        || k.starts_with("CLAUDE_CODE_USE_")
        || k.starts_with("AWS_")
        || k.starts_with("CLOUD_ML_")
        || matches!(k, "API_TIMEOUT_MS" | "CLAUDE_CODE_MAX_OUTPUT_TOKENS" | "MAX_THINKING_TOKENS")
}

/// Claude Code keeps its login in the macOS keychain; Claude Code itself reads it through `security`.
fn keychain_credentials() -> Option<String> {
    let user = std::env::var("USER").ok()?;
    let out = std::process::Command::new("security")
        .args(["find-generic-password", "-s", "Claude Code-credentials", "-a", &user, "-w"])
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && serde_json::from_str::<Value>(&text).is_ok()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Claude settings Janus copies are the ones that reach the model; the rest are the
    /// person's own.
    #[test]
    fn only_the_settings_that_reach_the_model_are_kept() {
        let kept = ["ANTHROPIC_BASE_URL", "CLAUDE_CODE_USE_BEDROCK", "AWS_REGION", "CLOUD_ML_REGION", "API_TIMEOUT_MS"];
        for k in kept.into_iter().chain(["CLAUDE_CODE_MAX_OUTPUT_TOKENS", "MAX_THINKING_TOKENS"]) {
            assert!(env_kept(k), "{k}");
        }
        for k in ["EDITOR", "CLAUDE_CODE_DISABLE_TELEMETRY", "HTTP_PROXY", "API_KEY"] {
            assert!(!env_kept(k), "{k}");
        }
    }
}
