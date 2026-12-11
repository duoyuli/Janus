//! What differs between the kinds of Solo: the rules each kind follows, each a `match` over the
//! three, and what only a kind's own module knows (`KindHooks`): what its session is told of
//! working with Janus, and what follows a turn's end, a broken session or an answer. A Loop's
//! hooks are in `team::loops`, a consolidation's in `team::memory::consolidation`, and a chat is a
//! plain Solo with none; `App::solo_kinds` hands each kind its hooks, so a Solo names none of those
//! modules.
// @project-doc docs/domains/20261120-chats.md#chat_session

use super::Solo;
use crate::agent::record::RecordKind;
pub(crate) use crate::agent::record::SoloKind;
use crate::agent::record::status::RecordStatus;
use crate::agent::session::Member;
use crate::agent::session::converse::Next;
use crate::agent::session::status::StatusNote;
use crate::agent::tools::MemoryAccess;
use crate::agent::tools::{Tools, Toolset};
use crate::app::App;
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
    pub(crate) fn resumable(self, previous: RecordStatus) -> Result<bool, &'static str> {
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

    /// Whether the first message the person sends names it in the lists.
    pub(crate) fn titled_by_first_message(self) -> bool {
        match self {
            SoloKind::Chat => true,
            SoloKind::Loop | SoloKind::Consolidation => false,
        }
    }
}

/// What a kind of Solo does that only its own module knows. Each hook has the plain Solo's
/// behaviour, a chat's, by default.
pub(crate) trait KindHooks: Send + Sync {
    /// How its session works with Janus: the collaboration part of the system layer of a session
    /// that opens anew. A chat works by its digital employee's instructions alone.
    fn collaboration(&self, _app: &App, _solo: &Solo) -> String {
        String::new()
    }

    /// A turn of its session ended with `text`: whether the session goes on.
    fn turn_ended(&self, _app: &App, _solo: &Solo, _text: &str) -> Result<Next> {
        Ok(Next::GoOn)
    }

    /// Its session broke off on `error`.
    fn broke_off(&self, _app: &App, _solo: &Solo, _error: &str) {}

    /// The person answered a question its session asked.
    fn answered(&self, _app: &App, _solo: &Solo) {}
}

/// A Solo with nothing of its own beyond its session: a chat.
struct Plain;

impl KindHooks for Plain {}

/// Each kind's hooks, given once when the service starts (`App::new`), by the modules that know
/// them.
pub(crate) struct SoloKinds {
    pub(crate) loops: &'static dyn KindHooks,
    pub(crate) consolidation: &'static dyn KindHooks,
}

impl SoloKinds {
    pub(crate) fn of(&self, kind: SoloKind) -> &'static dyn KindHooks {
        match kind {
            SoloKind::Chat => &Plain,
            SoloKind::Loop => self.loops,
            SoloKind::Consolidation => self.consolidation,
        }
    }
}
