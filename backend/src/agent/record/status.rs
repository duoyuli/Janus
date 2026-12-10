//! Where a record (a goal run or a Solo) stands, and why one failed: stored and sent as the
//! snake_case strings the database, the events and the app use, each written once in its
//! `wire_enum!`. The allowed moves are stated once, in `can_transition_to`; a call that does not
//! fit is a bug in the caller.

use crate::base::lang::Lang;
use crate::base::wire::wire_enum;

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
