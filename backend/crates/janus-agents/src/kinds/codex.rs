//! Codex, started through its official ACP runtime (`codex-acp`).

use super::{
    Account, AccountLogin, ApiCheck, BoardWait, ConfigDir, Copied, Driver, Goal, GoalClear, GoalReport, HttpMcp,
    InstructionChannel, Kept, NativeWait, Profile, RecordLayout, RecordLine, Records, Retrying,
};
use crate::agent_records::{UsageRecords, counts, find, of_session};
use crate::catalog::{API_KEY, Auth, Field, FieldKey, FieldType, Kind};
use crate::local_config::rewrite;
use crate::runtimes::{RuntimeDef, Source};
use crate::usage::Tokens;
use crate::{Agent, AuthMethod};
use anyhow::{Context, Result};
use janus_base::sys::{Os, program};
use janus_base::util::expand_home;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

struct Codex;

const RUNTIME: RuntimeDef = RuntimeDef { name: "Codex", source: Source::Npm("@agentclientprotocol/codex-acp") };

pub(super) static PROFILE: Profile = Profile {
    catalog: Kind {
        name: "Codex",
        desc: "OpenAI Codex",
        color: "#1f2937",
        init: "CX",
        note: None,
        auths: &[
            Auth::import(""),
            Auth { login: true, ..Auth::new(AuthMethod::Chatgpt, "ChatGPT", "创建后在浏览器里登录。", &[]) },
            Auth::new(
                AuthMethod::Apikey,
                "自定义 API",
                "OpenAI API，或兼容 Responses API 的网关。",
                &[
                    Field::new(FieldKey::BaseUrl, "Base URL", FieldType::Text).placeholder("https://api.openai.com/v1"),
                    API_KEY,
                ],
            ),
        ],
    },
    runtime: &RUNTIME,
    command: "codex",
    home: "~/.codex",
    // `.agents` holds the skills it shares with other agents.
    host_paths: &[".codex", ".agents"],
    never_linked: &[".config/codex"],
    driver: &Codex,
    config_dir: ConfigDir::Var("CODEX_HOME"),
    command_var: Some("CODEX_PATH"),
    default_env: &[],
    fixed_env: &[],
    api_key_var: Some("OPENAI_API_KEY"),
    // A ChatGPT account: `codex login`, into the agent's own `CODEX_HOME`.
    account_login: Some(AccountLogin {
        auth: AuthMethod::Chatgpt,
        args: &["cli", "login"],
        account: Account::Own(|config| config.join("auth.json").exists()),
        // It stays when the agent signs in another way, for when it comes back to ChatGPT.
        keeps: |_| Kept::default(),
        pages: &["https://auth.openai.com/oauth/authorize?"],
    }),
    copied: Copied { settings: &[("config.toml", CODEX_KEEP)], files: &[CATALOG] },
    api_check: ApiCheck::Key,
    // Full access.
    default_mode: "agent-full-access",
    // Codex's runtime applies a mode only to the prompts it sends; `/goal`, and the turns Codex
    // continues a goal with, run under the thread's own approval and sandbox settings, which come
    // from its config (`CODEX_CONFIG`) and otherwise default to asking and to a workspace-write
    // sandbox. So the thread starts with the settings of the member's mode, one of the presets
    // Codex's runtime declares.
    mode_settings: &[
        ("read-only", &[("approval_policy", "on-request"), ("sandbox_mode", "read-only")]),
        ("workspace-write", &[("approval_policy", "on-request"), ("sandbox_mode", "workspace-write")]),
        (
            "agent",
            &[
                ("approval_policy", "on-request"),
                ("approvals_reviewer", "auto_review"),
                ("sandbox_mode", "workspace-write"),
            ],
        ),
        ("agent-full-access", &[("approval_policy", "never"), ("sandbox_mode", "danger-full-access")]),
    ],
    lists_modes: true,
    opening_modes: &[],
    // Under the AIR metadata of the official runtimes, sent to a client that declares AIR.
    goal: Some(Goal {
        report: AIR_GOAL,
        clear: GoalClear::Method,
        // Its MCP client gives a call 300 seconds. Its `sleep` tool is on for a lead whatever
        // the model; a steered message ends it.
        board_wait: BoardWait {
            limit_secs: 280,
            env: &[],
            config: &[("features.sleep_tool.mode", "always_on")],
            native: NativeWait::Sleep,
        },
    }),
    plan_call: None,
    retrying: Some(retrying),
    turn_usage: None,
    account_notice: None,
    instructions: InstructionChannel::Developer,
    launch_opening: None,
    own_server: None,
    trusts_workspaces: false,
    loads_elsewhere: true,
    loads_with_options: true,
    loads_new_skills: false,
    loads_new_servers: true,
    http_mcp: HttpMcp::Declared,
    computer_use: Some(bundled_cli),
    plan_pool: Some("codex"),
    // Codex reads `.agents/skills` under each additional root.
    skills_dir: ".agents/skills",
    bundle_is_plugin: false,
    // By year, month and day, as `rollout-…` files.
    records: Some(Records {
        layout: RecordLayout { dir: "sessions", depth: 4, by_year: true, prefix: "rollout-" },
        line: record_line,
        usage: Some(|| Box::new(Usage::default())),
        carries: true,
    }),
    session_dirs: &["sessions"],
};

