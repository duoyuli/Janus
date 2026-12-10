//! What happened, as the event log names it (`events.type`). Every event Janus writes has one of
//! these kinds, and code that looks for an event asks by kind, never by spelling it out. The log
//! keeps the kind as text: a run recorded by an earlier Janus may hold kinds this one no longer
//! writes, and those read back as `EventKind::Unknown` from `Event::kind`.
// @project-doc docs/interfaces/20261031-events.md#event_types

use crate::base::wire::wire_enum;

wire_enum! {
    /// The kind of an event, grouped as the events document lists them.
    pub enum EventKind {
        /// A kind an earlier Janus wrote and this one no longer does, as `Event::kind` reads it
        /// back. Janus never writes it.
        Unknown = "unknown",
        // Run
        RunQueued = "run.queued",
        RunStarting = "run.starting",
        RunRequeued = "run.requeued",
        RunCreated = "run.created",
        RunDelivered = "run.delivered",
        RunAccepted = "run.accepted",
        RunMerged = "run.merged",
        RunMergeTarget = "run.merge_target",
        RunMergeHandedBack = "run.merge_handed_back",
        RunFailed = "run.failed",
        RunCancelled = "run.cancelled",
        RunInterrupted = "run.interrupted",
        RunRecovered = "run.recovered",
        RunPaused = "run.paused",
        RunResumed = "run.resumed",
        // Team Loops
        LoopWoke = "loop.woke",
        LoopSlept = "loop.slept",
        LoopScheduled = "loop.scheduled",
        LoopNextWake = "loop.next_wake",
        LoopDispatchEnded = "loop.dispatch_ended",
        LoopMoved = "loop.moved",
        LoopTouched = "loop.touched",
        LoopFailed = "loop.failed",
        LoopPaused = "loop.paused",
        LoopResumed = "loop.resumed",
        // Team memory
        MemoryRemembered = "memory.remembered",
        MemoryRecalled = "memory.recalled",
        MemoryForgotten = "memory.forgotten",
        MemoryConsolidated = "memory.consolidated",
        MemoryUndone = "memory.undone",
        // The lead and its goal
        GoalStatus = "goal.status",
        LeadFailed = "lead.failed",
        SkillUsed = "skill.used",
        McpRouted = "mcp.routed",
        LeadRouted = "lead.routed",
        LeadEdited = "lead.edited",
        LeadStalled = "lead.stalled",
        OrchestrationAccepted = "orchestration.accepted",
        OrchestrationRejected = "orchestration.rejected",
        BoardPosted = "board.posted",
        // Subtasks and attempts
        SubtaskAssigned = "subtask.assigned",
        SubtaskReady = "subtask.ready",
        AttemptLaunchRequested = "attempt.launch_requested",
        AttemptStarted = "attempt.started",
        ContextHandoff = "context.handoff",
        ResultAmended = "result.amended",
        ResultSubmitted = "result.submitted",
        OutputCreated = "output.created",
        AttemptFailed = "attempt.failed",
        AttemptLateResult = "attempt.late_result",
        SubtaskRetryScheduled = "subtask.retry_scheduled",
        SubtaskSucceeded = "subtask.succeeded",
        SubtaskFailed = "subtask.failed",
        SubtaskBlocked = "subtask.blocked",
        /// A blocked subtask waits again: none of its dependencies is failed any more.
        SubtaskUnblocked = "subtask.unblocked",
        SubtaskStalled = "subtask.stalled",
        SubtaskConflict = "subtask.conflict",
        SubtaskSplitRequested = "subtask.split_requested",
        SubtaskSkippedByDecision = "subtask.skipped_by_decision",
        SubtaskReopened = "subtask.reopened",
        // Verification
        VerificationStarted = "verification.started",
        VerificationPassed = "verification.passed",
        VerificationFailed = "verification.failed",
        // Sessions
        MemberStatus = "member.status",
        MemberMessage = "member.message",
        SessionPrompt = "session.prompt",
        ToolCall = "tool.call",
        ToolStarted = "tool.started",
        MemberThought = "member.thought",
        MemberPlan = "member.plan",
        SessionControls = "session.controls",
        SessionControl = "session.control",
        SessionCommands = "session.commands",
        SessionUsage = "session.usage",
        ToolCompleted = "tool.completed",
        UserMessage = "user.message",
        MessageRouted = "message.routed",
        MessageDelivered = "message.delivered",
        MessageRetracted = "message.retracted",
        SessionParked = "session.parked",
        SessionInterrupted = "session.interrupted",
        /// The agent ended a turn short of done (`StopReason`).
        TurnStopped = "turn.stopped",
        /// A notice the agent put in front of the person (ACP `notice`).
        SessionNotice = "session.notice",
        /// The person took over the session (`takeOver`): the agent waits for them after each turn.
        SessionTakenOver = "session.taken_over",
        /// The person handed the session back (`handBack`): the agent goes on by itself.
        SessionHandedBack = "session.handed_back",
        // Requests that wait on someone
        QuestionAsked = "question.asked",
        QuestionEscalated = "question.escalated",
        QuestionAnswered = "question.answered",
        AnswerDelivered = "answer.delivered",
        ApprovalRequested = "approval.requested",
        ApprovalGranted = "approval.granted",
        ApprovalDenied = "approval.denied",
        InputRequested = "input.requested",
        InputAnswered = "input.answered",
        DecisionWithdrawn = "decision.withdrawn",
        // Digital employees a chat proposes (`propose_employees`) and what the person did with them
        EmployeesProposed = "employees.proposed",
        EmployeesCreated = "employees.created",
        EmployeesDeclined = "employees.declined",
        // Pages an agent published for the person (`publish_artifact`)
        ArtifactPublished = "artifact.published",
    }
}

