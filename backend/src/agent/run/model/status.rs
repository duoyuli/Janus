//! The states the orchestrator moves through, as types instead of strings.
//!
//! Every value here is stored and sent as the same snake_case string the database, the events
//! and the app already use (`RunStatus::Running.as_str() == "running"`), written once in its
//! `wire_enum!`. This module changes where a state is allowed to change, not the wire format. The
//! allowed moves are stated once, in `can_transition_to`; a call that does not fit is a bug in the
//! caller.

use crate::agent::run::model::events::EventKind;
use crate::base::lang::Lang;
use crate::base::wire::wire_enum;
use serde::Serialize;

wire_enum! {
    /// The lifecycle of one Run, as `runs.status` and the app's run list see it.
    ///
    /// `paused` and `cancelled` are not separate values: a paused Run keeps `Running` (running
    /// attempts finish), and cancelling sets `Cancelled`.
    #[derive(Default)]
    pub enum RunStatus {
        /// Waiting in the dispatch queue for a free slot (`orchestrator/queue.rs`): nothing of it
        /// has started, no worktree, no members snapshot, no session.
        Queued = "queued",
        /// Created, the lead's goal session is starting.
        #[default]
        Starting = "starting",
        Running = "running",
        /// Delivered, waiting for the person to accept it.
        Delivered = "delivered",
        Accepted = "accepted",
        Cancelled = "cancelled",
        Failed = "failed",
        /// The orchestrator restarted while the Run was unfinished.
        Interrupted = "interrupted",
    }
}

wire_enum! {
    /// What a Run is: a goal the lead pursues with its collaborators, a conversation with one digital
    /// employee, a team Loop's session, or a consolidation of a team memory
    /// (`runs.kind`). A chat has one member, no board, no goal and no delivery; it works in its own
    /// scratch directory under Janus home. A Loop's session is the team lead alone, in the
    /// team's directory, waking on a rhythm. A consolidation is the lead alone too, in its
    /// own directory, with the memory tools only.
    // @project-doc docs/domains/20261120-chats.md#chat_model
    // @project-doc docs/domains/20261121-loops.md#loop_model
    #[derive(Default)]
    pub enum RunKind {
        #[default]
        Goal = "goal",
        Chat = "chat",
        Loop = "loop",
        /// The team lead consolidating the team memory (`orchestrator/memory.rs`).
        Consolidation = "consolidation",
    }
}

wire_enum! {
    /// Who asked for a goal run (`runs.origin`): the person on a team's home, a Loop that
    /// dispatched it (then `runs.loop_id` names the Loop), or the steward, dispatching
    /// what the person asked of it (then `steward_dispatches.run_id` names the run).
    #[derive(Default)]
    pub enum RunOrigin {
        #[default]
        User = "user",
        Loop = "loop",
        Steward = "steward",
    }
}

wire_enum! {
    /// Who a chat is with: a digital employee, or an Agent itself, with no employee's instructions.
    pub enum ChatWith {
        Employee = "employee",
        Agent = "agent",
    }
}

wire_enum! {
    /// Where a chat works: a directory of its own that Janus makes and deletes with it, or a
    /// project folder of the person's, which it edits in place and which stays when it is deleted.
    pub enum ChatDir {
        Own = "own",
        Project = "project",
    }
}

/// A chat's two choices, kept in its snapshot (`runs.snapshot.chat`).
// @project-doc docs/domains/20261120-chats.md#chat_model
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChatPlace {
    pub with: ChatWith,
    pub dir: ChatDir,
}

impl ChatPlace {
    /// The chat a run's snapshot records; `None` for any other kind of run.
    pub fn of(snapshot: &serde_json::Value) -> Option<ChatPlace> {
        serde_json::from_value(snapshot["chat"].clone()).ok()
    }
}

/// What differs between the kinds of run. Code that would branch on a run's kind asks here, so a
/// new kind is one more arm in each of these, not another check in every module.
impl RunKind {
    /// One member in the run's main session, no board and no delivery: a chat, a Loop's session
    /// or a consolidation.
    pub fn single_session(self) -> bool {
        self != RunKind::Goal
    }