/// The folder with the `codex` that the runtime's version `dir` brings.
fn bundled_cli(dir: &Path) -> Option<PathBuf> {
    let bin = codex_bin(dir);
    bin.join(program("codex")).is_file().then_some(bin)
}

/// Where a version of the runtime has its `codex` for this machine.
pub(crate) fn codex_bin(dir: &Path) -> PathBuf {
    let (package, platform) = match (Os::HERE, std::env::consts::ARCH) {
        (Os::Macos, "aarch64") => ("codex-darwin-arm64", "aarch64-apple-darwin"),
        (Os::Macos, _) => ("codex-darwin-x64", "x86_64-apple-darwin"),
        (Os::Windows, "aarch64") => ("codex-win32-arm64", "aarch64-pc-windows-msvc"),
        (Os::Windows, _) => ("codex-win32-x64", "x86_64-pc-windows-msvc"),
    };
    dir.join("node_modules/@openai").join(package).join("vendor").join(platform).join("bin")
}

/// Where the official runtimes report a goal: under their AIR metadata, sent to a client that
/// declares AIR. Claude Code's runtime reports it there too.
pub(super) const AIR_GOAL: GoalReport = GoalReport::SessionInfo(&["jetbrains", "air", "goal"]);

/// `_meta.codex.error` of a `session_info_update`: Codex reports an error of the turn there, and
/// `willRetry` says it tries again by itself. Nothing says when it got through; the turn goes on.
fn retrying(update: &Value) -> Option<Retrying> {
    let error = &update["_meta"]["codex"]["error"];
    if update["sessionUpdate"] != "session_info_update" || error["willRetry"] != true {
        return None;
    }
    let said = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let step = said(&error["message"])?;
    Some(Retrying { reason: said(&error["additionalDetails"]).unwrap_or_else(|| step.clone()), step })
}

impl Driver for Codex {
    /// A custom API with a Base URL is a model provider of Janus's own in the runtime's config.
    fn sign_in_env(&self, agent: &Agent, _secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        let base_url = agent.base_url.as_deref().unwrap_or_default();
        if agent.auth != AuthMethod::Apikey || base_url.is_empty() {
            return vec![];
        }
        let provider = json!({
            "model_provider": "janus",
            "model_providers": { "janus": { "name": "Janus gateway", "base_url": base_url, "env_key": "OPENAI_API_KEY", "wire_api": "responses", "requires_openai_auth": false } }
        });
        vec![("CODEX_CONFIG", provider.to_string()), ("MODEL_PROVIDER", "janus".into())]
    }

