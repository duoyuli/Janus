//! Grok, xAI's agent, through its CLI Grok Build, which serves ACP itself (`grok agent stdio`).
//! Its runtime is npm's `@xai-official/grok`, whose program comes compressed in a package per
//! platform: Janus unpacks it and checks xAI's signature (docs/decisions/20261211-grok.md).
//!
//! A session's system layer goes in `_meta.rules`, its skills as a plugin in `_meta.pluginDirs`,
//! its MCP servers in `session/new` as for any agent. Grok declares no permission mode over ACP,
//! so its sessions open in its own unrestricted mode (`yoloMode`).

use super::{
    ApiCheck, BoardWait, ConfigDir, Driver, Goal, GoalClear, GoalReport, HttpMcp, InstructionChannel, Profile,
};
use crate::catalog::{API_KEY, Auth, Kind};
use crate::local_config::rewrite;
use crate::runtimes::{Packed, RuntimeDef, Source};
use crate::{Agent, AuthMethod};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::Path;

struct Grok;

/// The Apple team that signs xAI's programs (Developer ID Application: X.AI Corporation).
const XAI_TEAM: &str = "5Y6N3AJ54S";

const RUNTIME: RuntimeDef = RuntimeDef {
    name: "Grok",
    source: Source::NpmPacked(Packed {
        package: "@xai-official/grok",
        packed: "bin/grok.br",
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
        cmd: None,
        note: None,
        auths: &[
            Auth::import(
                "复制 Grok 的模型设置（包括自定义模型的地址和 Key）和 grok login 的登录，以及终端里的 XAI_API_KEY。",
            ),
            Auth::new(
                AuthMethod::Apikey,
                "xAI API Key",
                "用 xAI 控制台（console.x.ai）的 API Key，按用量计费。",
                &[API_KEY],
            ),
        ],
    },
    runtime: &RUNTIME,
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
    env_holds_secrets: false,
    account_login: None,
    api_check: ApiCheck::Key,
    // Grok declares no mode over ACP: its permissions are its `yoloMode` (`open_meta`).
    default_mode: "default",
    mode_settings: &[],
    // Worked on in the turn that sets it, and reported in its own notification.
    // @project-doc docs/interfaces/20261031-acp_integration.md#goal_status
    goal: Some(Goal {
        report: GoalReport::Notification { method: "_x.ai/session_notification", update: "goal_updated" },
        after_turn: false,
        clear: GoalClear::Command("/goal clear"),
        // Not measured yet: what it gives an MCP call, and whether a message ends its own wait.
        board_wait: BoardWait::SHORT,
    }),
    plan_call: None,
    retrying: None,
    account_notice: None,
    instructions: InstructionChannel::System,
    launch_opening: None,
    trusts_workspaces: false,
    loads_elsewhere: false,
    loads_with_options: false,
    loads_new_skills: false,
    loads_new_servers: false,
    http_mcp: HttpMcp::Declared,
    computer_use: None,
    skills_dir: "skills",
    // Its `pluginDirs` take a Claude Code plugin.
    bundle_is_plugin: true,
    records: None,
    session_dirs: &[],
};

impl Driver for Grok {
    fn sign_in_env(&self, _agent: &Agent, _secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        vec![]
    }

    fn prepare_config(&self, _agent: &Agent, _config: &Path, _home: &Path, _person: &Path) -> Result<()> {
        Ok(())
    }
    /// `system` is appended to its own system prompt, which a loaded session keeps. Every session
    /// runs without asking (Janus's default for every agent, and Grok offers no mode to pick) and
    /// without its ask-the-user tool, which waits half an hour for a client that has none.
    // @project-doc docs/domains/20261031-agents_and_employees.md#permission_modes
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["rules"] = json!(text);
        }
        meta["yoloMode"] = json!(true);
        meta["askUserQuestion"] = json!(false);
    }
    /// For this session only.
    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "pluginDirs": [path] })
    }
    fn import_plan(&self, src: &Path, _person: &Path) -> Vec<(String, String)> {
        let mut out = vec![];
        if src.join("config.toml").is_file() {
            out.push(("config.toml".into(), "模型和默认模型".into()));
        }
        let signed_in = std::fs::read_to_string(src.join("auth.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|v| v.as_object().is_some_and(|m| !m.is_empty()));
        if signed_in {
            out.push(("auth.json".into(), "Grok 登录令牌".into()));
        }
        out
    }
    fn import_file(&self, _src: &Path, _file: &str) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
    /// `config.toml` keeps only how to reach a model (`GROK_KEEP`).
    fn tidy_import(&self, home: &Path, _person: &Path) -> Result<()> {
        rewrite(home, "config.toml", &|t| {
            let mut config: toml::Table = t.parse().context("config.toml 不是有效的 TOML")?;
            config.retain(|k, _| GROK_KEEP.contains(&k));
            Ok(toml::to_string(&config)?)
        })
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

/// Its config: the default model and its effort (`models`) and the models it can reach, custom
/// ones with their address and key (`model`). Instructions, skills, plugins, MCP, hooks,
/// permissions and the interface's settings stay behind.
// @project-doc docs/operations/20261031-security.md#local_config_import
const GROK_KEEP: &[&str] = &["models", "model"];

#[cfg(test)]
mod tests {
    use super::*;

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
