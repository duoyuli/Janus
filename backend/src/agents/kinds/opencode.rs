//! OpenCode, through its own program, which serves ACP itself (`opencode acp`). Its runtime is
//! npm's `@opencode/cli`, whose program comes in a package per platform
//! (docs/decisions/20261211-opencode_and_antigravity.md).
//!
//! OpenCode reads no `_meta` when a session opens, so a session's skills and system layer go to it
//! when its process starts, in its inline config (`OPENCODE_CONFIG_CONTENT`); its MCP servers go
//! in `session/new` as for any agent.

use super::{AccountLogin, ConfigDir, Driver, GoalClear, InstructionChannel, RecordLayout, RecordLine};
use crate::agents::agent_records::UsageRecords;
use crate::agents::catalog::{Auth, Kind};
use crate::agents::local_config::{keep_json, rewrite};
use crate::agents::runtimes::{RuntimeDef, Source};
use crate::agents::{Agent, AuthMethod};
use anyhow::Result;
use serde_json::{Value, json};
use std::path::Path;

pub(super) struct Opencode;

const RUNTIME: RuntimeDef = RuntimeDef {
    id: "opencode",
    name: "OpenCode",
    source: Source::NpmProgram { package: "@opencode/cli", program: "bin/opencode", args: &["acp"] },
};

/// The variable OpenCode reads a config from, above every config file: where a session's opening
/// goes (`launch_opening`).
// @project-doc docs/interfaces/20261031-acp_integration.md#opencode_launch
const CONFIG_CONTENT: &str = "OPENCODE_CONFIG_CONTENT";

/// The config files OpenCode reads from its config folder.
const CONFIG_FILES: &[&str] = &["opencode.json", "opencode.jsonc"];

