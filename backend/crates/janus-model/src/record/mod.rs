//! What a stored record is: a goal run (`runs`) or a Solo of one kind (`solos`). Both keep their
//! events in the one `events` table, whose `owner` says which (`LogOwner`); the ids are unique
//! across both. What a Solo's kind does lives with the Solo (`janus_solos::solo::kind`); here is only
//! what storage, the layout and the views read about a record: its kind, where it stands
//! (`status`) and what the person may do to it now (`ops`), how a list names it (`glance`), the
//! title the person gives one (`title`), and what an event says when the log keeps no words for it
//! (`said`). What a chat's record keeps is the chat's (`crate::chat`).

pub mod actor;
pub mod crew;
pub mod events;
pub mod facts;
pub mod glance;
pub mod log;
pub mod ops;
pub mod quota;
pub mod said;
pub mod status;
pub mod title;

use crate::session::status::StatusNote;
use crate::tools::{Dispatches, MemoryAccess, Tools, Toolset};
pub use actor::Actor;
use janus_base::layout::{Layout, RecordDirs};
use janus_base::wire_enum;
use std::path::{Path, PathBuf};

wire_enum! {
    /// Whose log an event is in (`events.owner`): a goal run's or a Solo's.
    pub enum LogOwner {
        Run = "run",
        Solo = "solo",
    }
}

wire_enum! {
    /// What a Solo is: a conversation with one digital employee (or an Agent itself), a project
    /// Loop's session, or a consolidation of a project's memory.
    pub enum SoloKind {
        /// One member, no goal: titled by the first message, in a directory of its own or the
        /// person's project.
        Chat = "chat",
        /// Someone on watch in the project's directory, waking on a rhythm.
        Loop = "loop",
        /// The project's keeper consolidating its memory, in a directory of its own, with the memory
        /// tools only: one turn.
        Consolidation = "consolidation",
    }
}

/// What a record is: a goal run, or a Solo of one kind. It travels as one string (`goal`, or the
/// Solo's kind), as `run.created` records it and the lists filter by it.
// @project-doc docs/architecture/20261031-data_model.md#locations
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum RecordKind {
    #[default]
    Goal,
    Solo(SoloKind),
}

impl RecordKind {
    pub const ALL: [RecordKind; 4] = [
        RecordKind::Goal,
        RecordKind::Solo(SoloKind::Chat),
        RecordKind::Solo(SoloKind::Loop),
        RecordKind::Solo(SoloKind::Consolidation),
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            RecordKind::Goal => "goal",
            RecordKind::Solo(kind) => kind.as_str(),
        }
    }

    pub fn parse(s: &str) -> Option<RecordKind> {
        RecordKind::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// Whose table it is in, and whose log its events are.
    pub fn owner(self) -> LogOwner {
        match self {
            RecordKind::Goal => LogOwner::Run,
            RecordKind::Solo(_) => LogOwner::Solo,
        }
    }

    /// The Solo's kind; `None` for a goal run.
    pub fn solo(self) -> Option<SoloKind> {
        match self {
            RecordKind::Goal => None,
            RecordKind::Solo(kind) => Some(kind),
        }
    }

    /// Whether the first message the person sends names it in the lists: a chat.
    pub fn titled_by_first_message(self) -> bool {
        self == RecordKind::Solo(SoloKind::Chat)
    }

    /// The folder its files sit in, in every category of Janus home (`data/<dir>/<id>`, ...).
    pub fn dir(self) -> &'static str {
        match self {
            RecordKind::Goal => "goals",
            RecordKind::Solo(SoloKind::Chat) => "chats",
            RecordKind::Solo(SoloKind::Loop) => "loops",
            RecordKind::Solo(SoloKind::Consolidation) => "memory-consolidations",
        }
    }

    /// Whether images can be pasted into it (a consolidation takes no messages).
    pub fn takes_images(self) -> bool {
        self != RecordKind::Solo(SoloKind::Consolidation)
    }
}

impl std::fmt::Display for RecordKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl serde::Serialize for RecordKind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl RecordKind {
    /// Where Janus keeps record `id` of this kind: its data, its work and its logs.
    pub fn dirs(self, layout: &Layout, id: &str) -> RecordDirs {
        layout.record_dirs(self.dir(), id)
    }