wire_enum! {
    /// The audit log's filters (besides 「全部」): which one an event shows under.
    pub enum AuditCategory {
        Subtasks = "subtasks",
        Messages = "messages",
        Outputs = "outputs",
        Decisions = "decisions",
        Progress = "progress",
    }
}

wire_enum! {
    /// What an output is (`outputs.kind`, `output.created` `data.kind`).
    pub enum OutputKind {
        /// A subtask's final reply in a turn.
        Report = "report",
        /// What a subtask changed in its attempt.
        SubtaskChanges = "subtask_changes",
        /// What the whole run changed that is not back on its source yet.
        RunChanges = "run_changes",
    }
}

impl OutputKind {
    /// A diff, of a subtask's attempt or of the whole run, as opposed to a report.
    pub fn is_diff(self) -> bool {
        matches!(self, OutputKind::SubtaskChanges | OutputKind::RunChanges)
    }
}

wire_enum! {
    /// Why an ended subtask runs again, as `subtask.reopened` records it (`data.reason`).
    pub enum ReopenReason {
        /// The lead's `retry`.
        LeadRetry = "lead.retry",
        /// Dropped only because an upstream subtask was cancelled; it comes back with that subtask's retry.
        UpstreamRetry = "upstream.retry",
        /// A verification whose target the lead retried: its verdict was about the old result.
        TargetReworked = "target.reworked",
    }
}

wire_enum! {
    /// What ended the session a subtask's new attempt goes back into, as `attempt.started` records
    /// it (`data.brokeOff`).
    pub enum BrokeOffKind {
        /// The orchestrator restarted while the attempt was working.
        Restart = "restart",
        /// The attempt failed.
        Failure = "failure",
    }
}