impl Driver for Opencode {
    fn product_name(&self) -> &'static str {
        "OpenCode"
    }

    fn catalog(&self) -> Kind {
        Kind {
            name: "OpenCode",
            desc: "OpenCode coding agent",
            color: "#3b3b3b",
            init: "OC",
            cmd: None,
            note: None,
            auths: vec![
                Auth::import(
                    "复制 OpenCode 的服务商和默认模型，以及终端里的 API Key 变量。opencode auth login 保存的登录不复制。",
                    "~/.config/opencode",
                ),
                Auth {
                    env: true,
                    template: Some(OPENCODE_API_TEMPLATE),
                    placeholder: Some("export DEEPSEEK_API_KEY=…\nexport OPENROUTER_API_KEY=…"),
                    ..Auth::new(
                        AuthMethod::Apikey,
                        "自定义 API",
                        "用环境变量填服务商的 API Key，OpenCode 会用上有 Key 的服务商。不填也能用 OpenCode 的免费模型。",
                        vec![],
                    )
                },
            ],
        }
    }

    fn runtime(&self) -> &'static RuntimeDef {
        &RUNTIME
    }

    /// Its settings, instructions and skills folder. Its sign-ins and sessions are in its data
    /// folder, under the agent's own HOME.
    fn config_dir(&self) -> ConfigDir {
        ConfigDir::Var("OPENCODE_CONFIG_DIR")
    }

    /// None: it runs the version installed with its runtime.
    fn command_var(&self) -> Option<&'static str> {
        None
    }

    fn default_env(&self) -> Vec<(&'static str, &'static str)> {
        vec![]
    }

    /// Janus updates it, not OpenCode itself.
    fn launch_env(&self, _agent: &Agent, _secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        vec![("OPENCODE_DISABLE_AUTOUPDATE", "1".into())]
    }

    fn prepare_config(&self, _agent: &Agent, _config: &Path) -> Result<()> {
        Ok(())
    }

    /// Its custom API is set as environment lines.
    fn env_holds_secrets(&self) -> bool {
        true
    }

    fn account_login(&self, _auth: AuthMethod) -> Option<AccountLogin> {
        None
    }

    /// Its custom API is its environment, and it also runs on OpenCode's free models: only the
    /// trial run can tell.
    fn api_check(&self, _agent: &Agent, _has: &dyn Fn(&str) -> bool) -> (bool, String) {
        (true, "由 OpenCode 在试运行时验证环境变量".into())
    }

    /// Build, its agent that works; it asks only before reading `.env` files.
    fn default_mode(&self) -> &'static str {
        "build"
    }

    fn mode_settings(&self, _mode: &str) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    fn can_lead(&self) -> bool {
        true
    }

    /// Under its own key.
    fn goal_report<'a>(&self, update: &'a Value) -> Option<&'a Value> {
        update["_meta"].get("opencode/goal")
    }

    /// Its `/goal` command returns at once; the goal runs after it.
    fn goal_after_turn(&self) -> bool {
        true
    }

    /// It has no goal extension; its `/goal` command clears the goal.
    fn goal_clear(&self) -> GoalClear {
        GoalClear::Command("/goal clear")
    }

    fn session_update<'a>(&self, method: &str, params: &'a Value) -> Option<&'a Value> {
        super::acp_update(method, params)
    }

    /// Its config's `instructions`, which Janus gives it at launch (`launch_opening`).
    fn instruction_channel(&self) -> InstructionChannel {
        InstructionChannel::System
    }

    /// `system` goes to its config with the rest of the opening (`launch_opening`).
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["opencode"]["system"] = json!(text);
        }
    }

    fn trusts_workspaces(&self) -> bool {
        false
    }

    // @project-doc docs/interfaces/20261031-acp_integration.md#opencode_launch
    fn opens_at_launch(&self) -> bool {
        true
    }

    /// Its inline config: the skill folders, and the system layer as an instruction file. Its
    /// `instructions` take only paths and links, so the layer is written to a file in the agent's
    /// temp folder, named by its content.
    fn launch_opening(
        &self,
        meta: &Value,
        _mcp_servers: &[Value],
        scratch: &Path,
    ) -> Result<Option<(&'static str, String)>> {
        let mut config = json!({});
        if let Some(skills) = meta["opencode"]["skills"].as_array() {
            config["skills"] = json!(skills);
        }
        if let Some(text) = meta["opencode"]["system"].as_str() {
            use sha2::{Digest, Sha256};
            let name = crate::base::util::hex(&Sha256::digest(text.as_bytes()));
            let file = scratch.join("janus-opencode").join(format!("{}.md", &name[..16]));
            std::fs::create_dir_all(file.parent().unwrap_or(scratch))?;
            crate::base::util::write_whole(&file, text.as_bytes())?;
            config["instructions"] = json!([file]);
        }
        Ok(Some((CONFIG_CONTENT, config.to_string())))
    }

    fn takes_http_mcp(&self, caps: &Value) -> bool {
        caps["mcpCapabilities"]["http"] == true
    }

    /// Its config's `skills` takes the folder.
    fn skills_dir(&self) -> &'static str {
        "skills"
    }

    fn bundle_is_plugin(&self) -> bool {
        false
    }

    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "opencode": { "skills": [format!("{path}/{}", self.skills_dir())] } })
    }

    fn user_config_dir(&self) -> &'static str {
        "~/.config/opencode"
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

    /// None: it keeps its sessions in its database.
    fn session_records(&self) -> Option<RecordLayout> {
        None
    }

    /// None in its config folder: its sessions are in its database, in its data folder.
    fn session_dirs(&self) -> &'static [&'static str] {
        &[]
    }

    /// None: its runtime reports each turn's usage.
    fn usage_records(&self) -> Option<Box<dyn UsageRecords>> {
        None
    }

    fn record_line<'a>(&self, _line: &'a Value) -> RecordLine<'a> {
        RecordLine::default()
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
        let dir = crate::base::scratch::dir("opencode-import");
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
            crate::agents::local_config::import_local(crate::agents::kinds::AgentKind::Opencode, &src, &home, &src)
                .unwrap();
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
        let dir = crate::base::scratch::dir("opencode-opening");
        let mut meta = Opencode.bundle_meta("/b");
        Opencode.open_meta(&mut meta, Some("规则"));
        let (var, config) = Opencode.launch_opening(&meta, &[], &dir).unwrap().unwrap();
        assert_eq!(var, CONFIG_CONTENT);
        let config: Value = serde_json::from_str(&config).unwrap();
        assert_eq!(config["skills"], json!(["/b/skills"]));
        let file = config["instructions"][0].as_str().unwrap();
        assert_eq!(std::fs::read_to_string(file).unwrap(), "规则");
        let again: Value =
            serde_json::from_str(&Opencode.launch_opening(&meta, &[], &dir).unwrap().unwrap().1).unwrap();
        assert_eq!(again["instructions"][0], file);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
