//! Settings' data versions: a Loop's rhythm becoming a schedule (20), the per-path sharing of the
//! person's home that the mirrored HOME replaced (21), phone access named as the app names it
//! (96) and gone (131), and the one-row settings under one id (111).

use super::super::edit_configs;
use anyhow::{Context, Result};
use rusqlite::Transaction;
use serde_json::Value;
use std::path::Path;

/// Data version 38.
pub const LOOPS_KEEP_NO_TIME_ZONE: &str = "UPDATE configs SET data = json_remove(data, '$.schedule.tz') WHERE kind = 'loop' AND json_type(data, '$.schedule') = 'object';";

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
    std::fs::remove_dir_all(&devices).with_context(|| format!("删不掉 {}", devices.display()))?;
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
