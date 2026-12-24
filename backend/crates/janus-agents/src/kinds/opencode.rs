//! OpenCode, through its own program, which serves ACP itself (`opencode acp`). Its runtime is
//! npm's `@opencode/cli`, whose program comes in a package per platform
//! (docs/decisions/20261211-opencode_and_antigravity.md).
//!
//! OpenCode reads no `_meta` when a session opens, so a session's skills and system layer go to it
//! when its process starts, in its inline config (`OPENCODE_CONFIG_CONTENT`); its MCP servers go
//! in `session/new` as for any agent.

use super::{ApiCheck, ConfigDir, Driver, HttpMcp, InstructionChannel, Launch, Profile};
use crate::catalog::{Auth, Kind};
use crate::local_config::{keep_json, rewrite};
use crate::runtimes::{RuntimeDef, Source};
use crate::{Agent, AuthMethod};
use anyhow::Result;
use serde_json::{Value, json};
use std::path::Path;

struct Opencode;

const RUNTIME: RuntimeDef = RuntimeDef {
    name: "OpenCode",
    source: Source::NpmProgram { package: "@opencode/cli", program: "bin/opencode", args: &["acp"] },
};

/// The variable OpenCode reads a config from, above every config file: where a session's opening
/// goes (`launch_opening`).
const CONFIG_CONTENT: &str = "OPENCODE_CONFIG_CONTENT";

/// The config files OpenCode reads from its config folder.
const CONFIG_FILES: &[&str] = &["opencode.json", "opencode.jsonc"];

pub(super) static PROFILE: Profile = Profile {
    catalog: Kind {
        name: "OpenCode",
        desc: "OpenCode coding agent",
        color: "#3b3b3b",
        init: "OC",
        cmd: None,
        note: Some("OpenCode 不能担任负责人，可以做协作者、对话和值班。"),
        auths: &[
            Auth::import(
                "复制 OpenCode 的服务商和默认模型，以及终端里的 API Key 变量。opencode auth login 保存的登录不复制。",
            ),
            Auth {
                env: true,
                template: Some(OPENCODE_API_TEMPLATE),
                placeholder: Some("export DEEPSEEK_API_KEY=…\nexport OPENROUTER_API_KEY=…"),
                ..Auth::new(
                    AuthMethod::Apikey,
                    "自定义 API",
                    "用环境变量填服务商的 API Key，OpenCode 会用上有 Key 的服务商。不填也能用 OpenCode 的免费模型。",
                    &[],
                )
            },
        ],
    },
    runtime: &RUNTIME,
    home: "~/.config/opencode",
    host_paths: &[".config/opencode", ".agents"],
    // Its sign-in and sessions are in `.local/share`, where its background service answers in
    // `.local/state`, the plugins and skills it downloaded in `.cache`.
    never_linked: &[".local/share/opencode", ".local/state/opencode", ".cache/opencode", ".opencode"],
    driver: &Opencode,
    config_dir: ConfigDir::Var("OPENCODE_CONFIG_DIR"),
    command_var: None,
    default_env: &[],
    fixed_env: &[("OPENCODE_DISABLE_AUTOUPDATE", "1")],
    api_key_var: None,
    env_holds_secrets: true,
    account_login: None,
    api_check: ApiCheck::Env,
    default_mode: "build",
    mode_settings: &[],
    lists_modes: true,
    opening_modes: &[],
    // It has a `/goal`, but calls MCP tools from a script of its own, so Janus cannot tell a lead's
    // board calls (docs/decisions/20261223-opencode_does_not_lead.md).
    goal: None,
    plan_call: None,
    retrying: None,
    turn_usage: None,
    account_notice: None,
    instructions: InstructionChannel::System,
    // @project-doc docs/interfaces/20261031-acp_integration.md#opencode_launch
    launch_opening: Some(launch_opening),
    own_server: Some(own_server),
    trusts_workspaces: false,
    loads_elsewhere: false,
    // 2.6.7: a session a new process loads answers with its model and mode, and its next turn runs on
    // the model it is switched to.
    loads_with_options: true,
    loads_new_skills: false,
    loads_new_servers: false,
    http_mcp: HttpMcp::Declared,
    computer_use: None,
    plan_pool: None,
    skills_dir: "skills",
    bundle_is_plugin: false,
    records: None,
    session_dirs: &[],
};

/// Its name for Janus's own server in the sessions of record `id`: with the record's id in it, no server
/// of the person's or of their project begins the same way. Letters, digits and `_` alone, so its scripts
/// write it as a word and its permission names keep it as it is.
fn own_server(id: &str) -> String {
    let word: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("janus_{word}")
}

