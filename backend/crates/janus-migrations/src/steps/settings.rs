//! Settings' data versions: a Loop's rhythm becoming a schedule (20), the per-path sharing of the
//! person's home that the mirrored HOME replaced (21), phone access named as the app names it
//! (96) and gone (131), the one-row settings under one id (111), the paths hidden from agents kept
//! as changes to the default list (139), which became eight paths (141), and the first steps closed
//! for whoever has started (161).

use super::super::edit_configs;
use anyhow::{Context, Result};
use rusqlite::Transaction;
use serde_json::Value;
use std::path::Path;

/// Data version 38.
pub const LOOPS_KEEP_NO_TIME_ZONE: &str = "UPDATE configs SET data = json_remove(data, '$.schedule.tz') WHERE kind = 'loop' AND json_type(data, '$.schedule') = 'object';";

/// Data version 161.
pub const WHO_HAS_STARTED_IS_SHOWN_NO_FIRST_STEPS: &str = "
INSERT OR IGNORE INTO configs (kind, id, data, updated_at)
  SELECT 'get_started', 'app', '{\"shown\":\"closed\"}', 0
  WHERE EXISTS (SELECT 1 FROM configs WHERE kind IN ('agent', 'project'))
     OR EXISTS (SELECT 1 FROM runs) OR EXISTS (SELECT 1 FROM solos);";

/// Data version 20: a Loop's `rhythm` becomes a `schedule` in the service's time zone. An interval
/// comes round on the clock now (every 30 minutes: on the hour and the half hour); a self-paced
/// Loop wakes every 30 minutes and can still ask for another time; a manual one has none.
pub fn rhythm_to_schedule(tx: &Transaction) -> Result<usize> {
    // The zone's IANA name, `UTC` when it has none.
    let tz = jiff::tz::TimeZone::system().iana_name().unwrap_or("UTC").to_string();
    edit_configs(tx, "loop", |_, o| {
        let Some(rhythm) = o.remove("rhythm") else { return false };
        let cron = match rhythm["kind"].as_str() {
            Some("interval") => match rhythm["minutes"].as_u64().unwrap_or(30).max(1) {
                m if m < 60 => Some(format!("*/{m} * * * *")),
                m if m < 24 * 60 => Some(format!("0 */{} * * *", m / 60)),
                _ => Some("0 0 * * *".to_string()),
            },
            Some("manual") => None,
            _ => Some("*/30 * * * *".to_string()),
        };
        o.insert("schedule".into(), cron.map_or(Value::Null, |c| serde_json::json!({ "cron": c, "tz": tz })));
        true
    })
}

/// Data version 21: agents' HOME mirrors the person's home folder but a hidden list (`host_env`),
/// which starts as the defaults; the paths shared one by one before (`host_link`) mean nothing now.
pub fn drop_host_links(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute("DELETE FROM configs WHERE kind = 'host_link'", [])?)
}

/// Data version 96: the switch of Settings › 手机访问 is stored under its name: the kind
/// `lan_access` becomes `phone_access`.
pub fn phone_access_is_named_so(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute(
        "UPDATE configs SET kind = 'phone_access' WHERE kind = 'lan_access'
           AND NOT EXISTS (SELECT 1 FROM configs p WHERE p.kind = 'phone_access' AND p.id = configs.id)",
        [],
    )?)
}

/// Data version 131: phone access is gone, and with it its switch and what Janus kept of the
/// browsers and phones paired with it.
pub fn phone_access_is_gone(tx: &Transaction, home: Option<&Path>) -> Result<usize> {
    let rows = tx.execute("DELETE FROM configs WHERE kind = 'phone_access'", [])?;
    let Some(devices) = home.map(|h| h.join("data/secrets/devices")).filter(|d| d.is_dir()) else { return Ok(rows) };
    janus_base::sys::remove_dir_all(&devices).with_context(|| format!("删不掉 {}", devices.display()))?;
    Ok(rows + 1)
}

/// Data version 111: every one-row setting is stored under the id `app` (`AppSetting`); code mode
/// and the library's settings said `settings`. One already moved is left alone, so it can run
/// again.
pub fn app_settings_share_one_id(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute(
        "UPDATE configs SET id = 'app' WHERE kind IN ('code_mode', 'library_settings') AND id = 'settings'",
        [],
    )?)
}

