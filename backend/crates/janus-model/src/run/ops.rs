//! What the person may do to a goal run now, and why not (`GoalFacts::allowed`): the run's part of
//! the action rule (`crate::record::ops`).

use crate::record::ops::{Common, Reason, RecordOp, Why};
use crate::record::status::RecordStatus;
use janus_base::lang::Lang;
use janus_base::tr;

/// What the rule reads about a goal run: the service's memory of it when it is live, its record
/// otherwise.
#[derive(Clone, Copy, Debug)]
pub struct GoalFacts {
    pub status: RecordStatus,
    /// In the service's memory.
    pub live: bool,
    /// A delivery or acceptance already put its result on the person's branch (or in their
    /// folder): not one held off the branch or one that could not merge.
    pub on_branch: bool,
    /// It left the queue but never got its snapshot: it queues again.
    pub never_started: bool,
    /// The lead is in a turn (what the person asked after a delivery).
    pub lead_busy: bool,
    /// A request waits for the person's answer; the questions the lead left with its delivery do
    /// not count, since accepting settles them.
    pub asking: bool,
    /// The person paused it (`RecordStatus::holds_pause`): it resumes, it is not paused again.
    pub paused: bool,
}

/// Why an action cannot be done to a goal run now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalWhy {
    Queued,
    NeverStarted,
    /// It just left the queue and is being set up.
    Starting,
    ResultOnBranch,
    Paused,
    NotPaused,
    NotDelivered(RecordStatus),
    LeadBusy,
    Asking,
    NotQueued,
    NotResumable,
    StillWorking,
    /// A goal run is made in its project.
    OnlyChats,
    /// Stopped by the person, it does not go on: a change to its team changes nothing.
    Stopped,
    Common(Common),
}

impl From<Common> for GoalWhy {
    fn from(c: Common) -> GoalWhy {
        GoalWhy::Common(c)
    }
}

impl Reason for GoalWhy {
    fn conflict(&self) -> bool {
        match self {
            GoalWhy::Queued | GoalWhy::NeverStarted | GoalWhy::Starting | GoalWhy::StillWorking => true,
            GoalWhy::Common(c) => c.conflict(),
            _ => false,
        }
    }

    fn text(&self, lang: Lang) -> String {
        let l = lang;
        match self {
            GoalWhy::Queued => {
                l.pick("这个任务还在排队：可以立即开始，或者取消", "This run is still queued: start it now, or cancel it")
                    .into()
            }
            GoalWhy::NeverStarted => l
                .pick(
                    "这个任务没能开始：点「从中断处继续」重新排队",
                    "This run could not start: choose Resume to queue it again",
                )
                .into(),
            GoalWhy::Starting => l.pick("这个任务正在开始，稍后再试", "This run is starting; try again in a moment").into(),
            GoalWhy::ResultOnBranch => l
                .pick(
                    "这个任务的结果已经放进你的分支或目录，停止撤不回它。要停下负责人这一轮，就打断它；不想要这个结果，让负责人回退。",
                    "This run's result is on your branch or in your folder already, and stopping cannot take it back. Interrupt the lead to stop its turn; ask the lead to revert the result if you do not want it.",
                )
                .into(),
            GoalWhy::Paused => l.pick("这个任务已经暂停", "This run is paused already").into(),
            GoalWhy::NotPaused => {
                l.pick("这个任务没有暂停，不需要继续", "This run is not paused; there is nothing to resume").into()
            }
            GoalWhy::NotDelivered(status) => tr!(
                l,
                "任务现在是「{status}」，只有已交付的任务 可以验收",
                "This run is {status}; only a delivered run can be accepted"
            ),
            GoalWhy::LeadBusy => l
                .pick(
                    "负责人还在处理你交代的事，等它这一轮结束后再验收",
                    "The lead is still working on what you asked; accept once its turn ends",
                )
                .into(),
            GoalWhy::Asking => l
                .pick(
                    "还有等你回答的请求，先处理它们再验收",
                    "Requests still wait for your answer; handle them before accepting",
                )
                .into(),
            GoalWhy::NotQueued => l.pick("只有排队中的任务可以立即开始", "Only a queued run can be started now").into(),
            GoalWhy::NotResumable => l
                .pick(
                    "只有中断、失败、已交付或已验收的子任务可以继续",
                    "Only an interrupted, failed, delivered or accepted run can go on",
                )
                .into(),
            GoalWhy::StillWorking => {
                l.pick("任务还在进行，先停止任务再删除", "This run is still at work; stop it before deleting it").into()
            }
            GoalWhy::Stopped => l
                .pick(
                    "这个任务已经停止，不会再接着做，改队伍没有用",
                    "This run was stopped and does not go on, so changing its team changes nothing",
                )
                .into(),
            GoalWhy::OnlyChats => {
                l.pick("只有临时对话能放进项目", "Only a temporary chat can be put in a project").into()
            }
            GoalWhy::Common(c) => c.text(lang),
        }
    }
}

