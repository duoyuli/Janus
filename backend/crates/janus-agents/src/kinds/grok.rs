//! Grok, xAI's agent, through its CLI Grok Build, which serves ACP itself (`grok agent stdio`).
//! Its runtime is npm's `@xai-official/grok`, whose program comes compressed in a package per
//! platform: Janus unpacks it and checks xAI's signature.
//!
//! A session's system layer goes in `_meta.rules`, its skills as a plugin in `_meta.pluginDirs`,
//! its MCP servers in `session/new` as for any agent. Grok declares no permission mode over ACP: a
//! session opens in the one its `_meta` names (`opening_modes`), its unrestricted one unless the
//! employee has another.

use super::background;
use super::refusal::{self, NotReopened, Refusal};
use super::{
    Account, AccountLogin, ApiCheck, CompactionSaid, ConfigDir, Copied, Driver, HttpMcp, InstructionChannel, Kept,
    OpeningMode, Place, Profile, Rewind, Said, SessionFolders, TurnUsage,
};
use crate::catalog::{API_KEY, Auth, Kind};
use crate::runtimes::{Packed, RuntimeDef, Source};
use crate::usage::Tokens;
use crate::{Agent, AuthMethod};
use anyhow::Result;
use janus_base::paths::Written;
use janus_model::session::compaction::CompactionState;
use serde_json::{Value, json};
use std::path::Path;

struct Grok;

/// The Apple team that signs xAI's programs (Developer ID Application: X.AI Corporation).
const XAI_TEAM: &str = "5Y6N3AJ54S";

const RUNTIME: RuntimeDef = RuntimeDef {
    name: "Grok",
    source: Source::NpmPacked(Packed {
        package: "@xai-official/grok",
        packed: "bin/grok",
        program: "grok",
        team: XAI_TEAM,
        // Janus updates it, and each agent's process serves its own sessions, never a shared one.
        args: &["--no-auto-update", "agent", "--no-leader", "stdio"],
    }),
};