    /// Whether it pursues a goal to a delivery: it goes through the dispatch queue, has a
    /// snapshot of its members, records what it changed for the delivery, counts towards its
    /// team memory, carries on by itself after a restart, and is stopped before it
    /// is deleted.
    pub fn delivers(self) -> bool {
        self == RunKind::Goal
    }

    /// Whether the first message the person sends names it in the lists: a chat.
    pub fn titled_by_first_message(self) -> bool {
        self == RunKind::Chat
    }

    /// The folder its files sit in, in every category of Janus home (`data/<dir>/<id>`, ...).
    pub fn dir(self) -> &'static str {
        match self {
            RunKind::Goal => "goals",
            RunKind::Chat => "chats",
            RunKind::Loop => "loops",
            RunKind::Consolidation => "consolidations",
        }
    }

    /// The log of its main session's agent process.
    pub fn conversation_log(self) -> &'static str {
        match self {
            RunKind::Goal => "lead-conversation.log",
            RunKind::Chat => "chat.log",
            RunKind::Loop => "loop.log",
            RunKind::Consolidation => "consolidation.log",
        }
    }

    /// Whether the person stops and pauses it on the run page. A Loop's session is paused on its
    /// Loop and goes when the Loop is deleted.
    pub fn stopped_on_run_page(self) -> bool {
        self != RunKind::Loop
    }

    /// Whether images can be pasted into it (a consolidation takes no messages).
    pub fn takes_images(self) -> bool {
        self != RunKind::Consolidation
    }

    /// Whether its main session's agent may close while nothing happens in it, given whether a
    /// goal run still needs its lead (its goal not ended, or its collaborators at work).
    pub fn parks_when_idle(self, lead_needed: bool) -> bool {
        self.single_session() || !lead_needed
    }

    /// Whether its main session's agent closes after `idle_after` with nothing to do. A chat's
    /// stays open while the person may be looking at it: chats are limited by how many are open
    /// (`max_open_chats`) and by the seats instead.
    pub fn closes_when_idle(self) -> bool {
        self != RunKind::Chat
    }

    /// Whether a run that is not live can be brought back after it ended `previous`, or why not.
    pub fn resumable(self, previous: RunStatus) -> Result<bool, &'static str> {
        match self {
            RunKind::Chat | RunKind::Loop => Ok(previous != RunStatus::Cancelled),
            // A consolidation is one turn; a new one starts from the team's page.
            RunKind::Consolidation => Err("整理团队记忆只有一轮，结束后不能继续；可以在团队页重新整理"),
            RunKind::Goal => Ok(matches!(
                previous,
                RunStatus::Interrupted | RunStatus::Failed | RunStatus::Delivered | RunStatus::Accepted
            )),
        }
    }

    /// How the record names what Janus tells its main session about working with it, when that
    /// differs from a goal run's (`None`: the team's collaboration text).
    pub fn collaboration_label(self) -> Option<&'static str> {
        match self {
            RunKind::Loop => Some("向值班注入值班的工作方式"),
            RunKind::Consolidation => Some("向负责人注入整理团队记忆的做法"),
            RunKind::Goal | RunKind::Chat => None,
        }
    }
}

impl RunStatus {
    /// Work can still start or is in progress: the states in which a run's sessions may still
    /// write, so its data cannot be deleted out from under them.
    pub fn is_active(self) -> bool {
        matches!(self, RunStatus::Starting | RunStatus::Running)
    }

    /// Whether a pause the person set still holds once the run is in this status. A pause only
    /// keeps new work from starting, so it ends when the run leaves starting and running
    /// (delivered, failed, cancelled, interrupted), and a run that goes on afterwards (a message
    /// after its delivery, a continue) is not paused. The service's memory (`App::move_status`),
    /// the run's view (`RunInfo::move_to`) and the restart (`goes_on_after_restart`, which reads
    /// the view) all follow this one rule.
    pub fn holds_pause(self) -> bool {
        self.is_active()
    }

