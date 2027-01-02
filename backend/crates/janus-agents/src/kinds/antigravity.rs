//! Antigravity, Google's agent, through its CLI `agy`, which serves ACP itself (`agy acp`). Janus
//! downloads `agy` from Google's release server rather than npm.

use super::refusal::{self, NotReopened, Refusal};
use super::{
    Account, AccountLogin, ApiCheck, ConfigDir, Copied, Driver, HttpMcp, InstructionChannel, Kept, OpeningMode, Place,
    Profile, Rewind, Said,
};
use crate::catalog::{API_KEY, Auth, Kind};
use crate::runtimes::{Release, RuntimeDef, Source};
use crate::usage::Tokens;
use crate::{Agent, AuthMethod};
use anyhow::Result;
use janus_base::paths::Written;
use serde_json::{Value, json};
use std::path::Path;

struct Antigravity;

/// Where Google lists the newest `agy` for each platform: its version, download and SHA-512.
const RELEASES: &str = "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests";

/// This machine as Google names its builds (`darwin_arm64`).
fn manifest() -> Option<String> {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "windows",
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
    name: "Antigravity",
    source: Source::Release(Release { manifest, member: "antigravity", program: "agy", args: &["acp"] }),
};

/// Where `agy` keeps its settings and sessions under its data folder (`--gemini-dir`).
const CLI_DIR: &str = "antigravity-cli";

/// Its settings, there.
const SETTINGS: &str = "antigravity-cli/settings.json";