/// Its inline config: the skill folders, the system layer as an instruction file, and leave to call
/// Janus's own tools without asking. Its `instructions` take only paths and links, so the layer is
/// written to a file in the agent's temp folder, named by its content.
///
/// It asks before each tool a script calls, not before the script, by `<server>_<tool>`, and what it asks
/// Janus names only the script. So Janus's tools are let through here and everything else asks as it did:
/// what a project's config says for one of its modes goes before what it says for all, so both have the rule.
// @project-doc docs/interfaces/20261031-acp_integration.md#opencode_own_tools
fn launch_opening(opening: &Launch<'_>) -> Result<(&'static str, String)> {
    let Launch { meta, own_server, scratch, .. } = opening;
    let own = json!({ "permission": { format!("{own_server}_*"): "allow" } });
    let mut config = json!({ "permission": own["permission"], "agent": { "build": own, "plan": own } });
    if let Some(skills) = meta["opencode"]["skills"].as_array() {
        config["skills"] = json!(skills);
    }
    if let Some(text) = meta["opencode"]["system"].as_str() {
        use sha2::{Digest, Sha256};
        let name = janus_base::util::hex(&Sha256::digest(text.as_bytes()));
        let file = scratch.join("janus-opencode").join(format!("{}.md", &name[..16]));
        std::fs::create_dir_all(file.parent().unwrap_or(scratch))?;
        janus_base::util::write_whole(&file, text.as_bytes())?;
        config["instructions"] = json!([file]);
    }
    Ok((CONFIG_CONTENT, config.to_string()))
}

impl Driver for Opencode {
    fn sign_in_env(&self, _agent: &Agent, _secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        vec![]
    }

    fn prepare_config(&self, _agent: &Agent, _config: &Path, _home: &Path, _mac_signed_in: bool) -> Result<()> {
        Ok(())
    }
    /// `system` goes to its config with the rest of the opening (`launch_opening`).
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["opencode"]["system"] = json!(text);
        }
    }
    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "opencode": { "skills": [format!("{path}/{}", PROFILE.skills_dir)] } })
    }
    fn import_plan(&self, src: &Path, _person: &Path) -> Vec<(String, String)> {
        CONFIG_FILES
            .iter()
            .filter(|f| src.join(f).is_file())
            .map(|f| (f.to_string(), "服务商和默认模型".to_string()))
            .collect()
    }
    /// A config with comments is written as plain JSON, which it still reads.
    fn import_file(&self, src: &Path, file: &str) -> Result<Option<Vec<u8>>> {
        Ok(Some(plain_json(&std::fs::read_to_string(src.join(file))?).into_bytes()))
    }
    /// Its configs keep how to reach a model (`OPENCODE_KEEP`).
    fn tidy_import(&self, home: &Path, _person: &Path) -> Result<()> {
        for file in CONFIG_FILES {
            rewrite(home, file, &|t| Ok(serde_json::to_string_pretty(&keep_json(t, OPENCODE_KEEP, file)?)?))?;
        }
        Ok(())
    }
    /// The keys its built-in providers read, and those its config names (`{env:…}`, a provider's
    /// `env`).
    fn credential_vars(&self, src: &Path) -> Vec<String> {
        let mut vars: Vec<String> = PROVIDER_KEYS.iter().map(|k| k.to_string()).collect();
        for file in CONFIG_FILES {
            let Ok(text) = std::fs::read_to_string(src.join(file)) else { continue };
            vars.extend(env_refs(&text));
            let config: Value = serde_json::from_str(&plain_json(&text)).unwrap_or_default();
            for providers in [&config["provider"], &config["providers"]] {
                for p in providers.as_object().into_iter().flat_map(|m| m.values()) {
                    vars.extend(p["env"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned));
                }
            }
        }
        vars
    }
}

/// The custom API's template: the keys of the providers most used here.
const OPENCODE_API_TEMPLATE: &str = "DEEPSEEK_API_KEY=\nOPENROUTER_API_KEY=\nMOONSHOT_API_KEY=";

/// The keys OpenCode's built-in providers read from the environment.
const PROVIDER_KEYS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "DEEPSEEK_API_KEY",
    "GEMINI_API_KEY",
    "GOOGLE_GENERATIVE_AI_API_KEY",
    "GROQ_API_KEY",
    "MOONSHOT_API_KEY",
    "OPENAI_API_KEY",
    "OPENCODE_API_KEY",
    "OPENROUTER_API_KEY",
    "XAI_API_KEY",
    "ZHIPU_API_KEY",
];

/// Its config: how to reach a model. Agents, commands, plugins, MCP, permissions, instructions
/// and skills stay behind.
// @project-doc docs/operations/20261031-security.md#local_config_import
const OPENCODE_KEEP: &[&str] =
    &["$schema", "model", "small_model", "provider", "providers", "enabled_providers", "disabled_providers"];

