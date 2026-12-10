//! Which `RunSpec` a run of each kind has: the run machinery knows the interface, and only here
//! is each kind tied to the module that implements it.

use crate::agent::run::kind::RunSpec;
use crate::agent::run::model::status::RunKind;

impl RunKind {
    /// What a run of this kind gives the run machinery.
    pub(crate) fn spec(self) -> &'static dyn RunSpec {
        match self {
            RunKind::Goal => &crate::team::goal::GoalRun,
            RunKind::Chat => &crate::chat::ChatRun,
            RunKind::Loop => &crate::team::loops::LoopRun,
            RunKind::Consolidation => &crate::team::memory::consolidation::ConsolidationRun,
        }
    }
}