/// Data version 114: the steward's settings are an `AppSetting` too, under the id `app`; they said
/// `steward`. One already moved is left alone, so it can run again.
pub fn steward_settings_share_the_app_id(tx: &Transaction) -> Result<usize> {
    Ok(tx.execute("UPDATE configs SET id = 'app' WHERE kind = 'steward' AND id = 'steward'", [])?)
}

/// The default list at data version 139: what the agents Janus runs keep in the home folder.
const AGENT_PATHS: &[&str] = &[
    ".agents",
    ".cache/opencode",
    ".claude",
    ".claude.json",
    ".claude.json.backup",
    ".codex",
    ".config/claude",
    ".config/codex",
    ".config/grove",
    ".config/opencode",
    ".gemini",
    ".grok",
    ".local/share/grove",
    ".local/share/opencode",
    ".local/state/opencode",
    ".opencode",
    ".pi",
    "Library/Application Support/Claude",
    "Library/Caches/claude-cli-nodejs",
];

/// And the rest of it, which had not changed since the list came (data version 21).
const OTHER_PATHS: &[&str] = &[
    ".codeium",
    ".config/github-copilot",
    ".copilot",
    ".cursor",
    ".kiro",
    ".qwen",
    ".windsurf",
    "Library/Application Support/Cursor",
    ".aws",
    ".azure",
    ".config/gcloud",
    ".gnupg",
    ".kube",
    ".password-store",
    "Library/Application Support/1Password",
    "Library/Application Support/Google/Chrome",
    "Library/Application Support/Firefox",
    "Library/Cookies",
    "Library/Mail",
    "Library/Messages",
];

/// Data version 139: the paths hidden from agents are kept as what the person added to the default
/// list and took out of it, not as a whole list, which froze the defaults of the day it was
/// changed. Which defaults such a list had seen is not recorded: the agents' own paths, some of
/// them added since, are all hidden again; of the rest, one the list lacks was taken out, unless it
/// is inside a path that is on it. `~/.janus` is hidden always now, and leaves the list.
pub fn hidden_paths_are_changes(tx: &Transaction) -> Result<usize> {
    let within = |path: &str, folder: &str| path == folder || path.starts_with(&format!("{folder}/"));
    let changed = edit_configs(tx, "host_env", |_, o| {
        let Some(paths) = o.remove("paths") else { return false };
        let listed: Vec<&str> = paths.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let known = |p: &str| AGENT_PATHS.contains(&p) || OTHER_PATHS.contains(&p) || within(p, ".janus");
        let added: Vec<&str> = listed.iter().copied().filter(|p| !known(p)).collect();
        let hidden = |p: &str| listed.iter().any(|l| within(p, l));
        let removed: Vec<&str> = OTHER_PATHS.iter().copied().filter(|p| !hidden(p)).collect();
        o.insert("added".into(), serde_json::json!(added));
        o.insert("removed".into(), serde_json::json!(removed));
        true
    })?;
    drop_unchanged_hidden_paths(tx)?;
    Ok(changed)
}

/// The default list at data version 141.
const EIGHT_PATHS: &[&str] =
    &[".agents", ".claude", ".claude.json", ".codex", ".config/opencode", ".gemini", ".grok", ".pi"];

/// Data version 141: the default list is where the agents Janus runs keep their setup, and nothing
/// else. What the person took out of it that is no default any more is forgotten; what they added
/// stays, and so does a default of now they took out.
pub fn hidden_defaults_are_eight(tx: &Transaction) -> Result<usize> {
    let changed = edit_configs(tx, "host_env", |_, o| {
        let Some(removed) = o.get_mut("removed").and_then(Value::as_array_mut) else { return false };
        let before = removed.len();
        removed.retain(|p| p.as_str().is_some_and(|p| EIGHT_PATHS.contains(&p)));
        removed.len() != before
    })?;
    drop_unchanged_hidden_paths(tx)?;
    Ok(changed)
}

/// A person who changed nothing of the hidden paths has no row.
fn drop_unchanged_hidden_paths(tx: &Transaction) -> Result<()> {
    tx.execute(
        "DELETE FROM configs WHERE kind = 'host_env' AND data ->> '$.added' = '[]' AND data ->> '$.removed' = '[]'",
        [],
    )?;
    Ok(())
}
