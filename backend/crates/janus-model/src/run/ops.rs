//! What the person may do to a goal run now, and why not (`GoalFacts::allowed`): the run's part of
//! the action rule (`crate::record::ops`).

use crate::record::ops::{Common, Reason, RecordOp, Why};
use crate::record::status::{CannotLead, RecordStatus};
use janus_base::lang::Lang;

/// What the rule reads about a goal run: the service's memory of it when it is live, its record
/// otherwise.
#[derive(Clone, Debug)]
pub struct GoalFacts {
    pub status: RecordStatus,
    /// In the service's memory.
    pub live: bool,
    /// It already put its result on the person's branch (or in their
    /// folder): not one held off the branch or one that could not merge.
    pub on_branch: bool,
    /// It left the queue but never got its snapshot: it queues again.
    pub never_started: bool,
    /// The person paused it (`RecordStatus::holds_pause`): it resumes, it is not paused again.
    pub paused: bool,
    /// Set up with a lead who can lead no more: it does not go on.
    pub cannot_lead: Option<CannotLead>,
}

/// Why an action cannot be done to a goal run now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GoalWhy {
    Queued,
    NeverStarted,
    /// It just left the queue and is being set up.
    Starting,
    ResultOnBranch,
    Paused,
    NotPaused,
    NotQueued,
    NotResumable,
    StillWorking,
    /// A goal run is made in its project.
    OnlyChats,
    /// Stopped by the person, it does not go on: a change to its team changes nothing.
    Stopped,
    CannotLead(CannotLead),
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
            GoalWhy::NotQueued => l.pick("只有排队中的任务可以立即开始", "Only a queued run can be started now").into(),
            GoalWhy::NotResumable => l
                .pick(
                    "只有中断、失败或已交付的任务可以继续",
                    "Only an interrupted, failed or delivered run can go on",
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
            GoalWhy::CannotLead(c) => c.text(lang),
            GoalWhy::Common(c) => c.text(lang),
        }
    }
}

/// Whether a goal run that is not live goes on after it ended `previous`: delivered runs reopen as a conversation; interrupted and failed runs rebuild the board and continue the
/// goal; a cancelled one does not, nor one whose lead can lead no more (`cannot_lead`).
pub fn resumes_after(previous: RecordStatus, cannot_lead: Option<CannotLead>) -> Result<(), Why> {
    resumes(previous, cannot_lead).map_err(Why::from)
}

fn resumes(previous: RecordStatus, cannot_lead: Option<CannotLead>) -> Result<(), GoalWhy> {
    match (previous, cannot_lead) {
        (RecordStatus::Interrupted | RecordStatus::Failed | RecordStatus::Delivered, None) => Ok(()),
        (RecordStatus::Interrupted | RecordStatus::Failed | RecordStatus::Delivered, Some(why)) => {
            Err(GoalWhy::CannotLead(why))
        }
        _ => Err(GoalWhy::NotResumable),
    }
}

impl GoalFacts {
    /// Whether `op` can be done to the run now, or why not.
    pub fn allowed(&self, op: RecordOp) -> Result<(), Why> {
        self.rule(op).map_err(Why::from)
    }

    /// What every action on a run that is not live first needs: it left the queue and was set up.
    pub fn gate(&self) -> Result<(), Why> {
        self.set_up().map_err(Why::from)
    }

    /// Why nothing takes an action on the run, which is not live: nobody waits for it, and where that is so,
    /// that it does not go on either.
    pub fn not_going(&self) -> Why {
        self.nobody_waits().into()
    }

