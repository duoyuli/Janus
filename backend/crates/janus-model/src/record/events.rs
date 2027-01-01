//! What happened, as a record's event log names it (`events.type`). Every event Janus writes has one of
//! these kinds, and code that looks for an event asks by kind, never by spelling it out. The log
//! keeps the kind as text: a run recorded by an earlier Janus may hold kinds this one no longer
//! writes, and those read back as `EventKind::Unknown` from `Event::kind`.

use janus_base::wire_enum;

wire_enum! {
    /// The kind of an event. A new one, or a change to what one holds, is read in the app's
    /// `EventKind` (`frontend/macos/Sources/JanusWire/EventKind.swift`), the view's fold
    /// (`janus_view::Fold`), the lead's board (`janus_runs::board::entries`), bringing a run back
    /// (`janus_runs::orchestrator::recovery`) and `audit_category`, which files a kind it does not
    /// name under the subtasks. New `session.usage` fields go into `janus_agents::usage` and
    /// `testdata/usage_cases.json`. The compiler asks for none of them.
    // @project-doc docs/interfaces/20261031-events.md#event_types
    pub enum EventKind {
        /// A kind an earlier Janus wrote and this one no longer does, as `Event::kind` reads it
        /// back. Janus never writes it.
        Unknown = "unknown",
        // Run
        RunQueued = "run.queued",
        RunStarting = "run.starting",
        RunRequeued = "run.requeued",
        /// A queued goal run has waited `wait_notice_after` without starting: told once per spell
        /// on the queue (`Runs::watch_queue`).
        RunQueueWaited = "run.queue_waited",
        RunCreated = "run.created",
        RunDelivered = "run.delivered",
        RunMerged = "run.merged",
        /// The person asked for the result on a branch, and it goes there with the next delivery:
        /// the lead changed it since, or bringing it stopped on something the lead resolves first.
        RunMergeAsked = "run.merge_asked",
        RunMergeTarget = "run.merge_target",
        RunMergeHandedBack = "run.merge_handed_back",
        /// The person gave a goal run or a chat its title (`rename`): its goal or its first message no
        /// longer names it.
        RunRenamed = "run.renamed",
        /// A temporary chat was put in a project: from here on it works in the project's folder.
        /// What a chat's copy of the person's repository has that their branch does not, found to have
        /// changed after a turn or once the branch moved (`ChatChanges`).
        ChatChanges = "chat.changes",
        RunInProject = "run.in_project",
        /// Others were brought into a chat: from here on it is a goal run, its lead going on from
        /// what was said.
        RunCrew = "run.crew",
        /// The person changed the team of a goal run (`crew::CrewChanged`).
        RunCrewChanged = "run.crew_changed",
        /// The lead's round was about to be delivered with subtasks left undone (`critique::Undone`):
        /// Janus told it and holds the delivery for its next turn, once for all but what is to
        /// follow a fix, told for each fix.
        RunDeliveryHeld = "run.delivery_held",
        RunFailed = "run.failed",
        RunCancelled = "run.cancelled",
        /// What a run went on to do after its delivery was stopped, all of it; what it delivered stands.
        RunRoundStopped = "run.round_stopped",
        RunInterrupted = "run.interrupted",
        RunRecovered = "run.recovered",
        RunPaused = "run.paused",
        RunResumed = "run.resumed",
        // Project Loops
        LoopWoke = "loop.woke",
        LoopSlept = "loop.slept",
        LoopScheduled = "loop.scheduled",
        LoopNextWake = "loop.next_wake",
        LoopDispatchEnded = "loop.dispatch_ended",
        LoopMoved = "loop.moved",
        /// Someone else watches from now on, the one who does was set up another way, or what it
        /// dispatches changed: its next session opens anew.
        LoopHandedOver = "loop.handed_over",
        /// The one who watches was set to another model or effort, or has other things from the
        /// library: its session goes on with it.
        LoopRetuned = "loop.retuned",
        LoopTouched = "loop.touched",
        LoopFailed = "loop.failed",
        LoopPaused = "loop.paused",
        LoopResumed = "loop.resumed",
        // Project memory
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
        // Finding fault with the work, and what was found (`run::critique`, `run::issues`)
        /// Janus put a critique on the board.
        CritiqueOpened = "critique.opened",
        /// The rounds changed the work: the lead writes its conclusion again.
        CritiqueSettled = "critique.settled",
        IssueRaised = "issue.raised",
        IssueResolved = "issue.resolved",
        /// A critique wants a gap closed that whoever did the work reported.
        IssueRequired = "issue.required",
        /// The lead says why an issue stays as it is.
        IssueDeclined = "issue.declined",
        /// What a critique left to fix went to whoever did it.
        IssueSentBack = "issue.sent_back",
        /// The work was changed because of issues, and nobody looked at it since.
        IssueReworked = "issue.reworked",
        // Sessions
        MemberStatus = "member.status",
        /// A goal run's session has waited `wait_notice_after` for an agent seat, or (`resolved`)
        /// got one after that (`Sessions::take_seat`).
        MemberSeatWaited = "member.seat_waited",
        MemberMessage = "member.message",
        /// What Janus sent a session (`PromptChannel`). One without data is no prompt: the agent
        /// refused a `/goal`, and the text says why.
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
        /// The agent handed work to one of its own (`janus_session::subagents`): what it is called, and how all
        /// it does is read back from the agent. Nobody of the team.
        SubagentSpawned = "subagent.spawned",
        /// How that one ended, and what it said at the end (`data.id`, the newest `subagent.spawned` of it).
        SubagentEnded = "subagent.ended",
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
        /// The agent began a turn by itself, one of its background commands being done: nobody's words
        /// opened it.
        TurnBegan = "turn.began",
        /// A command of a chat's agent goes on in the background, and is over (`HowEnded`); what it
        /// writes meanwhile only goes out live.
        BackgroundStarted = "background.started",
        BackgroundEnded = "background.ended",
        /// The agent tries a failed model request again by itself (`data.step`, `data.reason`), or no
        /// longer does (`data.over`).
        SessionRetrying = "session.retrying",
        /// The agent makes room in its context: how far it is (`Compaction`).
        SessionCompaction = "session.compaction",
        /// The person took over the session (`takeOver`): the agent waits for them after each turn.
        SessionTakenOver = "session.taken_over",
        /// The person handed the session back (`handBack`): the agent goes on by itself.
        SessionHandedBack = "session.handed_back",
        /// A member that changed Agents opened its session there: the same one goes on, or a new
        /// one was told where things stand (`quota::Moved`).
        SessionMoved = "session.moved",
        /// A member went on in a new session, its agent unable to go back into the earlier one
        /// (`replaced::Replaced`).
        SessionReplaced = "session.replaced",
        /// The agent was to forget the message the person took back: its session goes on as if it had not been sent,
        /// or it did not manage to (`data.done`).
        SessionRewind = "session.rewind",
        // Requests that wait on someone
        QuestionAsked = "question.asked",
        /// A question for the person. One Janus passes on from a collaborator has only its key and
        /// reason: what it asks is in the `question.asked` of that key. The lead's own carries the
        /// question and its options. One that goes first to whoever dispatched the run names them
        /// (`FirstAsked`).
        QuestionEscalated = "question.escalated",
        /// A question or an approval that went first to whoever handed out the work waits for the
        /// person now, and why (`Returned`).
        QuestionReturned = "question.returned",
        QuestionAnswered = "question.answered",
        AnswerDelivered = "answer.delivered",
        /// One that goes first to whoever handed out the work names them (`FirstAsked`).
        ApprovalRequested = "approval.requested",
        ApprovalGranted = "approval.granted",
        ApprovalDenied = "approval.denied",
        InputRequested = "input.requested",
        InputAnswered = "input.answered",
        DecisionWithdrawn = "decision.withdrawn",
        /// An Agent of the record is out of quota: its members stop until the person says who goes
        /// on (`quota::RanOut`).
        QuotaRanOut = "quota.ran_out",
        /// They go on, on another Agent or on the same one (`quota::Settled`).
        QuotaSettled = "quota.settled",
        // Digital employees a chat proposes (`propose_employees`) and what the person did with them
        EmployeesProposed = "employees.proposed",
        EmployeesCreated = "employees.created",
        EmployeesDeclined = "employees.declined",
        /// A chat's digital employee handed work out (`WorkDispatched`); what comes of it comes back as
        /// a message (`HandedBack`).
        WorkDispatched = "work.dispatched",
        /// It stopped a piece of that work (`WorkStopped`), so its end is no news to it.
        WorkStopped = "work.stopped",
        /// What that work changed is on the branch it was to go to (`WorkMerged`).
        WorkMerged = "work.merged",
        // Pages an agent published for the person (`publish_artifact`)
        ArtifactPublished = "artifact.published",
    }
}

