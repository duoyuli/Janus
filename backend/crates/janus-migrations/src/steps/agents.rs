//! Agents' data versions, called connections until data version 90: the presets over Claude Code
//! (7), agents started by a custom command (9), Claude's API key and private variables leaving the
//! database (13), Pi's API key becoming a custom API (51), `connection` becoming `agent`
//! everywhere (90), and its kind, command path and check, the runtimes' folders and the check's
//! log taking the screens' words (92). Then the permission modes Janus adds to those an agent lists: Grok's
//! (148) and Antigravity's (149). Then what sign-ins left before
//! they said why one failed (150). Then the credentials in the environment of Codex, Grok and
//! Antigravity leaving the database (152). Last, the versions of runtimes the person pinned coming
//! into it (154).

use anyhow::{Context, Result, bail};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::Path;

// What these versions knew of an agent's ids and credentials, kept here so they keep doing what
// they did whatever `agents` does later.

/// An agent's id names its folders and files: lowercase letters, digits and `-`, starting with a
/// letter or digit.
fn check_id(id: &str) -> Result<()> {
    let ok = !id.is_empty()
        && id.len() <= 40
        && id.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !ok {
        bail!("ID「{id}」不合法：只能用小写字母、数字和 -，并以字母或数字开头");
    }
    Ok(())
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().map(str::trim).unwrap_or("")
}

/// An agent's secrets file; none yet reads as empty.
pub fn read_secrets(file: &Path) -> Result<Value> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(Value::Object(serde_json::from_slice(&bytes).context("无法读取 Agent 凭据文件")?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.into()),
    }
}

/// Save a secrets file owner-only and whole, so a failed write never truncates the previous
/// credentials.
fn write_secrets(file: &Path, secrets: &Value) -> Result<()> {
    janus_base::util::write_private(file, &serde_json::to_vec_pretty(secrets)?)
}

/// A private variable in the secrets file: the API key in its own slot, the others under `env`.
pub fn private_env_value<'a>(secrets: &'a Value, name: &str) -> Option<&'a str> {
    if name == "ANTHROPIC_API_KEY" { &secrets["apiKey"] } else { &secrets["env"][name] }.as_str()
}

/// Whether a Claude variable may stay in the database: the ordinary settings, and an endpoint
/// without credentials in it. Anything else may hold a gateway credential.
fn is_public(name: &str, value: &str) -> bool {
    match name {
        "ANTHROPIC_BASE_URL" => plain_url(value),
        "ANTHROPIC_MODEL"
        | "ANTHROPIC_SMALL_FAST_MODEL"
        | "ANTHROPIC_DEFAULT_FABLE_MODEL"
        | "ANTHROPIC_DEFAULT_OPUS_MODEL"
        | "ANTHROPIC_DEFAULT_SONNET_MODEL"
        | "ANTHROPIC_DEFAULT_HAIKU_MODEL"
        | "CLAUDE_CODE_SUBAGENT_MODEL"
        | "CLAUDE_CODE_EFFORT_LEVEL"
        | "CLAUDE_CODE_AUTO_COMPACT_WINDOW"
        | "CLAUDE_CODE_MAX_OUTPUT_TOKENS"
        | "MAX_THINKING_TOKENS"
        | "API_TIMEOUT_MS"
        | "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"
        | "CLAUDE_CODE_DISABLE_NONSTREAMING_FALLBACK" => true,
        _ => false,
    }
}

/// An endpoint without credentials in it.
fn plain_url(value: &str) -> bool {
    url::Url::parse(value).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    })
}

/// Move a Claude agent's private variables out of its environment into its secrets: the API key
/// to its own slot, the others under `env`; the environment keeps their names, with no value.
pub fn protect_claude_env(env: &mut BTreeMap<String, Option<String>>, secrets: &mut Value) {
    let mut private = Map::new();
    for (name, value) in env {
        if let Some(s) = value.as_deref()
            && !s.is_empty()
            && !is_public(name, s)
        {
            let s = json!(value.take());
            if name == "ANTHROPIC_API_KEY" {
                secrets["apiKey"] = s;
            } else {
                private.insert(name.clone(), s);
            }
        }
    }
    if !private.is_empty() {
        secrets["env"] = Value::Object(private);
    }
}

