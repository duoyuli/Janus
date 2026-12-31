//! What the person may do to a Solo now, and why not (`SoloFacts::allowed`): the Solo's part of the
//! action rule (`crate::record::ops`). A Solo is stopped and continued; it has no queue and no
//! pause, and a Loop's session is paused and deleted with its Loop.

use crate::record::SoloKind;
use crate::record::ops::{Common, Reason, RecordOp, Why};
use crate::record::status::RecordStatus;
use janus_base::lang::Lang;

/// What the rule reads about a Solo: the service's memory of it when it is live, its record
/// otherwise.
#[derive(Clone, Copy, Debug)]
pub struct SoloFacts {
    pub kind: SoloKind,
    pub status: RecordStatus,
    /// In the service's memory.
    pub live: bool,
    /// It works in a project.
    pub in_project: bool,
    /// It is with 项目主控, who hands work out (`Fixed::dispatches`), in a project or not.
    pub project_hub: bool,
    /// Its session is opening or in a turn, or waits for an answer.
    pub busy: bool,
}

/// Why an action cannot be done to a Solo now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoloWhy {
    /// A Loop's session is paused and deleted on its Loop's page.
    OnLoopPage,
    /// Pausing, going on and starting now are a goal run's.
    OnlyGoals(RecordOp),
    /// A consolidation is one turn.
    OneTurn,
    /// The person stopped it: nothing opens it again.
    Cancelled,
    /// Only a chat is put in a project, or has others brought in.
    OnlyChats(RecordOp),
    InProject,
    /// A temporary chat is with one person.
    NoProject,
    /// Nothing was said in it: a team would have nothing to work on.
    NothingSaid,
    /// Its Agent is out of quota, and how it goes on is not settled: the team would wait for that too.
    OutOfQuota,
    /// 项目主控 hands work to others: nobody is brought in, and what comes of it reaches it only as a chat.
    HandsOut,
    /// Its session has to be between turns.
    Busy(RecordOp),
    /// Others were brought into it while this was asked: it is a goal run now, and no Solo.
    BecameRun,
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
            SoloWhy::Busy(_) | SoloWhy::InProject | SoloWhy::OutOfQuota | SoloWhy::BecameRun => true,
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
            SoloWhy::OnlyGoals(RecordOp::Start) => {
                l.pick("只有排队中的目标任务可以立即开始", "Only a queued goal run can be started now").into()
            }
            SoloWhy::OnlyGoals(_) => l.pick("只有目标任务能暂停或继续", "Only a goal run pauses and goes on").into(),
            SoloWhy::OneTurn => l
                .pick(
                    "整理项目记忆只有一轮，结束后不能继续；可以在项目页重新整理",
                    "A project memory consolidation is one turn and cannot go on; consolidate again from the project page",
                )
                .into(),
            SoloWhy::Cancelled => {
                l.pick("已经停止的对话或值班不能继续", "A stopped chat or Loop session cannot go on").into()
            }
            SoloWhy::OnlyChats(RecordOp::Crew) => {
                l.pick("只有对话能拉人进来", "Others can only be brought into a chat").into()
            }
            SoloWhy::OnlyChats(_) => l.pick("只有对话能放进项目", "Only a chat can be put in a project").into(),
            SoloWhy::InProject => l.pick("这段对话已经在项目里了", "This chat is in a project already").into(),
            SoloWhy::NoProject => l
                .pick(
                    "临时对话只能和一个人聊；先放进项目，再拉人",
                    "A temporary chat is with one person; put it in a project first, then bring others in",
                )
                .into(),
            SoloWhy::NothingSaid => {
                l.pick("先说说要做什么，再拉人", "Say what there is to do first, then bring others in").into()
            }
            SoloWhy::OutOfQuota => l
                .pick(
                    "它的 Agent 额度用完了，先选好怎么接着做，再拉人",
                    "Its Agent is out of quota; choose how it goes on first, then bring others in",
                )
                .into(),
            SoloWhy::HandsOut => l
                .pick(
                    "它把要做的事派给别人，不能拉人进来",
                    "It hands work out to others; nobody can be brought in",
                )
                .into(),
            SoloWhy::Busy(RecordOp::Crew) => l
                .pick("它还在忙，等这一轮说完再拉人", "It is still at work; bring others in once its turn ends")
                .into(),
            SoloWhy::Busy(_) => l
                .pick("它还在忙，等这一轮说完再放进项目", "It is still at work; put it in a project once its turn ends")
                .into(),
            SoloWhy::BecameRun => l
                .pick(
                    "这段对话刚拉了人进来，已经是任务了，请在任务里再做一次",
                    "Others were just brought into this chat and it is a run now; do this again there",
                )
                .into(),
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
        // A new consolidation starts from the project's page.
        SoloKind::Consolidation => Err(SoloWhy::OneTurn),
        SoloKind::Chat | SoloKind::Loop if previous == RecordStatus::Cancelled => Err(SoloWhy::Cancelled),
        SoloKind::Chat | SoloKind::Loop => Ok(()),
    }
}

