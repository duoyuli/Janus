//! What the other parts ask of the Solos (`janus_ports::SoloStarts`: chats and Loops, for the
//! steward) and of the team memory (`janus_ports::TeamMemory`: what a working session is told of
//! it, for goal runs; what a consolidation kept of the person's corrections, for the steward).

use crate::Solos;
use crate::chat::ChatStart;
use crate::loops::{LoopDef, LoopState};
use crate::memory::Memories;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_model::chat::{ChatOpening, ChatWho, ChatWith};
use janus_model::loops::LoopGlance;
use janus_model::memory::Corrections;
use janus_model::record::status::RunOrigin;
use janus_model::session::SessionKey;
use janus_model::tools::Tools;
use janus_ports::{SoloStarts, TeamMemory};
use janus_session::serve::Caller;
use serde_json::Value;

impl SoloStarts for Solos {
    fn start_chat(&self, c: ChatOpening, origin: RunOrigin) -> Result<String> {
        let solos = self.me.upgrade().context("Janus is stopping")?;
        let (with, employee) = match &c.with {
            ChatWho::Employee(id) => (ChatWith::Employee, self.library.employee(id)?),
            ChatWho::Agent(id) => (ChatWith::Agent, self.agent_as_last_chatted(id)?),
        };
        let start = ChatStart { id: c.id, with, employee, project: c.project, text: c.text, images: c.images };
        solos.start_chat(start, origin)
    }

    fn loops(&self) -> Result<Vec<LoopGlance>> {
        let defs = self.k.db.list::<LoopDef>()?;
        Ok(defs
            .into_iter()
            .map(|d| LoopGlance {
                awake: self.loop_awake(&d),
                paused: d.state == LoopState::Paused,
                title: d.title(),
                id: d.id,
                team: d.team,
            })
            .collect())
    }

    fn wake_loop_now(&self, id: &str) -> Result<()> {
        Solos::wake_loop_now(self, id).map(drop)
    }
}

impl TeamMemory for Memories {
    fn note(&self, team: &str, l: Lang) -> String {
        self.team_memory_note(team, l)
    }

    fn tool_definitions(&self, tools: Tools, l: Lang) -> Vec<Value> {
        crate::memory::tools::definitions(tools, l)
    }

    fn tool(
        &self,
        c: &dyn Caller,
        seat: &SessionKey,
        tools: Tools,
        name: &str,
        args: &Value,
    ) -> Option<std::result::Result<String, String>> {
        self.janus_tool(c, seat, tools, name, args)
    }

    fn corrections(&self, id: &str) -> Result<Option<Corrections>> {
        self.consolidation_corrections(id)
    }
}
