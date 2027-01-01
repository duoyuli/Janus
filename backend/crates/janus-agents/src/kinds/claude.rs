//! Claude Code, started through its official ACP runtime (`claude-agent-acp`).

use super::background::{self, Background};
use super::{
    Account, AccountLogin, ApiCheck, BoardWait, ConfigDir, Copied, Driver, Goal, HttpMcp, InstructionChannel, Kept,
    NativeWait, Place, Profile, RecordLayout, RecordLine, Records, Rewind, SessionFolders,
};
use crate::agent_records::{UsageRecords, counts, find};
use crate::catalog::{Auth, Field, FieldKey, FieldType, Kind};
use crate::local_config::rewrite;
use crate::runtimes::{RuntimeDef, Source};
use crate::usage::Tokens;
use crate::{Agent, AuthMethod};
use anyhow::{Context, Result};
use janus_base::paths::Written;
use janus_base::process::Start;
use janus_base::util::expand_home;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

struct Claude;

const RUNTIME: RuntimeDef =
    RuntimeDef { name: "Claude Code", source: Source::Npm("@agentclientprotocol/claude-agent-acp") };

pub(super) static PROFILE: Profile = Profile {
    catalog: Kind {
        name: "Claude",
        desc: "Anthropic Claude Code",
        color: "#b4532a",
        init: "CC",
        note: None,
        auths: &[
            Auth::import(""),
            Auth {
                login: true,
                ..Auth::new(
                    AuthMethod::Account,
                    "Claude 账号",
                    "创建后在浏览器里登录。登录只给这个 Agent 用，不影响本机的 Claude Code。",
                    &[],
                )
            },
            Auth::new(
                AuthMethod::Oauth,
                "Claude 订阅",
                "在终端运行 claude setup-token，把生成的 token 粘贴到这里。",
                &[Field::new(FieldKey::Token, "OAuth Token", FieldType::Secret)
                    .required()
                    .placeholder("sk-ant-oat01-...")],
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
                    &[],
                )
            },
        ],
    },
    runtime: &RUNTIME,
    command: "claude",
    home: "~/.claude",
    // `.claude.json` holds the account and the person's MCP servers, and is beside `.claude`, not in it.
    host_paths: &[".claude", ".claude.json"],
    // The last is the desktop app's, whose MCP servers Claude Code can take over.
    never_linked: &[
        ".claude.json.backup",
        ".config/claude",
        "Library/Caches/claude-cli-nodejs",
        "Library/Application Support/Claude",
        "AppData/Local/claude-cli-nodejs",
        "AppData/Roaming/Claude",
    ],
    driver: &Claude,
    config_dir: ConfigDir::Var("CLAUDE_CONFIG_DIR"),
    command_var: Some("CLAUDE_CODE_EXECUTABLE"),
    // Claude Code waits 10 minutes for a model's answer by default. A gateway that takes a request and
    // never answers would hold the turn that long before a retry.
    default_env: &[("API_TIMEOUT_MS", "120000")],
    fixed_env: &[
        // Janus reads a returned turn as the agent's answer. A command or subagent Claude Code
        // sends to the background would end the turn before the work is done. Monitor still works
        // with this set: a lead waits for its board with it (`NativeWait::Monitor`). A chat, which has no
        // work to be done with, goes without it (`background`).
        ("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1"),
        // Its own memory would be kept per working directory, and every run and chat has its
        // own: what a run learns goes to the project memory instead.
        ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
    ],
    // Its custom API is environment lines, which carry their own key.
    api_key_var: None,
    // `claude auth login` of the Claude Code its runtime brings, as the runtime's own sign-in method
    // runs it. The page it prints ends with a code to type back in, so it is not offered.
    account_login: Some(AccountLogin {
        auth: AuthMethod::Account,
        args: &["--cli", "auth", "login", "--claudeai"],
        account: Account::Own(signed_in),
        // The tokens, in the keychain or, where that cannot be reached, in a file; and who they are of,
        // in a file it writes anew. It has no setting to use the file instead. Keeping the keychain
        // out of the agent's HOME would force it, but every other tool the agent runs would lose the
        // keychain too.
        keeps: |config| Kept {
            files: [".credentials.json", ".claude.json"].map(|f| config.join(f)).to_vec(),
            keychain: keychain_items(config),
        },
        pages: &[],
    }),
    // The model and the variables that reach it.
    copied: Copied { settings: &[("settings.json", &["env", "model"])], files: &[] },
    api_check: ApiCheck::Env,
    default_mode: "bypassPermissions",
    mode_settings: &[],
    lists_modes: true,
    opening_modes: &[],
    goal: Some(Goal {
        report: super::codex::AIR_GOAL,
        // Its MCP client gives an HTTP request 60 seconds and a call that sends nothing 5 minutes;
        // these lift both past the longest `wait`.
        board_wait: BoardWait {
            limit_secs: 30 * 60,
            env: &[
                ("MCP_TOOL_TIMEOUT", "2400000"),
                ("CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT", "0"),
                ("BUN_CONFIG_HTTP_IDLE_TIMEOUT", "2400"),
            ],
            config: &[],
            native: NativeWait::Monitor,
        },
    }),
    plan_call: None,
    retrying: None,
    turn_failed: None,
    turn_usage: None,
    account_notice: None,
    background: Some(Background { off: Some("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS"), ..background::AIR }),
    instructions: InstructionChannel::System,
    launch_opening: None,
    own_server: None,
    trusts_workspaces: true,
    loads_elsewhere: true,
    rewind: Some(Rewind::Cursor),
    loads_with_options: true,
    loads_new_skills: true,
    loads_new_servers: false,
    http_mcp: HttpMcp::Declared,
    computer_use: None,
    plan_pool: Some("plan"),
    skills_dir: "skills",
    bundle_is_plugin: true,
    records: Some(Records {
        layout: RecordLayout { dir: "projects", depth: 1, by_year: false, prefix: "" },
        line: record_line,
        reader: |_| Box::new(super::claude_sessions::Reader::default()),
        usage: Some(|| Box::new(Usage::default())),
        carries: true,
    }),
    session_dirs: &["projects", "session-env"],
    session_folders: Some(SessionFolders { dir: "projects", within: project_within }),
};