/// The variables a config names as `{env:NAME}`.
fn env_refs(text: &str) -> Vec<String> {
    text.split("{env:")
        .skip(1)
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name.trim().to_string())
        .collect()
}

/// JSON with comments (`//`, `/* */`) and trailing commas, as plain JSON. Strings are left as
/// they are.
fn plain_json(text: &str) -> String {
    // Comments out, then commas that close nothing.
    let mut bare: Vec<char> = Vec::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            bare.push(c);
            match c {
                '\\' => bare.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|c| *c != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
            }
            _ => {
                in_string = c == '"';
                bare.push(c);
            }
        }
    }
    let mut out = String::with_capacity(bare.len());
    let mut in_string = false;
    let mut i = 0;
    while i < bare.len() {
        let c = bare[i];
        if in_string {
            if c == '\\' {
                out.push(c);
                i += 1;
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else if c == ',' && matches!(bare[i + 1..].iter().find(|c| !c.is_whitespace()), Some('}' | ']')) {
            i += 1;
            continue;
        }
        if let Some(&c) = bare.get(i) {
            out.push(c);
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Comments and trailing commas go; a `//` inside a string stays.
    #[test]
    fn a_config_with_comments_reads_as_json() {
        let text = "{\n  // the model\n  \"model\": \"a/b\", /* note */\n  \"url\": \"https://x//y\",\n  \"list\": [1, 2,],\n}";
        let v: Value = serde_json::from_str(&plain_json(text)).unwrap();
        assert_eq!(v, json!({ "model": "a/b", "url": "https://x//y", "list": [1, 2] }));
    }

    /// Copying OpenCode's setup brings its providers and default model, and finds the keys its
    /// config reads from the environment; what would run or instruct it stays behind.
    #[test]
    fn an_opencode_import_takes_how_to_reach_a_model_only() {
        let dir = janus_base::testkit::scratch::dir("opencode-import");
        let (src, home) = (dir.join("src"), dir.join("home"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let config = r#"{
          // mine
          "model": "gw/m",
          "provider": { "gw": { "options": { "apiKey": "{env:GW_KEY}" }, "env": ["GW_TOKEN"] } },
          "plugin": ["x"], "mcp": { "s": {} }, "permission": "allow", "instructions": ["a.md"],
        }"#;
        std::fs::write(src.join("opencode.jsonc"), config).unwrap();
        let vars = Opencode.credential_vars(&src);
        assert!(vars.contains(&"GW_KEY".to_string()) && vars.contains(&"GW_TOKEN".to_string()), "{vars:?}");
        let (files, _) =
            crate::local_config::import_local(crate::kinds::AgentKind::Opencode, &src, &home, &src).unwrap();
        assert_eq!(files, ["opencode.jsonc"]);
        let kept: Value = serde_json::from_str(&std::fs::read_to_string(home.join("opencode.jsonc")).unwrap()).unwrap();
        assert_eq!(
            kept,
            json!({ "model": "gw/m", "provider": { "gw": { "options": { "apiKey": "{env:GW_KEY}" }, "env": ["GW_TOKEN"] } } })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The skills and the system layer reach OpenCode in its inline config; the layer is a file
    /// named by its content, so the same layer is the same file.
    #[test]
    fn its_opening_is_an_inline_config() {
        let dir = janus_base::testkit::scratch::dir("opencode-opening");
        let mut meta = Opencode.bundle_meta("/b");
        Opencode.open_meta(&mut meta, Some("规则"));
        let opening = Launch { meta: &meta, mcp_servers: &[], own_server: "janus_r1", scratch: &dir };
        let (var, config) = launch_opening(&opening).unwrap();
        assert_eq!(var, CONFIG_CONTENT);
        let said = &config;
        assert_eq!(said.matches("allow").count(), 3, "nothing but Janus's own tools is let through: {said}");
        let config: Value = serde_json::from_str(&config).unwrap();
        assert_eq!(config["skills"], json!(["/b/skills"]));
        let file = config["instructions"][0].as_str().unwrap();
        assert_eq!(std::fs::read_to_string(file).unwrap(), "规则");
        let again: Value = serde_json::from_str(&launch_opening(&opening).unwrap().1).unwrap();
        assert_eq!(again["instructions"][0], file);
        for own in ["/permission", "/agent/build/permission", "/agent/plan/permission"] {
            assert_eq!(config.pointer(own), Some(&json!({ "janus_r1_*": "allow" })), "{own}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The server's name is one word, and no name without the record's id begins with it.
    #[test]
    fn janus_own_server_is_named_by_the_record() {
        assert_eq!(own_server("rmy0vsg0z"), "janus_rmy0vsg0z");
        assert_eq!(own_server("run-1"), "janus_run_1");
    }
}
