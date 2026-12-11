//! "复制本机配置": copying an agent's own setup on this machine into an agent's isolated home,
//! without the user's history, sessions or other credentials.

use crate::agents::kinds::AgentKind;
use crate::base::util::expand_home;
use anyhow::Context;
use anyhow::Result;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;

/// What may be carried over from the user's own agents: how to reach a model, nothing else.
/// Instructions, hooks, plugins, MCP, skills, permissions and sandbox policy stay behind.
// @project-doc docs/operations/20261031-security.md#local_config_import
pub(crate) const CODEX_KEEP: &[&str] = &[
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

pub(crate) const CLAUDE_KEEP: &[&str] = &["env", "model"];

/// Pi's `settings.json`: which model it starts with. Packages, extensions, skills and project
/// trust stay behind.
pub(crate) const PI_KEEP: &[&str] = &[
    "defaultProvider",
    "defaultModel",
    "defaultThinkingLevel",
    "modelThinkingLevels",
    "thinkingBudgets",
    "enabledModels",
];

/// Claude `settings.json` env entries that configure the model endpoint; anything else is user preference.
pub(crate) fn claude_env_kept(k: &str) -> bool {
    k.starts_with("ANTHROPIC_")
        || k.starts_with("CLAUDE_CODE_USE_")
        || k.starts_with("AWS_")
        || k.starts_with("CLOUD_ML_")
        || matches!(k, "API_TIMEOUT_MS" | "CLAUDE_CODE_MAX_OUTPUT_TOKENS" | "MAX_THINKING_TOKENS")
}

/// Keep only the allowed keys; a referenced model catalog (`~` is the `person`'s home) is copied
/// into `home` and re-pointed there.
pub(crate) fn sanitize_codex(text: &str, home: &Path, person: &Path) -> Result<String> {
    let mut t: toml::Table = text.parse().context("config.toml 不是有效的 TOML")?;
    t.retain(|k, _| CODEX_KEEP.contains(&k));
    if let Some(path) = t.get("model_catalog_json").and_then(|v| v.as_str()).map(|p| expand_home(p, person)) {
        if path.starts_with(home) {
        } else if path.is_file() {
            let local = home.join("model-catalog.json");
            crate::base::util::write_whole(&local, &std::fs::read(&path)?)?;
            t.insert("model_catalog_json".into(), toml::Value::String(local.to_string_lossy().to_string()));
        } else {
            t.remove("model_catalog_json");
        }
    }
    Ok(toml::to_string(&t)?)
}

pub(crate) fn sanitize_json(text: &str, keep: &[&str], what: &str) -> Result<String> {
    let mut v: Value = serde_json::from_str(text).with_context(|| format!("{what} 不是有效的 JSON"))?;
    if let Some(m) = v.as_object_mut() {
        m.retain(|k, _| keep.contains(&k.as_str()));
        if let Some(env) = m.get_mut("env").and_then(|e| e.as_object_mut()) {
            env.retain(|k, _| claude_env_kept(k));
        }
    }
    Ok(serde_json::to_string_pretty(&v)?)
}

/// Bring an agent home in line with the rules above, on import: files that are not
/// configuration-for-a-model are removed.
fn sanitize_home(kind: AgentKind, home: &Path, person: &Path) -> Result<()> {
    let rewrite = |name: &str, f: &dyn Fn(&str) -> Result<String>| -> Result<()> {
        let p = home.join(name);
        if p.is_file() {
            let out = f(&std::fs::read_to_string(&p)?)?;
            crate::base::util::write_whole(&p, out.as_bytes())?;
        }
        Ok(())
    };
    match kind {
        AgentKind::Codex => rewrite("config.toml", &|t| sanitize_codex(t, home, person))?,
        AgentKind::Claude => rewrite("settings.json", &|t| sanitize_json(t, CLAUDE_KEEP, "settings.json"))?,
        AgentKind::Pi => rewrite("settings.json", &|t| sanitize_json(t, PI_KEEP, "settings.json"))?,
    }
    for global in ["AGENTS.md", "CLAUDE.md"] {
        let _ = std::fs::remove_file(home.join(global));
    }
    Ok(())
}

/// The folder to copy an agent's setup from: `source`, or the agent's own folder in the `person`'s home.
pub(crate) fn local_source(kind: AgentKind, source: &str, person: &Path) -> PathBuf {
    let source = source.trim();
    expand_home(if source.is_empty() { kind.driver().user_config_dir() } else { source }, person)
}

/// Claude Code keeps its login in the macOS keychain; Claude Code itself reads it through `security`.
pub(crate) fn claude_keychain_credentials() -> Option<String> {
    let user = std::env::var("USER").ok()?;
    let out = std::process::Command::new("security")
        .args(["find-generic-password", "-s", "Claude Code-credentials", "-a", &user, "-w"])
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && serde_json::from_str::<Value>(&text).is_ok()).then_some(text)
}

