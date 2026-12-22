//! A project memory as data the parts share: a memory and its kind (`Memory`), and what a
//! consolidation kept of the person's corrections (`Corrections`), which the steward reads for the
//! follow-up it notes. The memories themselves, their versions and the rules of reading and
//! writing them are the project memory's (`janus-solos`, `memory`).

pub mod said;

use crate::record::status::RecordStatus;
use crate::record::{Actor, LogOwner};
use janus_base::lang::Lang;
use janus_base::wire_enum;
use said::Said;
use serde::{Deserialize, Serialize};

wire_enum! {
    /// What a memory is: a fact about the project, a decision and its reason, a trap someone fell
    /// into, how to do something, or what the person asked for or corrected.
    #[derive(Default)]
    pub enum MemoryKind {
        #[default]
        Fact = "fact",
        Decision = "decision",
        Pitfall = "pitfall",
        HowTo = "howto",
        Preference = "preference",
    }
}

wire_enum! {
    /// What a memory rests on: the person said it, its writer checked it (ran it, read the files,
    /// a test passed), or its writer inferred it and has not checked. Memories written before
    /// there was a basis are taken as inferred.
    #[derive(Default)]
    pub enum MemoryBasis {
        Said = "said",
        Checked = "checked",
        #[default]
        Inferred = "inferred",
    }
}

/// A file a memory rests on: its path in the working directory, and a hash of what it held when the
/// memory was written (`orchestrator/memory/refs.rs`).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MemoryRef {
    pub path: String,
    pub hash: String,
}

/// One memory, as stored and as the app and the agents read it. `record_id` and `who` say who
/// wrote this version: a member of that run, or the agent of that consolidation (`who` is its member
/// id, `author` its name), or the person (`who` is `Actor::User`, no record); who wrote it first is in its
/// revisions. `external`: a session that wrote it, or a memory merged into it, had read outside
/// content first. `record_owner` (a goal run's record or a Solo's), `record_title` (a run's title: the
/// person's, else its goal; a Solo's title) and `record_status` are read from the record beside it: a
/// memory from a cancelled run is not handed to later runs, and the next consolidation removes it.
// @project-doc docs/domains/20261123-project_memory.md#memory_model
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub id: String,
    pub project: String,
    pub kind: MemoryKind,
    pub title: String,
    pub hook: String,
    pub body: String,
    pub refs: Vec<MemoryRef>,
    pub external: bool,
    pub basis: MemoryBasis,
    pub record_id: Option<String>,
    pub who: Actor,
    pub author: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub record_owner: Option<LogOwner>,
    pub record_title: Option<String>,
    pub record_status: Option<RecordStatus>,
}

impl Memory {
    /// Whether later runs get it: not when the run that wrote it was cancelled.
    pub fn in_use(&self) -> bool {
        self.record_status != Some(RecordStatus::Cancelled)
    }

    /// Whether this version is the person's own.
    pub fn by_user(&self) -> bool {
        self.who == Actor::User
    }
}

/// A memory's kind in a word.
pub fn kind_label(kind: MemoryKind, l: Lang) -> &'static str {
    match kind {
        MemoryKind::Fact => l.pick("事实", "Fact"),
        MemoryKind::Decision => l.pick("决定", "Decision"),
        MemoryKind::Pitfall => l.pick("坑", "Pitfall"),
        MemoryKind::HowTo => l.pick("做法", "How-to"),
        MemoryKind::Preference => l.pick("偏好", "Preference"),
    }
}

/// What a consolidation kept of the person's corrections (`janus_ports::ProjectMemory::corrections`).
pub struct Corrections {
    /// The project's name.
    pub project: String,
    /// The preferences and ways of working it wrote or rewrote, as it left them.
    pub memories: Vec<Memory>,
    /// The runs it was told of in which the person said something, the latest first.
    pub runs: Vec<CorrectedIn>,
    /// The project's digital employees by name, and whether each leads it; the lead first.
    pub employees: Vec<(String, bool)>,
}

/// A run a consolidation was told of, and what the person said in it.
pub struct CorrectedIn {
    pub id: String,
    pub goal: String,
    pub said: Vec<Said>,
}
