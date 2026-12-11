//! What a stored record is: a goal run (`runs`) or a Solo of one kind (`solos`). Both keep their
//! events in the one `events` table, whose `owner` says which (`LogOwner`); the ids are unique
//! across both. What a Solo's kind does lives with the Solo (`agent::solo::kind`); here is only
//! what storage, the layout and the views read about a record: its kind, where it stands
//! (`status`) and what the person may do to it now (`ops`). What a chat's record keeps is the
//! chat's (`chat::model`).
// @project-doc docs/architecture/20261031-data_model.md#sqlite_tables

pub(crate) mod events;
pub(crate) mod log;
pub(crate) mod ops;
pub(crate) mod status;

use crate::base::wire::wire_enum;
use status::RecordStatus;

wire_enum! {
    /// Whose log an event is in (`events.owner`): a goal run's or a Solo's.
    pub enum LogOwner {
        Run = "run",
        Solo = "solo",
    }
}

wire_enum! {
    /// What a Solo is: a conversation with one digital employee (or an Agent itself), a team
    /// Loop's session, or a consolidation of a team's memory.
    // @project-doc docs/domains/20261120-chats.md#chat_model
    // @project-doc docs/domains/20261121-loops.md#loop_model
    pub enum SoloKind {
        /// One member, no goal: titled by the first message, in a directory of its own or the
        /// person's project.
        Chat = "chat",
        /// The team's lead, in the team's directory, waking on a rhythm.
        Loop = "loop",
        /// The team's lead consolidating its memory, in a directory of its own, with the memory
        /// tools only: one turn.
        Consolidation = "consolidation",
    }
}

/// What a record is: a goal run, or a Solo of one kind. It travels as one string (`goal`, or the
/// Solo's kind), as `run.created` records it and the lists filter by it.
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
            RecordKind::Solo(SoloKind::Consolidation) => "consolidations",
        }
    }

    /// Whether the person stops and pauses it on its page. A Loop's session is paused on its
    /// Loop and goes when the Loop is deleted.
    pub fn stopped_on_its_page(self) -> bool {
        self != RecordKind::Solo(SoloKind::Loop)
    }

    /// Whether images can be pasted into it (a consolidation takes no messages).
    pub fn takes_images(self) -> bool {
        self != RecordKind::Solo(SoloKind::Consolidation)
    }

    /// Whether one that is not in memory can be brought back after it ended `previous`, or why
    /// not.
    pub fn resumable(self, previous: RecordStatus) -> Result<bool, &'static str> {
        match self {
            RecordKind::Solo(SoloKind::Chat | SoloKind::Loop) => Ok(previous != RecordStatus::Cancelled),
            // A consolidation is one turn; a new one starts from the team's page.
            RecordKind::Solo(SoloKind::Consolidation) => {
                Err("整理团队记忆只有一轮，结束后不能继续；可以在团队页重新整理")
            }
            RecordKind::Goal => Ok(matches!(
                previous,
                RecordStatus::Interrupted | RecordStatus::Failed | RecordStatus::Delivered | RecordStatus::Accepted
            )),
        }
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