/// Whether a goal run that is not live goes on after it ended `previous`: delivered and accepted
/// runs reopen as a conversation; interrupted and failed runs rebuild the board and continue the
/// goal; a cancelled one does not.
pub fn resumes_after(previous: RecordStatus) -> Result<(), Why> {
    resumes(previous).map_err(Why::from)
}

fn resumes(previous: RecordStatus) -> Result<(), GoalWhy> {
    match previous {
        RecordStatus::Interrupted | RecordStatus::Failed | RecordStatus::Delivered | RecordStatus::Accepted => Ok(()),
        _ => Err(GoalWhy::NotResumable),
    }
}

impl GoalFacts {
    /// Whether `op` can be done to the run now, or why not.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_action_rules
    pub fn allowed(&self, op: RecordOp) -> Result<(), Why> {
        self.rule(op).map_err(Why::from)
    }

    /// What every action on a run that is not live first needs: it left the queue and was set up.
    pub fn gate(&self) -> Result<(), Why> {
        self.set_up().map_err(Why::from)
    }

    fn set_up(&self) -> Result<(), GoalWhy> {
        if self.live {
            return Ok(());
        }
        match self.status {
            RecordStatus::Queued => Err(GoalWhy::Queued),
            RecordStatus::Failed if self.never_started => Err(GoalWhy::NeverStarted),
            RecordStatus::Starting => Err(GoalWhy::Starting),
            _ => Ok(()),
        }
    }

    /// Its team changes while it can still go on, whether it is at work, waits or ended: one that
    /// waits to start gets it whole, a stopped one never works again.
    // @project-doc docs/domains/20261031-run_lifecycle.md#crew_change
    fn crew(&self) -> Result<(), GoalWhy> {
        match self.status {
            RecordStatus::Cancelled => Err(GoalWhy::Stopped),
            RecordStatus::Starting if !self.live => Err(GoalWhy::Starting),
            _ => Ok(()),
        }
    }

