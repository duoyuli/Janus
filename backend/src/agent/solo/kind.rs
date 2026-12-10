//! What differs between the kinds of Solo, each a `match` over the three. What a kind tells its
//! session and does after a turn comes from its own module (`chat`, `team::loops`,
//! `team::memory::consolidation`); everything else about a Solo is the same for all three.
// @project-doc docs/domains/20261120-chats.md#chat_session

use super::Solo;
use crate::agent::record::RecordKind;
pub(crate) use crate::agent::record::SoloKind;
use crate::agent::run::model::status::RunStatus;
use crate::agent::run::orchestrator::board::{Tools, Toolset};
use crate::agent::session::Member;
use crate::agent::session::converse::Next;
use crate::agent::session::status::StatusNote;
use crate::app::App;
use crate::store::db::Event;
use crate::team::memory::MemoryAccess;
use anyhow::Result;

impl SoloKind {
    /// The log of its agent process.
    pub(crate) fn conversation_log(self) -> &'static str {
        match self {
            SoloKind::Chat => "chat.log",
            SoloKind::Loop => "loop.log",
            SoloKind::Consolidation => "consolidation.log",
        }
    }

    /// How the record names what Janus tells its session about working with it (`None`: a chat
    /// is told nothing of the kind).
    pub(crate) fn collaboration_label(self) -> Option<&'static str> {
        match self {
            SoloKind::Chat => None,
            SoloKind::Loop => Some("向值班注入值班的工作方式"),
            SoloKind::Consolidation => Some("向负责人注入整理团队记忆的做法"),
        }
    }

    /// Whether its session's agent closes after `idle_after` with nothing to do. A chat's stays
    /// open while the person may be looking at it: chats are limited by how many are open
    /// (`max_open_chats`) and by the seats instead.
    pub(crate) fn closes_when_idle(self) -> bool {
        match self {
            SoloKind::Chat => false,
            SoloKind::Loop | SoloKind::Consolidation => true,
        }
    }

    /// Whether one that is not live can be brought back after it ended `previous`, or why not
    /// (the rule its record's kind states, which the run-action rule reads too).
    pub(crate) fn resumable(self, previous: RunStatus) -> Result<bool, &'static str> {
        RecordKind::Solo(self).resumable(previous)
    }

    /// How its session's opening reads: the old session `loaded`, or a new one after `before`, an
    /// earlier session on record.
    pub(crate) fn opened_note(self, loaded: bool, before: bool) -> StatusNote {
        match (loaded, before) {
            (true, _) => StatusNote::ChatResumed,
            (false, true) => StatusNote::ChatReopened,
            (false, false) => StatusNote::ChatStarted,
        }
    }

    /// What its session is told when it opens anew: how it works with Janus (nothing for a chat,
    /// which works by its digital employee's instructions alone), and what was said so far.
    // @project-doc docs/domains/20261121-loops.md#loop_session
    pub(crate) fn system(self, app: &App, solo: &Solo, events: &[Event]) -> (String, String) {
        let lang = solo.hub.lang;
        match self {
            SoloKind::Chat => (String::new(), crate::chat::chat_history(events, lang)),
            SoloKind::Loop => (
                format!("{}{}", app.loop_collaboration(solo), app.memory_section(solo, MemoryAccess::Write)),
                crate::chat::chat_history(events, lang),
            ),
            SoloKind::Consolidation => (app.consolidation_collaboration(solo), crate::chat::chat_history(events, lang)),
        }
    }

    /// Its session's `janus` tools, given its `member`.
    pub(crate) fn tools(self, member: &Member) -> Tools {
        match self {
            // The artifacts, and proposing digital employees when its employee does. A chat
            // belongs to no team, so it has no team memory.
            SoloKind::Chat => {
                Tools { own: member.propose_employees.then_some(Toolset::Proposer), memory: None, artifacts: true }
            }
            SoloKind::Loop => Tools { own: Some(Toolset::Loop), memory: Some(MemoryAccess::Write), artifacts: true },
            // The memory tools alone.
            SoloKind::Consolidation => Tools { own: None, memory: Some(MemoryAccess::Consolidate), artifacts: false },
        }
    }

    /// A turn of its session ended with `text`: a Loop's wake settles, a consolidation is on
    /// record and its session closes.
    pub(crate) fn turn_ended(self, app: &App, solo: &Solo, text: &str) -> Result<Next> {
        match self {
            SoloKind::Chat => Ok(Next::GoOn),
            SoloKind::Loop => {
                app.loop_turn_ended(solo);
                Ok(Next::GoOn)
            }
            SoloKind::Consolidation => {
                app.consolidation_turn_ended(solo, text)?;
                Ok(Next::Stop)
            }
        }
    }

    /// Its session broke off on `error`: a Loop's wake in progress fails with it.
    pub(crate) fn broke_off(self, app: &App, solo: &Solo, error: &str) {
        match self {
            SoloKind::Loop => app.loop_session_ended(solo, error),
            SoloKind::Chat | SoloKind::Consolidation => {}
        }
    }

    /// Whether the first message the person sends names it in the lists.
    pub(crate) fn titled_by_first_message(self) -> bool {
        match self {
            SoloKind::Chat => true,
            SoloKind::Loop | SoloKind::Consolidation => false,
        }
    }
}