/// Data version 7: the presets over Claude Code are gone. An agent made from one becomes a Claude
/// Code agent signed in with an API key, its preset's variables written into its own (where the
/// person had not set or unset them), its endpoint choice dropped, and left to be checked again.
/// Its key stays where the preset kept it, outside the database, so the person enters it once more
/// as the API key.
pub fn drop_preset_kinds(tx: &rusqlite::Transaction) -> Result<usize> {
    let rows: Vec<(String, String)> = {
        let mut stmt = tx.prepare("SELECT id, data FROM configs WHERE kind = ?1")?;
        stmt.query_map(["connection"], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
    };
    let mut changed = 0;
    for (id, data) in rows {
        let mut c: Value = serde_json::from_str(&data)?;
        let Some(vars) = preset_vars(str_of(&c, "kind"), str_of(&c, "endpoint")) else { continue };
        let mut env = serde_json::Map::new();
        for (k, v) in vars {
            env.insert(k.to_string(), json!(v));
        }
        for (k, v) in c["env"].as_object().cloned().unwrap_or_default() {
            match v.as_str() {
                Some("") => {
                    env.remove(&k);
                }
                _ => {
                    env.insert(k, v);
                }
            }
        }
        let o = c.as_object_mut().context("connection")?;
        o.remove("endpoint");
        o.insert("kind".into(), json!("claude"));
        o.insert("base".into(), json!("claude"));
        o.insert("auth".into(), json!("apikey"));
        o.insert("env".into(), Value::Object(env));
        o.insert("status".into(), json!("untested"));
        tx.execute(
            "UPDATE configs SET data = ?1 WHERE kind = ?2 AND id = ?3",
            rusqlite::params![c.to_string(), "connection", id],
        )?;
        changed += 1;
    }
    Ok(changed)
}

/// Data version 9: Janus runs only Codex and Claude Code. Agents started by a custom command are
/// deleted, and the roles bound to one come out unbound, as deleting an agent leaves them. Members
/// of past runs that ran on one are recorded as Claude Code: their agent is gone, so such a run can
/// be read but not continued.
pub fn drop_custom_agents(tx: &rusqlite::Transaction) -> Result<usize> {
    let custom: Vec<String> = {
        let mut stmt = tx.prepare("SELECT id, data FROM configs WHERE kind = ?1")?;
        let rows: Vec<(String, String)> =
            stmt.query_map(["connection"], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        rows.into_iter()
            .filter(|(_, data)| serde_json::from_str::<Value>(data).is_ok_and(|c| c["base"] == "custom"))
            .map(|(id, _)| id)
            .collect()
    };
    let mut changed = 0;
    for id in &custom {
        changed +=
            tx.execute("DELETE FROM configs WHERE kind = ?1 AND id = ?2", rusqlite::params!["connection", id])?;
    }
    changed += super::super::edit_configs(tx, "role", |_, role| {
        if !role.get("connection").and_then(Value::as_str).is_some_and(|c| custom.iter().any(|id| id == c)) {
            return false;
        }
        role.insert("connection".into(), json!(""));
        role.insert("model".into(), json!(""));
        role.insert("effort".into(), json!(""));
        role.insert("session".into(), json!({}));
        true
    })?;
    changed += super::super::edit(tx, super::super::Target::RunMember, |m| {
        if m.get("kind").and_then(Value::as_str) != Some("custom") {
            return false;
        }
        m.insert("kind".into(), json!("claude"));
        true
    })?;
    Ok(changed)
}

/// Version 13. The API key saved apart from the environment becomes its `ANTHROPIC_API_KEY`, and
/// private values typed into the environment move out of SQLite. The private file is written
/// first; if the transaction rolls back, running it again finds the values already there.
pub fn migrate_claude_env(tx: &rusqlite::Transaction, home: Option<&Path>) -> Result<usize> {
    super::super::try_edit_configs(tx, "connection", |id, c| {
        if c.get("kind").and_then(Value::as_str) != Some("claude") {
            return Ok(false);
        }
        check_id(id)?;
        // Where version 13 kept them; version 14 moves them (`layout::move_to_categories`).
        let file = home.map(|h| h.join("agents").join(id).join("secrets.json"));
        let mut secrets = match &file {
            Some(file) => read_secrets(file)?,
            None => json!({}), // The dry run projects the database shape without touching credential files.
        };
        let before = secrets.clone();
        let api_auth = c["auth"] == "apikey";
        let original: BTreeMap<String, Option<String>> =
            serde_json::from_value(c.get("env").cloned().unwrap_or_default())
                .context("Claude Agent 环境变量格式无效")?;
        let mut env = original.clone();
        if api_auth && let Some(key) = private_env_value(&secrets, "ANTHROPIC_API_KEY").filter(|s| !s.is_empty()) {
            env.insert("ANTHROPIC_API_KEY".into(), Some(key.to_string()));
        }
        protect_claude_env(&mut env, &mut secrets);
        let changed = env != original;
        c.insert("env".into(), json!(env));
        if secrets != before
            && let Some(file) = &file
        {
            write_secrets(file, &secrets)?;
        }
        Ok(changed)
    })
}

/// The variables the removed presets over Claude Code (DeepSeek, MiniMax, GLM) set, by kind, and
/// for GLM by the endpoint it was given.
fn preset_vars(kind: &str, endpoint: &str) -> Option<Vec<(&'static str, &'static str)>> {
    let quiet = ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1");
    Some(match kind {
        "deepseek-claude" => vec![
            ("ANTHROPIC_BASE_URL", "https://api.deepseek.com/anthropic"),
            ("ANTHROPIC_MODEL", "deepseek-v4-pro[1m]"),
            ("ANTHROPIC_DEFAULT_OPUS_MODEL", "deepseek-v4-pro"),
            ("ANTHROPIC_DEFAULT_SONNET_MODEL", "deepseek-v4-pro"),
            ("ANTHROPIC_DEFAULT_HAIKU_MODEL", "deepseek-v4-flash"),
            ("CLAUDE_CODE_SUBAGENT_MODEL", "deepseek-v4-pro"),
            quiet,
            ("CLAUDE_CODE_DISABLE_NONSTREAMING_FALLBACK", "1"),
        ],
        "minimax-claude" => vec![
            ("ANTHROPIC_BASE_URL", "https://api.minimaxi.com/anthropic"),
            ("API_TIMEOUT_MS", "3000000"),
            quiet,
            ("ANTHROPIC_MODEL", "MiniMax-M3"),
            ("ANTHROPIC_DEFAULT_OPUS_MODEL", "MiniMax-M3"),
            ("ANTHROPIC_DEFAULT_SONNET_MODEL", "MiniMax-M3"),
            ("ANTHROPIC_DEFAULT_HAIKU_MODEL", "MiniMax-M3"),
        ],
        "glm-claude" => vec![
            ("ANTHROPIC_DEFAULT_HAIKU_MODEL", "glm-4.7"),
            ("ANTHROPIC_DEFAULT_SONNET_MODEL", "glm-5.2[1m]"),
            ("ANTHROPIC_DEFAULT_OPUS_MODEL", "glm-5.2[1m]"),
            ("CLAUDE_CODE_AUTO_COMPACT_WINDOW", "1000000"),
            quiet,
            ("API_TIMEOUT_MS", "3000000"),
            (
                "ANTHROPIC_BASE_URL",
                if endpoint == "zai" {
                    "https://api.z.ai/api/anthropic"
                } else {
                    "https://open.bigmodel.cn/api/anthropic"
                },
            ),
        ],
        _ => return None,
    })
}

/// The endpoint and wire format of the providers whose key alone Pi's API Key sign-in used to take,
/// by the key's variable.
const PI_VENDORS: &[(&str, &str, &str)] = &[
    ("DEEPSEEK_API_KEY", "https://api.deepseek.com/v1", "openai-completions"),
    ("ANTHROPIC_API_KEY", "https://api.anthropic.com", "anthropic-messages"),
    ("OPENAI_API_KEY", "https://api.openai.com/v1", "openai-responses"),
];

/// Version 51. Pi's API Key sign-in was a provider's key as an environment line; it becomes a
/// custom API like Codex's. An agent whose environment holds one key, of DeepSeek, Anthropic or
/// OpenAI, gets that provider's endpoint and format, the key moved to the custom API's. Any other
/// agent gets the most common format and keeps its variables, which Pi still reads; its check asks
/// for the Base URL. Each is checked again.
pub fn pi_custom_api(tx: &rusqlite::Transaction, home: Option<&Path>) -> Result<usize> {
    super::super::try_edit_configs(tx, "connection", |id, c| {
        if c.get("kind").and_then(Value::as_str) != Some("pi")
            || c.get("auth").and_then(Value::as_str) != Some("apikey")
            || c.contains_key("api")
        {
            return Ok(false);
        }
        check_id(id)?;
        // Where version 14 put them (`layout::move_to_categories`).
        let file = home.map(|h| h.join("data/secrets/agents").join(format!("{id}.json")));
        let mut secrets = match &file {
            Some(file) => read_secrets(file)?,
            None => json!({}), // The dry run projects the database shape without touching credential files.
        };
        let mut env: BTreeMap<String, Option<String>> =
            serde_json::from_value(c.get("env").cloned().unwrap_or_default()).context("Pi Agent 环境变量格式无效")?;
        let keys: Vec<&String> = env.keys().filter(|k| k.ends_with("_API_KEY") || k.ends_with("_TOKEN")).collect();
        let vendor = match keys.as_slice() {
            [only] => PI_VENDORS.iter().find(|(var, ..)| var == only),
            _ => None,
        };
        c.insert("api".into(), json!(vendor.map_or("openai-completions", |v| v.2)));
        if let Some((var, url, _)) = vendor {
            let key =
                env[*var].clone().or_else(|| private_env_value(&secrets, var).map(str::to_string)).unwrap_or_default();
            env.remove(*var);
            if let Some(map) = secrets["env"].as_object_mut() {
                map.remove(*var);
            }
            secrets["apiKey"] = json!(key);
            c.insert("baseUrl".into(), json!(url));
            c.insert("env".into(), json!(env));
            if let Some(file) = &file {
                write_secrets(file, &secrets)?;
            }
        }
        c.insert("status".into(), json!("untested"));
        c.remove("error");
        c.remove("errorLog");
        Ok(true)
    })
}

/// Rename the key `from` of `o` to `to` unless `to` is there already; whether it changed.
fn renamed(o: &mut Map<String, Value>, from: &str, to: &str) -> bool {
    if o.contains_key(to) {
        return false;
    }
    let Some(v) = o.remove(from) else { return false };
    o.insert(to.into(), v);
    true
}

/// Data version 90: an Agent is an `agent`, as the screens call it (设置 › Agent); it was a
/// `connection`. Its records (`configs` kind `connection`), the Agent each digital employee is
/// bound to (`employee`'s `connection`) and the Agent and its name each member of a run's snapshot
/// ran on (`runs.config.members[]`'s `connection` and `connection_name`) take the new name. What
/// has the new name already is left alone, so it can run again.
pub fn connections_become_agents(tx: &rusqlite::Transaction) -> Result<usize> {
    let mut changed = tx.execute(
        "UPDATE configs SET kind = 'agent' WHERE kind = 'connection'
           AND NOT EXISTS (SELECT 1 FROM configs a WHERE a.kind = 'agent' AND a.id = configs.id)",
        [],
    )?;
    changed += super::super::edit_configs(tx, "employee", |_, e| renamed(e, "connection", "agent"))?;
    let rows: Vec<(String, String)> = tx
        .prepare("SELECT id, config FROM runs")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, config) in rows {
        let Ok(mut config) = serde_json::from_str::<Value>(&config) else { continue };
        let mut any = false;
        for m in config.get_mut("members").and_then(Value::as_array_mut).into_iter().flatten() {
            let Some(m) = m.as_object_mut() else { continue };
            any |= renamed(m, "connection", "agent");
            any |= renamed(m, "connection_name", "agent_name");
        }
        if any {
            changed +=
                tx.execute("UPDATE runs SET config = ?1 WHERE id = ?2", rusqlite::params![config.to_string(), id])?;
        }
    }
    Ok(changed)
}

/// Move the value of `o`'s key `from` to `to`, replacing what `to` held; whether it moved.
fn moved(o: &mut Map<String, Value>, from: &str, to: &str) -> bool {
    let Some(v) = o.remove(from) else { return false };
    o.insert(to.into(), v);
    true
}

/// Data version 92: an Agent's record uses the screens' words. Its kind (Agent 类型) is `kind`, it
/// was `base`; the path of its own command (命令路径) is `commandPath`, it was `bin`; its check
/// (检查) starts at `checkStartedAt` and stands `unchecked` or `checking`, it was `testStartedAt`,
/// `untested` and `testing`; the check's step that works out how the Agent starts is 「启动命令」,
/// it was 「运行时」. An Agent without the old names is left alone, so it can run again.
pub fn agents_use_the_screens_words(tx: &rusqlite::Transaction) -> Result<usize> {
    super::super::edit_configs(tx, "agent", |_, a| {
        let mut any = moved(a, "base", "kind");
        any |= moved(a, "bin", "commandPath");
        any |= moved(a, "testStartedAt", "checkStartedAt");
        let status = match a.get("status").and_then(Value::as_str) {
            Some("untested") => Some("unchecked"),
            Some("testing") => Some("checking"),
            _ => None,
        };
        if let Some(status) = status {
            a.insert("status".into(), json!(status));
            any = true;
        }
        for step in a.get_mut("check").and_then(Value::as_array_mut).into_iter().flatten() {
            if step["step"] == "运行时" {
                step["step"] = json!("启动命令");
                any = true;
            }
        }
        any
    })
}

/// Data version 92: the components Agents start through are runtimes (运行组件), as the screens
/// call them; Janus home kept them as adapters. `cache/adapters/` and `logs/adapters/` move to
/// `cache/runtimes/` and `logs/runtimes/`, each installed version's `.janus-adapter.json` is
/// `.janus-runtime.json`, and an Agent's check log `logs/agents/<id>/test.log` is `check.log`.
/// Nothing Janus records names these paths: a session finds its runtime when it starts. Without a
/// home (the dry run) nothing moves; what moved already is left alone, so it can run again.
pub fn runtimes_and_checks_take_their_names(_tx: &rusqlite::Transaction, home: Option<&Path>) -> Result<usize> {
    let Some(home) = home else { return Ok(0) };
    let mut changed = 0;
    for category in ["cache", "logs"] {
        changed +=
            super::runs::move_folder(&home.join(category).join("adapters"), &home.join(category).join("runtimes"))?;
    }
    let rename = |old: &Path, new: &Path| -> Result<usize> {
        if old.is_file() && !new.exists() {
            janus_base::sys::rename(old, new)
                .with_context(|| format!("没能把 {} 改名为 {}", old.display(), new.display()))?;
            return Ok(1);
        }
        Ok(0)
    };
    for runtime in dirs(&home.join("cache/runtimes")) {
        for version in dirs(&runtime) {
            changed += rename(&version.join(".janus-adapter.json"), &version.join(".janus-runtime.json"))?;
        }
    }
    for agent in dirs(&home.join("logs/agents")) {
        changed += rename(&agent.join("test.log"), &agent.join("check.log"))?;
    }
    Ok(changed)
}

/// The folders directly in `dir`, not following links; none when it is not there.
fn dirs(dir: &Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

/// Data version 109: an Agent's session options always hold `effortByModel`, the effort its check
/// read on each model. An Agent that passed a check before checks read it gets none (`{}`) and
/// stands `outdated`: it works as passed and is checked again in the background on start
/// (`check_outdated_agents`), so nothing tells old options apart by a missing key. An Agent that
/// has it, or has no options yet, is left alone, so it can run again.
pub fn agents_read_each_models_effort(tx: &rusqlite::Transaction) -> Result<usize> {
    super::super::edit_configs(tx, "agent", |_, a| {
        let Some(options) = a.get_mut("options").and_then(Value::as_object_mut) else { return false };
        if options.contains_key("effortByModel") {
            return false;
        }
        options.insert("effortByModel".into(), json!({}));
        if a.get("status").and_then(Value::as_str) == Some("ok") {
            a.insert("status".into(), json!("outdated"));
        }
        true
    })
}

/// Data version 148: a Grok Agent's session options hold the permission mode its employees may choose, which
/// Grok itself does not list, as a check records it from now on. One not checked yet gets it with its check.
pub fn grok_agents_offer_a_permission_mode(tx: &rusqlite::Transaction) -> Result<usize> {
    super::super::edit_configs(tx, "agent", |_, a| {
        if a.get("kind").and_then(Value::as_str) != Some("grok") {
            return false;
        }
        let Some(options) = a.get_mut("options").and_then(Value::as_object_mut) else { return false };
        let Some(controls) = options.get_mut("controls").and_then(Value::as_array_mut) else { return false };
        if controls.iter().any(|c| c["id"] == "mode") {
            return false;
        }
        let choices = json!([
            { "value": "ask", "name": "Ask", "desc": null },
            { "value": "auto-review", "name": "Auto-review", "desc": null },
            { "value": "always-approve", "name": "Always-approve", "desc": null },
        ]);
        controls.push(json!({
            "id": "mode", "name": "Mode", "desc": null, "category": "mode", "type": "select", "via": "opening",
            "current": "always-approve", "permission": true, "options": choices,
        }));
        options.insert("mode".into(), json!({ "id": "mode", "current": "always-approve", "options": choices }));
        true
    })
}

const SKIPS: &str = "skip-permissions";

/// Data version 149: Antigravity's default is not to ask. A checked Antigravity Agent's session options offer it
/// beside the modes agy lists, as a check records it from now on. A member of a run, a chat or a Loop kept the
/// default of before, Auto, as if it was chosen, or no mode on an account without Auto: it goes on in the new
/// default, unless a mode was ever chosen for it (`chose`), and has a mode in any case.
pub fn antigravity_skips_permissions_unless_chosen(tx: &rusqlite::Transaction) -> Result<usize> {
    let mut asks_in: BTreeMap<String, String> = BTreeMap::new();
    let mut changed = super::super::edit_configs(tx, "agent", |id, a| {
        if a.get("kind").and_then(Value::as_str) != Some("antigravity") {
            return false;
        }
        let Some(options) = a.get_mut("options").and_then(Value::as_object_mut) else { return false };
        if let Some(mode) = options.get("mode").and_then(|m| m["current"].as_str()).filter(|m| *m != "plan") {
            asks_in.insert(id.into(), mode.into());
        }
        let mut any = false;
        let mut offer = |modes: &mut Value| {
            if let Some(modes) = modes["options"].as_array_mut().filter(|o| o.iter().all(|x| x["value"] != SKIPS)) {
                modes.push(json!({ "value": SKIPS, "name": "Skip permissions", "desc": null }));
                any = true;
            }
        };
        options.get_mut("mode").filter(|m| m.is_object()).map(&mut offer);
        let controls = options.get_mut("controls").and_then(Value::as_array_mut).into_iter().flatten();
        controls.filter(|c| c["category"] == "mode").for_each(offer);
        any
    })?;
    let mut members: Vec<(&str, String, Value)> = vec![];
    for table in ["runs", "solos"] {
        let rows: Vec<(String, String)> = tx
            .prepare(&format!("SELECT id, snapshot FROM {table} WHERE snapshot LIKE '%\"antigravity\"%'"))?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        members.extend(rows.into_iter().filter_map(|(id, s)| Some((table, id, serde_json::from_str(&s).ok()?))));
    }
    for (table, id, mut snapshot) in members {
        let mut any = false;
        for m in snapshot["members"].as_array_mut().into_iter().flatten().filter(|m| m["kind"] == "antigravity") {
            let mode = m["session"]["mode"].as_str().map(str::to_owned);
            if !m.is_object() || mode.as_deref().is_some_and(|mode| mode != "auto") {
                continue;
            }
            let now = match (chose(tx, &id, m)?, mode) {
                (false, _) => {
                    m["permission"] = json!("Skip permissions");
                    SKIPS.to_string()
                }
                (true, Some(_)) => continue,
                (true, None) => {
                    let agent = m["agent"].as_str().unwrap_or_default();
                    asks_in.get(agent).cloned().unwrap_or_else(|| "default".into())
                }
            };
            if !m["session"].is_object() {
                m["session"] = json!({});
            }
            m["session"]["mode"] = json!(now);
            any = true;
        }
        if any {
            changed += tx.execute(
                &format!("UPDATE {table} SET snapshot = ?1 WHERE id = ?2"),
                rusqlite::params![snapshot.to_string(), id],
            )?;
        }
    }
    Ok(changed)
}

/// Data version 150: a sign-in that failed says why. One of before does not: its Agent is back to not signed in,
/// as if it had not been tried. What those programs printed is no longer kept, so their logs in Janus home,
/// `logs/agents/<id>/login.log`, go. Without a home (the dry run) no file is touched.
pub fn sign_ins_say_why_and_keep_no_log(tx: &rusqlite::Transaction, home: Option<&Path>) -> Result<usize> {
    let mut changed = super::super::edit_configs(tx, "agent", |_, a| {
        let unsaid = a.get("login").is_some_and(|l| l["state"] == "failed" && l["error"].is_null());
        unsaid && a.remove("login").is_some()
    })?;
    for agent in home.map(|h| dirs(&h.join("logs/agents"))).unwrap_or_default() {
        let log = agent.join("login.log");
        if log.is_file() {
            janus_base::sys::remove_file(&log).with_context(|| format!("没能删掉 {}", log.display()))?;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Version 152. What Codex, Grok and Antigravity agents have in their environment leaves the database
/// where it may be a credential: the value goes to the agent's secrets file, the name stays with a
/// null value. The file is on disk before the database changes, so a value is in one of the two
/// whenever this stops, and running it again writes the same. A value the database still has is the
/// one in use: it goes over one the file has, which a restored backup leaves there.
pub fn every_agents_env_keeps_its_keys_out(tx: &rusqlite::Transaction, home: Option<&Path>) -> Result<usize> {
    let stays = |name: &str, value: &str| match name {
        _ if matches!(value, "" | "0" | "1" | "true" | "false") => true,
        "OPENAI_BASE_URL" => plain_url(value),
        "RUST_LOG" => true,
        _ => is_public(name, value),
    };
    super::super::try_edit_configs(tx, "agent", |id, a| {
        if !matches!(a.get("kind").and_then(Value::as_str), Some("codex" | "grok" | "antigravity")) {
            return Ok(false);
        }
        let Some(env) = a.get_mut("env").and_then(Value::as_object_mut) else { return Ok(false) };
        let mut private = Map::new();
        for (name, value) in env.iter_mut() {
            if value.as_str().is_some_and(|v| !stays(name, v)) {
                private.insert(name.clone(), value.take());
            }
        }
        if private.is_empty() {
            return Ok(false);
        }
        // The dry run projects the database's shape without touching credential files.
        if let Some(home) = home {
            check_id(id)?;
            let file = home.join("data/secrets/agents").join(format!("{id}.json"));
            let mut secrets = read_secrets(&file)?;
            let mut kept = secrets["env"].as_object().cloned().unwrap_or_default();
            kept.extend(private);
            secrets["env"] = Value::Object(kept);
            write_secrets(&file, &secrets)?;
            janus_base::sys::on_disk(&file).with_context(|| format!("没能写好 {}", file.display()))?;
        }
        Ok(true)
    })
}

/// Data version 178: a checked Agent's session options say what its own plan mode is and where it stood among its
/// modes (`plan`), for a chat to offer, as a check records it from now on. Checks before took it out and left no
/// trace, so it is as each of these agents lists it; of another kind, or without the control it is in, none (`null`).
pub fn agents_say_what_their_plan_mode_is(tx: &rusqlite::Transaction) -> Result<usize> {
    super::super::edit_configs(tx, "agent", |_, a| {
        let plan = |control: &str, at: usize, desc: &str| json!({ "control": control, "at": at, "option": { "value": "plan", "name": "Plan", "desc": desc } });
        let plan = match a.get("kind").and_then(Value::as_str) {
            Some("claude") => plan("mode", 2, "Create a plan before making changes"),
            Some("codex") => plan("collaboration_mode", 1, "Plan before making changes"),
            Some("opencode") => {
                plan("mode", 1, "Read-only agent for exploring the codebase and planning work before implementation.")
            }
            Some("antigravity") => plan("mode", 3, "Plan carefully before executing a task."),
            _ => Value::Null,
        };
        let Some(options) = a.get_mut("options").and_then(Value::as_object_mut) else { return false };
        if options.contains_key("plan") {
            return false;
        }
        let listed = |c: &Value| c["id"] == plan["control"] && c["options"].is_array();
        let has = options.get("controls").and_then(Value::as_array).is_some_and(|c| c.iter().any(listed));
        options.insert("plan".into(), if has { plan } else { Value::Null });
        true
    })
}

/// Version 154: the version of a runtime the person switched to by hand is kept in the database, one
/// `pinned_runtime` a runtime; it was the file `pinned` in the runtime's folder in `cache/`, lost
/// with the cache. A file naming a version that is not the current one held no more, and is left out.
/// The files stay for the next version to remove: they are only gone once this one is committed.
pub fn pins_leave_the_cache(tx: &rusqlite::Transaction, home: Option<&Path>) -> Result<usize> {
    let Some(home) = home else { return Ok(0) };
    let mut changed = 0;
    for runtime in std::fs::read_dir(home.join("cache/runtimes")).into_iter().flatten().flatten() {
        let Ok(pin) = std::fs::read_to_string(runtime.path().join("pinned")) else { continue };
        let (pin, id) = (pin.trim(), runtime.file_name().to_string_lossy().into_owned());
        let current = std::fs::read_link(runtime.path().join("current")).unwrap_or_default();
        if pin.is_empty() || current.file_name() != Some(pin.as_ref()) {
            continue;
        }
        changed += tx.execute(
            "INSERT INTO configs (kind, id, data, updated_at) VALUES ('pinned_runtime', ?1, ?2, ?3)
             ON CONFLICT (kind, id) DO NOTHING",
            rusqlite::params![id, json!({ "id": id, "version": pin }).to_string(), janus_base::util::now_ms()],
        )?;
    }
    Ok(changed)
}

/// Whether the person ever chose a permission mode for member `m` of record `id`, which is in Antigravity's
/// default of before or in none: in its session; on its digital employee, now or as it was then, or one that is
/// not known any more; or for a chat with the Agent itself, where a new chat takes the mode of the one before, so
/// that another in any of them was chosen.
fn chose(tx: &rusqlite::Transaction, id: &str, m: &Value) -> Result<bool> {
    let any = |sql: &str, params: &[&dyn rusqlite::ToSql]| -> Result<bool> {
        Ok(tx.query_row(&format!("SELECT EXISTS ({sql})"), params, |r| r.get(0))?)
    };
    let switched =
        "SELECT 1 FROM events WHERE record_id = ?1 AND type = 'session.control' AND actor = ?2 AND json_valid(data)
        AND data ->> '$.by' = 'user' AND (data ->> '$.id' = 'mode' OR data ->> '$.via' = 'mode')";
    if any(switched, &[&id, &m["id"].as_str().unwrap_or_default()])? {
        return Ok(true);
    }
    let employee = m["employee"].as_str().unwrap_or_default();
    if employee.is_empty() {
        let chats = "SELECT 1 FROM solos s, json_each(s.snapshot, '$.members') m WHERE s.kind = 'chat' AND json_valid(s.snapshot)
            AND m.value ->> '$.employee' = '' AND m.value ->> '$.agent' = ?1 AND m.value ->> '$.kind' = 'antigravity'
            AND m.value ->> '$.session.mode' NOT IN ('auto', 'skip-permissions')";
        let chat = "SELECT 1 FROM solos WHERE id = ?1 AND kind = 'chat'";
        return Ok(any(chat, &[&id])? && any(chats, &[&m["agent"].as_str().unwrap_or_default()])?);
    }
    let modes: Vec<Option<String>> = tx
        .prepare(
            "SELECT data ->> '$.session.mode' FROM configs WHERE kind = 'employee' AND id = ?1 AND json_valid(data)
             UNION ALL SELECT data ->> '$.session.mode' FROM employee_revisions WHERE employee_id = ?1 AND version = ?2 AND json_valid(data)",
        )?
        .query_map(rusqlite::params![employee, m["employeeVersion"].as_i64()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(modes.is_empty() || modes.iter().any(Option::is_some))
}
