//! Codex, started through its official ACP runtime (`codex-acp`).

use super::{AccountLogin, ConfigDir, Driver, GoalClear, InstructionChannel, RecordLayout, RecordLine};
use crate::agents::agent_records::{UsageRecords, counts, find, of_session};
use crate::agents::catalog::{Auth, Field, FieldKey, FieldType, Kind, api_key};
use crate::agents::local_config::rewrite;
use crate::agents::runtimes::{RuntimeDef, Source};
use crate::agents::{Agent, AuthMethod};
use crate::base::util::expand_home;
use crate::usage::Tokens;
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(super) struct Codex;

pub(super) const RUNTIME: RuntimeDef =
    RuntimeDef { id: "codex", name: "Codex", source: Source::Npm("@agentclientprotocol/codex-acp") };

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

    fn config_dir(&self) -> ConfigDir {
        ConfigDir::Var("CODEX_HOME")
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

    fn prepare_config(&self, _agent: &Agent, _config: &Path) -> Result<()> {
        Ok(())
    }

    fn env_holds_secrets(&self) -> bool {
        false
    }

    /// A ChatGPT account: `codex login`, into the agent's own `CODEX_HOME`.
    fn account_login(&self, auth: AuthMethod) -> Option<AccountLogin> {
        (auth == AuthMethod::Chatgpt).then_some(AccountLogin { args: &["cli", "login"], credentials: "auth.json" })
    }

    fn api_check(&self, _agent: &Agent, has: &dyn Fn(&str) -> bool) -> (bool, String) {
        if has("apiKey") { (true, "已保存 API Key".into()) } else { (false, "没有填写 API Key".into()) }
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
    fn session_records(&self) -> Option<RecordLayout> {
        Some(RecordLayout { dir: "sessions", depth: 4, by_year: true, prefix: "rollout-" })
    }

    fn session_dirs(&self) -> &'static [&'static str] {
        &["sessions"]
    }

    fn usage_records(&self) -> Option<Box<dyn UsageRecords>> {
        Some(Box::new(Usage::default()))
    }

    /// `session_meta` says where it ran; the person's words are `user_message` events.
    fn record_line<'a>(&self, v: &'a Value) -> RecordLine<'a> {
        if v["type"] == "session_meta" {
            RecordLine { cwd: v["payload"]["cwd"].as_str(), said: None }
        } else if v["type"] == "event_msg" && v["payload"]["type"] == "user_message" {
            RecordLine { cwd: None, said: Some(&v["payload"]["message"]) }
        } else {
            RecordLine::default()
        }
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

/// What Codex's records add up to: `token_count` events carry the thread's running total; its
/// `input_tokens` include the cache reads and writes, which are taken out as the runtime does.
/// The model is the latest `turn_context`'s.
#[derive(Default)]
struct Usage {
    /// The thread's running total as last read.
    last: Option<Value>,
    /// The model in use.
    model: String,
    by_model: BTreeMap<String, Tokens>,
}

impl UsageRecords for Usage {
    /// `sessions/<yyyy>/<mm>/<dd>/rollout-<time>-<session>.jsonl` (the ACP session id is the
    /// Codex thread id): one file.
    fn discover(&self, config: &Path, sid: &str, known: &[PathBuf]) -> Vec<PathBuf> {
        if !known.is_empty() {
            return vec![];
        }
        find(&config.join("sessions"), 4, &|n| n.starts_with("rollout-") && of_session(n, sid)).into_iter().collect()
    }

    fn take(&mut self, v: &Value) {
        match (v["type"].as_str(), v["payload"]["type"].as_str()) {
            (Some("turn_context"), _) => {
                if let Some(m) = v["payload"]["model"].as_str().filter(|m| !m.is_empty()) {
                    self.model = m.to_owned();
                }
            }
            (Some("event_msg"), Some("token_count")) => {
                let info = &v["payload"]["info"];
                let total = &info["total_token_usage"];
                if !total.is_object() {
                    return;
                }
                let n = |u: &Value, k: &str| u[k].as_i64().unwrap_or(0);
                // The increment over the previous total; when the total went back (a rewound
                // thread), this request's own usage.
                let delta = |k: &str| match self.last.as_ref() {
                    Some(prev) if n(total, "total_tokens") >= n(prev, "total_tokens") => {
                        (n(total, k) - n(prev, k)).max(0)
                    }
                    Some(_) => n(&info["last_token_usage"], k),
                    None => n(total, k),
                };
                let (input, cached, cache_write, output) = (
                    delta("input_tokens"),
                    delta("cached_input_tokens"),
                    delta("cache_write_input_tokens"),
                    delta("output_tokens"),
                );
                let added = counts(
                    (input - cached - cache_write).max(0),
                    output,
                    cached,
                    cache_write,
                    delta("reasoning_output_tokens"),
                    match delta("total_tokens") {
                        0 => input + output,
                        t => t,
                    },
                );
                self.last = Some(total.clone());
                if added != counts(0, 0, 0, 0, 0, 0) {
                    self.by_model.entry(self.model.clone()).or_default().add(&added);
                }
            }
            _ => {}
        }
    }

    fn by_model(&self) -> BTreeMap<String, Tokens> {
        self.by_model.clone()
    }
}
