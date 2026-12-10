//! What a session reports of itself: what its agent is doing (`member.status`), why a turn
//! stopped short, and Janus's own notes on it.

use crate::base::lang::Lang;
use crate::base::wire::wire_enum;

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