pub(super) static PROFILE: Profile = Profile {
    catalog: Kind {
        name: "Antigravity",
        desc: "Google Antigravity CLI",
        color: "#1a73e8",
        init: "AG",
        note: Some("Antigravity 不能担任负责人，可以做协作者、对话和值班。"),
        auths: &[
            // Its Google sign-in is in the login keychain, which every agent's home reaches:
            // all Antigravity agents use the account signed in on this Mac.
            Auth {
                label: "共用本机 Google 登录",
                ..Auth::import(
                    "使用这台 Mac 上 Antigravity 登录的 Google 账号（所有 Antigravity Agent 共用），并复制默认模型。还没登录时，先在 Antigravity 里登录 Google 账号。",
                )
            },
            Auth {
                login: true,
                ..Auth::new(
                    AuthMethod::Account,
                    "Google 账号",
                    "使用这台 Mac 上 Antigravity 登录的 Google 账号，没有登录或想换账号时在浏览器里登录。登录会改变这台 Mac 上 Antigravity 当前的账号，所有 Antigravity Agent 一起变（用 API Key 的除外），登录前会先问你。",
                    &[],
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
    command: "agy",
    home: "~/.gemini",
    host_paths: &[".gemini"],
    // It reads other agents' settings only when the person has it import them.
    never_linked: &[],
    driver: &Antigravity,
    config_dir: ConfigDir::Flag("--gemini-dir"),
    command_var: None,
    default_env: &[],
    fixed_env: &[("AGY_CLI_DISABLE_AUTO_UPDATE", "1")],
    api_key_var: Some("GEMINI_API_KEY"),
    // `agy login`: the browser comes back to a port of this Mac, and the sign-in goes to the login
    // keychain, where every `agy` on this Mac reads it. An account for each agent would take a
    // keychain for each, and the other tools it runs would lose the person's sign-ins; a Gemini API
    // key is the way to keep agents apart.
    account_login: Some(AccountLogin {
        auth: AuthMethod::Account,
        args: &["login"],
        account: Account::Shared { marker: SIGNED_IN, with: &[AuthMethod::Import] },
        // It is not the agent's to take away.
        keeps: |_| Kept::default(),
        pages: &["https://accounts.google.com/o/oauth2/"],
    }),
    copied: Copied { settings: &[(SETTINGS, AGY_KEEP)], files: &[] },
    api_check: ApiCheck::Key,
    default_mode: "skip-permissions",
    mode_settings: &[],
    lists_modes: true,
    // Tried on agy 1.6.3: a process started with this argument asks for nothing in any of its sessions, new or
    // loaded, whatever mode they are in or are switched to, so it is a mode of its own and only of the sessions
    // that have it. Without it, a session that ran with it asks again.
    opening_modes: &[OpeningMode {
        value: "skip-permissions",
        name: "Skip permissions",
        says: ("工具直接执行，不请求批准。", "Runs tools right away, without asking for approval."),
        meta: &[],
        args: &["--dangerously-skip-permissions"],
    }],
    plan_unlisted: false,
    plan_review: None,
    plan_note: None,
    // Its `/goal` reports no progress over ACP.
    goal: None,
    plan_call: Some(plan_call),
    subagents: Some(&super::subagents::ANTIGRAVITY),
    retrying: None,
    compaction: None,
    turn_failed: None,
    tokens_said: Some(tokens_said),
    turn_usage: None,
    account_notice: Some(account_notice),
    // Its turn stays open until the command is done.
    background: None,
    instructions: InstructionChannel::System,
    launch_opening: None,
    own_server: None,
    // agy 1.6.7 checks a call against the tool's schema before it asks, so this one's input is the server and
    // the tool it goes to. An MCP tool it lists by itself (`mcp_<server>_<tool>`) has the tool's own fields there.
    asks_mcp_with: Some("call_mcp_tool"),
    trusts_workspaces: false,
    refuses,
    reopens_gone: false,
    // Tried: its commands run in the new folder. Its model hears of a new server; of a changed skill it hears
    // the new text beside the old one.
    loads_elsewhere: true,
    rewind: Some(Rewind::Fork),
    // agy 1.6.3: a session a new process loads answers with its model, effort and mode, each back at
    // its default, and its next turn runs on what it is switched to.
    loads_with_options: true,
    loads_new_skills: false,
    loads_new_servers: true,
    http_mcp: HttpMcp::Declared,
    computer_use: None,
    plan_pool: None,
    skills_dir: ".agents/skills",
    bundle_is_plugin: false,
    records: None,
    session_dirs: &[CLI_DIR],
    session_folders: None,
};

/// `session/resume` says the same of one it cannot read and of one that is not there; `session/load` tells.
fn refuses(r: &Refusal) -> NotReopened {
    match r.code {
        refusal::INTERNAL if r.method == "session/resume" && r.message.starts_with("Failed to read session") => {
            NotReopened::AskLoad
        }
        _ => refusal::as_acp(r),
    }
}

/// Its plan is a call of its `update_steps` tool, each with the whole list: `title` and `status`,
/// where `done` is ACP's `completed`; `skipped` and `failed`, which ACP has no word for, stay.
fn plan_call(u: &Value) -> Option<Value> {
    let call = matches!(u["sessionUpdate"].as_str(), Some("tool_call" | "tool_call_update"));
    if !call || u["name"] != "update_steps" {
        return None;
    }
    let steps = u["rawInput"]["steps"].as_array().map(|steps| {
        let entry = |s: &Value| {
            let status = if s["status"] == "done" { json!("completed") } else { s["status"].clone() };
            json!({ "content": s["title"], "status": status })
        };
        steps.iter().map(entry).collect::<Vec<_>>()
    });
    Some(json!({ "sessionUpdate": "plan", "entries": steps }))
}

/// Its notice that Google wants the account verified, which is all it says then: the notice as a
/// whole, not a reply that quotes or explains it. The words are from `agy` and from how other clients
/// read them, not tried with an account that has to be verified.
fn account_notice(said: &str) -> bool {
    let said = said.trim().trim_start_matches(['\u{26a0}', '\u{fe0f}']).trim().trim_end_matches('.');
    ["Verification Required", "Verify your account to continue", "Verify your account to continue using Antigravity"]
        .iter()
        .any(|notice| said.eq_ignore_ascii_case(notice))
}

/// Antigravity's `usage_update` carries the turn's usage so far, in the shape of ACP's `usage`.
fn tokens_said(method: &str, params: &Value) -> Option<Said> {
    let u = &params["update"];
    if method != "session/update" || u["sessionUpdate"] != "usage_update" {
        return None;
    }
    Some(&u["_meta"]["antigravity"]["turnUsage"]).filter(|t| t.is_object()).map(|t| Said::Turn(Tokens::of_prompt(t)))
}

impl Driver for Antigravity {
    fn sign_in_env(&self, _agent: &Agent, _secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        vec![]
    }

    fn prepare_config(&self, agent: &Agent, place: &Place<'_>) -> Result<()> {
        share_sign_in(place.home, place.mac_signed_in)?;
        name_provider(agent, place.config)
    }
    /// `system` is appended to its own system prompt. It reads only this key, not the top-level
    /// `systemPrompt` Claude Code takes.
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["antigravity"]["systemPrompt"] = json!({ "append": text });
        }
    }
    fn bundle_meta(&self, path: &Path) -> Value {
        json!({ "additionalRoots": [path.written()] })
    }
    /// Its default model; the sign-in is the keychain's, nothing to copy.
    fn import_plan(&self, src: &Path, _person: &Path) -> Vec<(String, String)> {
        if src.join(SETTINGS).is_file() { vec![(SETTINGS.into(), "默认模型".into())] } else { vec![] }
    }
    fn import_file(&self, _src: &Path, _file: &str) -> Result<Option<Vec<u8>>> {
        Ok(None)
    }
    fn tidy_import(&self, _home: &Path, _person: &Path) -> Result<()> {
        Ok(())
    }
    /// None: it signs in with the keychain's Google account.
    fn credential_vars(&self, _src: &Path) -> Vec<String> {
        vec![]
    }
}

/// The empty file in the home folder that has `agy` sign in with the Google account in the
/// keychain; without it in HOME, never in `--gemini-dir`, it asks to sign in again.
const SIGNED_IN: &str = ".gemini/antigravity-unified-session";

/// The sandbox HOME has the marker exactly when the Mac's account is signed in: the person's home
/// folder has it, or someone signed in through Janus. `.gemini` is
/// hidden from the sandbox, so the marker is Janus's own empty file there; when the person
/// lets their `.gemini` through, it is theirs and left alone.
fn share_sign_in(home: &Path, signed_in: bool) -> Result<()> {
    let folder = home.join(".gemini");
    if std::fs::symlink_metadata(&folder).is_ok_and(|m| m.file_type().is_symlink()) {
        return Ok(());
    }
    let marker = home.join(SIGNED_IN);
    match (signed_in, marker.is_file()) {
        (true, false) => {
            std::fs::create_dir_all(&folder)?;
            std::fs::write(&marker, b"")?;
        }
        (false, true) => janus_base::sys::remove_file(&marker)?,
        _ => {}
    }
    Ok(())
}

/// With a Google account in the keychain, `agy` takes the key only when its settings name
/// Gemini's API as the model provider.
fn name_provider(agent: &Agent, config: &Path) -> Result<()> {
    let file = config.join(SETTINGS);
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
    janus_base::util::write_whole(&file, serde_json::to_string_pretty(&settings)?.as_bytes())
}

/// Its `settings.json`: which model it starts with. Permissions, trusted folders, hooks and
/// plugins stay behind.
const AGY_KEEP: &[&str] = &["model"];

#[cfg(test)]
mod tests {
    use super::*;

    /// A call of its plan tool is its plan, whether it starts or ends; other calls stay calls.
    #[test]
    fn its_steps_are_its_plan() {
        let steps = json!([{ "status": "done", "title": "a" }, { "status": "skipped", "title": "b" }]);
        for update in ["tool_call", "tool_call_update"] {
            let u = json!({ "sessionUpdate": update, "toolCallId": "c", "name": "update_steps", "rawInput": { "steps": steps } });
            assert_eq!(
                plan_call(&u).unwrap(),
                json!({ "sessionUpdate": "plan", "entries": [
                    { "content": "a", "status": "completed" }, { "content": "b", "status": "skipped" }] })
            );
        }
        assert!(plan_call(&json!({ "sessionUpdate": "tool_call", "name": "write_file", "rawInput": {} })).is_none());
        assert!(plan_call(&json!({ "sessionUpdate": "agent_message_chunk", "name": "update_steps" })).is_none());
    }

    /// Only the notice as a whole is one: a reply that quotes it, explains it or goes on after it is a
    /// reply.
    #[test]
    fn only_the_whole_notice_asks_to_verify() {
        for said in [
            "⚠ Verification Required",
            "\n\u{26a0}\u{fe0f} Verification Required\n",
            "Verification Required",
            "⚠ Verify your account to continue.",
            "⚠️ verify your account to continue using Antigravity.",
        ] {
            assert!(account_notice(said), "{said}");
        }
        for said in [
            "",
            "⚠",
            "Example:\n⚠ Verification Required",
            "⚠ Verification Required is the label shown in the UI.",
            "⚠ Verification Required\n\nThis banner means Google wants the account verified.",
            "`Verification Required`",
        ] {
            assert!(!account_notice(said), "{said}");
        }
    }

    /// A Gemini API key is used only when its settings name Gemini's API as the provider; going
    /// back to the Google account takes that out again, and the rest of the settings stay.
    #[test]
    fn its_settings_follow_how_it_signs_in() {
        let dir = janus_base::testkit::scratch::dir("agy-settings");
        let mut agent: Agent =
            janus_base::testkit::input(crate::testkit::test_agent("ag", "antigravity", serde_json::json!({})));
        let settings = || -> Value {
            serde_json::from_str(&std::fs::read_to_string(dir.join(CLI_DIR).join("settings.json")).unwrap()).unwrap()
        };
        let home = dir.join("home");
        let rules = crate::host_env::Rules::default();
        let place = Place { config: &dir, home: &home, mac_signed_in: false, person: &home, rules: &rules };
        agent.auth = AuthMethod::Apikey;
        Antigravity.prepare_config(&agent, &place).unwrap();
        assert_eq!(settings(), json!({ "modelProvider": "gemini" }));
        std::fs::write(dir.join(CLI_DIR).join("settings.json"), r#"{ "model": "m", "modelProvider": "gemini" }"#)
            .unwrap();
        agent.auth = AuthMethod::Import;
        Antigravity.prepare_config(&agent, &place).unwrap();
        assert_eq!(settings(), json!({ "model": "m" }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The sandbox HOME has the sign-in marker exactly when the Mac's account is signed in, and a
    /// `.gemini` the person lets through is never written to.
    #[test]
    fn the_sandbox_follows_the_macs_google_sign_in() {
        let dir = janus_base::testkit::scratch::dir("agy-sign-in");
        let (home, person) = (dir.join("home"), dir.join("person"));
        share_sign_in(&home, false).unwrap();
        assert!(!home.join(SIGNED_IN).exists(), "nobody has signed in");
        share_sign_in(&home, true).unwrap();
        assert!(home.join(SIGNED_IN).is_file());
        share_sign_in(&home, false).unwrap();
        assert!(!home.join(SIGNED_IN).exists(), "signing out reaches the sandbox");

        // The person's own `.gemini`, linked in: their marker stays where it is.
        std::fs::create_dir_all(person.join(".gemini")).unwrap();
        std::fs::remove_dir_all(home.join(".gemini")).unwrap();
        janus_base::sys::link(person.join(".gemini"), home.join(".gemini")).unwrap();
        share_sign_in(&home, true).unwrap();
        assert!(!person.join(SIGNED_IN).exists());
        std::fs::write(person.join(SIGNED_IN), b"").unwrap();
        share_sign_in(&home, false).unwrap();
        assert!(person.join(SIGNED_IN).is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
