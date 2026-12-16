//! What the person may do to a Solo now, and why not (`SoloFacts::allowed`): the Solo's part of the
//! action rule (`engine::record::ops`). A Solo is stopped and continued; it has no queue, no pause
//! and no result to accept, and a Loop's session is paused and deleted with its Loop.
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_action_rules

use crate::base::lang::Lang;
use crate::engine::record::SoloKind;
use crate::engine::record::ops::{Common, Reason, RecordOp, Why};
use crate::engine::record::status::RecordStatus;

/// What the rule reads about a Solo: the service's memory of it when it is live, its record
/// otherwise.
#[derive(Clone, Copy, Debug)]
pub struct SoloFacts {
    pub kind: SoloKind,
    pub status: RecordStatus,
    /// In the service's memory.
    pub live: bool,
}

/// Why an action cannot be done to a Solo now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoloWhy {
    /// A Loop's session is paused and deleted on its Loop's page.
    OnLoopPage,
    /// Pausing, going on, starting now and accepting are a goal run's.
    OnlyGoals(RecordOp),
    /// A consolidation is one turn.
    OneTurn,
    /// The person stopped it: nothing opens it again.
    Cancelled,
    Common(Common),
}

impl From<Common> for SoloWhy {
    fn from(c: Common) -> SoloWhy {
        SoloWhy::Common(c)
    }
}

impl Reason for SoloWhy {
    fn conflict(&self) -> bool {
        match self {
            SoloWhy::Common(c) => c.conflict(),
            _ => false,
        }
    }

    fn text(&self, lang: Lang) -> String {
        let l = lang;
        match self {
            SoloWhy::OnLoopPage => l
                .pick(
                    "值班在值班页暂停或删除，不能当作任务暂停或停止",
                    "A Loop is paused or deleted on its own page, not paused or stopped as a run",
                )
                .into(),
            SoloWhy::OnlyGoals(RecordOp::Accept) => {
                l.pick("只有目标任务有结果可验收", "Only a goal run has a result to accept").into()
            }
            SoloWhy::OnlyGoals(RecordOp::Start) => {
                l.pick("只有排队中的目标任务可以立即开始", "Only a queued goal run can be started now").into()
            }
            SoloWhy::OnlyGoals(_) => l.pick("只有目标任务能暂停或继续", "Only a goal run pauses and goes on").into(),
            SoloWhy::OneTurn => l
                .pick(
                    "整理团队记忆只有一轮，结束后不能继续；可以在团队页重新整理",
                    "A team memory consolidation is one turn and cannot go on; consolidate again from the team page",
                )
                .into(),
            SoloWhy::Cancelled => {
                l.pick("已经停止的对话或值班不能继续", "A stopped chat or Loop session cannot go on").into()
            }
            SoloWhy::Common(c) => c.text(lang),
        }
    }
}

/// Whether a Solo of `kind` that is not live can be brought back after it ended `previous`.
pub fn resumes_after(kind: SoloKind, previous: RecordStatus) -> Result<(), Why> {
    resumes(kind, previous).map_err(Why::from)
}

fn resumes(kind: SoloKind, previous: RecordStatus) -> Result<(), SoloWhy> {
    match kind {
        // A new consolidation starts from the team's page.
        SoloKind::Consolidation => Err(SoloWhy::OneTurn),
        SoloKind::Chat | SoloKind::Loop if previous == RecordStatus::Cancelled => Err(SoloWhy::Cancelled),
        SoloKind::Chat | SoloKind::Loop => Ok(()),
    }
}

impl SoloFacts {
    /// Whether `op` can be done to the Solo now, or why not.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_action_rules
    pub fn allowed(&self, op: RecordOp) -> Result<(), Why> {
        self.rule(op).map_err(Why::from)
    }

    fn rule(&self, op: RecordOp) -> Result<(), SoloWhy> {
        match op {
            // It goes while it talks.
            RecordOp::Delete => Ok(()),
            RecordOp::Accept => Err(SoloWhy::OnlyGoals(op)),
            RecordOp::ResumeRun if self.live => Err(Common::Live.into()),
            RecordOp::ResumeRun => resumes(self.kind, self.status),
            // Nothing in the service takes the rest of one that is not live.
            _ if !self.live => Err(Common::not_going(self.status).into()),
            RecordOp::Pause | RecordOp::Resume | RecordOp::Cancel if self.kind == SoloKind::Loop => {
                Err(SoloWhy::OnLoopPage)
            }
            RecordOp::Pause | RecordOp::Resume | RecordOp::Start => Err(SoloWhy::OnlyGoals(op)),
            RecordOp::Cancel if !self.status.is_active() => Err(Common::NotActive(op, self.status).into()),
            RecordOp::Cancel => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(kind: SoloKind, status: RecordStatus, live: bool) -> SoloFacts {
        SoloFacts { kind, status, live }
    }

    /// A chat or a consolidation is stopped, never paused, and has no result to accept, live or
    /// not; only a goal does.
    #[test]
    fn only_a_goal_pauses_and_is_accepted() {
        let chat = facts(SoloKind::Chat, RecordStatus::Running, true);
        assert!(chat.rule(RecordOp::Cancel).is_ok());
        assert_eq!(chat.rule(RecordOp::Pause), Err(SoloWhy::OnlyGoals(RecordOp::Pause)));
        assert_eq!(chat.rule(RecordOp::Resume), Err(SoloWhy::OnlyGoals(RecordOp::Resume)));
        let stored = facts(SoloKind::Chat, RecordStatus::Interrupted, false);
        assert_eq!(stored.rule(RecordOp::Pause), Err(Common::Stopped.into()));
        for live in [true, false] {
            let consolidated = facts(SoloKind::Consolidation, RecordStatus::Delivered, live);
            assert_eq!(consolidated.rule(RecordOp::Accept), Err(SoloWhy::OnlyGoals(RecordOp::Accept)));
        }
    }

    #[test]
    fn a_loops_session_is_stopped_on_its_loops_page() {
        let lp = facts(SoloKind::Loop, RecordStatus::Running, true);
        assert_eq!(lp.rule(RecordOp::Cancel), Err(SoloWhy::OnLoopPage));
        assert!(lp.rule(RecordOp::Delete).is_ok());
    }

    #[test]
    fn a_chat_goes_on_unless_it_was_stopped_and_a_consolidation_never_does() {
        assert!(facts(SoloKind::Chat, RecordStatus::Interrupted, false).rule(RecordOp::ResumeRun).is_ok());
        assert!(facts(SoloKind::Loop, RecordStatus::Delivered, false).rule(RecordOp::ResumeRun).is_ok());
        let stopped = facts(SoloKind::Chat, RecordStatus::Cancelled, false);
        assert_eq!(stopped.rule(RecordOp::ResumeRun), Err(SoloWhy::Cancelled));
        let consolidation = facts(SoloKind::Consolidation, RecordStatus::Interrupted, false);
        assert_eq!(consolidation.rule(RecordOp::ResumeRun), Err(SoloWhy::OneTurn));
        assert_eq!(
            facts(SoloKind::Chat, RecordStatus::Running, true).rule(RecordOp::ResumeRun),
            Err(Common::Live.into())
        );
    }

    #[test]
    fn a_chat_is_deleted_while_it_talks() {
        assert!(facts(SoloKind::Chat, RecordStatus::Running, true).rule(RecordOp::Delete).is_ok());
    }
}