wire_enum! {
    /// The audit log's filters (besides 「全部」): which one an event shows under.
    pub enum AuditCategory {
        Subtasks = "subtasks",
        Messages = "messages",
        /// Each round of critique: what it found and what was changed after it.
        Critiques = "critiques",
        Outputs = "outputs",
        Decisions = "decisions",
        Progress = "progress",
    }
}

impl EventKind {
    /// What answers or withdraws a request (`data.key`): a question, an approval, a form, or an
    /// Agent out of quota. Open requests are read from the log and have no table of their own, so
    /// whoever drops one from `HubState::pending` writes one of these (or stops the record): without
    /// it the card stays open and every answer to it is refused.
    pub const SETTLES_REQUEST: [EventKind; 6] = [
        EventKind::QuestionAnswered,
        EventKind::ApprovalGranted,
        EventKind::ApprovalDenied,
        EventKind::InputAnswered,
        EventKind::DecisionWithdrawn,
        EventKind::QuotaSettled,
    ];

    /// The audit log's filter that shows this kind (`GET /api/meta` gives every kind's, so the
    /// clients filter the log the same way).
    pub fn audit_category(self) -> AuditCategory {
        use EventKind::*;
        let family = self.as_str().split('.').next().unwrap_or("");
        if matches!(
            self,
            QuestionAnswered
                | InputAnswered
                | ApprovalGranted
                | ApprovalDenied
                | QuotaSettled
                | RunMerged
                | WorkMerged
                | RunMergeAsked
                | RunMergeTarget
                | RunRenamed
                | RunInProject
                | RunCrew
                | RunCrewChanged
                | RunPaused
                | RunResumed
                | RunCancelled
                | RunRoundStopped
        ) {
            AuditCategory::Decisions
        } else if matches!(family, "question" | "answer" | "session")
            || matches!(
                self,
                ApprovalRequested | InputRequested | QuotaRanOut | UserMessage | MessageDelivered | MessageRetracted
            )
        {
            AuditCategory::Messages
        } else if matches!(self, MemberMessage | TurnBegan | TurnStopped | ChatChanges) {
            AuditCategory::Progress
        } else if matches!(family, "critique" | "issue") {
            AuditCategory::Critiques
        } else if family == "output" || self == ContextHandoff {
            AuditCategory::Outputs
        } else if matches!(family, "tool" | "background" | "subagent") || self == MemberStatus {
            AuditCategory::Progress
        } else {
            AuditCategory::Subtasks
        }
    }

