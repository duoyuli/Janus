//! Claude Code, started through its official ACP runtime (`claude-agent-acp`).

use super::{AccountLogin, ConfigDir, Driver, GoalClear, InstructionChannel, RecordLayout, RecordLine};
use crate::agents::agent_records::{UsageRecords, counts, find};
use crate::agents::catalog::{Auth, Field, FieldKey, FieldType, Kind};
use crate::agents::local_config::{keep_json, rewrite};
use crate::agents::runtimes::{RuntimeDef, Source};
use crate::agents::{Agent, AuthMethod};
use crate::base::util::expand_home;
use crate::usage::Tokens;
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub(super) struct Claude;

pub(super) const RUNTIME: RuntimeDef =
    RuntimeDef { id: "claude", name: "Claude Code", source: Source::Npm("@agentclientprotocol/claude-agent-acp") };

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

    fn config_dir(&self) -> ConfigDir {
        ConfigDir::Var("CLAUDE_CONFIG_DIR")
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
    fn prepare_config(&self, _agent: &Agent, _config: &Path) -> Result<()> {
        Ok(())
    }

    fn env_holds_secrets(&self) -> bool {
        true
    }

    /// None: a subscription signs in with a token the person pastes.
    fn account_login(&self, _auth: AuthMethod) -> Option<AccountLogin> {
        None
    }

    /// Its custom API is its environment; a gateway may name its credential anything, so only
    /// the trial run can tell whether it works.
    fn api_check(&self, _agent: &Agent, _has: &dyn Fn(&str) -> bool) -> (bool, String) {
        (true, "由 Claude Code 在试运行时验证环境变量".into())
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

    /// Under the AIR metadata of the official runtimes, sent to a client that declares AIR.
    fn goal_report<'a>(&self, update: &'a Value) -> Option<&'a Value> {
        update["_meta"]["jetbrains"]["air"].get("goal")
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

    fn launch_opening(
        &self,
        _meta: &Value,
        _mcp_servers: &[Value],
        _scratch: &Path,
    ) -> Result<Option<(&'static str, String)>> {
        Ok(None)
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
    fn session_records(&self) -> Option<RecordLayout> {
        Some(RecordLayout { dir: "projects", depth: 1, by_year: false, prefix: "" })
    }

    /// Its transcripts, and their environments.
    fn session_dirs(&self) -> &'static [&'static str] {
        &["projects", "session-env"]
    }

    fn usage_records(&self) -> Option<Box<dyn UsageRecords>> {
        Some(Box::new(Usage::default()))
    }

    /// Every line says where it ran; the person's words are `user` lines that are not Claude
    /// Code's own (`isMeta`).
    fn record_line<'a>(&self, v: &'a Value) -> RecordLine<'a> {
        let said = v["type"] == "user" && v["isMeta"] != true && v["message"]["role"] == "user";
        RecordLine { cwd: v["cwd"].as_str(), said: said.then_some(&v["message"]["content"]) }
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

/// What Claude Code's records add up to: each response's last usage, by `(message id, request
/// id)`, with its model. One response is written on several lines, so a response (`message.id`
/// with `requestId`, or `requestRef` in later versions) counts once, its last line.
#[derive(Default)]
struct Usage {
    responses: HashMap<(String, String), (String, Tokens)>,
    /// Lines without a response id, numbered so each counts once.
    anonymous: usize,
}

impl UsageRecords for Usage {
    /// `projects/<project>/<session>.jsonl`, then its subagents' `<session>/subagents/*.jsonl`.
    fn discover(&self, config: &Path, sid: &str, known: &[PathBuf]) -> Vec<PathBuf> {
        let mut out = vec![];
        let main = match known.first() {
            Some(main) => main.clone(),
            None => {
                let name = format!("{sid}.jsonl");
                let Some(main) = find(&config.join("projects"), 2, &|n| n == name) else { return out };
                out.push(main.clone());
                main
            }
        };
        let mut subagents: Vec<PathBuf> = std::fs::read_dir(main.with_extension("").join("subagents"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
            .collect();
        subagents.sort();
        out.extend(subagents.into_iter().filter(|p| !known.contains(p)));
        out
    }

    /// An `assistant` line's `message.usage` and `message.model`.
    fn take(&mut self, v: &Value) {
        let usage = &v["message"]["usage"];
        if v["type"] != "assistant" || !usage.is_object() {
            return;
        }
        let n = |k: &str| usage[k].as_i64().unwrap_or(0);
        let (input, output, cache_read, cache_write) =
            (n("input_tokens"), n("output_tokens"), n("cache_read_input_tokens"), n("cache_creation_input_tokens"));
        let thought = usage["output_tokens_details"]["thinking_tokens"].as_i64().unwrap_or(0);
        let counts = counts(input, output, cache_read, cache_write, thought, input + output + cache_read + cache_write);
        let request = v["requestId"].as_str().or_else(|| v["requestRef"].as_str()).unwrap_or("");
        let key = match v["message"]["id"].as_str().filter(|id| !id.is_empty()) {
            Some(id) => (id.to_owned(), request.to_owned()),
            None => {
                self.anonymous += 1;
                (String::new(), self.anonymous.to_string())
            }
        };
        let model = v["message"]["model"].as_str().unwrap_or("").to_owned();
        self.responses.insert(key, (model, counts));
    }

    fn by_model(&self) -> BTreeMap<String, Tokens> {
        let mut out: BTreeMap<String, Tokens> = BTreeMap::new();
        for (model, c) in self.responses.values() {
            out.entry(model.clone()).or_default().add(c);
        }
        out
    }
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