    fn nobody_waits(&self) -> GoalWhy {
        match (Common::not_going(self.status), &self.cannot_lead) {
            (Common::Stopped, Some(why)) => GoalWhy::CannotLead(why.clone()),
            (common, _) => common.into(),
        }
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
                RecordOp::ResumeRun => resumes(self.status, self.cannot_lead.clone()),
                _ => Err(self.nobody_waits()),
            };
        }
        match op {
            // A delivery already put its result on the person's branch: stopping would only end
            // the lead's conversation and call the run cancelled. One held off the branch is not
            // there, and can be stopped (and then deleted).
            RecordOp::Cancel if self.on_branch => Err(GoalWhy::ResultOnBranch),
            RecordOp::Pause | RecordOp::Resume | RecordOp::Cancel if !self.status.is_active() => {
                Err(Common::NotActive(op, self.status).into())
            }
            RecordOp::Pause if self.paused => Err(GoalWhy::Paused),
            RecordOp::Resume if !self.paused => Err(GoalWhy::NotPaused),
            RecordOp::Pause | RecordOp::Resume | RecordOp::Cancel => Ok(()),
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
        GoalFacts { status, live, on_branch: false, never_started: false, paused: false, cannot_lead: None }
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
        // Delivered runs reopen as a conversation; a stopped one does not.
        for (status, ok) in [
            (RecordStatus::Interrupted, true),
            (RecordStatus::Failed, true),
            (RecordStatus::Delivered, true),
            (RecordStatus::Cancelled, false),
        ] {
            assert_eq!(facts(status, false).rule(RecordOp::ResumeRun).is_ok(), ok, "{status}");
        }
        assert_eq!(facts(RecordStatus::Running, true).rule(RecordOp::ResumeRun), Err(Common::Live.into()));
        let never = GoalFacts { never_started: true, ..facts(RecordStatus::Failed, false) };
        assert!(never.rule(RecordOp::ResumeRun).is_ok());
        assert_eq!(never.rule(RecordOp::Pause), Err(GoalWhy::NeverStarted));
    }

    #[test]
    fn a_live_run_is_stopped_only_before_its_result_is_on_the_branch() {
        let running = facts(RecordStatus::Running, true);
        assert!(running.rule(RecordOp::Cancel).is_ok());
        assert!(running.rule(RecordOp::Pause).is_ok());
        assert_eq!(GoalFacts { on_branch: true, ..running }.rule(RecordOp::Cancel), Err(GoalWhy::ResultOnBranch));
        let delivered = facts(RecordStatus::Delivered, true);
        assert_eq!(
            delivered.rule(RecordOp::Pause),
            Err(Common::NotActive(RecordOp::Pause, RecordStatus::Delivered).into())
        );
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

    /// A lead who can lead no more ends what goes on with the run, and says so wherever going on would be the
    /// way; what was delivered stands, and it can be deleted.
    #[test]
    fn one_whose_lead_can_lead_no_more_does_not_go_on() {
        let why = CannotLead { kind: "Grok".into(), instead: vec!["Codex".into(), "Claude Code".into()] };
        let off = |status| GoalFacts { cannot_lead: Some(why.clone()), ..facts(status, false) };
        for status in [RecordStatus::Interrupted, RecordStatus::Failed, RecordStatus::Delivered] {
            assert_eq!(off(status).rule(RecordOp::ResumeRun), Err(GoalWhy::CannotLead(why.clone())), "{status}");
            assert!(off(status).rule(RecordOp::Delete).is_ok());
        }
        assert_eq!(off(RecordStatus::Interrupted).rule(RecordOp::Pause), Err(GoalWhy::CannotLead(why.clone())));
        assert_eq!(off(RecordStatus::Delivered).rule(RecordOp::Pause), Err(Common::NotGoing.into()));
        assert_eq!(off(RecordStatus::Cancelled).rule(RecordOp::ResumeRun), Err(GoalWhy::NotResumable));
        // For good: a conflict would be told as one to look at and try again.
        assert!(!GoalWhy::CannotLead(why.clone()).conflict());
        let (zh, en) = (why.text(Lang::Zh), why.text(Lang::En));
        assert!(zh.starts_with("这个任务的负责人用的是 Grok，Grok 不能再担任负责人"), "{zh}");
        assert!(zh.ends_with("用 Codex 或 Claude Code 当负责人重新发起"), "{zh}");
        assert!(en.ends_with("start a new run led by Codex or Claude Code"), "{en}");
    }

    #[test]
    fn one_that_is_not_live_and_stopped_short_is_resumed_first() {
        let a = answers(|op| facts(RecordStatus::Interrupted, false).allowed(op), false, Lang::Zh);
        assert!(a["resumeRun"].ok);
        assert_eq!(a["pause"].why.as_deref(), Some(Common::Stopped.text(Lang::Zh).as_str()));
    }
}
