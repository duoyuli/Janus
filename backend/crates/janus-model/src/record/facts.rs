//! What the action rule reads about a record, for the rule of its kind (`OpFacts`): a goal run's
//! (`crate::run::ops`) or a Solo's (`crate::solo::ops`). Whoever holds the record says them: its
//! memory of the record when it is live, the record otherwise.

use super::ops::{RecordOp, Why};
use crate::run::ops::GoalFacts;
use crate::solo::ops::SoloFacts;

/// What the action rule reads about a record, for the rule of its kind.
pub enum OpFacts {
    Goal(GoalFacts),
    Solo(SoloFacts),
}

impl OpFacts {
    /// Whether `op` can be done to it now, or why not, as its kind's rule says.
    pub fn allowed(&self, op: RecordOp) -> Result<(), Why> {
        match self {
            OpFacts::Goal(f) => f.allowed(op),
            OpFacts::Solo(f) => f.allowed(op),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::record::ops::{Common, Reason, RecordOp};
    use crate::record::status::RecordStatus;
    use crate::run::ops::GoalWhy;
    use crate::solo::ops::SoloWhy;
    use janus_base::lang::Lang;

    /// Each refusal, of either kind's rule, says its own reason in both languages.
    #[test]
    fn each_refusal_says_why_in_its_own_words() {
        let common = [
            Common::Stopped,
            Common::NotGoing,
            Common::NotActive(RecordOp::Pause, RecordStatus::Failed),
            Common::NotActive(RecordOp::Resume, RecordStatus::Failed),
            Common::NotActive(RecordOp::Cancel, RecordStatus::Failed),
            Common::Live,
            Common::Replaying,
        ];
        let goal = [
            GoalWhy::Queued,
            GoalWhy::NeverStarted,
            GoalWhy::Starting,
            GoalWhy::ResultOnBranch,
            GoalWhy::Paused,
            GoalWhy::NotPaused,
            GoalWhy::NotDelivered(RecordStatus::Running),
            GoalWhy::LeadBusy,
            GoalWhy::Asking,
            GoalWhy::NotQueued,
            GoalWhy::NotResumable,
            GoalWhy::StillWorking,
            GoalWhy::OnlyChats(RecordOp::Project),
            GoalWhy::OnlyChats(RecordOp::Crew),
        ];
        let solo = [
            SoloWhy::OnLoopPage,
            SoloWhy::OnlyGoals(RecordOp::Pause),
            SoloWhy::OnlyGoals(RecordOp::Start),
            SoloWhy::OnlyGoals(RecordOp::Accept),
            SoloWhy::OneTurn,
            SoloWhy::Cancelled,
            SoloWhy::OnlyChats(RecordOp::Project),
            SoloWhy::OnlyChats(RecordOp::Crew),
            SoloWhy::InProject,
            SoloWhy::NoProject,
            SoloWhy::NothingSaid,
            SoloWhy::OutOfQuota,
            SoloWhy::Busy(RecordOp::Project),
            SoloWhy::Busy(RecordOp::Crew),
        ];
        let all: Vec<&dyn Reason> = common
            .iter()
            .map(|r| r as &dyn Reason)
            .chain(goal.iter().map(|r| r as &dyn Reason))
            .chain(solo.iter().map(|r| r as &dyn Reason))
            .collect();
        for lang in [Lang::Zh, Lang::En] {
            let said: std::collections::HashSet<String> = all.iter().map(|w| w.text(lang)).collect();
            assert_eq!(said.len(), all.len(), "{said:?}");
        }
    }
}