    /// An agent did something in the run: spoke, thought, wrote a plan, called a tool, handed in
    /// a result or put subtasks on the board. Its model answered, so what stops it is no quota or
    /// credential. Opening a session, Janus's own notes and usage readings are not work.
    pub fn is_agent_progress(self) -> bool {
        matches!(
            self,
            EventKind::MemberMessage
                | EventKind::MemberThought
                | EventKind::MemberPlan
                | EventKind::ToolCall
                | EventKind::SubagentSpawned
                | EventKind::ResultSubmitted
                | EventKind::OrchestrationAccepted
                | EventKind::SubtaskSucceeded
                | EventKind::IssueRaised
        )
    }

    /// Progress that acts, not only thinking or a plan: a message, a tool call, a result or
    /// subtasks on the board.
    pub fn is_agent_action(self) -> bool {
        self.is_agent_progress() && !matches!(self, EventKind::MemberThought | EventKind::MemberPlan)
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
            ("quota.settled", "decisions"),
            ("quota.ran_out", "messages"),
            ("session.moved", "messages"),
            ("session.replaced", "messages"),
            ("session.rewind", "messages"),
            ("session.notice", "messages"),
            ("session.compaction", "messages"),
            ("turn.stopped", "progress"),
            ("run.merged", "decisions"),
            ("run.merge_asked", "decisions"),
            ("run.merge_target", "decisions"),
            ("run.renamed", "decisions"),
            ("run.in_project", "decisions"),
            ("run.crew", "decisions"),
            ("run.crew_changed", "decisions"),
            ("run.paused", "decisions"),
            ("run.resumed", "decisions"),
            ("run.cancelled", "decisions"),
            ("run.round_stopped", "decisions"),
            ("question.asked", "messages"),
            ("question.escalated", "messages"),
            ("question.returned", "messages"),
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
            ("turn.began", "progress"),
            ("background.started", "progress"),
            ("background.ended", "progress"),
            ("subagent.spawned", "progress"),
            ("subagent.ended", "progress"),
            ("output.created", "outputs"),
            ("context.handoff", "outputs"),
            ("critique.opened", "critiques"),
            ("issue.raised", "critiques"),
            ("issue.sent_back", "critiques"),
            ("issue.reworked", "critiques"),
            ("subtask.succeeded", "subtasks"),
            ("attempt.started", "subtasks"),
            ("run.created", "subtasks"),
            ("message.routed", "subtasks"),
            ("run.delivered", "subtasks"),
            // What Janus did with a delivery, beside it.
            ("run.delivery_held", "subtasks"),
            ("run.merge_handed_back", "subtasks"),
        ];
        for (kind, category) in cases {
            let k = EventKind::parse(kind).unwrap_or_else(|| panic!("{kind} is a kind"));
            assert_eq!(k.audit_category().as_str(), category, "{kind}");
        }
    }
}
