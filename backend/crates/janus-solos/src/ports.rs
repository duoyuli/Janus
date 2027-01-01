//! What the other parts ask of the Solos (`janus_ports::SoloStarts`: chats and Loops, for the
//! steward and holding; `janus_ports::Holds`: the Solos as holding serves them to the person) and of the project memory (`janus_ports::ProjectMemory`: what a working session is told of
//! it, for goal runs; what a consolidation kept of the person's corrections, for the steward).

use crate::Solos;
use crate::memory::Memories;
use crate::memory::store::MemoryDb;
use crate::solo::Solo;
use anyhow::{Context, Result, anyhow, bail};
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_kernel::records::{RecordOrigin, RecordRow};
use janus_library::loops::{LoopDef, LoopState};
use janus_model::chat::NewChat;
use janus_model::dispatch::{HandedBack, HandedTo};
use janus_model::loops::LoopGlance;
use janus_model::memory::Corrections;
use janus_model::record::SoloKind;
use janus_model::record::facts::OpFacts;
use janus_model::record::status::{CutOff, RunOrigin};
use janus_model::session::SessionKey;
use janus_model::session::now::Now;
use janus_model::session::status::Parked;
use janus_model::tools::Tools;
use janus_ports::{Boxed, FolderWork, Holds, KeptMemories, ProjectMemory, SoloStarts};
use janus_session::action::{RecordAction, Refused};
use janus_session::converse::Conversant;
use janus_session::serve::Caller;
use janus_session::{Deleted, SendTo, Steer};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

impl SoloStarts for Solos {
    fn start_chat(&self, c: NewChat, origin: RunOrigin) -> Result<String> {
        let solos = self.me.upgrade().context("Janus is stopping")?;
        let origin = match origin {
            RunOrigin::User => RecordOrigin::User,
            RunOrigin::Steward => RecordOrigin::Steward { dispatch_key: None },
            RunOrigin::Loop | RunOrigin::Chat => bail!("what dispatches opens its chats itself"),
        };
        solos.start_chat(c, origin)
    }

    fn loops(&self) -> Result<Vec<LoopGlance>> {
        let loops = self.k.db.list::<LoopDef>()?;
        let stopped = !loops.is_empty() && self.loops_stopped(Lang::Zh).is_some();
        Ok(loops.into_iter().map(|d| self.glance(d, stopped)).collect())
    }

    fn folder_taken(&self, project: &str, but: &str) -> Result<Option<String>> {
        self.folder_taken_by(project, but)
    }

    fn still_out(&self, place: &str) -> Result<Vec<String>> {
        self.still_out_of(place)
    }

    fn wake_loop_now(&self, id: &str) -> Result<()> {
        Solos::wake_loop_now(self, id).map(drop)
    }

    fn lists_read(&self) {
        self.branches_may_have_moved();
    }

    fn hand_back<'a>(
        &'a self,
        chat: &'a str,
        back: &'a HandedBack,
        words: &'a (dyn Fn(Lang) -> String + Sync),
    ) -> Boxed<'a, Result<HandedTo>> {
        Box::pin(async move { self.tell_dispatcher(chat, back, words).await })
    }

    fn loop_of(&self, solo: &str) -> Option<LoopGlance> {
        Solos::loop_of(self, solo).map(|d| self.glance(d, self.loops_stopped(Lang::Zh).is_some()))
    }

    fn loops_stopped(&self, l: Lang) -> Option<Problem> {
        Solos::loops_stopped(self, l)
    }
}

impl Solos {
    /// Loop `d` as another part sees it, with whether all are `stopped`.
    fn glance(&self, d: LoopDef, stopped: bool) -> LoopGlance {
        LoopGlance {
            stopped,
            awake: self.loop_awake(&d),
            paused: d.state == LoopState::Paused,
            next: self.next_wake_at(&d),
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

    fn now(&self, id: &str) -> Option<Vec<Now>> {
        self.solo(id).map(|solo| solo.hub.now())
    }

    fn facts(&self, row: &RecordRow) -> OpFacts {
        let facts = match self.solo(&row.id) {
            Some(solo) => solo.facts(&solo.hub.st.lock().unwrap()),
            None => self.stored_facts(row),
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
            Ok(match self.loop_of(id) {
                Some(def) => solos.delete_loop(&def.id).await.map(|()| Deleted::default())?,
                None => solos.delete_solo(id).await?,
            })
        })
    }

    /// A Solo goes while it talks: nothing has to be stopped first.
    fn discard<'a>(&'a self, id: &'a str) -> Boxed<'a, Result<Deleted, Refused>> {
        self.delete(id)
    }

    /// Only a chat in a copy of the person's repository has something to bring anywhere.
    fn unmerged(&self, row: &RecordRow) -> bool {
        self.unmerged_chat(row)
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

    /// A consolidation Janus started on its own is not asked about: the person does not know of it,
    /// what it changed stays, and what it did not get to is told to the next.
    fn quit_cuts_off(&self) -> Option<CutOff> {
        let cut_off = |s: &Arc<Solo>| match s.kind {
            SoloKind::Consolidation if self.own_try(&s.hub.id).is_some() => None,
            SoloKind::Consolidation => Some(CutOff::Consolidation),
            _ => Some(CutOff::Work),
        };
        let at_work = self.all().into_iter().filter(|s| s.hub.st.lock().unwrap().main.in_turn());
        at_work.filter_map(|s| cut_off(&s)).max()
    }

    fn holds_agent(&self, agent: &str) -> bool {
        self.all().iter().any(|s| s.hub.members().iter().any(|m| m.agent == agent) && s.holds_agents())
    }
}

impl FolderWork for Solos {
    fn chat_at_work(&self, top: &Path) -> Option<String> {
        self.chat_there(top, "")
    }
}

impl KeptMemories for Memories {
    fn count(&self, project: &str) -> Result<usize> {
        Ok(self.k.db.memories(project)?.len())
    }

    fn forget(&self, project: &str) -> Result<()> {
        self.k.db.delete_project_memories(project)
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
