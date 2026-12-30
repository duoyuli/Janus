//! A Loop as the person sends it (`POST /api/projects/{id}/loops`, `PUT /api/loops/{id}`), checked.

use crate::Solos;
use anyhow::{Result, bail};
use janus_base::text::clip;
use janus_model::schedule::Schedule;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LoopInput {
    /// Optional: the first line of its prompt stands in for it.
    #[serde(default)]
    pub name: String,
    pub prompt: String,
    /// `null`: it wakes only when it is called.
    #[serde(default)]
    pub schedule: Option<CronInput>,
    /// Wake it as soon as it is made; only for a new one.
    #[serde(default)]
    pub wake_now: bool,
}

/// A schedule as the form sends it, read in Janus's time zone.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CronInput {
    pub cron: String,
}

/// A `LoopInput` that can be kept.
pub(super) struct Checked {
    pub(super) name: String,
    pub(super) prompt: String,
    pub(super) schedule: Option<Schedule>,
}

impl Solos {
    /// `input` as it can be kept: it says what to look after, and its schedule comes round.
    pub(super) fn checked_loop(&self, input: LoopInput) -> Result<Checked> {
        let prompt = input.prompt.trim().to_string();
        if prompt.is_empty() {
            bail!("要它做什么不能为空");
        }
        let zone = self.k.time_zone();
        Ok(Checked {
            name: clip(input.name.lines().next().unwrap_or("").trim(), 40),
            prompt,
            schedule: input.schedule.map(|s| Schedule::new(&s.cron, &zone)).transpose()?,
        })
    }
}
