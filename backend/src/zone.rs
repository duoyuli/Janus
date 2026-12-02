//! The time zone Janus keeps time in: the one the person chose in the general settings, or the
//! system's. Every clock time follows it: when a Loop wakes, when the assistant writes its brief,
//! and the times the service writes for the app.
// @project-doc docs/domains/20261202-time_zone.md#rules

use crate::db::{ConfigKind, Setting};
use crate::lang::{Lang, tr};
use crate::orchestrator::{App, Change};
use crate::text::Clock;
use anyhow::{Context, Result};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The person's choice: the one row of `ConfigKind::TimeZone`.
#[derive(Serialize, Deserialize)]
struct AppZone {
    /// An IANA name, e.g. `Asia/Shanghai`; empty follows the system.
    zone: String,
}

impl Setting for AppZone {
    const KIND: ConfigKind = ConfigKind::TimeZone;
    fn id(&self) -> &str {
        "app"
    }
}

impl App {
    /// The zone Janus keeps time in: the chosen one, or the system's when none is chosen (or the
    /// chosen one is no longer known).
    pub fn time_zone(&self) -> TimeZone {
        let chosen = self.db.get::<AppZone>("app").ok().flatten().map(|z| z.zone).unwrap_or_default();
        if chosen.is_empty() { None } else { TimeZone::get(&chosen).ok() }.unwrap_or_else(TimeZone::system)
    }

    /// Now, in Janus's time zone: for writing times as the person reads them.
    pub fn clock(&self) -> Clock {
        Clock { now: crate::util::now_ms(), zone: self.time_zone() }
    }

    /// The general settings' time zone: what was chosen (`""` for the system's), the zone in use,
    /// and every zone to choose from, labelled with its offset now.
    pub fn time_zone_view(&self, l: Lang) -> Result<Value> {
        let chosen = self.db.get::<AppZone>("app")?.map(|z| z.zone).unwrap_or_default();
        let now = Timestamp::now();
        let system = name(&TimeZone::system());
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
            "using": name(&self.time_zone()),
            "system": tr!(l, "跟随系统（{system}）", "Follow the system ({system})"),
            "zones": zones,
        }))
    }

    /// Choose the zone (`zone`, an IANA name; `""` follows the system). Every Loop's next wake
    /// is worked out again in it, and the app hears of the change.
    pub fn save_time_zone(&self, body: &Value) -> Result<Value> {
        let zone = body["zone"].as_str().context("要给出 zone")?.trim().to_string();
        if !zone.is_empty() {
            TimeZone::get(&zone).with_context(|| format!("没有这个时区：{zone}"))?;
        }
        self.db.put(&AppZone { zone }, crate::util::now_ms())?;
        self.reschedule_loops();
        let _ = self.changes.send(Change::TimeZone);
        Ok(json!({ "ok": true }))
    }
}

/// A zone's IANA name, `UTC` when it has none.
pub fn name(zone: &TimeZone) -> String {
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