wire_enum! {
    /// What a prompt Janus records for a session is (`session.prompt`, `data.channel`): a part of
    /// the system layer, or a prompt sent into the session and why.
    pub enum PromptChannel {
        /// System layer: Janus's collaboration text (`*_collaboration`), how to work with Janus and
        /// the other members. A goal's, a Loop's and a consolidation's sessions get it; a chat does not.
        Collaboration = "collaboration",
        /// System layer: a reopened chat's recent exchanges.
        History = "history",
        /// System layer: the digital employee's own standing instructions.
        Instructions = "instructions",
        /// `/goal <goal>`.
        Goal = "goal",
        /// What comes next in the lead's session: the person's message, or messages that waited.
        Followup = "followup",
        /// Board entries pushed into the lead's running turn.
        Board = "board",
        /// Janus asks a lead whose goal does not settle whether it is done.
        GoalCheck = "goal_check",
        /// The lead's own session loaded again after a restart: what happened meanwhile.
        Resume = "resume",
        /// A collaborator whose turn ended without handing anything in, reminded to hand in.
        Fix = "fix",
    }
}

impl PromptChannel {
    /// A part of the system layer, not a prompt sent into a turn.
    pub fn in_system_layer(self) -> bool {
        matches!(self, PromptChannel::Collaboration | PromptChannel::History | PromptChannel::Instructions)
    }

    /// The channel `session.prompt` data names, if it names one Janus knows.
    pub fn of(d: &serde_json::Value) -> Option<PromptChannel> {
        d["channel"].as_str().and_then(PromptChannel::parse)
    }
}

wire_enum! {
    /// How a sent message goes into a session: `pending` on the message as it is sent
    /// (`user.message`), then how a session took it (`message.routed`, `data.delivery`).
    pub enum Delivery {
        /// Sent; no session has taken it yet.
        Pending = "pending",
        /// Joined the running turn.
        Steer = "steer",
        /// Waits for the running turn to end.
        Queued = "queued",
        /// Stopped the running turn and goes in right after it.
        Interrupt = "interrupt",
        /// A turn of its own.
        Prompt = "prompt",
        /// Left for the agent's next session.
        Next = "next",
    }
}

wire_enum! {
    /// Why a subtask failed (`subtask.failed` `data.reason`): which way it went to the lead.
    pub enum FailReason {
        /// Its result did not pass the acceptance check: another attempt would hand in the same.
        Verification = "verification",
        /// The agent ended without handing in a result, or kept asking: trying again in the
        /// same session would end the same way.
        NoResult = "no_result",
        /// Its attempts broke off (the process, the connection, the provider) until none were left.
        Attempts = "attempts",
    }
}

wire_enum! {
    /// What the scheduler does after a failed attempt (`attempt.failed` `data.next`), decided with
    /// the subtask's state so that readers of the log need not guess.
    pub enum AfterAttempt {
        /// Another attempt follows.
        Retry = "retry",
        /// The subtask failed: no attempts are left, or its result did not pass; the lead decides.
        Failed = "failed",
    }
}

wire_enum! {
    /// What a collaborator's `board_post` is (`board.posted` `data.kind`).
    #[derive(Default)]
    pub enum BoardPostKind {
        #[default]
        Progress = "progress",
        Note = "note",
    }
}

impl BoardPostKind {
    /// What a post's `data.kind` says, progress when it says nothing Janus knows.
    pub fn of(data: &serde_json::Value) -> BoardPostKind {
        data["kind"].as_str().and_then(BoardPostKind::parse).unwrap_or_default()
    }

    pub fn label(self, lang: crate::base::lang::Lang) -> &'static str {
        match self {
            BoardPostKind::Note => lang.pick("备注", "Note"),
            BoardPostKind::Progress => lang.pick("进展", "Progress"),
        }
    }
}

impl EventKind {
    /// What answers or withdraws a request (`data.key`): a question, an approval or a form.
    pub const SETTLES_REQUEST: [EventKind; 5] = [
        EventKind::QuestionAnswered,
        EventKind::ApprovalGranted,
        EventKind::ApprovalDenied,
        EventKind::InputAnswered,
        EventKind::DecisionWithdrawn,
    ];

