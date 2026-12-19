//! The person's app-wide choices the service keeps, each one row of its own `ConfigKind`:
//!
//! - The language the app is used in (`PUT /api/language`): what Janus writes to agents in.
//! - The time zone Janus keeps time in: the one the person chose in the general settings, or the
//!   system's. Every clock time follows it: when a Loop wakes, when the steward writes its brief,
//!   and the times the service writes for the app.

use crate::app::told::Happened;
use crate::app::{App, Change};
use crate::store::db::RecordsDb;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::tr;
use janus_store::AppSetting;
use janus_store::ConfigKind;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The language the app is used in: the one row of `ConfigKind::Language`; Chinese until the
/// app says.
#[derive(Serialize, Deserialize, Default)]
struct AppLanguage {
    language: Lang,
}

impl AppSetting for AppLanguage {
    const KIND: ConfigKind = ConfigKind::Language;
}

impl App {
    /// The language the person last used the app in; Chinese until the app says.
    // @project-doc docs/domains/20261031-goal_mode.md#prompt_language
    pub fn language(&self) -> Lang {
        self.db.app_setting_or_default::<AppLanguage>().language
    }

    /// The language run `run_id` was created in, from its record.
    pub fn run_lang(&self, run_id: &str) -> Lang {
        self.db.record(run_id).ok().flatten().map(|r| Lang::of_snapshot(&r.snapshot)).unwrap_or_default()
    }

    /// Keep the app's language for the runs created from now on.
    pub fn save_language(&self, body: &Value) -> Result<Value> {
        let lang = body["language"]
            .as_str()
            .and_then(Lang::parse)
            .ok_or_else(|| anyhow::anyhow!("language 只能是 zh 或 en"))?;
        self.db.put_app_setting(&AppLanguage { language: lang }, janus_base::util::now_ms())?;
        Ok(json!({ "language": lang }))
    }
}

/// The person's choice: the one row of `ConfigKind::TimeZone`.
#[derive(Serialize, Deserialize, Default)]
struct AppZone {
    /// An IANA name, e.g. `Asia/Shanghai`; empty follows the system.
    zone: String,
}

impl AppSetting for AppZone {
    const KIND: ConfigKind = ConfigKind::TimeZone;
}

impl App {
    /// The zone Janus keeps time in: the chosen one, or the system's when none is chosen (or the
    /// chosen one is no longer known).
    // @project-doc docs/domains/20261202-time_zone.md#rules
    pub fn time_zone(&self) -> TimeZone {
        let chosen = self.db.app_setting_or_default::<AppZone>().zone;
        if chosen.is_empty() { None } else { TimeZone::get(&chosen).ok() }.unwrap_or_else(TimeZone::system)
    }

    /// Now, in Janus's time zone: for writing times as the person reads them.
    pub fn clock(&self) -> Clock {
        Clock { now: janus_base::util::now_ms(), zone: self.time_zone() }
    }

    /// The general settings' time zone: what was chosen (`""` for the system's), the zone in use,
    /// and every zone to choose from, labelled with its offset now.
    pub fn time_zone_view(&self, l: Lang) -> Result<Value> {
        let chosen = self.db.app_setting::<AppZone>()?.zone;
        let now = Timestamp::now();
        let system = zone_name(&TimeZone::system());
        let mut zones: Vec<(i32, String)> = jiff::tz::db()
            .available()
            .filter_map(|n| {
                let z = TimeZone::get(n.as_str()).ok()?;
                // The Area/Place names and UTC: not the other aliases (`PRC`, `Etc/GMT+8`, …).
                (n.as_str() == "UTC" || n.as_str().contains('/') && !n.as_str().starts_with("Etc/"))
                    .then(|| (z.to_offset(now).seconds(), n.to_string()))
            })
            .collect();
        zones.sort();
        let zones: Vec<Value> =
            zones.into_iter().map(|(secs, id)| json!({ "id": id, "label": format!("{} {id}", gmt(secs)) })).collect();
        Ok(json!({
            "zone": chosen,
            "using": zone_name(&self.time_zone()),
            "system": tr!(l, "跟随系统（{system}）", "Follow the system ({system})"),
            "zones": zones,
        }))
    }

    /// Choose the zone (`zone`, an IANA name; `""` follows the system). Whatever keeps clock
    /// times hears of it (`Happened::TimeZoneChanged`: every Loop's next wake is worked out
    /// again), and so does the app.
    pub fn save_time_zone(&self, body: &Value) -> Result<Value> {
        let zone = body["zone"].as_str().context("要给出 zone")?.trim().to_string();
        if !zone.is_empty() {
            TimeZone::get(&zone).with_context(|| format!("没有这个时区：{zone}"))?;
        }
        self.db.put_app_setting(&AppZone { zone }, janus_base::util::now_ms())?;
        self.tell(Happened::TimeZoneChanged);
        let _ = self.changes.send(Change::TimeZone);
        Ok(json!({ "ok": true }))
    }
}

/// A zone's IANA name, `UTC` when it has none.
pub fn zone_name(zone: &TimeZone) -> String {
    zone.iana_name().unwrap_or("UTC").to_string()
}

/// An offset as a zone list writes it: `GMT+08:00`, `GMT-03:30`.
fn gmt(secs: i32) -> String {
    let sign = if secs < 0 { '-' } else { '+' };
    let m = secs.abs() / 60;
    format!("GMT{sign}{:02}:{:02}", m / 60, m % 60)
}

#[cfg(test)]
mod tests {
    use super::gmt;

    #[test]
    fn offsets_are_written_as_gmt() {
        assert_eq!(gmt(8 * 3600), "GMT+08:00");
        assert_eq!(gmt(-(3 * 3600 + 1800)), "GMT-03:30");
        assert_eq!(gmt(0), "GMT+00:00");
    }
}