    /// Whether the Run may move from `self` to `to`. Repeating a state is always allowed: the
    /// scheduling loop recomputes the status on every pass.
    pub fn can_transition_to(self, to: RunStatus) -> bool {
        use RunStatus::*;
        if self == to {
            return true;
        }
        matches!(
            (self, to),
            // A queued run starts, is cancelled, or cannot start (its team is gone).
            (Queued, Starting | Cancelled | Failed)
                // One that never got set up goes back on the queue: the service stopped while it
                // was being set up, or it could not start and the person continues it.
                | (Starting | Failed, Queued)
                | (Starting, Running | Delivered | Failed | Cancelled | Interrupted)
                | (Running, Delivered | Failed | Cancelled | Interrupted)
                | (Delivered, Accepted | Running | Failed | Cancelled | Interrupted)
                // Continuing an accepted run (a new request or goal in its session) reopens it.
                | (Accepted, Running | Delivered)
                // Resuming rebuilds the run from its event log; the new driver starts running.
                | (Failed, Running)
                | (Interrupted, Running)
        )
    }
}

wire_enum! {
    /// A subtask on the shared board. These are the states the scheduler writes; the run view derives
    /// display states (`ready`, `assigned`, `verifying`, `verification_failed`, `waiting_for_input`,
    /// `waiting_for_approval`) from events (`run_view::state::SubtaskShown`), see
    /// `docs/domains/20261031-run_lifecycle.md`.
    #[derive(Default)]
    pub enum SubtaskStatus {
        #[default]
        Pending = "pending",
        Running = "running",
        /// A dependency failed; returns to `Pending` once that dependency succeeds.
        Blocked = "blocked",
        Succeeded = "succeeded",
        Failed = "failed",
        Cancelled = "cancelled",
        /// The lead dropped the subtask with `cancel`.
        SkippedByDecision = "skipped_by_decision",
    }
}

impl SubtaskStatus {
    /// What the person reads.
    pub fn label(self) -> &'static str {
        self.label_in(Lang::Zh)
    }

    /// What an agent reads, in the run's language.
    pub fn label_in(self, lang: Lang) -> &'static str {
        match self {
            SubtaskStatus::Pending => lang.pick("等待开始", "pending"),
            SubtaskStatus::Running => lang.pick("执行中", "running"),
            SubtaskStatus::Succeeded => lang.pick("已完成", "done"),
            SubtaskStatus::Failed => lang.pick("失败", "failed"),
            SubtaskStatus::Blocked => lang.pick("依赖失败", "blocked by a failed dependency"),
            SubtaskStatus::Cancelled => lang.pick("已取消", "cancelled"),
            SubtaskStatus::SkippedByDecision => lang.pick("负责人已取消", "cancelled by the lead"),
        }
    }

    /// No further work starts from this state without an explicit retry or acceptance.
    pub fn terminal(self) -> bool {
        matches!(
            self,
            SubtaskStatus::Succeeded
                | SubtaskStatus::Failed
                | SubtaskStatus::Cancelled
                | SubtaskStatus::SkippedByDecision
        )
    }

    /// A failed dependency blocks its downstream subtask.
    pub fn failed_dependency(self) -> bool {
        matches!(
            self,
            SubtaskStatus::Failed
                | SubtaskStatus::Cancelled
                | SubtaskStatus::Blocked
                | SubtaskStatus::SkippedByDecision
        )
    }

    pub fn can_transition_to(self, to: SubtaskStatus) -> bool {
        use SubtaskStatus::*;
        if self == to {
            return true;
        }
        matches!(
            (self, to),
            (Pending, Running | Blocked | Cancelled | SkippedByDecision)
                | (Running, Pending | Succeeded | Failed | Cancelled | SkippedByDecision)
                | (Blocked, Pending | Cancelled | SkippedByDecision)
                // The lead's retry (subtask.reopened) reopens failed and cancelled subtasks, and a
                // finished one it sends back for rework, together with the verifications of it.
                | (Succeeded, Pending)
                | (Failed, Pending | Succeeded | SkippedByDecision)
                | (Cancelled, Pending | SkippedByDecision)
                | (SkippedByDecision, Pending)
        )
    }

    /// The status a subtask's event leaves it in, as the scheduler set it when it wrote the event;
    /// `None` for an event that does not change it. Recovery and the app's view both read a
    /// subtask's status this way, so a restart and a replay agree with the run as it went.
    pub fn after(kind: EventKind) -> Option<SubtaskStatus> {
        match kind {
            EventKind::SubtaskSucceeded => Some(SubtaskStatus::Succeeded),
            EventKind::SubtaskFailed => Some(SubtaskStatus::Failed),
            EventKind::SubtaskBlocked => Some(SubtaskStatus::Blocked),
            EventKind::SubtaskSkippedByDecision => Some(SubtaskStatus::SkippedByDecision),
            EventKind::SubtaskUnblocked | EventKind::SubtaskReopened => Some(SubtaskStatus::Pending),
            _ => None,
        }
    }
}