impl Driver for Claude {
    fn sign_in_env(&self, agent: &Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        if agent.auth == AuthMethod::Oauth { vec![("CLAUDE_CODE_OAUTH_TOKEN", secret("token"))] } else { vec![] }
    }

    /// Its custom API is set as environment lines.
    fn prepare_config(&self, _agent: &Agent, _place: &Place<'_>) -> Result<()> {
        Ok(())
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
    fn bundle_meta(&self, path: &Path) -> Value {
        json!({ "claudeCode": { "options": { "plugins": [{ "type": "local", "path": path.written() }] } } })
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
        } else if src == expand_home(PROFILE.home, person) && keychain_credentials().is_some() {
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
    /// The `env` of `settings.json` keeps the variables that reach the model.
    fn tidy_import(&self, home: &Path, _person: &Path) -> Result<()> {
        rewrite(home, "settings.json", &|t| {
            let mut v: Value = serde_json::from_str(t)?;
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
}

fn record_line(v: &Value) -> RecordLine<'_> {
    let said = v["type"] == "user" && v["isMeta"] != true && v["message"]["role"] == "user";
    RecordLine { cwd: v["cwd"].as_str(), said: said.then_some(&v["message"]["content"]) }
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
fn env_kept(k: &str) -> bool {
    k.starts_with("ANTHROPIC_")
        || k.starts_with("CLAUDE_CODE_USE_")
        || k.starts_with("AWS_")
        || k.starts_with("CLOUD_ML_")
        || matches!(k, "API_TIMEOUT_MS" | "CLAUDE_CODE_MAX_OUTPUT_TOKENS" | "MAX_THINKING_TOKENS")
}

/// Whether the account Claude Code last signed in to with config directory `config` is on record there;
/// its tokens are in the keychain, which is not read for this.
fn signed_in(config: &Path) -> bool {
    std::fs::read_to_string(config.join(".claude.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v["oauthAccount"].as_object().is_some_and(|a| !a.is_empty()))
}

/// The person's own sign-in in the login keychain. One made with a config directory of its own has
/// the directory's hash after it (`keychain_items`).
const KEYCHAIN_ITEM: &str = "Claude Code-credentials";

/// The items of the login keychain where Claude Code keeps the sign-in of an agent with config
/// directory `config`: its own, named by the directory, and those a long one goes on in.
/// The hash is of the path exactly as `CLAUDE_CONFIG_DIR` gives it (`Sessions::spec_for`), so both
/// must be written the same way, and moving Janus home changes it. Claude Code puts the path in
/// Unicode NFC first and Janus does not: for a path that is not, the items are left behind.
fn keychain_items(config: &Path) -> Vec<String> {
    use sha2::{Digest, Sha256};
    let hash = janus_base::util::hex(&Sha256::digest(config.written().as_bytes())[..4]);
    let own = format!("{KEYCHAIN_ITEM}-{hash}");
    vec![format!("{own}-overflow-a"), format!("{own}-overflow-b"), own]
}

/// Claude Code keeps its login in the macOS keychain; Claude Code itself reads it through `security`. On a
/// system without one it is in `.credentials.json`, and there is nothing to look for.
fn keychain_credentials() -> Option<String> {
    if !janus_base::sys::Features::HERE.keychain {
        return None;
    }
    let user = std::env::var("USER").ok()?;
    let out = std::process::Command::new("security")
        .args(["find-generic-password", "-s", KEYCHAIN_ITEM, "-a", &user, "-w"])
        .start_output()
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

/// Whether folder `name` in `projects` is that of `path` or of a directory below it: Claude Code names one
/// after the directory, `-` in place of all but letters and digits.
fn project_within(name: &str, path: &str) -> bool {
    let of = path.replace(|c: char| !c.is_ascii_alphanumeric(), "-");
    name.strip_prefix(&of).is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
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

    /// The keychain items of an agent's sign-in are its own: never the person's, nor another
    /// agent's.
    #[cfg(target_os = "macos")]
    #[test]
    fn an_agents_keychain_items_are_its_own() {
        let a = keychain_items(Path::new("/j/data/agents/a/config"));
        // `printf %s /j/data/agents/a/config | shasum -a 256`, as Claude Code 2.1.355 names it.
        assert_eq!(a[2], "Claude Code-credentials-d4d7c63f");
        assert_eq!(a[..2], [format!("{}-overflow-a", a[2]), format!("{}-overflow-b", a[2])]);
        let b = keychain_items(Path::new("/j/data/agents/b/config"));
        assert!(a.iter().all(|item| !b.contains(item) && item != KEYCHAIN_ITEM));
    }
}
