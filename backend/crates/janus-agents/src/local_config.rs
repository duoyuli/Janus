//! "复制本机配置": copying an agent's own setup on this machine into an agent's isolated home,
//! without the user's history, sessions or other credentials. Which files and variables, each kind's
//! driver says (`Driver::import_plan`); which keys of its settings an import keeps, and an agent that
//! signs in another way later loses, its profile (`Profile::copied`).

use crate::kinds::AgentKind;
use anyhow::Context;
use anyhow::Result;
use janus_base::process::Start;
use janus_base::util::expand_home;
use janus_base::zh;
use serde_json::Value;
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;

/// Rewrite file `name` in an agent's `home` with `f`, if it is there.
pub(crate) fn rewrite(home: &Path, name: &str, f: &dyn Fn(&str) -> Result<String>) -> Result<()> {
    let p = home.join(name);
    if p.is_file() {
        let out = f(&std::fs::read_to_string(&p)?)?;
        janus_base::util::write_whole(&p, out.as_bytes())?;
    }
    Ok(())
}

/// What settings file `name` says (`text`), JSON (comments allowed) or TOML, with only the keys that
/// `keep`. Rewritten as plain JSON, which whoever takes comments reads too.
fn cut_down(name: &str, text: &str, keep: &dyn Fn(&str) -> bool) -> Result<String> {
    if name.ends_with(".toml") {
        let mut t: toml::Table = text.parse().with_context(|| zh!("{name} 不是有效的 TOML"))?;
        t.retain(|k, _| keep(k));
        Ok(toml::to_string(&t)?)
    } else {
        let mut v: Value = serde_json::from_str(&plain_json(text)).with_context(|| zh!("{name} 不是有效的 JSON"))?;
        if let Some(m) = v.as_object_mut() {
            m.retain(|k, _| keep(k));
        }
        Ok(serde_json::to_string_pretty(&v)?)
    }
}