wire_enum! {
    /// One ACP attempt, as the `attempts` table records it.
    #[derive(Default)]
    pub enum AttemptStatus {
        #[default]
        Starting = "starting",
        Running = "running",
        Succeeded = "succeeded",
        Failed = "failed",
        Cancelled = "cancelled",
        /// The orchestrator restarted while the attempt was open.
        Interrupted = "interrupted",
    }
}

wire_enum! {
    /// A person's action claimed by its `commandId`, as the `commands` table records it.
    pub enum CommandState {
        /// Claimed; the action is being carried out.
        Running = "running",
        /// The action took effect.
        Done = "done",
        /// The service stopped while the action was running: whether it took effect is not known.
        Interrupted = "interrupted",
    }
}

wire_enum! {
    /// What an agent's session is doing, as `member.status` events report it. The app maps unknown
    /// values to `idle`, but this is the complete set Janus emits.
    #[derive(Default)]
    pub enum MemberStatus {
        #[default]
        Idle = "idle",
        Thinking = "thinking",
        Coordinating = "coordinating",
        ReadingFiles = "reading_files",
        Editing = "editing",
        RunningTool = "running_tool",
        RunningTest = "running_test",
        WaitingForInput = "waiting_for_input",
        WaitingForMember = "waiting_for_member",
        WaitingForApproval = "waiting_for_approval",
        /// Every seat for an agent process is taken (`seats`).
        WaitingForSeat = "waiting_for_seat",
        Error = "error",
    }
}

impl MemberStatus {
    /// What an agent reads, in the run's language.
    pub fn label_in(self, lang: Lang) -> &'static str {
        match self {
            MemberStatus::Idle => lang.pick("空闲", "idle"),
            MemberStatus::Thinking => lang.pick("思考中", "thinking"),
            MemberStatus::Coordinating => lang.pick("协调中", "coordinating"),
            MemberStatus::ReadingFiles => lang.pick("读取文件", "reading files"),
            MemberStatus::Editing => lang.pick("修改文件", "editing files"),
            MemberStatus::RunningTool => lang.pick("调用工具", "calling a tool"),
            MemberStatus::RunningTest => lang.pick("运行测试", "running tests"),
            MemberStatus::WaitingForInput => lang.pick("等待输入", "waiting for input"),
            MemberStatus::WaitingForMember => lang.pick("等待协作者", "waiting for a collaborator"),
            MemberStatus::WaitingForApproval => lang.pick("等待用户审批", "waiting for the user's approval"),
            MemberStatus::WaitingForSeat => lang.pick("等空位", "waiting for a free seat"),
            MemberStatus::Error => lang.pick("出错", "error"),
        }
    }
}

wire_enum! {
    /// How a delivery's result reached the person's branch, for the app (`run.delivered`
    /// `merge.state`).
    // @project-doc docs/interfaces/20261031-events.md#event_types
    pub enum MergeState {
        /// On the branch now.
        Merged = "merged",
        /// Nothing new since the last merge-back.
        Nothing = "nothing",
        /// Something that takes judgement (a conflict, the person's uncommitted changes in the
        /// way) that the lead is dealing with now.
        Resolving = "resolving",
        /// The same stop again after the lead's turn: the person tells the lead what to do, or
        /// accepts to hand it back.
        Conflict = "conflict",
        /// Nobody in the run can deal with it (the worktree or the repository gone).
        Blocked = "blocked",
        /// Not a Git repository: the run changed the person's folder directly.
        InPlace = "in_place",
    }
}