pub(super) static PROFILE: Profile = Profile {
    catalog: Kind {
        name: "Grok",
        desc: "xAI Grok Build",
        color: "#111111",
        init: "GK",
        note: Some("Grok 不能担任负责人，可以做协作者、对话和值班。"),
        auths: &[
            Auth::import(
                "复制 Grok 的模型设置（包括自定义模型的地址和 Key）和 grok login 的登录，以及终端里的 XAI_API_KEY。",
            ),
            Auth {
                login: true,
                ..Auth::new(
                    AuthMethod::Account,
                    "Grok 账号",
                    "创建后在浏览器里登录。登录只给这个 Agent 用，不影响本机的 Grok。",
                    &[],
                )
            },
            Auth::new(
                AuthMethod::Apikey,
                "xAI API Key",
                "用 xAI 控制台（console.x.ai）的 API Key，按用量计费。",
                &[API_KEY],
            ),
        ],
    },
    runtime: &RUNTIME,
    command: "grok",
    home: "~/.grok",
    host_paths: &[".grok", ".agents"],
    // Grove is the part of it that keeps worktrees. It loads skills, rules, MCP servers and hooks
    // from Cursor's folder by itself, as it does from Claude Code's.
    never_linked: &[".config/grove", ".local/share/grove", ".cursor"],
    driver: &Grok,
    // Its settings, sign-in, sessions and skills.
    config_dir: ConfigDir::Var("GROK_HOME"),
    // None: it runs the version installed with its runtime.
    command_var: None,
    default_env: &[],
    // Janus updates it. With no terminal, Grok would quietly skip a project's instructions,
    // skills and MCP servers until the folder is trusted in a prompt it cannot show: the project
    // is the person's, as for every agent.
    fixed_env: &[("GROK_DISABLE_AUTOUPDATER", "1"), ("GROK_FOLDER_TRUST", "0")],
    api_key_var: Some("XAI_API_KEY"),
    // `grok login`, into the agent's own `GROK_HOME`: the browser comes back to a port of this Mac.
    account_login: Some(AccountLogin {
        auth: AuthMethod::Account,
        args: &["login", "--oauth"],
        account: Account::Own(|config| signed_in(&config.join("auth.json"))),
        // It goes before `XAI_API_KEY`.
        keeps: |config| Kept { files: vec![config.join("auth.json")], ..Kept::default() },
        pages: &["https://auth.x.ai/", "https://accounts.x.ai/"],
    }),
    copied: Copied { settings: &[("config.toml", GROK_KEEP)], files: &[] },
    api_check: ApiCheck::Key,
    default_mode: "always-approve",
    mode_settings: &[],
    // Grok declares no mode over ACP, but opens a session in the one its `_meta` names. Both false asks,
    // on `session/load` too, where one left out keeps what the session had. It can also be switched in
    // an open session (`x.ai/yolo_mode_changed`), which it does not answer: Janus could not tell that it
    // took, so it does not offer that.
    lists_modes: false,
    opening_modes: &[
        OpeningMode {
            value: "ask",
            name: "Ask",
            says: (
                "运行工具前先请求批准，它认为安全的命令除外。",
                "Asks for approval before it runs a tool, except for commands it considers safe.",
            ),
            meta: &[("yoloMode", false), ("autoMode", false)],
            args: &[],
        },
        OpeningMode {
            value: "auto-review",
            name: "Auto-review",
            says: (
                "由它自己审查要做的事，拿不准的才请求批准。",
                "Reviews what it is about to do itself and asks for approval only when unsure.",
            ),
            meta: &[("yoloMode", false), ("autoMode", true)],
            args: &[],
        },
        OpeningMode {
            value: "always-approve",
            name: "Always-approve",
            says: ("工具直接执行，不请求批准。", "Runs tools right away, without asking for approval."),
            meta: &[("yoloMode", true)],
            args: &[],
        },
    ],
    // Tried with 1.0.122: it plans, asks with `exit_plan_mode`, and says the mode back as it leaves it.
    plan_unlisted: true,
    plan_review: Some(super::plan_review::grok),
    plan_note: None,
    // It has a `/goal` of its own, which Janus does not lead with.
    goal: None,
    plan_call: None,
    subagents: Some(&super::subagents::GROK),
    retrying: None,
    compaction: Some(compaction),
    turn_failed: None,
    tokens_said: Some(tokens_said),
    turn_usage: Some(turn_usage),
    account_notice: None,
    background: Some(background::GROK),
    instructions: InstructionChannel::System,
    launch_opening: None,
    own_server: None,
    asks_mcp_with: None,
    trusts_workspaces: false,
    refuses,
    reopens_gone: false,
    // Tried on 1.0.116: in another folder it fails with "Path not found"; it answers with its options, and
    // the next turn runs on the model and effort then picked; it does not tell its model of a plugin the
    // session did not open with, but does of the MCP servers, a changed one's instructions included.
    loads_elsewhere: false,
    // It declares it nowhere: as tried with Grok 1.0.122.
    rewind: Some(Rewind::Points),
    loads_with_options: true,
    loads_new_skills: false,
    loads_new_servers: true,
    http_mcp: HttpMcp::Declared,
    computer_use: None,
    plan_pool: None,
    skills_dir: "skills",
    // Its `pluginDirs` take a Claude Code plugin.
    bundle_is_plugin: true,
    records: None,
    session_dirs: &["sessions"],
    session_folders: Some(SessionFolders { dir: "sessions", within: project_within }),
};

/// A session is a folder of its own, which it does not find.
fn refuses(r: &Refusal) -> NotReopened {
    match r.data["code"].as_str() {
        Some("FS_NOT_FOUND") if r.code == refusal::INTERNAL => NotReopened::Gone,
        _ => refusal::as_acp(r),
    }
}

/// Whether folder `name` in `sessions` is that of `path` or of a directory below it: Grok (1.0.116) names one
/// after the directory, URL-encoded. One too long for a folder's name gets a short name of its own, and
/// is not found.
fn project_within(name: &str, path: &str) -> bool {
    let bytes = name.as_bytes();
    let (mut of, mut at) = (vec![], 0);
    while at < bytes.len() {
        let hex = name.get(at + 1..at + 3).filter(|_| bytes[at] == b'%');
        let (byte, len) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()).map_or((bytes[at], 1), |b| (b, 3));
        of.push(byte);
        at += len;
    }
    let one = |p: &str| p.replace('\\', "/");
    let of = one(&String::from_utf8_lossy(&of));
    of.strip_prefix(&one(path)).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// xAI counts a cost in ticks, ten billion to the US dollar (`costUsdTicks` in Grok's own session guide).
const TICKS_PER_USD: f64 = 1e10;

