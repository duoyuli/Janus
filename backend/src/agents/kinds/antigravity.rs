//! Antigravity, Google's agent, through its CLI `agy`, which serves ACP itself (`agy acp`). Janus
//! downloads `agy` from Google's release server rather than npm
//! (docs/decisions/20261211-opencode_and_antigravity.md).

use super::{ApiCheck, ConfigDir, Driver, HttpMcp, InstructionChannel, Profile};
use crate::agents::catalog::{API_KEY, Auth, Kind};
use crate::agents::local_config::{keep_json, rewrite};
use crate::agents::runtimes::{Release, RuntimeDef, Source};
use crate::agents::{Agent, AuthMethod};
use anyhow::Result;
use serde_json::{Value, json};
use std::path::Path;

struct Antigravity;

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

pub(super) static PROFILE: Profile = Profile {
    catalog: Kind {
        name: "Antigravity",
        desc: "Google Antigravity CLI",
        color: "#1a73e8",
        init: "AG",
        cmd: None,
        note: Some("Antigravity 不能担任负责人，只做协作者和对话。"),
        auths: &[
            // Its Google sign-in is in the login keychain, which every agent's home reaches:
            // all Antigravity agents use the account signed in on this Mac.
            // @project-doc docs/operations/20261031-security.md#host_env
            Auth {
                label: "共用本机 Google 登录",
                ..Auth::import(
                    "使用这台 Mac 上 Antigravity 登录的 Google 账号（所有 Antigravity Agent 共用），并复制默认模型。还没登录时，先在 Antigravity 里登录 Google 账号。",
                )
            },
            Auth::new(
                AuthMethod::Apikey,
                "Gemini API Key",
                "用 Gemini Developer API 的 Key，不用 Google 账号。",
                &[API_KEY],
            ),
        ],
    },
    runtime: &RUNTIME,
    home: "~/.gemini",
    driver: &Antigravity,
    config_dir: ConfigDir::Flag("--gemini-dir"),
    command_var: None,
    default_env: &[],
    fixed_env: &[("AGY_CLI_DISABLE_AUTO_UPDATE", "1")],
    api_key_var: Some("GEMINI_API_KEY"),
    env_holds_secrets: false,
    account_login: None,
    api_check: ApiCheck::Key,
    default_mode: "auto",
    mode_settings: &[],
    // Its `/goal` reports no progress over ACP.
    goal: None,
    instructions: InstructionChannel::System,
    launch_opening: None,
    trusts_workspaces: false,
    http_mcp: HttpMcp::Declared,
    skills_dir: ".agents/skills",
    bundle_is_plugin: false,
    records: None,
    session_dirs: &[CLI_DIR],
};

impl Driver for Antigravity {
    fn sign_in_env(&self, _agent: &Agent, _secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        vec![]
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
    /// `system` is appended to its own system prompt.
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["antigravity"]["systemPrompt"] = json!({ "append": text });
        }
    }
    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "additionalRoots": [path] })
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