    fn prepare_config(&self, _agent: &Agent, _config: &Path, _home: &Path, _mac_signed_in: bool) -> Result<()> {
        Ok(())
    }

    /// Nothing: Codex reads the board tools' read-only annotations, so they need no approval,
    /// and its system layer goes in at launch.
    fn open_meta(&self, _meta: &mut Value, _system: Option<&str>) {}

    /// The session may also reach the files in these folders, so only the bundle goes here.
    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "additionalRoots": [path] })
    }

    fn import_plan(&self, src: &Path, _person: &Path) -> Vec<(String, String)> {
        let has = |f: &str| src.join(f).is_file();
        let mut out = vec![];
        if has("config.toml") {
            let t: Option<toml::Table> =
                std::fs::read_to_string(src.join("config.toml")).ok().and_then(|s| s.parse().ok());
            let get = |k: &str| t.as_ref()?.get(k)?.as_str();
            let named: Vec<&str> = ["model", "model_provider"].into_iter().filter_map(get).collect();
            let note = if named.is_empty() { "模型和服务商设置".to_string() } else { named.join(" · ") };
            out.push(("config.toml".into(), note));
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
    /// The model catalog `config.toml` names comes along.
    fn tidy_import(&self, home: &Path, person: &Path) -> Result<()> {
        rewrite(home, "config.toml", &|t| bring_catalog(t, home, person))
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
}

/// `session_meta` says where it ran; the person's words are `user_message` events.
fn record_line(v: &Value) -> RecordLine<'_> {
    if v["type"] == "session_meta" {
        RecordLine { cwd: v["payload"]["cwd"].as_str(), said: None }
    } else if v["type"] == "event_msg" && v["payload"]["type"] == "user_message" {
        RecordLine { cwd: None, said: Some(&v["payload"]["message"]) }
    } else {
        RecordLine::default()
    }
}

/// What may be carried over from the person's own Codex: how to reach a model, nothing else.
/// Instructions, hooks, plugins, MCP, skills, permissions and sandbox policy stay behind.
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

/// The name an imported model catalog has in the agent's config directory.
const CATALOG: &str = "model-catalog.json";

/// A referenced model catalog (`~` is the `person`'s home) is copied into `home` and re-pointed there.
fn bring_catalog(text: &str, home: &Path, person: &Path) -> Result<String> {
    let mut t: toml::Table = text.parse().context("config.toml 不是有效的 TOML")?;
    if let Some(path) = t.get("model_catalog_json").and_then(|v| v.as_str()).map(|p| expand_home(p, person)) {
        if path.starts_with(home) {
        } else if path.is_file() {
            let local = home.join(CATALOG);
            janus_base::util::write_whole(&local, &std::fs::read(&path)?)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Only an error Codex tries again by itself is a retry: one it gives up on, or of another turn,
    /// comes in the same place without `willRetry`.
    #[test]
    fn a_retry_is_an_error_it_tries_again() {
        let update =
            |error: Value| json!({ "sessionUpdate": "session_info_update", "_meta": { "codex": { "error": error } } });
        let details = "unexpected status 503 Service Unavailable: overloaded";
        let error = json!({ "message": "Reconnecting... 2/5", "additionalDetails": details, "willRetry": true });
        let read = retrying(&update(error.clone())).unwrap();
        assert_eq!((read.step.as_str(), read.reason.as_str()), ("Reconnecting... 2/5", details));
        let bare = retrying(&update(
            json!({ "message": "Reconnecting... 1/5", "additionalDetails": null, "willRetry": true }),
        ));
        assert_eq!(bare.unwrap().reason, "Reconnecting... 1/5");
        for other in [json!(false), json!(null), json!("true")] {
            let mut error = error.clone();
            error["willRetry"] = other;
            assert_eq!(retrying(&update(error)), None);
        }
        assert_eq!(retrying(&json!({ "sessionUpdate": "session_info_update", "title": "x" })), None);
    }
}