    fn rule(&self, op: RecordOp) -> Result<(), GoalWhy> {
        if op == RecordOp::Project {
            return Err(GoalWhy::OnlyChats);
        }
        if op == RecordOp::Crew {
            return self.crew();
        }
        if op == RecordOp::Delete {
            // Its sessions and attempts would keep writing.
            return if self.status.is_active() { Err(GoalWhy::StillWorking) } else { Ok(()) };
        }
        if !self.live {
            match (op, self.status) {
                (RecordOp::Start | RecordOp::Cancel, RecordStatus::Queued) => return Ok(()),
                (RecordOp::ResumeRun, RecordStatus::Failed) if self.never_started => return Ok(()),
                _ => {}
            }
            self.set_up()?;
            return match op {
                // Acceptance needs no live agents: a run delivered before a restart is accepted
                // from its record.
                RecordOp::Accept if self.status == RecordStatus::Delivered => Ok(()),
                RecordOp::Accept => Err(GoalWhy::NotDelivered(self.status)),
                RecordOp::ResumeRun => resumes(self.status),
                _ => Err(Common::not_going(self.status).into()),
            };
        }
        match op {
            // A delivery already put its result on the person's branch: stopping would only end
            // the lead's conversation and call the run cancelled. One held off the branch is not
            // there, and can be stopped (and then deleted).
            // @project-doc docs/domains/20261031-run_lifecycle.md#user_actions
            RecordOp::Cancel if self.on_branch => Err(GoalWhy::ResultOnBranch),
            RecordOp::Pause | RecordOp::Resume | RecordOp::Cancel if !self.status.is_active() => {
                Err(Common::NotActive(op, self.status).into())
            }
            RecordOp::Pause if self.paused => Err(GoalWhy::Paused),
            RecordOp::Resume if !self.paused => Err(GoalWhy::NotPaused),
            RecordOp::Pause | RecordOp::Resume | RecordOp::Cancel => Ok(()),
            // Only a delivered run has results to accept; a delivery the lead still works on, or
            // one that waits on the person's answer, is not the result to accept yet.
            // @project-doc docs/domains/20261031-run_lifecycle.md#delivery_conditions
            RecordOp::Accept if self.status != RecordStatus::Delivered => Err(GoalWhy::NotDelivered(self.status)),
            RecordOp::Accept if self.lead_busy => Err(GoalWhy::LeadBusy),
            RecordOp::Accept if self.asking => Err(GoalWhy::Asking),
            RecordOp::Accept => Ok(()),
            RecordOp::Start => Err(GoalWhy::NotQueued),
            RecordOp::ResumeRun => Err(Common::Live.into()),
            RecordOp::Delete | RecordOp::Project | RecordOp::Crew => unreachable!("answered above"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::ops::answers;

    fn facts(status: RecordStatus, live: bool) -> GoalFacts {
        GoalFacts {
            status,
            live,
            on_branch: false,
            never_started: false,
            lead_busy: false,
            asking: false,
            paused: false,
        }
    }

    #[test]
    fn a_queued_run_only_starts_now_is_cancelled_or_deleted() {
        let f = facts(RecordStatus::Queued, false);
        for op in RecordOp::ALL {
            let ok = matches!(op, RecordOp::Start | RecordOp::Cancel | RecordOp::Delete | RecordOp::Crew);
            assert_eq!(f.rule(*op).is_ok(), ok, "{op}");
        }
        assert_eq!(f.rule(RecordOp::Pause), Err(GoalWhy::Queued));
    }

    /// The team changes as long as the run may go on; not while it is being set up, nor once stopped.
    #[test]
    fn the_team_changes_while_the_run_can_go_on() {
        use RecordStatus::*;
        for (status, live) in [
            (Queued, false),
            (Starting, true),
            (Running, true),
            (Delivered, true),
            (Interrupted, false),
            (Failed, false),
            (Delivered, false),
            (Accepted, false),
        ] {
            assert!(facts(status, live).rule(RecordOp::Crew).is_ok(), "{status}");
        }
        let never = GoalFacts { never_started: true, ..facts(Failed, false) };
        assert!(never.rule(RecordOp::Crew).is_ok(), "the team may be why it could not start");
        assert_eq!(facts(Starting, false).rule(RecordOp::Crew), Err(GoalWhy::Starting));
        for live in [true, false] {
            assert_eq!(facts(Cancelled, live).rule(RecordOp::Crew), Err(GoalWhy::Stopped));
        }
        assert_eq!(facts(Running, true).rule(RecordOp::Project), Err(GoalWhy::OnlyChats));
    }

    #[test]
    fn a_finished_goal_that_is_not_live_resumes_as_the_service_allows() {
        // Delivered and accepted runs reopen as a conversation; a stopped one does not.
        for (status, ok) in [
            (RecordStatus::Interrupted, true),
            (RecordStatus::Failed, true),
            (RecordStatus::Delivered, true),
            (RecordStatus::Accepted, true),
            (RecordStatus::Cancelled, false),
        ] {
            assert_eq!(facts(status, false).rule(RecordOp::ResumeRun).is_ok(), ok, "{status}");
        }
        assert_eq!(facts(RecordStatus::Running, true).rule(RecordOp::ResumeRun), Err(Common::Live.into()));
        let never = GoalFacts { never_started: true, ..facts(RecordStatus::Failed, false) };
        assert!(never.rule(RecordOp::ResumeRun).is_ok());
        assert_eq!(never.rule(RecordOp::Accept), Err(GoalWhy::NeverStarted));
    }

    #[test]
    fn a_live_run_is_stopped_only_before_its_result_is_on_the_branch_and_accepted_only_when_it_rests() {
        let running = facts(RecordStatus::Running, true);
        assert!(running.rule(RecordOp::Cancel).is_ok());
        assert!(running.rule(RecordOp::Pause).is_ok());
        assert_eq!(GoalFacts { on_branch: true, ..running }.rule(RecordOp::Cancel), Err(GoalWhy::ResultOnBranch));
        let delivered = facts(RecordStatus::Delivered, true);
        assert!(delivered.rule(RecordOp::Accept).is_ok());
        assert_eq!(GoalFacts { lead_busy: true, ..delivered }.rule(RecordOp::Accept), Err(GoalWhy::LeadBusy));
        assert_eq!(GoalFacts { asking: true, ..delivered }.rule(RecordOp::Accept), Err(GoalWhy::Asking));
        assert_eq!(
            delivered.rule(RecordOp::Pause),
            Err(Common::NotActive(RecordOp::Pause, RecordStatus::Delivered).into())
        );
        assert_eq!(running.rule(RecordOp::Accept), Err(GoalWhy::NotDelivered(RecordStatus::Running)));
        assert!(facts(RecordStatus::Delivered, false).rule(RecordOp::Accept).is_ok());
    }

    #[test]
    fn a_paused_run_only_resumes_and_one_at_work_only_pauses() {
        let running = facts(RecordStatus::Running, true);
        assert!(running.rule(RecordOp::Pause).is_ok());
        assert_eq!(running.rule(RecordOp::Resume), Err(GoalWhy::NotPaused));
        let paused = GoalFacts { paused: true, ..running };
        assert!(paused.rule(RecordOp::Resume).is_ok());
        assert_eq!(paused.rule(RecordOp::Pause), Err(GoalWhy::Paused));
        assert!(paused.rule(RecordOp::Cancel).is_ok(), "a paused run can still be stopped");
        let a = answers(|op| paused.allowed(op), false, Lang::En);
        assert!(a["resume"].ok && !a["pause"].ok);
        assert_eq!(a["pause"].why.as_deref(), Some("This run is paused already"));
    }

    #[test]
    fn a_goal_at_work_is_stopped_before_it_is_deleted() {
        assert_eq!(facts(RecordStatus::Running, true).rule(RecordOp::Delete), Err(GoalWhy::StillWorking));
        assert!(facts(RecordStatus::Cancelled, false).rule(RecordOp::Delete).is_ok());
    }

    #[test]
    fn one_that_is_not_live_and_stopped_short_is_resumed_first() {
        let a = answers(|op| facts(RecordStatus::Interrupted, false).allowed(op), false, Lang::Zh);
        assert!(a["resumeRun"].ok);
        assert_eq!(a["pause"].why.as_deref(), Some(Common::Stopped.text(Lang::Zh).as_str()));
    }
}