wire_enum! {
    /// Why an agent ended a turn before it was done, when the person should hear of it
    /// (`turn.stopped`, `data.reason`): the ACP `stopReason`s besides `end_turn` and `cancelled`.
    pub enum StopReason {
        /// The reply ran into the model's output limit.
        MaxTokens = "max_tokens",
        /// The turn ran into the agent's limit of model requests.
        MaxTurnRequests = "max_turn_requests",
        /// The agent refused to go on.
        Refusal = "refusal",
    }
}

wire_enum! {
    /// What Janus itself says in a `member.status` event (`data.note`), so the conversation shows
    /// it in the reader's language; an agent's own status has none and keeps its words.
    pub enum StatusNote {
        GoalStarted = "goal_started",
        /// The lead's session came back after an interruption: loaded, or opened anew.
        GoalResumed = "goal_resumed",
        GoalReopened = "goal_reopened",
        ChatStarted = "chat_started",
        ChatResumed = "chat_resumed",
        /// A new session that is given the conversation so far.
        ChatReopened = "chat_reopened",
        ChatContinued = "chat_continued",
        /// A chat's session is open and the person writes first.
        SessionOpen = "session_open",
        GoalDone = "goal_done",
        TurnOver = "turn_over",
        /// The turn is over while the person has taken over the session.
        TurnOverTakenOver = "turn_over_taken_over",
        /// Every agent seat is taken (`data.seats` of them).
        SeatsFull = "seats_full",
    }
}

impl StatusNote {
    /// The note in `lang`; `seats` is how many agents may run at once, for `SeatsFull`.
    pub fn text(self, lang: Lang, seats: u64) -> String {
        match self {
            StatusNote::GoalStarted => lang.pick("开始推进目标", "Working on the goal").into(),
            StatusNote::GoalResumed => lang
                .pick("恢复了原来的会话，从中断处继续推进目标", "Picked up its session again, going on with the goal")
                .into(),
            StatusNote::GoalReopened => {
                lang.pick("新开会话，从中断处继续推进目标", "Opened a new session, going on with the goal").into()
            }
            StatusNote::ChatStarted => lang.pick("开始对话", "Chat started").into(),
            StatusNote::ChatResumed => lang.pick("恢复了之前的会话", "Picked up the earlier session").into(),
            StatusNote::ChatReopened => {
                lang.pick("新开会话，带上之前的对话", "Opened a new session with the conversation so far").into()
            }
            StatusNote::ChatContinued => lang.pick("继续之前的对话", "Going on with the conversation").into(),
            StatusNote::SessionOpen => {
                lang.pick("会话已打开，等待你的消息", "Session open, waiting for your message").into()
            }
            StatusNote::GoalDone => {
                lang.pick("目标已完成，可以继续对话或设置新的目标", "Goal done: keep talking or set a new goal").into()
            }
            StatusNote::TurnOver => {
                lang.pick("这一轮已结束，等待你的消息", "This turn is over, waiting for your message").into()
            }
            StatusNote::TurnOverTakenOver => lang
                .pick(
                    "这一轮已结束，等待你的消息（人工接管中）",
                    "This turn is over, waiting for your message (taken over)",
                )
                .into(),
            StatusNote::SeatsFull => match lang {
                Lang::Zh => format!("同时开着的 Agent 已满（{seats} 个），等空位"),
                Lang::En => format!("All {seats} agent seats are taken, waiting for one"),
            },
        }
    }
}

wire_enum! {
    /// Why a run failed (`run.failed`'s `reason`), so each reader words it in their language.
    pub enum RunFailure {
        /// It left the queue and could not start.
        NotStarted = "not_started",
        /// The lead's goal stopped on an error.
        Failed = "failed",
        /// A conversation's session ended (a chat, a Loop's session): the next message reopens it.
        SessionEnded = "session_ended",
    }
}

