//! How the "Add Agent" dialog shows a kind of agent and its ways to sign in: each kind's profile
//! gives its entry (`Profile::catalog`).

use crate::AuthMethod;
use crate::kinds::AgentKind;
use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use janus_base::lang::{Lang, says};
use janus_base::paths::Written;
use janus_base::problem::install::not_on_windows;
use janus_base::sys::Os;
use janus_base::sys::which;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;
use std::path::Path;

/// One kind of agent in the "Add Agent" dialog: its kind and its sign-in methods.
pub struct Kind {
    pub name: &'static str,
    pub desc: &'static str,
    pub color: &'static str,
    pub init: &'static str,
    /// What it cannot do in Janus, whole, as the app translates it (`L.catalogText`).
    pub note: Option<&'static str>,
    pub auths: &'static [Auth],
}

/// A way to sign in, by its method (`AuthMethod`).
#[derive(Serialize)]
pub struct Auth {
    pub id: AuthMethod,
    pub label: &'static str,
    pub desc: &'static str,
    /// Janus drives the login itself, in the browser, after the agent is created.
    #[serde(skip_serializing_if = "is_false")]
    pub login: bool,
    /// Filled in as environment lines (`env`): `template` is what the app's "Insert template"
    /// button brings in, `placeholder` what the empty box shows.
    #[serde(skip_serializing_if = "is_false")]
    pub env: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<&'static str>,
    pub fields: &'static [Field],
}

janus_base::wire_enum! {
    /// What a sign-in field holds, which is where it is kept: a plain field on the agent
    /// (`Agent::set_field`), or a secret in its secrets file.
    pub enum FieldKey {
        Source = "source",
        BaseUrl = "baseUrl",
        Api = "api",
        Model = "model",
        ApiKey = "apiKey",
        Token = "token",
    }
}

janus_base::wire_enum! {
    /// How the editor shows a field: a line of text, a secret, or a choice of `options`.
    pub enum FieldType {
        Text = "text",
        Secret = "secret",
        Select = "select",
    }
}

/// One field of a sign-in method.
#[derive(Serialize)]
pub struct Field {
    pub key: FieldKey,
    pub label: &'static str,
    #[serde(rename = "type")]
    pub ty: FieldType,
    #[serde(skip_serializing_if = "is_false")]
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<&'static str>,
    /// A choice's values and labels.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub options: &'static [(&'static str, &'static str)],
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Field {
    pub(crate) const fn new(key: FieldKey, label: &'static str, ty: FieldType) -> Field {
        Field { key, label, ty, required: false, placeholder: None, help: None, options: &[] }
    }

    pub(crate) const fn required(self) -> Field {
        Field { required: true, ..self }
    }

    pub(crate) const fn placeholder(self, placeholder: &'static str) -> Field {
        Field { placeholder: Some(placeholder), ..self }
    }
}

/// The API key of a custom API.
pub(crate) const API_KEY: Field =
    Field::new(FieldKey::ApiKey, "API Key", FieldType::Secret).required().placeholder("sk-...");

/// The folder 「复制本机配置」 copies from; its placeholder is the kind's `Profile::home` (`offered`).
const SOURCE: &[Field] = &[Field::new(FieldKey::Source, "来源目录", FieldType::Text)];

impl Auth {
    pub(crate) const fn new(id: AuthMethod, label: &'static str, desc: &'static str, fields: &'static [Field]) -> Auth {
        Auth { id, label, desc, login: false, env: false, template: None, placeholder: None, fields }
    }