/// The user's login-shell environment. Janus may have been started from anywhere, so API keys
/// exported in ~/.zshrc and friends are read the way a new terminal would see them.
pub(crate) fn shell_env() -> HashMap<String, String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let out = std::process::Command::new(&shell)
        .args(["-ilc", "printf '\\0JANUS_ENV\\0'; env -0"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    let mut env: HashMap<String, String> = std::env::vars().collect();
    if let Ok(out) = out {
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some((_, tail)) = text.split_once("\0JANUS_ENV\0") {
            for entry in tail.split('\0') {
                if let Some((k, v)) = entry.split_once('=') {
                    env.insert(k.to_string(), v.to_string());
                }
            }
        }
    }
    env
}

/// Environment variables that carry an agent's credentials or endpoint when it is not logged in
/// through its own store: the standard ones, plus any a Codex config names as a provider's `env_key`.
pub(crate) fn credential_vars(kind: AgentKind, src: &Path) -> Vec<String> {
    let mut vars: Vec<String> = match kind {
        AgentKind::Codex => vec!["OPENAI_API_KEY", "OPENAI_BASE_URL", "OPENAI_ORG_ID", "OPENAI_PROJECT_ID"],
        AgentKind::Claude => vec![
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
        ],
        // The keys Pi reads for its built-in providers.
        AgentKind::Pi => vec![
            "AI_GATEWAY_API_KEY",
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_OAUTH_TOKEN",
            "CEREBRAS_API_KEY",
            "COPILOT_GITHUB_TOKEN",
            "DEEPSEEK_API_KEY",
            "FIREWORKS_API_KEY",
            "GEMINI_API_KEY",
            "GROQ_API_KEY",
            "HF_TOKEN",
            "KIMI_API_KEY",
            "MINIMAX_API_KEY",
            "MISTRAL_API_KEY",
            "MOONSHOT_API_KEY",
            "OPENAI_API_KEY",
            "OPENROUTER_API_KEY",
            "TOGETHER_API_KEY",
            "XAI_API_KEY",
            "ZAI_API_KEY",
        ],
    }
    .into_iter()
    .map(str::to_owned)
    .collect();
    // Codex also takes a key from each model provider its config names.
    match kind {
        AgentKind::Codex => {
            let t: Option<toml::Table> =
                std::fs::read_to_string(src.join("config.toml")).ok().and_then(|s| s.parse().ok());
            if let Some(providers) = t.as_ref().and_then(|t| t.get("model_providers")).and_then(|v| v.as_table()) {
                for p in providers.values() {
                    if let Some(k) = p.get("env_key").and_then(|v| v.as_str()) {
                        vars.push(k.to_string());
                    }
                }
            }
        }
        AgentKind::Claude | AgentKind::Pi => {}
    }
    vars.sort();
    vars.dedup();
    vars
}

/// What a migration would copy, described without secrets.
pub(crate) fn plan_import(kind: AgentKind, src: &Path, person: &Path) -> Vec<(String, String)> {
    let has = |f: &str| src.join(f).is_file();
    let mut out = vec![];
    let mut add = |name: &str, note: String| out.push((name.to_string(), note));
    match kind {
        AgentKind::Codex => {
            if has("config.toml") {
                let t: Option<toml::Table> =
                    std::fs::read_to_string(src.join("config.toml")).ok().and_then(|s| s.parse().ok());
                let get =
                    |k: &str| t.as_ref().and_then(|t| t.get(k)).and_then(|v| v.as_str()).unwrap_or("默认").to_string();
                add("config.toml", format!("{} · {}", get("model"), get("model_provider")));
            }
            if has("auth.json") {
                let mode = std::fs::read_to_string(src.join("auth.json"))
                    .ok()
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                    .and_then(|v| v["auth_mode"].as_str().map(str::to_owned))
                    .unwrap_or_default();
                add("auth.json", if mode == "chatgpt" { "ChatGPT 登录令牌".into() } else { "API Key".into() });
            }
        }
        AgentKind::Claude => {
            if has("settings.json") {
                add("settings.json", "模型与接入点变量".into());
            }
            let account = src
                .parent()
                .map(|p| p.join(".claude.json"))
                .filter(|p| p.is_file() && src.ends_with(".claude"))
                .or_else(|| Some(src.join(".claude.json")).filter(|p| p.is_file()));
            if account.is_some() {
                add(".claude.json", "账号信息".into());
            }
            if has(".credentials.json") {
                add(".credentials.json", "登录令牌".into());
            } else if cfg!(target_os = "macos")
                && src == local_source(kind, "", person)
                && claude_keychain_credentials().is_some()
            {
                add(".credentials.json", "登录令牌（来自钥匙串）".into());
            }
        }
        AgentKind::Pi => {
            if has("auth.json") {
                add("auth.json", "登录凭据和 API Key".into());
            }
            if has("models.json") {
                add("models.json", "自定义的模型和接入点".into());
            }
            if has("settings.json") {
                add("settings.json", "默认模型".into());
            }
        }
    }
    out
}

/// Preview for the Agent dialog: which files and shell variables would be copied, never their values.
pub fn local_preview(kind: &str, source: &str, person: &Path) -> Result<Value> {
    let kind = AgentKind::of(kind)?;
    let src = local_source(kind, source, person);
    let files: Vec<Value> =
        plan_import(kind, &src, person).into_iter().map(|(f, n)| json!({ "file": f, "note": n })).collect();
    let shell = shell_env();
    let env: Vec<Value> = credential_vars(kind, &src)
        .into_iter()
        .filter(|k| shell.get(k).is_some_and(|v| !v.is_empty()))
        .map(|k| json!({ "name": k }))
        .collect();
    Ok(json!({ "source": src, "exists": src.is_dir(), "files": files, "env": env }))
}

/// Copy the files into `home` and return the credential variables found in the user's shell.
pub(crate) fn import_local(
    kind: AgentKind,
    src: &Path,
    home: &Path,
    person: &Path,
) -> Result<(Vec<String>, serde_json::Map<String, Value>)> {
    let plan = plan_import(kind, src, person);
    let shell = shell_env();
    let env: serde_json::Map<String, Value> = credential_vars(kind, src)
        .into_iter()
        .filter_map(|k| shell.get(&k).filter(|v| !v.is_empty()).map(|v| (k, json!(v))))
        .collect();
    for (file, _) in &plan {
        let from = src.join(file);
        let body: Vec<u8> = match (kind, file.as_str()) {
            (AgentKind::Claude, ".claude.json") => {
                let path = src
                    .parent()
                    .map(|p| p.join(".claude.json"))
                    .filter(|p| p.is_file() && src.ends_with(".claude"))
                    .unwrap_or_else(|| src.join(".claude.json"));
                let v: Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
                let mut keep = serde_json::Map::new();
                for k in ["hasCompletedOnboarding", "lastOnboardingVersion", "oauthAccount", "userID", "firstStartTime"]
                {
                    if let Some(x) = v.get(k) {
                        keep.insert(k.into(), x.clone());
                    }
                }
                serde_json::to_vec_pretty(&keep)?
            }
            (AgentKind::Claude, ".credentials.json") if !from.is_file() => {
                claude_keychain_credentials().context("无法从钥匙串读取 Claude 登录令牌")?.into_bytes()
            }
            _ => std::fs::read(&from)?,
        };
        crate::base::util::write_whole(&home.join(file), &body)?;
    }
    sanitize_home(kind, home, person)?;
    Ok((plan.into_iter().map(|(f, _)| f).collect(), env))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Copying Pi's setup brings its sign-ins, custom models and default model, nothing that would
    /// run or instruct it: packages, extensions and skills stay behind.
    #[test]
    fn a_pi_import_takes_how_to_reach_a_model_only() {
        let dir = crate::base::scratch::dir("pi-import");
        let (src, home) = (dir.join("agent"), dir.join("home"));
        std::fs::create_dir_all(src.join("extensions")).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(src.join("auth.json"), r#"{ "anthropic": { "type": "api_key", "key": "k" } }"#).unwrap();
        std::fs::write(src.join("models.json"), r#"{ "providers": {} }"#).unwrap();
        let settings = r#"{ "defaultProvider": "anthropic", "defaultModel": "m", "packages": ["npm:x"], "extensions": ["./e.ts"], "defaultProjectTrust": "always" }"#;
        std::fs::write(src.join("settings.json"), settings).unwrap();
        std::fs::write(src.join("extensions/e.ts"), "export default () => {}").unwrap();
        let plan: Vec<String> = plan_import(AgentKind::Pi, &src, &src).into_iter().map(|(f, _)| f).collect();
        assert_eq!(plan, ["auth.json", "models.json", "settings.json"]);
        for f in &plan {
            std::fs::copy(src.join(f), home.join(f)).unwrap();
        }
        sanitize_home(AgentKind::Pi, &home, &src).unwrap();
        let kept: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap();
        assert_eq!(kept, json!({ "defaultProvider": "anthropic", "defaultModel": "m" }));
        assert!(credential_vars(AgentKind::Pi, &src).contains(&"ANTHROPIC_API_KEY".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A Codex import names its model and provider and how it signs in; a Claude import its
    /// settings, account and sign-in, the account file found beside `.claude` as Claude keeps it.
    /// Missing files are left out, and nothing says a secret.
    #[test]
    fn an_import_plan_says_what_each_file_holds() {
        let dir = crate::base::scratch::dir("import-plan");
        let person = dir.join("person");
        let (codex, claude) = (dir.join("codex"), dir.join(".claude"));
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::create_dir_all(&claude).unwrap();
        assert!(plan_import(AgentKind::Codex, &codex, &person).is_empty());
        assert!(plan_import(AgentKind::Claude, &claude, &person).is_empty());

        std::fs::write(codex.join("config.toml"), "model = \"gpt\"\n").unwrap();
        std::fs::write(codex.join("auth.json"), r#"{ "auth_mode": "chatgpt", "tokens": { "access_token": "t" } }"#)
            .unwrap();
        let plan = plan_import(AgentKind::Codex, &codex, &person);
        assert_eq!(
            plan,
            [("config.toml".into(), "gpt · 默认".into()), ("auth.json".into(), "ChatGPT 登录令牌".into())]
        );
        std::fs::write(codex.join("auth.json"), r#"{ "OPENAI_API_KEY": "sk-secret" }"#).unwrap();
        assert_eq!(plan_import(AgentKind::Codex, &codex, &person)[1].1, "API Key");

        std::fs::write(claude.join("settings.json"), "{}").unwrap();
        std::fs::write(dir.join(".claude.json"), "{}").unwrap();
        std::fs::write(claude.join(".credentials.json"), r#"{ "token": "secret" }"#).unwrap();
        let files: Vec<String> = plan_import(AgentKind::Claude, &claude, &person).into_iter().map(|(f, _)| f).collect();
        assert_eq!(files, ["settings.json", ".claude.json", ".credentials.json"]);
        std::fs::remove_file(dir.join(".claude.json")).unwrap();
        std::fs::write(claude.join(".claude.json"), "{}").unwrap();
        let plan = plan_import(AgentKind::Claude, &claude, &person);
        assert_eq!(plan[1], (".claude.json".into(), "账号信息".into()));
        assert!(plan.iter().all(|(_, note)| !note.contains("secret")), "{plan:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The Claude settings Janus copies are the ones that reach the model; the rest are the
    /// person's own.
    #[test]
    fn only_the_settings_that_reach_the_model_are_kept() {
        let kept = ["ANTHROPIC_BASE_URL", "CLAUDE_CODE_USE_BEDROCK", "AWS_REGION", "CLOUD_ML_REGION", "API_TIMEOUT_MS"];
        for k in kept.into_iter().chain(["CLAUDE_CODE_MAX_OUTPUT_TOKENS", "MAX_THINKING_TOKENS"]) {
            assert!(claude_env_kept(k), "{k}");
        }
        for k in ["EDITOR", "CLAUDE_CODE_DISABLE_TELEMETRY", "HTTP_PROXY", "API_KEY"] {
            assert!(!claude_env_kept(k), "{k}");
        }
    }
}
