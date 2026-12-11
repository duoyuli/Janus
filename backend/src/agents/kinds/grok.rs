//! Grok, xAI's agent, through its CLI Grok Build, which serves ACP itself (`grok agent stdio`).
//! Its runtime is npm's `@xai-official/grok`, whose program comes compressed in a package per
//! platform: Janus unpacks it and checks xAI's signature (docs/decisions/20261211-grok.md).
//!
//! A session's system layer goes in `_meta.rules`, its skills as a plugin in `_meta.pluginDirs`,
//! its MCP servers in `session/new` as for any agent. Grok declares no permission mode over ACP,
//! so its sessions open in its own unrestricted mode (`yoloMode`).

use super::{AccountLogin, ConfigDir, Driver, GoalClear, InstructionChannel, RecordLayout, RecordLine};
use crate::agents::agent_records::UsageRecords;
use crate::agents::catalog::{Auth, Kind, api_key};
use crate::agents::local_config::rewrite;
use crate::agents::runtimes::{Packed, RuntimeDef, Source};
use crate::agents::{Agent, AuthMethod};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::Path;

pub(super) struct Grok;

/// The Apple team that signs xAI's programs (Developer ID Application: X.AI Corporation).
const XAI_TEAM: &str = "5Y6N3AJ54S";

const RUNTIME: RuntimeDef = RuntimeDef {
    id: "grok",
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

/// The extension notification Grok reports its goal in (`goal_updated`), beside ACP's updates.
// @project-doc docs/interfaces/20261031-acp_integration.md#goal_status
const XAI_NOTIFICATION: &str = "_x.ai/session_notification";

impl Driver for Grok {
    fn product_name(&self) -> &'static str {
        "Grok"
    }

    fn catalog(&self) -> Kind {
        Kind {
            name: "Grok",
            desc: "xAI Grok Build",
            color: "#111111",
            init: "GK",
            cmd: None,
            note: None,
            auths: vec![
                Auth::import(
                    "复制 Grok 的模型设置（包括自定义模型的地址和 Key）和 grok login 的登录，以及终端里的 XAI_API_KEY。",
                    "~/.grok",
                ),
                Auth::new(
                    AuthMethod::Apikey,
                    "xAI API Key",
                    "用 xAI 控制台（console.x.ai）的 API Key，按用量计费。",
                    vec![api_key()],
                ),
            ],
        }
    }

    fn runtime(&self) -> &'static RuntimeDef {
        &RUNTIME
    }

    /// Its settings, sign-in, sessions and skills.
    fn config_dir(&self) -> ConfigDir {
        ConfigDir::Var("GROK_HOME")
    }

    /// None: it runs the version installed with its runtime.
    fn command_var(&self) -> Option<&'static str> {
        None
    }

    fn default_env(&self) -> Vec<(&'static str, &'static str)> {
        vec![]
    }

    /// Janus updates it. With no terminal, Grok would quietly skip a project's instructions,
    /// skills and MCP servers until the folder is trusted in a prompt it cannot show: the
    /// project is the person's, as for every agent. An xAI key, when that is how it signs in.
    fn launch_env(&self, agent: &Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        let mut env = vec![("GROK_DISABLE_AUTOUPDATER", "1".to_string()), ("GROK_FOLDER_TRUST", "0".to_string())];
        if agent.auth == AuthMethod::Apikey {
            env.push(("XAI_API_KEY", secret("apiKey")));
        }
        env
    }

    fn prepare_config(&self, _agent: &Agent, _config: &Path) -> Result<()> {
        Ok(())
    }

    fn env_holds_secrets(&self) -> bool {
        false
    }

    /// None: `grok login` is copied with its setup.
    fn account_login(&self, _auth: AuthMethod) -> Option<AccountLogin> {
        None
    }

    fn api_check(&self, _agent: &Agent, has: &dyn Fn(&str) -> bool) -> (bool, String) {
        if has("apiKey") { (true, "已保存 API Key".into()) } else { (false, "没有填写 API Key".into()) }
    }

    /// Grok declares no mode over ACP: its permissions are its `yoloMode` (`open_meta`).
    fn default_mode(&self) -> &'static str {
        "default"
    }

    fn mode_settings(&self, _mode: &str) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    /// Its `/goal` works in the turn of the prompt that sets it.
    fn can_lead(&self) -> bool {
        true
    }

    /// Its own `goal_updated`, `{ objective, status, … }`; `status` ends `cleared` once cleared.
    fn goal_report<'a>(&self, update: &'a Value) -> Option<&'a Value> {
        (update["sessionUpdate"] == "goal_updated").then_some(update)
    }

    fn goal_after_turn(&self) -> bool {
        false
    }

    fn goal_clear(&self) -> GoalClear {
        GoalClear::Command("/goal clear")
    }

    /// ACP's updates, and those of its own notification (its goal).
    fn session_update<'a>(&self, method: &str, params: &'a Value) -> Option<&'a Value> {
        super::acp_update(method, params).or_else(|| (method == XAI_NOTIFICATION).then(|| &params["update"]))
    }

    fn instruction_channel(&self) -> InstructionChannel {
        InstructionChannel::System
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

    fn skills_dir(&self) -> &'static str {
        "skills"
    }

    /// It loads a Claude Code plugin's layout and manifest.
    fn bundle_is_plugin(&self) -> bool {
        true
    }

    /// For this session only.
    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "pluginDirs": [path] })
    }

    fn user_config_dir(&self) -> &'static str {
        "~/.grok"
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

    /// None: the steward does not read its session store.
    fn session_records(&self) -> Option<RecordLayout> {
        None
    }

    fn session_dirs(&self) -> &'static [&'static str] {
        &[]
    }

    fn usage_records(&self) -> Option<Box<dyn UsageRecords>> {
        None
    }

    fn record_line<'a>(&self, _line: &'a Value) -> RecordLine<'a> {
        RecordLine::default()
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
        let dir = crate::base::scratch::dir("grok-import");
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
        crate::agents::local_config::import_local(crate::agents::kinds::AgentKind::Grok, &src, &home, &src).unwrap();
        let kept: toml::Table = std::fs::read_to_string(home.join("config.toml")).unwrap().parse().unwrap();
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["model", "models"]);
        assert_eq!(kept["model"]["gw"]["base_url"].as_str(), Some("https://gw.example/v1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Its goal comes in its own notification, which reads as a session update.
    #[test]
    fn its_goal_is_reported_in_its_own_notification() {
        let params = json!({ "sessionId": "s", "update": { "sessionUpdate": "goal_updated", "objective": "o", "status": "active" } });
        let update = Grok.session_update(XAI_NOTIFICATION, &params).unwrap();
        assert_eq!(Grok.goal_report(update).unwrap()["status"], "active");
        assert!(Grok.session_update("_x.ai/session/setup", &params).is_none());
        let chunk = json!({ "update": { "sessionUpdate": "agent_message_chunk" } });
        assert!(Grok.goal_report(Grok.session_update("session/update", &chunk).unwrap()).is_none());
    }
}