/// JSON with comments (`//`, `/* */`) and trailing commas, as plain JSON. Strings are left as
/// they are.
pub(crate) fn plain_json(text: &str) -> String {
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

/// Files as they were, to put back when what changes them fails.
pub(crate) struct Before(Vec<(PathBuf, Option<Vec<u8>>)>);

impl Before {
    pub(crate) fn of(files: impl IntoIterator<Item = PathBuf>) -> Result<Before> {
        let read = |file: PathBuf| match std::fs::read(&file) {
            Ok(body) => Ok((file, Some(body))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((file, None)),
            Err(e) => Err(e).with_context(|| format!("读取 {} 失败", file.display())),
        };
        Ok(Before(files.into_iter().map(read).collect::<Result<_>>()?))
    }

    pub(crate) fn put_back(self) -> Result<()> {
        for (file, body) in self.0 {
            match body {
                Some(body) => janus_base::util::write_whole(&file, &body)?,
                None => janus_base::layout::remove(&file),
            }
        }
        Ok(())
    }
}

/// The files of a copied setup in an agent's `home`, beside its sign-in: those `forget_import` changes.
pub(crate) fn import_files(kind: AgentKind, home: &Path) -> Vec<PathBuf> {
    let copied = &kind.profile().copied;
    copied.settings.iter().map(|(f, _)| f).chain(copied.files).map(|f| home.join(f)).collect()
}

/// Take a copied setup (`Profile::copied`) out of an agent's `home`: it signs in another way now. The
/// sign-in the setup may have brought is not among it (`Agents::forget_login`). A settings file that
/// cannot be read is of no use to its program either, and goes whole: it must not keep the agent on the
/// setup it leaves.
pub(crate) fn forget_import(kind: AgentKind, home: &Path) -> Result<()> {
    let copied = &kind.profile().copied;
    let remove =
        |file: &Path| janus_base::sys::remove_file(file).with_context(|| format!("删除 {} 失败", file.display()));
    for (name, keys) in copied.settings {
        let file = home.join(name);
        if !file.is_file() {
            continue;
        }
        let body = std::fs::read(&file).with_context(|| format!("读取 {} 失败", file.display()))?;
        let text = std::str::from_utf8(&body).map_err(anyhow::Error::from);
        match text.and_then(|text| cut_down(name, text, &|k| !keys.contains(&k))) {
            Ok(rest) => janus_base::util::write_whole(&file, rest.as_bytes())?,
            Err(_) => {
                remove(&file)?;
                janus_base::config::log(format!("a copied {name} that cannot be read was removed"));
            }
        }
    }
    for file in copied.files.iter().map(|f| home.join(f)).filter(|f| f.exists()) {
        remove(&file)?;
    }
    Ok(())
}

/// Bring an agent home in line with the rules above, on import: files that are not
/// configuration-for-a-model are removed.
fn sanitize_home(kind: AgentKind, home: &Path, person: &Path) -> Result<()> {
    for (file, keys) in kind.profile().copied.settings {
        rewrite(home, file, &|text| cut_down(file, text, &|k| keys.contains(&k)))?;
    }
    kind.driver().tidy_import(home, person)?;
    for global in ["AGENTS.md", "CLAUDE.md"] {
        let _ = janus_base::sys::remove_file(home.join(global));
    }
    Ok(())
}

/// The folder to copy an agent's setup from: `source`, or the agent's own folder in the `person`'s home.
pub(crate) fn local_source(kind: AgentKind, source: &str, person: &Path) -> PathBuf {
    let source = source.trim();
    expand_home(if source.is_empty() { kind.profile().home } else { source }, person)
}

/// The user's login-shell environment. Janus may have been started from anywhere, so API keys
/// exported in ~/.zshrc and friends are read the way a new terminal would see them.
pub(crate) fn shell_env() -> HashMap<String, String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let out = std::process::Command::new(&shell)
        .args(["-ilc", "printf '\\0JANUS_ENV\\0'; env -0"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .start()
        .and_then(|shell| shell.wait_with_output());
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
/// through its own store, each once.
fn credential_vars(kind: AgentKind, src: &Path) -> Vec<String> {
    let mut vars = kind.driver().credential_vars(src);
    vars.sort();
    vars.dedup();
    vars
}

/// Preview for the Agent dialog: which files and shell variables would be copied, never their values.
pub fn local_preview(kind: &str, source: &str, person: &Path) -> Result<Value> {
    let kind = AgentKind::of(kind)?;
    let src = local_source(kind, source, person);
    let files: Vec<Value> =
        kind.driver().import_plan(&src, person).into_iter().map(|(f, n)| json!({ "file": f, "note": n })).collect();
    let shell = shell_env();
    let env: Vec<Value> = credential_vars(kind, &src)
        .into_iter()
        .filter(|k| shell.get(k).is_some_and(|v| !v.is_empty()))
        .map(|k| json!({ "name": k }))
        .collect();
    Ok(json!({ "source": src, "exists": src.is_dir(), "files": files, "env": env }))
}

/// What an import copied: the files, by their names in the agent's home, and the credential variables
/// found in the user's shell.
pub(crate) type Imported = (Vec<String>, serde_json::Map<String, Value>);

/// Copy the files into `home` and return the credential variables found in the user's shell. Whoever
/// saves the agent keeps the files it replaces, and puts them back when this or what follows fails
/// (`Agents::save_agent`).
pub(crate) fn import_local(kind: AgentKind, src: &Path, home: &Path, person: &Path) -> Result<Imported> {
    let plan = kind.driver().import_plan(src, person);
    let shell = shell_env();
    let env: serde_json::Map<String, Value> = credential_vars(kind, src)
        .into_iter()
        .filter_map(|k| shell.get(&k).filter(|v| !v.is_empty()).map(|v| (k, json!(v))))
        .collect();
    let files: Vec<String> = plan.into_iter().map(|(f, _)| f).collect();
    for file in &files {
        let body = match kind.driver().import_file(src, file)? {
            Some(body) => body,
            None => std::fs::read(src.join(file))?,
        };
        janus_base::util::write_whole(&home.join(file), &body)?;
    }
    sanitize_home(kind, home, person)?;
    Ok((files, env))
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

    /// Copying Pi's setup brings its sign-ins, custom models and default model, nothing that would
    /// run or instruct it: packages, extensions and skills stay behind.
    #[test]
    fn a_pi_import_takes_how_to_reach_a_model_only() {
        let dir = janus_base::testkit::scratch::dir("pi-import");
        let (src, home) = (dir.join("agent"), dir.join("home"));
        std::fs::create_dir_all(src.join("extensions")).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(src.join("auth.json"), r#"{ "anthropic": { "type": "api_key", "key": "k" } }"#).unwrap();
        std::fs::write(src.join("models.json"), r#"{ "providers": {} }"#).unwrap();
        let settings = r#"{ "defaultProvider": "anthropic", "defaultModel": "m", "packages": ["npm:x"], "extensions": ["./e.ts"], "defaultProjectTrust": "always" }"#;
        std::fs::write(src.join("settings.json"), settings).unwrap();
        std::fs::write(src.join("extensions/e.ts"), "export default () => {}").unwrap();
        let plan: Vec<String> = AgentKind::Pi.driver().import_plan(&src, &src).into_iter().map(|(f, _)| f).collect();
        assert_eq!(plan, ["auth.json", "models.json", "settings.json"]);
        for f in &plan {
            std::fs::copy(src.join(f), home.join(f)).unwrap();
        }
        sanitize_home(AgentKind::Pi, &home, &src).unwrap();
        let kept: Value = serde_json::from_str(&std::fs::read_to_string(home.join("settings.json")).unwrap()).unwrap();
        assert_eq!(kept, json!({ "defaultProvider": "anthropic", "defaultModel": "m" }));
        assert!(AgentKind::Pi.driver().credential_vars(&src).contains(&"ANTHROPIC_API_KEY".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A Codex import names its model and provider and how it signs in; a Claude import its
    /// settings, account and sign-in, the account file found beside `.claude` as Claude keeps it.
    /// Missing files are left out, and nothing says a secret.
    #[test]
    fn an_import_plan_says_what_each_file_holds() {
        let dir = janus_base::testkit::scratch::dir("import-plan");
        let person = dir.join("person");
        let (codex, claude) = (dir.join("codex"), dir.join(".claude"));
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::create_dir_all(&claude).unwrap();
        assert!(AgentKind::Codex.driver().import_plan(&codex, &person).is_empty());
        assert!(AgentKind::Claude.driver().import_plan(&claude, &person).is_empty());

        std::fs::write(codex.join("config.toml"), "model = \"gpt\"\n").unwrap();
        std::fs::write(codex.join("auth.json"), r#"{ "auth_mode": "chatgpt", "tokens": { "access_token": "t" } }"#)
            .unwrap();
        let plan = AgentKind::Codex.driver().import_plan(&codex, &person);
        assert_eq!(plan, [("config.toml".into(), "gpt".into()), ("auth.json".into(), "ChatGPT 登录令牌".into())]);
        std::fs::write(codex.join("auth.json"), r#"{ "OPENAI_API_KEY": "sk-secret" }"#).unwrap();
        assert_eq!(AgentKind::Codex.driver().import_plan(&codex, &person)[1].1, "API Key");

        std::fs::write(claude.join("settings.json"), "{}").unwrap();
        std::fs::write(dir.join(".claude.json"), "{}").unwrap();
        std::fs::write(claude.join(".credentials.json"), r#"{ "token": "secret" }"#).unwrap();
        let files: Vec<String> =
            AgentKind::Claude.driver().import_plan(&claude, &person).into_iter().map(|(f, _)| f).collect();
        assert_eq!(files, ["settings.json", ".claude.json", ".credentials.json"]);
        std::fs::remove_file(dir.join(".claude.json")).unwrap();
        std::fs::write(claude.join(".claude.json"), "{}").unwrap();
        let plan = AgentKind::Claude.driver().import_plan(&claude, &person);
        assert_eq!(plan[1], (".claude.json".into(), "账号信息".into()));
        assert!(plan.iter().all(|(_, note)| !note.contains("secret")), "{plan:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