    /// Where the copy of the person's repository goes that record `id` of this kind works in, when it has
    /// one. A chat may have had a directory of its own before it was put in a project.
    pub fn copy_dir(self, layout: &Layout, id: &str) -> PathBuf {
        match self {
            RecordKind::Solo(SoloKind::Chat) => layout.chat_copy(id),
            _ => self.dirs(layout, id).work,
        }
    }
}

/// Whether `path` is an output of a goal run, `data/goals/<run>/outputs/<subtask>/<file>`, or what
/// the whole run or a chat in a copy changed, `data/<goals|chats>/<id>/changes/<file>`: the only Janus
/// files a client reads as a record's, since the rest of the home holds the database and secrets.
pub fn is_output(layout: &Layout, path: &Path) -> bool {
    let (goals, chats) = (RecordKind::Goal.dir(), RecordKind::Solo(SoloKind::Chat).dir());
    layout.stored(path, &[goals], "outputs", 3) || layout.stored(path, &[goals, chats], "changes", 2)
}

/// Whether `path` is an image pasted into a run, a chat or a Loop, `data/<goals|chats|loops>/<id>/attachments/<file>`.
pub fn is_attachment(layout: &Layout, path: &Path) -> bool {
    let groups: Vec<&str> = RecordKind::ALL.iter().filter(|k| k.takes_images()).map(|k| k.dir()).collect();
    layout.stored(path, &groups, "attachments", 2)
}

/// What differs between the kinds of Solo that needs nothing above the record: each a `match`
/// over the three. What only a kind's own module knows is its `KindHooks` (`janus_solos::solo::kind`).
impl SoloKind {
    /// The log of its agent process.
    pub fn conversation_log(self) -> &'static str {
        match self {
            SoloKind::Chat => "chat.log",
            SoloKind::Loop => "loop.log",
            SoloKind::Consolidation => "consolidation.log",
        }
    }

    /// How the record names what Janus tells its session about working with it (a chat
    /// only what its project gives everyone in it).
    pub fn collaboration_label(self) -> &'static str {
        match self {
            SoloKind::Chat => "注入项目的共享资料和记忆",
            SoloKind::Loop => "向值班注入值班的工作方式",
            SoloKind::Consolidation => "向负责人注入整理项目记忆的做法",
        }
    }

    /// Whether its session's agent closes after `idle_after` with nothing to do. A chat's stays
    /// open while the person may be looking at it: chats are limited by how many are open
    /// (`max_open_chats`) and by the seats instead.
    pub fn closes_when_idle(self) -> bool {
        match self {
            SoloKind::Chat => false,
            SoloKind::Loop | SoloKind::Consolidation => true,
        }
    }

    /// How its session's opening reads: the old session `loaded`, or a new one after `before`, an
    /// earlier session on record.
    pub fn opened_note(self, loaded: bool, before: bool) -> StatusNote {
        match (loaded, before) {
            (true, _) => StatusNote::ChatResumed,
            (false, true) => StatusNote::ChatReopened,
            (false, false) => StatusNote::ChatStarted,
        }
    }

    /// Its session's `janus` tools, given whether its member's digital employee proposes
    /// digital employees (`Member::propose_employees`) and, for a Loop, what it dispatches.
    pub fn tools(self, propose_employees: bool, dispatches: Dispatches) -> Tools {
        match self {
            // The artifacts, and proposing digital employees when its employee does. A chat
            // in a project also has its memory (`janus_solos::tools`).
            SoloKind::Chat => {
                Tools { own: propose_employees.then_some(Toolset::Proposer), memory: None, artifacts: true }
            }
            SoloKind::Loop => {
                Tools { own: Some(Toolset::Loop(dispatches)), memory: Some(MemoryAccess::Write), artifacts: true }
            }
            // The memory tools alone.
            SoloKind::Consolidation => Tools { own: None, memory: Some(MemoryAccess::Consolidate), artifacts: false },
        }
    }

    /// Whether the first message the person sends names it in the lists.
    pub fn titled_by_first_message(self) -> bool {
        match self {
            SoloKind::Chat => true,
            SoloKind::Loop | SoloKind::Consolidation => false,
        }
    }
}

/// A goal as lists and headers show it: its first line with any text, without Markdown marks (a
/// goal can be a long pasted brief).
pub fn goal_title(g: &str) -> String {
    let first = g.split('\n').map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    janus_base::text::plain(first).trim().to_string()
}

#[cfg(test)]
mod tests;