impl SoloFacts {
    /// Whether `op` can be done to the Solo now, or why not.
    pub fn allowed(&self, op: RecordOp) -> Result<(), Why> {
        self.rule(op).map_err(Why::from)
    }

    fn rule(&self, op: RecordOp) -> Result<(), SoloWhy> {
        match op {
            // It goes while it talks.
            RecordOp::Delete => Ok(()),
            RecordOp::ResumeRun if self.live => Err(Common::Live.into()),
            RecordOp::ResumeRun => resumes(self.kind, self.status),
            RecordOp::Project | RecordOp::Crew if self.kind != SoloKind::Chat => Err(SoloWhy::OnlyChats(op)),
            RecordOp::Project if self.in_project => Err(SoloWhy::InProject),
            RecordOp::Crew if self.project_hub => Err(SoloWhy::HandsOut),
            RecordOp::Crew if !self.in_project => Err(SoloWhy::NoProject),
            RecordOp::Project | RecordOp::Crew if self.status == RecordStatus::Cancelled => Err(SoloWhy::Cancelled),
            RecordOp::Project | RecordOp::Crew if self.busy => Err(SoloWhy::Busy(op)),
            RecordOp::Project | RecordOp::Crew => Ok(()),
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
        SoloFacts { kind, status, live, in_project: false, project_hub: false, busy: false }
    }

    /// A chat or a consolidation is stopped, never paused, live or not; only a goal is.
    #[test]
    fn only_a_goal_pauses() {
        let chat = facts(SoloKind::Chat, RecordStatus::Running, true);
        assert!(chat.rule(RecordOp::Cancel).is_ok());
        assert_eq!(chat.rule(RecordOp::Pause), Err(SoloWhy::OnlyGoals(RecordOp::Pause)));
        assert_eq!(chat.rule(RecordOp::Resume), Err(SoloWhy::OnlyGoals(RecordOp::Resume)));
        let stored = facts(SoloKind::Chat, RecordStatus::Interrupted, false);
        assert_eq!(stored.rule(RecordOp::Pause), Err(Common::Stopped.into()));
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

    /// A temporary chat is put in a project between its turns, live or not; one in a project, one
    /// at work, a stopped one and any other Solo are not.
    #[test]
    fn only_a_temporary_chat_between_turns_goes_in_a_project() {
        let op = RecordOp::Project;
        let open = facts(SoloKind::Chat, RecordStatus::Running, true);
        assert!(open.rule(op).is_ok());
        assert!(facts(SoloKind::Chat, RecordStatus::Interrupted, false).rule(op).is_ok());
        assert_eq!(SoloFacts { busy: true, ..open }.rule(op), Err(SoloWhy::Busy(op)));
        assert_eq!(SoloFacts { in_project: true, ..open }.rule(op), Err(SoloWhy::InProject));
        assert_eq!(facts(SoloKind::Chat, RecordStatus::Cancelled, false).rule(op), Err(SoloWhy::Cancelled));
        assert_eq!(facts(SoloKind::Loop, RecordStatus::Running, true).rule(op), Err(SoloWhy::OnlyChats(op)));
    }

    /// Others are brought into a chat of a project between its turns; not into a temporary one, one
    /// at work, a stopped one or a Loop's session.
    #[test]
    fn others_are_brought_into_a_chat_of_a_project_between_turns() {
        let op = RecordOp::Crew;
        let open = SoloFacts { in_project: true, ..facts(SoloKind::Chat, RecordStatus::Running, true) };
        assert!(open.rule(op).is_ok());
        assert_eq!(SoloFacts { in_project: false, ..open }.rule(op), Err(SoloWhy::NoProject));
        assert_eq!(SoloFacts { busy: true, ..open }.rule(op), Err(SoloWhy::Busy(op)));
        assert_eq!(SoloFacts { status: RecordStatus::Cancelled, ..open }.rule(op), Err(SoloWhy::Cancelled));
        assert_eq!(SoloFacts { kind: SoloKind::Loop, ..open }.rule(op), Err(SoloWhy::OnlyChats(op)));
    }

    /// Nobody is brought into a chat with 项目主控, whatever it is at; it still goes in a project.
    #[test]
    fn nobody_is_brought_into_a_chat_with_the_project_hub() {
        let loose = SoloFacts { project_hub: true, ..facts(SoloKind::Chat, RecordStatus::Running, true) };
        let open = SoloFacts { in_project: true, ..loose };
        let stopped = SoloFacts { status: RecordStatus::Cancelled, live: false, ..open };
        for chat in [loose, open, SoloFacts { busy: true, ..open }, stopped] {
            assert_eq!(chat.rule(RecordOp::Crew), Err(SoloWhy::HandsOut), "{chat:?}");
        }
        assert!(loose.rule(RecordOp::Project).is_ok());
    }

    #[test]
    fn a_chat_is_deleted_while_it_talks() {
        assert!(facts(SoloKind::Chat, RecordStatus::Running, true).rule(RecordOp::Delete).is_ok());
    }
}