impl RunFailure {
    /// The reason of a `run.failed` event's data; a failure that names none is the plain one.
    pub fn of(d: &serde_json::Value) -> RunFailure {
        d["reason"].as_str().and_then(RunFailure::parse).unwrap_or(RunFailure::Failed)
    }

    /// The failure in `lang`, with the error that caused it.
    pub fn text(self, lang: Lang, error: &str) -> String {
        match (self, lang) {
            (RunFailure::NotStarted, Lang::Zh) => format!("任务没能开始：{error}"),
            (RunFailure::NotStarted, Lang::En) => format!("The run could not start: {error}"),
            (RunFailure::Failed, Lang::Zh) => format!("任务失败：{error}"),
            (RunFailure::Failed, Lang::En) => format!("The run failed: {error}"),
            (RunFailure::SessionEnded, Lang::Zh) => format!("对话的会话结束了：{error}。再发一条消息会重新打开会话"),
            (RunFailure::SessionEnded, Lang::En) => {
                format!("The conversation's session ended: {error}. Sending another message opens it again")
            }
        }
    }
}

wire_enum! {
    /// The colour a status is drawn in; the text says the same.
    pub enum Tone {
        Gray = "gray",
        Blue = "blue",
        Green = "green",
        Amber = "amber",
        Red = "red",
        Violet = "violet",
    }
}

/// A status in a word or two, and its colour.
#[derive(Clone, Debug, Serialize)]
pub struct Pill {
    pub text: String,
    pub tone: Tone,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An agent can tell every phase and every subtask status apart by its words, in either
    /// language.
    #[test]
    fn each_phase_and_status_reads_its_own_words() {
        for lang in [Lang::Zh, Lang::En] {
            let phases: std::collections::HashSet<_> = MemberStatus::ALL.iter().map(|p| p.label_in(lang)).collect();
            assert_eq!(phases.len(), MemberStatus::ALL.len(), "{phases:?}");
            let statuses: std::collections::HashSet<_> = SubtaskStatus::ALL.iter().map(|s| s.label_in(lang)).collect();
            assert_eq!(statuses.len(), SubtaskStatus::ALL.len(), "{statuses:?}");
        }
        assert_eq!(MemberStatus::WaitingForSeat.label_in(Lang::En), "waiting for a free seat");
        assert_eq!(SubtaskStatus::Blocked.label(), "依赖失败");
    }

    #[test]
    fn a_failed_run_is_worded_from_its_reason() {
        let d = serde_json::json!({ "reason": "session_ended", "error": "进程退出" });
        assert_eq!(RunFailure::of(&d), RunFailure::SessionEnded);
        assert_eq!(
            RunFailure::of(&d).text(Lang::Zh, "进程退出"),
            "对话的会话结束了：进程退出。再发一条消息会重新打开会话"
        );
        assert_eq!(RunFailure::NotStarted.text(Lang::En, "no team"), "The run could not start: no team");
        // One that names no reason, or one Janus does not know, is the plain failure.
        assert_eq!(RunFailure::of(&serde_json::json!({ "error": "x" })), RunFailure::Failed);
        assert_eq!(RunFailure::of(&serde_json::json!({ "reason": "odd" })), RunFailure::Failed);
    }

    #[test]
    fn every_state_keeps_its_wire_name() {
        for (s, name) in [
            (RunStatus::Queued, "queued"),
            (RunStatus::Starting, "starting"),
            (RunStatus::Running, "running"),
            (RunStatus::Delivered, "delivered"),
            (RunStatus::Accepted, "accepted"),
            (RunStatus::Cancelled, "cancelled"),
            (RunStatus::Failed, "failed"),
            (RunStatus::Interrupted, "interrupted"),
        ] {
            assert_eq!(s.as_str(), name);
            assert_eq!(serde_json::to_string(&s).unwrap(), format!("\"{name}\""));
            assert_eq!(serde_json::from_str::<RunStatus>(&format!("\"{name}\"")).unwrap(), s);
        }
        for (s, name) in [
            (SubtaskStatus::Pending, "pending"),
            (SubtaskStatus::Running, "running"),
            (SubtaskStatus::Blocked, "blocked"),
            (SubtaskStatus::Succeeded, "succeeded"),
            (SubtaskStatus::Failed, "failed"),
            (SubtaskStatus::Cancelled, "cancelled"),
            (SubtaskStatus::SkippedByDecision, "skipped_by_decision"),
        ] {
            assert_eq!(s.as_str(), name);
            assert_eq!(serde_json::to_string(&s).unwrap(), format!("\"{name}\""));
        }
    }

