//! What the other parts ask of the Solos (`janus_ports::SoloStarts`: chats and Loops, for the
//! steward and holding; `janus_ports::Holds`: the Solos as holding serves them to the person) and of the project memory (`janus_ports::ProjectMemory`: what a working session is told of
//! it, for goal runs; what a consolidation kept of the person's corrections, for the steward).

use crate::Solos;
use crate::chat::ChatStart;
use crate::loops::{LoopDef, LoopState};
use crate::memory::Memories;
use crate::solo::Solo;
use anyhow::{Context, Result, anyhow};
use janus_base::lang::Lang;
use janus_kernel::records::RecordRow;
use janus_model::chat::ChatOpening;
use janus_model::loops::LoopGlance;
use janus_model::memory::Corrections;
use janus_model::record::RecordKind;
use janus_model::record::facts::OpFacts;
use janus_model::record::status::RunOrigin;
use janus_model::session::SessionKey;
use janus_model::solo::ops::SoloFacts;
use janus_model::tools::Tools;
use janus_model::who::One;
use janus_ports::{Boxed, Holds, ProjectMemory, SoloStarts};
use janus_session::action::{RecordAction, Refused};
use janus_session::converse::Conversant;
use janus_session::serve::Caller;
use janus_session::{Deleted, Parked, SendTo, Steer};
use serde_json::Value;
use std::sync::Arc;

impl SoloStarts for Solos {
    fn start_chat(&self, c: ChatOpening, origin: RunOrigin) -> Result<String> {
        let solos = self.me.upgrade().context("Janus is stopping")?;
        let employee = match &c.who {
            One::Employee(id) => self.library.employee(id)?,
            One::Agent(id) => self.agent_as_last_chatted(id)?,
        };
        let project = self.chat_project(&c.project)?;
        let start = ChatStart { id: c.id, employee, project, text: c.text, images: c.images };
        solos.start_chat(start, origin)
    }

    fn loops(&self) -> Result<Vec<LoopGlance>> {
        Ok(self.k.db.list::<LoopDef>()?.into_iter().map(|d| self.glance(d)).collect())
    }

    fn wake_loop_now(&self, id: &str) -> Result<()> {
        Solos::wake_loop_now(self, id).map(drop)
    }

    fn loop_of(&self, solo: &str) -> Option<LoopGlance> {
        Solos::loop_of(self, solo).map(|d| self.glance(d))
    }
}

impl Solos {
    /// Loop `d` as another part sees it.
    fn glance(&self, d: LoopDef) -> LoopGlance {
        LoopGlance {
            awake: self.loop_awake(&d),
            paused: d.state == LoopState::Paused,
            title: d.title(),
            id: d.id,
            project: d.project,
            solo: d.solo,
        }
    }
}

/// The Solos as holding asks them: a Loop's session goes with its Loop.
impl Holds for Solos {
    fn live(&self, id: &str) -> bool {
        self.solo(id).is_some()
    }

    fn facts(&self, row: &RecordRow) -> OpFacts {
        let facts = match self.solo(&row.id) {
            Some(solo) => solo.facts(&solo.hub.st.lock().unwrap()),
            None => match row.kind {
                RecordKind::Solo(kind) => SoloFacts { kind, status: row.status, live: false },
                RecordKind::Goal => unreachable!("holding asks the Solos of their own records"),
            },
        };
        OpFacts::Solo(facts)
    }

    fn act<'a>(&'a self, row: &'a RecordRow, action: &'a RecordAction) -> Boxed<'a, Result<(), Refused>> {
        Box::pin(async move {
            let solos = self.me.upgrade().ok_or_else(|| anyhow!("Janus is stopping"))?;
            solos.act_on_solo(row, action).await
        })
    }

    fn delete<'a>(&'a self, id: &'a str) -> Boxed<'a, Result<Deleted, Refused>> {
        Box::pin(async move {
            let solos = self.me.upgrade().ok_or_else(|| anyhow!("Janus is stopping"))?;
            match self.loop_of(id) {
                Some(def) => solos.delete_loop(&def.id).await?,
                None => solos.delete_solo(id).await?,
            }
            Ok(Deleted::default())
        })
    }

    fn idlest(&self) -> Option<(i64, String)> {
        let idle_since = |s: &Arc<Solo>| s.hub.st.lock().unwrap().main.idle_since();
        let solos = self.all().into_iter().filter(|s| s.parkable());
        solos.filter_map(|s| Some((idle_since(&s)?, s.hub.id.clone()))).min_by_key(|(since, _)| *since)
    }

    fn park(&self, id: &str) {
        if let Some(solo) = self.solo(id) {
            let _ = self.sessions.send_steer(&*solo, SendTo::LEAD, Steer::Park(Parked::Full));
        }
    }

    fn at_work(&self) -> Vec<String> {
        self.all().iter().filter(|s| s.hub.st.lock().unwrap().main.in_turn()).map(|s| s.hub.id.clone()).collect()
    }

    fn holds_agent(&self, agent: &str) -> bool {
        self.all().iter().any(|s| s.hub.members.iter().any(|m| m.agent == agent) && s.holds_agents())
    }
}

impl ProjectMemory for Memories {
    fn note(&self, project: &str, l: Lang) -> String {
        self.project_memory_note(project, l)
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
