//! A Loop as the person sends it (`POST /api/projects/{id}/loops`, `PUT /api/loops/{id}`), checked
//! against who and what there is.

use crate::Solos;
use anyhow::{Result, bail};
use janus_base::text::clip;
use janus_library::loops::LoopDef;
use janus_model::schedule::Schedule;
use janus_model::who::{One, Who};
use serde::{Deserialize, Deserializer};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct LoopInput {
    /// Optional: the first line of its prompt stands in for it.
    #[serde(default)]
    pub name: String,
    /// Who watches: a digital employee or an Agent itself.
    pub by: One,
    pub prompt: String,
    /// `null`: it wakes only when it is called.
    #[serde(default)]
    pub schedule: Option<CronInput>,
    /// Who gets what it finds; `null` for nobody. Always sent: left out, it would quietly make a
    /// Loop that hands nothing out.
    #[serde(deserialize_with = "sent")]
    pub to: Option<Who>,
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

/// An optional value whose field must be there.
fn sent<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(d)
}

/// A `LoopInput` that can be kept.
pub(super) struct Checked {
    pub(super) name: String,
    pub(super) by: One,
    pub(super) prompt: String,
    pub(super) schedule: Option<Schedule>,
    pub(super) to: Option<Who>,
}

impl Solos {
    /// `input` as it can be kept: it says what to watch, its schedule comes round, and the one who
    /// watches (who need not be able to lead) and whoever gets its finds are there. Those of a Loop
    /// changed (`was`) are looked up only when they are others: one whose Agent went missing can
    /// still be edited.
    pub(super) fn checked_loop(&self, input: LoopInput, was: Option<&LoopDef>) -> Result<Checked> {
        let prompt = input.prompt.trim().to_string();
        if prompt.is_empty() {
            bail!("要它做什么不能为空");
        }
        if input.by.id().is_empty() {
            bail!("选一名数字员工或一个 Agent 来值班");
        }
        if was.is_none_or(|was| was.by != input.by) {
            self.library.person(&input.by)?;
        }
        let to = match input.to {
            Some(to) if was.is_none_or(|was| was.to.as_ref() != Some(&to)) => Some(self.library.checked_who(&to)?),
            to => to,
        };
        let zone = self.k.time_zone();
        Ok(Checked {
            name: clip(input.name.lines().next().unwrap_or("").trim(), 40),
            prompt,
            schedule: input.schedule.map(|s| Schedule::new(&s.cron, &zone)).transpose()?,
            to,
            by: input.by,
        })
    }
}