/// `_meta.usage` of a `session/prompt` response: the turn's sum over all its model calls, by model in
/// `modelUsage`. The counts beside it in `_meta` are only the last call's; its `turn_completed`
/// notification repeats these. Grok's input includes what was read from and written to the cache, which
/// Janus counts apart. A cost that Grok says is not all of it is none.
fn turn_usage(res: &Value) -> Option<TurnUsage> {
    let meta = &res["_meta"];
    let usage = Some(&meta["usage"]).filter(|u| u.is_object())?;
    let rows: Vec<(&String, &Value)> = usage["modelUsage"].as_object().into_iter().flatten().collect();
    // Alone, the model goes by the name it is picked by (`grok-4.7`), not that of its build.
    let picked = meta["modelId"].as_str().filter(|m| rows.len() == 1 && !m.is_empty());
    let mut models: Vec<(String, Tokens)> =
        rows.into_iter().map(|(name, row)| (picked.unwrap_or(name).to_owned(), tokens(row))).collect();
    if models.is_empty() {
        models.push((String::new(), tokens(usage)));
    }
    let partial = usage["costIsPartial"] == true || usage["usageIsIncomplete"] == true;
    let ticks = usage["costUsdTicks"].as_f64().filter(|_| !partial);
    let cost = ticks.map(|ticks| json!({ "amount": ticks / TICKS_PER_USD, "currency": "USD" }));
    Some(TurnUsage { models, cost })
}

/// Grok's `response_completed`: one model call, of the session or of a subagent's under that one's id. Its
/// input is apart from the cache, unlike the turn's in `turn_usage`.
fn tokens_said(method: &str, params: &Value) -> Option<Said> {
    let u = &params["update"];
    if method != "_x.ai/session_notification" || u["sessionUpdate"] != "response_completed" {
        return None;
    }
    let n = |k: &str| u["usage"][k].as_i64();
    let (input, output) = (n("input_tokens")?, n("output_tokens")?);
    let (read, written) = (n("cache_read_input_tokens"), n("cache_creation_input_tokens"));
    Some(Said::Call(
        None,
        Tokens {
            input: Some(input),
            output: Some(output),
            cached_read: read,
            cached_write: written,
            thought: n("reasoning_tokens"),
            total: Some(input + output + read.unwrap_or(0) + written.unwrap_or(0)),
        },
    ))
}

/// Grok's `auto_compact_*`, which it also sends for a `/compact`: only that it is done then.
fn compaction(method: &str, params: &Value) -> Option<CompactionSaid> {
    let u = (method == "_x.ai/session_notification").then_some(&params["update"])?;
    let state = match u["sessionUpdate"].as_str()? {
        "auto_compact_started" => CompactionState::InProgress,
        "auto_compact_completed" => CompactionState::Completed,
        "auto_compact_failed" => CompactionState::Failed,
        "auto_compact_cancelled" => CompactionState::Cancelled,
        _ => return None,
    };
    Some(CompactionSaid {
        id: None,
        state,
        before: u["tokens_before"].as_i64(),
        after: u["tokens_after"].as_i64(),
        error: u["error"].as_str().map(str::to_owned),
    })
}

fn tokens(c: &Value) -> Tokens {
    let n = |k: &str| c[k].as_i64();
    let (read, written) = (n("cachedReadTokens"), n("cacheCreationTokens"));
    Tokens {
        input: n("inputTokens").map(|i| (i - read.unwrap_or(0) - written.unwrap_or(0)).max(0)),
        output: n("outputTokens"),
        total: n("totalTokens"),
        cached_read: read,
        cached_write: written,
        thought: n("reasoningTokens"),
    }
}

impl Driver for Grok {
    fn sign_in_env(&self, _agent: &Agent, _secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        vec![]
    }

    fn prepare_config(&self, _agent: &Agent, _place: &Place<'_>) -> Result<()> {
        Ok(())
    }
    /// `system` is appended to its own system prompt, which a loaded session keeps. Every session
    /// runs without its ask-the-user tool, which waits half an hour for a client that has none.
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["rules"] = json!(text);
        }
        meta["askUserQuestion"] = json!(false);
    }
    /// For this session only.
    fn bundle_meta(&self, path: &Path) -> Value {
        json!({ "pluginDirs": [path.written()] })
    }
    fn import_plan(&self, src: &Path, _person: &Path) -> Vec<(String, String)> {
        let mut out = vec![];
        if src.join("config.toml").is_file() {
            out.push(("config.toml".into(), "模型和默认模型".into()));
        }
        if signed_in(&src.join("auth.json")) {
            out.push(("auth.json".into(), "Grok 登录令牌".into()));
        }
        out
    }
    fn import_file(&self, _src: &Path, _file: &str) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
    fn tidy_import(&self, _home: &Path, _person: &Path) -> Result<()> {
        Ok(())
    }
    /// xAI's key, and any a custom model reads from the environment (`env_key`).
    fn credential_vars(&self, src: &Path) -> Vec<String> {
        let mut vars = vec!["XAI_API_KEY".to_string()];
        let config: Option<toml::Table> =
            std::fs::read_to_string(src.join("config.toml")).ok().and_then(|t| t.parse().ok());
        if let Some(models) = config.as_ref().and_then(|c| c.get("model")).and_then(|m| m.as_table()) {
            vars.extend(models.values().filter_map(|m| m.get("env_key")?.as_str().map(str::to_owned)));
        }
        vars
    }
}