    /// "复制本机配置" from the agent's own folder (`Profile::home`) unless another is chosen.
    pub(crate) const fn import(desc: &'static str) -> Auth {
        Auth::new(AuthMethod::Import, "复制本机配置", desc, SOURCE)
    }
}

impl Kind {
    /// The kind as the dialog reads it (`kinds`): `id` is its kind, and a command path to choose
    /// (`commandPath`) says whether the command is on the person's `PATH` (`detected`); none for a kind
    /// that only runs the version installed with its runtime (`Profile::command_var`).
    fn to_json(&self, kind: AgentKind, os: Os, l: Lang) -> Value {
        let profile = kind.profile();
        let mut out = json!({
            "id": kind, "name": self.name, "desc": self.desc, "color": self.color,
            "init": self.init, "isolation": match profile.config_dir {
                super::kinds::ConfigDir::Var(name) | super::kinds::ConfigDir::Flag(name) => name,
            }, "auths": self.auths,
        });
        if profile.command_var.is_some() {
            let cmd = profile.command;
            out["commandPath"] = json!({ "cmd": cmd, "placeholder": format!("/path/to/{cmd}"), "detected": which(cmd).map(|at| at.written()) });
        }
        if let Some(note) = self.note {
            out["note"] = json!(note);
        }
        for auth in out["auths"].as_array_mut().into_iter().flatten() {
            for text in ["label", "desc"] {
                auth[text] = json!(says(os, auth[text].as_str().unwrap_or_default()));
            }
        }
        // Null for one that can be installed here, as an employee's or an Agent's own.
        let here = profile.runtime.runs_on(os);
        out["unavailable"] = if here { Value::Null } else { json!(not_on_windows(self.name, l)) };
        out
    }

