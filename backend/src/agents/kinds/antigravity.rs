//! Antigravity, Google's agent, through its CLI `agy`, which serves ACP itself (`agy acp`). Janus
//! downloads `agy` from Google's release server rather than npm
//! (docs/decisions/20261211-opencode_and_antigravity.md).

use super::{AccountLogin, ConfigDir, Driver, GoalClear, InstructionChannel, RecordLayout, RecordLine};
use crate::agents::agent_records::UsageRecords;
use crate::agents::catalog::{Auth, Kind, api_key};
use crate::agents::local_config::{keep_json, rewrite};
use crate::agents::runtimes::{Release, RuntimeDef, Source};
use crate::agents::{Agent, AuthMethod};
use anyhow::Result;
use serde_json::{Value, json};
use std::path::Path;

pub(super) struct Antigravity;

/// Where Google lists the newest `agy` for each platform: its version, download and SHA-512.
// @project-doc docs/architecture/20261031-runtimes.md#release_runtimes
const RELEASES: &str = "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests";

/// This machine as Google names its builds (`darwin_arm64`).
fn manifest() -> Option<String> {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "linux" => "linux",
        _ => return None,
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        _ => return None,
    };
    Some(format!("{RELEASES}/{os}_{arch}.json"))
}

const RUNTIME: RuntimeDef = RuntimeDef {
    id: "antigravity",
    name: "Antigravity",
    source: Source::Release(Release { manifest, member: "antigravity", program: "agy", args: &["acp"] }),
};

/// Where `agy` keeps its settings and sessions under its data folder (`--gemini-dir`).
const CLI_DIR: &str = "antigravity-cli";