/// Whether its `auth.json` holds an account; signed out, it is an empty object.
fn signed_in(auth: &Path) -> bool {
    std::fs::read_to_string(auth)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v.as_object().is_some_and(|m| !m.is_empty()))
}

/// Its config: the default model and its effort (`models`) and the models it can reach, custom
/// ones with their address and key (`model`). Instructions, skills, plugins, MCP, hooks,
/// permissions and the interface's settings stay behind.
const GROK_KEEP: &[&str] = &["models", "model"];

#[cfg(test)]
mod tests {
    use super::*;

    /// A turn of Grok 1.0.116: the sum over its model calls, not the last call's counts beside it; cached
    /// input apart from the rest; ticks as dollars, and no cost when it is not all of it.
    #[test]
    fn a_turns_usage_is_the_sum_with_its_cost() {
        let counts = json!({
            "inputTokens": 28604, "outputTokens": 94, "totalTokens": 28698, "cachedReadTokens": 16384,
            "cacheCreationTokens": 0, "reasoningTokens": 62, "modelCalls": 2, "apiDurationMs": 4571, "costUsdTicks": 112866400
        });
        let mut usage = counts.clone();
        usage["modelUsage"] = json!({ "grok-4.7-build": counts });
        usage["numTurns"] = json!(2);
        let mut res = json!({ "stopReason": "end_turn", "_meta": {
            "modelId": "grok-4.7", "inputTokens": 14350, "outputTokens": 20, "totalTokens": 14370, "usage": usage
        } });
        let turn = turn_usage(&res).unwrap();
        let [(model, used)] = &turn.models[..] else { panic!("one model") };
        assert_eq!((model.as_str(), used.total, used.thought), ("grok-4.7", Some(28698), Some(62)));
        assert_eq!((used.input, used.cached_read), (Some(12220), Some(16384)));
        assert_eq!(turn.cost.unwrap(), json!({ "amount": 0.01128664, "currency": "USD" }));

        res["_meta"]["usage"]["modelUsage"]["grok-mini"] = json!({ "totalTokens": 5 });
        let two = turn_usage(&res).unwrap();
        let names: Vec<&str> = two.models.iter().map(|(m, _)| m.as_str()).collect();
        assert_eq!(names, ["grok-4.7-build", "grok-mini"], "several go by the names reported");
        for flag in ["costIsPartial", "usageIsIncomplete"] {
            let mut partial = res.clone();
            partial["_meta"]["usage"][flag] = json!(true);
            assert!(turn_usage(&partial).unwrap().cost.is_none(), "{flag}");
        }
        assert!(turn_usage(&json!({ "stopReason": "end_turn", "_meta": { "totalTokens": 5 } })).is_none());
    }

    /// Copying Grok's setup brings its models and sign-in, and finds the keys its custom models
    /// read from the environment; what would run or instruct it stays behind.
    #[test]
    fn a_grok_import_takes_how_to_reach_a_model_only() {
        let dir = janus_base::testkit::scratch::dir("grok-import");
        let (src, home) = (dir.join("src"), dir.join("home"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let config = r#"
[cli]
auto_update = true
[models]
default = "gw"
[model."gw"]
base_url = "https://gw.example/v1"
env_key = "GW_KEY"
[ui]
permission_mode = "always-approve"
[mcp_servers.s]
command = "x"
"#;
        std::fs::write(src.join("config.toml"), config).unwrap();
        std::fs::write(src.join("auth.json"), "{}").unwrap();
        assert_eq!(Grok.import_plan(&src, &src), [("config.toml".to_string(), "模型和默认模型".to_string())]);
        std::fs::write(src.join("auth.json"), r#"{"https://accounts.x.ai/sign-in": {}}"#).unwrap();
        assert_eq!(Grok.import_plan(&src, &src).len(), 2, "a sign-in is copied once there is one");
        assert_eq!(Grok.credential_vars(&src), ["XAI_API_KEY", "GW_KEY"]);
        crate::local_config::import_local(crate::kinds::AgentKind::Grok, &src, &home, &src).unwrap();
        let kept: toml::Table = std::fs::read_to_string(home.join("config.toml")).unwrap().parse().unwrap();
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["model", "models"]);
        assert_eq!(kept["model"]["gw"]["base_url"].as_str(), Some("https://gw.example/v1"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