    #[test]
    fn run_states_only_move_where_the_lifecycle_allows() {
        assert!(RunStatus::Starting.can_transition_to(RunStatus::Running));
        assert!(RunStatus::Queued.can_transition_to(RunStatus::Starting));
        assert!(!RunStatus::Queued.can_transition_to(RunStatus::Running), "a queued run goes through starting");
        assert!(!RunStatus::Queued.is_active(), "nothing of a queued run is working yet");
        assert!(RunStatus::Running.can_transition_to(RunStatus::Delivered));
        assert!(RunStatus::Delivered.can_transition_to(RunStatus::Accepted));
        assert!(RunStatus::Delivered.can_transition_to(RunStatus::Running), "a retry reopens delivery");
        assert!(!RunStatus::Cancelled.can_transition_to(RunStatus::Running));
        assert!(RunStatus::Accepted.can_transition_to(RunStatus::Delivered), "a new goal delivers again");
        assert!(RunStatus::Accepted.can_transition_to(RunStatus::Running), "new work reopens it");
        assert!(!RunStatus::Starting.can_transition_to(RunStatus::Accepted));
        // Only a delivered run is accepted.
        assert!(!RunStatus::Running.can_transition_to(RunStatus::Accepted));
        assert!(
            [RunStatus::Cancelled, RunStatus::Interrupted, RunStatus::Failed]
                .iter()
                .all(|to| !RunStatus::Accepted.can_transition_to(*to))
        );
        assert!(RunStatus::Running.can_transition_to(RunStatus::Running));
        // Only these states still have work that could write to the run.
        assert!(RunStatus::Starting.is_active() && RunStatus::Running.is_active());
        assert!(
            ![
                RunStatus::Delivered,
                RunStatus::Accepted,
                RunStatus::Cancelled,
                RunStatus::Failed,
                RunStatus::Interrupted,
            ]
            .iter()
            .any(|s| s.is_active())
        );
    }

    #[test]
    fn subtask_states_only_move_where_the_scheduler_allows() {
        assert!(SubtaskStatus::Pending.can_transition_to(SubtaskStatus::Running));
        assert!(SubtaskStatus::Pending.can_transition_to(SubtaskStatus::Blocked));
        assert!(SubtaskStatus::Blocked.can_transition_to(SubtaskStatus::Pending));
        assert!(SubtaskStatus::Running.can_transition_to(SubtaskStatus::Succeeded));
        assert!(SubtaskStatus::Running.can_transition_to(SubtaskStatus::Failed));
        assert!(SubtaskStatus::Failed.can_transition_to(SubtaskStatus::Pending), "the lead retries it");
        assert!(SubtaskStatus::Failed.can_transition_to(SubtaskStatus::Succeeded), "the lead accepts it");
        assert!(
            SubtaskStatus::Succeeded.can_transition_to(SubtaskStatus::Pending),
            "the lead sends it back for rework"
        );
        assert!(!SubtaskStatus::Succeeded.can_transition_to(SubtaskStatus::Running));
        assert!(!SubtaskStatus::Succeeded.can_transition_to(SubtaskStatus::Failed));
        assert!(!SubtaskStatus::Pending.can_transition_to(SubtaskStatus::Succeeded));
        assert!(!SubtaskStatus::Blocked.terminal());
        assert!(SubtaskStatus::Failed.terminal());
        assert!(SubtaskStatus::Failed.failed_dependency());
    }
}
