//! What a goal run's events carry beyond their kind: what an output is, why a subtask runs again
//! or failed, what follows a failed attempt, and what a collaborator posted on the board.

use janus_base::wire_enum;
use serde_json::Value;

wire_enum! {
    /// What follows the lead's session breaking off (`lead.failed`, `data.next`).
    pub enum LeadNext {
        /// Janus goes back to its session after a pause.
        Reopen = "reopen",
        /// The run stops: the person decides.
        Stop = "stop",
        /// Reopened once already and broke off again without doing anything: Janus pauses the run
        /// and the lead goes back to its session when the person continues it.
        Pause = "pause",
        /// Its Agent is out of quota: it goes back once the person says who goes on
        /// (`quota.ran_out`).
        Quota = "quota",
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
    /// When bringing the run's result back stopped on something that takes judgement and went to
    /// the lead (`run.merge_handed_back`, `data.at`). Either way the turn that deals with it
    /// delivers the run again, which merges; after the person's acceptance that delivery does not
    /// hold the result for work left unfinished: they said it may go on their branch.
    pub enum MergeAt {
        /// The run was being delivered.
        Delivery = "delivery",
        /// The person accepted a delivery that had not brought its result back.
        Acceptance = "acceptance",
    }
}

wire_enum! {
    /// Why a subtask starts again, as `subtask.reopened` records it (`data.reason`).
    pub enum ReopenReason {
        /// The lead's `retry`.
        LeadRetry = "lead.retry",
        /// Dropped only because an upstream subtask was cancelled; it comes back with that subtask's retry.
        UpstreamRetry = "upstream.retry",
        /// Its critique, or the whole result's, left issues with it to fix.
        Issues = "issues",
        /// Whoever was on it left the team: it waits for the lead to give it to someone.
        MemberLeft = "member.left",
        /// The lead gave it to someone else (`data.member`), who starts it anew.
        Reassigned = "lead.reassign",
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

/// Why a result did not pass its acceptance check, a line per criterion (`attempt.failed` and
/// `subtask.failed` `data.failures`); empty when that is not what ended it.
pub fn failures_in(d: &Value) -> Vec<&str> {
    d["failures"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

wire_enum! {
    /// Why Janus paused a run itself (`run.paused` by `janus`, `data.reason`); the person's own
    /// pause has none.
    pub enum PauseReason {
        /// An automatic reopen of a session broke off again with nothing done (`AfterAttempt::Paused`,
        /// `LeadNext::Pause`).
        NoProgress = "no_progress",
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
        /// An automatic retry broke off again without doing anything: not counted, the subtask
        /// waits pending and Janus pauses the run for the person.
        Paused = "paused",
        /// Its Agent is out of quota: not counted, the subtask waits pending until the person says
        /// who goes on (`quota.ran_out`).
        Quota = "quota",
    }
}

impl AfterAttempt {
    /// The attempt does not count: what broke it off was neither the subtask's nor the agent's.
    pub fn uncounted(self) -> bool {
        matches!(self, AfterAttempt::Paused | AfterAttempt::Quota)
    }

    /// The subtask goes on in another attempt, back in the session that broke off.
    pub fn tries_again(self) -> bool {
        self != AfterAttempt::Failed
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

    pub fn label(self, lang: janus_base::lang::Lang) -> &'static str {
        match self {
            BoardPostKind::Note => lang.pick("备注", "Note"),
            BoardPostKind::Progress => lang.pick("进展", "Progress"),
        }
    }
}