    /// The audit log's filter that shows this kind (`GET /api/meta` gives every kind's, so the
    /// clients filter the log the same way).
    // @project-doc docs/architecture/20261206-macos_screens.md#run_page
    pub fn audit_category(self) -> AuditCategory {
        use EventKind::*;
        let family = self.as_str().split('.').next().unwrap_or("");
        if matches!(
            self,
            QuestionAnswered
                | InputAnswered
                | ApprovalGranted
                | ApprovalDenied
                | RunAccepted
                | RunMerged
                | RunMergeTarget
                | RunPaused
                | RunResumed
                | RunCancelled
        ) {
            AuditCategory::Decisions
        } else if matches!(family, "question" | "answer" | "session")
            || matches!(self, ApprovalRequested | InputRequested | UserMessage | MessageDelivered | MessageRetracted)
        {
            AuditCategory::Messages
        } else if matches!(self, MemberMessage | TurnStopped) {
            AuditCategory::Progress
        } else if family == "output" || self == ContextHandoff {
            AuditCategory::Outputs
        } else if family == "tool" || self == MemberStatus {
            AuditCategory::Progress
        } else {
            AuditCategory::Subtasks
        }
    }

    /// An agent did something in the run: spoke, called a tool, handed in a result or put
    /// subtasks on the board. Opening a session, Janus's own notes and usage readings are not work.
    pub fn is_agent_progress(self) -> bool {
        matches!(
            self,
            EventKind::MemberMessage
                | EventKind::ToolCall
                | EventKind::ResultSubmitted
                | EventKind::OrchestrationAccepted
                | EventKind::SubtaskSucceeded
        )
    }
}

impl PromptChannel {
    /// A prompt in the lead's session: a slash command starts a goal, anything else follows up.
    pub(crate) fn of_lead_prompt(prompt: &str) -> PromptChannel {
        if crate::agent::session::goal_settle::starts_goal(prompt) {
            PromptChannel::Goal
        } else {
            PromptChannel::Followup
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            PromptChannel::Goal => "向负责人发送目标提示",
            PromptChannel::Followup => "向负责人发送继续提示",
            PromptChannel::Board => "把看板上需要处理的消息推给负责人",
            PromptChannel::GoalCheck => "问负责人目标是否已经完成",
            PromptChannel::Resume => "告诉负责人编排器重启过，接着推进目标",
            PromptChannel::Fix => "提醒 Agent 交结果",
            // Recorded by `record_system`, which names them by what it put in.
            PromptChannel::Collaboration | PromptChannel::History | PromptChannel::Instructions => {
                "向 Agent 注入系统层"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each kind shows under the filter the audit log has always put it under.
    #[test]
    fn audit_categories() {
        let cases = [
            ("question.answered", "decisions"),
            ("input.answered", "decisions"),
            ("approval.granted", "decisions"),
            ("approval.denied", "decisions"),
            ("run.accepted", "decisions"),
            ("run.merged", "decisions"),
            ("run.merge_target", "decisions"),
            ("run.paused", "decisions"),
            ("run.resumed", "decisions"),
            ("run.cancelled", "decisions"),
            ("question.asked", "messages"),
            ("question.escalated", "messages"),
            ("approval.requested", "messages"),
            ("input.requested", "messages"),
            ("answer.delivered", "messages"),
            ("user.message", "messages"),
            ("message.delivered", "messages"),
            ("message.retracted", "messages"),
            ("session.taken_over", "messages"),
            ("session.prompt", "messages"),
            ("session.usage", "messages"),
            ("member.message", "progress"),
            ("member.status", "progress"),
            ("tool.call", "progress"),
            ("tool.completed", "progress"),
            ("output.created", "outputs"),
            ("context.handoff", "outputs"),
            ("subtask.succeeded", "subtasks"),
            ("attempt.started", "subtasks"),
            ("run.created", "subtasks"),
            ("message.routed", "subtasks"),
            ("run.delivered", "subtasks"),
        ];
        for (kind, category) in cases {
            let k = EventKind::parse(kind).unwrap_or_else(|| panic!("{kind} is a kind"));
            assert_eq!(k.audit_category().as_str(), category, "{kind}");
        }
    }
}
