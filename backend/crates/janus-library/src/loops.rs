//! A project's Loops as they are stored: what to look after and when. The project's liaison does it, so a
//! Loop names nobody; what a Loop does is above (`janus_solos::loops`).

use crate::Library;
use anyhow::{Result, bail};
use janus_base::text::clip;
use janus_base::util::now_ms;
use janus_base::wire_enum;
use janus_kernel::Change;
use janus_model::schedule::Schedule;
use janus_store::{ConfigKind, Setting};
use serde::{Deserialize, Serialize};

wire_enum! {
    /// Whether a Loop's clock runs (`loop.state`).
    pub enum LoopState {
        Active = "active",
        Paused = "paused",
    }
}

/// A Loop as stored (`configs`, kind `loop`).
// @project-doc docs/domains/20261121-loops.md#loop_model
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoopDef {
    pub id: String,
    pub project: String,
    /// What the person called it; empty: the first line of its prompt (`title`).
    pub name: String,
    pub prompt: String,
    /// When it wakes by itself; `None`: only when the person wakes it, or answers it.
    pub schedule: Option<Schedule>,
    pub state: LoopState,
    /// The Solo of kind `loop` its session lives in.
    pub solo: String,
}

impl Setting for LoopDef {
    const KIND: ConfigKind = ConfigKind::Loop;
    fn id(&self) -> &str {
        &self.id
    }
}

impl LoopDef {
    /// What it is called: the name the person gave it, or the first line of its prompt.
    pub fn title(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        clip(self.prompt.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(""), 30)
    }
}

impl Library {
    /// Save Loop `def`, made from `was` (`None`: a new one). Refused when the Loop is not as `was` any more.
    pub fn save_loop(&self, was: Option<&LoopDef>, def: &LoopDef) -> Result<()> {
        let _one_at_a_time = self.placing();
        if self.k.db.get::<LoopDef>(&def.id)?.as_ref() != was {
            bail!("这个值班刚刚变了，重新打开再改");
        }
        self.k.db.put(def, now_ms())?;
        let _ = self.k.changes.send(Change::Loop(def.id.clone()));
        Ok(())
    }

    pub fn loop_defs(&self) -> Result<Vec<LoopDef>> {
        self.k.db.list::<LoopDef>()
    }
}