impl Driver for Antigravity {
    fn product_name(&self) -> &'static str {
        "Antigravity"
    }

    fn catalog(&self) -> Kind {
        Kind {
            name: "Antigravity",
            desc: "Google Antigravity CLI",
            color: "#1a73e8",
            init: "AG",
            cmd: None,
            note: Some("Antigravity 不能担任负责人，只做协作者和对话。"),
            auths: vec![
                // Its Google sign-in is in the login keychain, which every agent's home reaches:
                // all Antigravity agents use the account signed in on this Mac.
                // @project-doc docs/operations/20261031-security.md#host_env
                Auth {
                    label: "共用本机 Google 登录",
                    ..Auth::import(
                        "使用这台 Mac 上 Antigravity 登录的 Google 账号（所有 Antigravity Agent 共用），并复制默认模型。还没登录时，先在 Antigravity 里登录 Google 账号。",
                        "~/.gemini",
                    )
                },
                Auth::new(
                    AuthMethod::Apikey,
                    "Gemini API Key",
                    "用 Gemini Developer API 的 Key，不用 Google 账号。",
                    vec![api_key()],
                ),
            ],
        }
    }

    fn runtime(&self) -> &'static RuntimeDef {
        &RUNTIME
    }

    /// `agy` reads no variable for its data folder.
    fn config_dir(&self) -> ConfigDir {
        ConfigDir::Flag("--gemini-dir")
    }

    /// None: it runs the version Janus downloaded.
    fn command_var(&self) -> Option<&'static str> {
        None
    }

    fn default_env(&self) -> Vec<(&'static str, &'static str)> {
        vec![]
    }

    /// `agy` would replace its own program, in Janus's version directory, with a newer one:
    /// Janus updates it instead. A Gemini API key, when that is how it signs in.
    fn launch_env(&self, agent: &Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        let mut env = vec![("AGY_CLI_DISABLE_AUTO_UPDATE", "1".to_string())];
        if agent.auth == AuthMethod::Apikey {
            env.push(("GEMINI_API_KEY", secret("apiKey")));
        }
        env
    }

    /// With a Google account in the keychain, `agy` takes the key only when its settings name
    /// Gemini's API as the model provider.
    fn prepare_config(&self, agent: &Agent, config: &Path) -> Result<()> {
        let file = config.join(CLI_DIR).join("settings.json");
        let mut settings: Value = std::fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        let wanted = (agent.auth == AuthMethod::Apikey).then(|| json!("gemini"));
        if settings.get("modelProvider") == wanted.as_ref() {
            return Ok(());
        }
        match wanted {
            Some(provider) => settings["modelProvider"] = provider,
            None => {
                settings.as_object_mut().map(|m| m.remove("modelProvider"));
            }
        }
        std::fs::create_dir_all(file.parent().unwrap_or(config))?;
        crate::base::util::write_whole(&file, serde_json::to_string_pretty(&settings)?.as_bytes())
    }

    fn env_holds_secrets(&self) -> bool {
        false
    }

    /// None: the Google account is the one signed in on this Mac.
    fn account_login(&self, _auth: AuthMethod) -> Option<AccountLogin> {
        None
    }

    fn api_check(&self, _agent: &Agent, has: &dyn Fn(&str) -> bool) -> (bool, String) {
        if has("apiKey") { (true, "已保存 API Key".into()) } else { (false, "没有填写 API Key".into()) }
    }

    /// Auto: edits and commands without asking, irreversible actions asked about.
    fn default_mode(&self) -> &'static str {
        "auto"
    }

    /// None: its mode applies to the whole session.
    fn mode_settings(&self, _mode: &str) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    /// Its `/goal` reports nothing over ACP, so Janus could not follow a goal.
    fn can_lead(&self) -> bool {
        false
    }

    fn goal_report<'a>(&self, _update: &'a Value) -> Option<&'a Value> {
        None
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

    /// `system` is appended to its own system prompt.
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["antigravity"]["systemPrompt"] = json!({ "append": text });
        }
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

    /// Like Codex, it reads `.agents/skills` under each additional root.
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
        "~/.gemini"
    }

    /// Its default model; the sign-in is the keychain's, nothing to copy.
    fn import_plan(&self, src: &Path, _person: &Path) -> Vec<(String, String)> {
        let file = format!("{CLI_DIR}/settings.json");
        if src.join(&file).is_file() { vec![(file, "默认模型".into())] } else { vec![] }
    }

    fn import_file(&self, _src: &Path, _file: &str) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }

    /// `settings.json` keeps which model it starts with (`AGY_KEEP`).
    fn tidy_import(&self, home: &Path, _person: &Path) -> Result<()> {
        let file = format!("{CLI_DIR}/settings.json");
        rewrite(home, &file, &|t| Ok(serde_json::to_string_pretty(&keep_json(t, AGY_KEEP, "settings.json")?)?))
    }

    /// None: it signs in with the keychain's Google account.
    fn credential_vars(&self, _src: &Path) -> Vec<String> {
        vec![]
    }

    /// None: its sessions are protocol buffers, which the steward does not read.
    fn session_records(&self) -> Option<RecordLayout> {
        None
    }

    /// Each session's conversation, its notes and plans, under `antigravity-cli`.
    fn session_dirs(&self) -> &'static [&'static str] {
        &[CLI_DIR]
    }

    /// None: its runtime reports each turn's usage.
    fn usage_records(&self) -> Option<Box<dyn UsageRecords>> {
        None
    }

    fn record_line<'a>(&self, _line: &'a Value) -> RecordLine<'a> {
        RecordLine::default()
    }
}

/// Its `settings.json`: which model it starts with. Permissions, trusted folders, hooks and
/// plugins stay behind.
// @project-doc docs/operations/20261031-security.md#local_config_import
const AGY_KEEP: &[&str] = &["model"];

#[cfg(test)]
mod tests {
    use super::*;

    /// A Gemini API key is used only when its settings name Gemini's API as the provider; going
    /// back to the Google account takes that out again, and the rest of the settings stay.
    #[test]
    fn its_settings_follow_how_it_signs_in() {
        let dir = crate::base::scratch::dir("agy-settings");
        let mut agent: Agent =
            crate::base::testkit::input(crate::agents::test_agent("ag", "antigravity", serde_json::json!({})));
        let settings = || -> Value {
            serde_json::from_str(&std::fs::read_to_string(dir.join(CLI_DIR).join("settings.json")).unwrap()).unwrap()
        };
        agent.auth = AuthMethod::Apikey;
        Antigravity.prepare_config(&agent, &dir).unwrap();
        assert_eq!(settings(), json!({ "modelProvider": "gemini" }));
        std::fs::write(dir.join(CLI_DIR).join("settings.json"), r#"{ "model": "m", "modelProvider": "gemini" }"#)
            .unwrap();
        agent.auth = AuthMethod::Import;
        Antigravity.prepare_config(&agent, &dir).unwrap();
        assert_eq!(settings(), json!({ "model": "m" }));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
