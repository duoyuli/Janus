//! The Solo kinds as the steward asks them (`janus_ports::SoloStarts`), and the team memory as goal
//! runs and the steward ask it (`janus_ports::TeamMemory`): chats and Loops, the team memory and
//! its consolidation are parts side by side here, so what answers for them is put together where
//! the app is.

use crate::app::App;
use crate::team::loops::{LoopDef, LoopState};
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_model::chat::{ChatOpening, ChatWho, ChatWith};
use janus_model::loops::LoopGlance;
use janus_model::memory::Corrections;
use janus_model::record::status::RunOrigin;
use janus_ports::{SoloStarts, TeamMemory};
use std::sync::{Arc, Weak};

/// The chats and Loops of the app it is wired into.
pub(crate) struct SoloStartsOf(pub(crate) Weak<App>);

impl SoloStartsOf {
    fn app(&self) -> Result<Arc<App>> {
        self.0.upgrade().context("Janus is stopping")
    }
}

impl SoloStarts for SoloStartsOf {
    fn start_chat(&self, c: ChatOpening, origin: RunOrigin) -> Result<String> {
        let app = self.app()?;
        let (with, employee) = match &c.with {
            ChatWho::Employee(id) => (ChatWith::Employee, app.library.employee(id)?),
            ChatWho::Agent(id) => (ChatWith::Agent, app.agent_as_last_chatted(id)?),
        };
        let start =
            crate::chat::ChatStart { id: c.id, with, employee, project: c.project, text: c.text, images: c.images };
        app.start_chat(start, origin)
    }

    fn loops(&self) -> Result<Vec<LoopGlance>> {
        let app = self.app()?;
        let defs = app.k.db.list::<LoopDef>()?;
        Ok(defs
            .into_iter()
            .map(|d| LoopGlance {
                awake: app.loop_awake(&d),
                paused: d.state == LoopState::Paused,
                title: d.title(),
                id: d.id,
                team: d.team,
            })
            .collect())
    }

    fn wake_loop_now(&self, id: &str) -> Result<()> {
        self.app()?.wake_loop_now(id).map(drop)
    }
}

/// The team memory and its consolidation of the app it is wired into.
pub(crate) struct TeamMemoryOf(pub(crate) Weak<App>);

impl TeamMemory for TeamMemoryOf {
    fn note(&self, team: &str, l: Lang) -> String {
        self.0.upgrade().map(|app| app.team_memory_note(team, l)).unwrap_or_default()
    }

    fn corrections(&self, id: &str) -> Result<Option<Corrections>> {
        self.0.upgrade().map_or(Ok(None), |app| app.consolidation_corrections(id))
    }
}