    /// The sign-in method `id`, else the kind's first.
    pub fn auth(&self, id: &str) -> &Auth {
        self.auths.iter().find(|a| a.id.as_str() == id).unwrap_or(&self.auths[0])
    }
}

/// Agent types for the "Add Agent" dialog: one per kind. The app translates their texts, but for
/// why one is `unavailable`, which is in `l`.
pub fn kinds(l: Lang) -> Value {
    kinds_on(Os::HERE, l)
}

/// `kinds`, with the folder 「复制本机配置」 copies from in its field, as people write it here.
pub fn offered(home: &Path, l: Lang) -> Value {
    offered_on(Os::HERE, home, l)
}

fn offered_on(os: Os, home: &Path, l: Lang) -> Value {
    let mut out = kinds_on(os, l);
    for (kind, shown) in AgentKind::ALL.iter().zip(out.as_array_mut().into_iter().flatten()) {
        let imports = |a: &&mut Value| a["id"] == AuthMethod::Import.as_str();
        for auth in shown["auths"].as_array_mut().into_iter().flatten().filter(imports) {
            let from = kind.profile().home.trim_start_matches("~/");
            auth["fields"][0]["placeholder"] = json!(janus_base::paths::said_on(os, home, from));
        }
    }
    out
}

fn kinds_on(os: Os, l: Lang) -> Value {
    Value::Array(AgentKind::ALL.iter().map(|kind| kind.profile().catalog.to_json(*kind, os, l)).collect())
}

/// A configured variable replaces any default of the same name; an empty value removes it.
pub fn override_env(env: &mut Vec<(String, String)>, k: &str, v: &str) {
    env.retain(|(name, _)| !janus_base::sys::same_var(name, k));
    if !v.is_empty() {
        env.push((k.to_string(), v.to_string()));
    }
}

/// A bare name keeps its previously saved private value. Assignment lines are parsed as data.
pub(crate) fn parse_env<'a>(
    text: &str,
    saved: impl Fn(&str) -> Option<&'a str>,
) -> Result<std::collections::BTreeMap<String, Option<String>>> {
    let mut out = std::collections::BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map(str::trim).unwrap_or(line);
        let Some((k, v)) = line.split_once('=') else {
            let stored = saved(line).with_context(|| format!("环境变量第 {} 行缺少 =", i + 1))?;
            out.insert(line.to_string(), Some(stored.to_string()));
            continue;
        };
        let k = k.trim();
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            bail!("环境变量第 {} 行的名字无效", i + 1);
        }
        let v = v.trim();
        let v = match (v.chars().next(), v.chars().last()) {
            (Some(q @ ('"' | '\'')), Some(e)) if q == e && v.len() >= 2 => &v[1..v.len() - 1],
            _ => v,
        };
        out.insert(k.to_string(), Some(v.to_string()));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn the_folder_copied_from_is_said_as_people_write_it_there() {
        let said = |os, home| {
            let kinds = offered_on(os, Path::new(home), Lang::Zh);
            let codex = kinds.as_array().unwrap().iter().find(|k| k["id"] == "codex").unwrap().clone();
            let auths = codex["auths"].as_array().unwrap().clone();
            let import = auths.into_iter().find(|a| a["id"] == AuthMethod::Import.as_str()).unwrap();
            import["fields"][0]["placeholder"].as_str().unwrap().to_owned()
        };
        assert_eq!(said(Os::Macos, "/Users/me"), "~/.codex");
        let there = said(Os::Windows, r"C:\Users\me");
        assert!(there.starts_with(r"C:\Users\me") && !there.contains('~'), "{there}");
    }

    /// Every string `v` holds, but its keys.
    fn texts(v: &Value, out: &mut BTreeSet<String>) {
        match v {
            Value::String(s) => _ = out.insert(s.clone()),
            Value::Array(items) => items.iter().for_each(|v| texts(v, out)),
            Value::Object(fields) => fields.values().for_each(|v| texts(v, out)),
            _ => {}
        }
    }

    /// Why a kind cannot be installed here is said before it is chosen, in the person's language.
    #[test]
    fn a_kind_that_cannot_be_installed_says_so() {
        let unavailable = |os, l| -> Vec<(String, String)> {
            let kinds = kinds_on(os, l);
            let of = |k: &Value| Some((k["id"].as_str()?.into(), k["unavailable"].as_str()?.into()));
            kinds.as_array().unwrap().iter().filter_map(of).collect()
        };
        assert!(unavailable(Os::Macos, Lang::Zh).is_empty());
        let zh = unavailable(Os::Windows, Lang::Zh);
        assert!(
            matches!(&zh[..], [(id, why)] if id == "grok" && why.starts_with("Grok 在 Windows 上装不了")),
            "{zh:?}"
        );
        let en = unavailable(Os::Windows, Lang::En);
        assert!(matches!(&en[..], [(_, why)] if why.starts_with("Grok can't be installed on Windows")), "{en:?}");
    }

    /// The app shows what the "Add Agent" dialog reads in Chinese unless its English table has it
    /// (`L.catalogText`): every text of the catalog is in there, and what a copied setup is said to hold.
    #[test]
    fn every_text_of_the_catalog_has_its_english() {
        let mut shown = BTreeSet::new();
        for os in [Os::Macos, Os::Windows] {
            let mut kinds = kinds_on(os, Lang::Zh);
            // In the person's language already.
            kinds.as_array_mut().unwrap().iter_mut().for_each(|k| k["unavailable"] = Value::Null);
            texts(&kinds, &mut shown);
        }
        let dir = janus_base::testkit::scratch::dir("catalog-english");
        for file in
            ["config.toml", "settings.json", ".claude.json", ".credentials.json", "models.json", "opencode.json"]
        {
            std::fs::write(dir.join(file), "").unwrap();
        }
        let auth = r#"{ "auth_mode": "chatgpt", "https://auth.x.ai": { "key": "k" } }"#;
        std::fs::write(dir.join("auth.json"), auth).unwrap();
        let cli = dir.join("antigravity-cli");
        std::fs::create_dir_all(&cli).unwrap();
        std::fs::write(cli.join("settings.json"), "{}").unwrap();
        for kind in AgentKind::ALL {
            let plan = kind.driver().import_plan(&dir, &dir);
            assert!(!plan.is_empty(), "{kind:?} finds its files");
            shown.extend(plan.into_iter().map(|(_, note)| note));
        }
        let _ = std::fs::remove_dir_all(&dir);

        let table = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../frontend/macos/Sources/JanusBase/en.lproj/Localizable.strings"
        );
        let table = std::fs::read_to_string(table).unwrap();
        let chinese = |s: &&String| s.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
        let quoted = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        let missing: Vec<_> =
            shown.iter().filter(chinese).filter(|s| !table.contains(&format!("\n\"{}\" = ", quoted(s)))).collect();
        assert!(missing.is_empty(), "add their English to Localizable.strings: {missing:#?}");
    }
}
