//! Where a record (a goal run or a Solo) stands, why one failed, who asked for a goal run and
//! where one of its attempts stands: stored and sent as the
//! snake_case strings the database, the events and the app use, each written once in its
//! `wire_enum!`. The allowed moves are stated once, in `can_transition_to`; a call that does not
//! fit is a bug in the caller.

use crate::base::lang::Lang;
use crate::base::wire::wire_enum;
use crate::engine::record::Actor;
use crate::engine::record::events::EventKind;
use crate::engine::record::log::{Ev, ev};

wire_enum! {
    /// The lifecycle of one record, a goal run or a Solo, as `runs.status`, `solos.status` and
    /// the app's lists see it.
    ///
    /// `paused` and `cancelled` are not separate values: a paused Run keeps `Running` (running
    /// attempts finish), and cancelling sets `Cancelled`.
    #[derive(Default)]
    pub enum RecordStatus {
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

impl RecordStatus {
    /// The statuses of the runs that may ask the person something: the ones the inbox reads, the
    /// run list's 「需要关注」 (`GET /api/records?attention=1`), and the other runs whose asks the
    /// steward's conversation is told of.
    pub const ASKING: [RecordStatus; 5] = [
        RecordStatus::Starting,
        RecordStatus::Running,
        RecordStatus::Delivered,
        RecordStatus::Interrupted,
        RecordStatus::Failed,
    ];

    /// Work can still start or is in progress: the states in which a run's sessions may still
    /// write, so its data cannot be deleted out from under them.
    pub fn is_active(self) -> bool {
        matches!(self, RecordStatus::Starting | RecordStatus::Running)
    }

    /// Whether a pause the person set still holds once the run is in this status. A pause only
    /// keeps new work from starting, so it ends when the run leaves starting and running
    /// (delivered, failed, cancelled, interrupted), and a run that goes on afterwards (a message
    /// after its delivery, a continue) is not paused. The service's memory (`Own::take_status`),
    /// the run's view (`RunInfo::move_to`) and the restart (`goes_on_after_restart`, which reads
    /// the view) all follow this one rule.
    pub fn holds_pause(self) -> bool {
        self.is_active()
    }

    /// Whether the Run may move from `self` to `to`. Repeating a state is always allowed: the
    /// scheduling loop recomputes the status on every pass.
    pub fn can_transition_to(self, to: RecordStatus) -> bool {
        use RecordStatus::*;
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
                // A conversation opened again whose session could not open fails as it was.
                | (Interrupted, Failed)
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
    /// Why a run or a Solo failed (`run.failed`'s `reason`), so each reader words it in their
    /// language.
    pub enum RecordFailure {
        /// It left the queue and could not start.
        NotStarted = "not_started",
        /// The lead's goal stopped on an error.
        Failed = "failed",
        /// A conversation's session ended (a chat, a Loop's session): the next message reopens it.
        SessionEnded = "session_ended",
    }
}

impl RecordFailure {
    /// The record failing for this reason with `error` (`run.failed`): the reason is kept apart,
    /// so each reader words it in their own language (`text`); the event's text is the log's.
    pub(crate) fn event(self, error: &str) -> Ev {
        ev(EventKind::RunFailed, Actor::Janus, self.text(Lang::Zh, error))
            .data(serde_json::json!({ "error": error, "reason": self }))
    }

    /// The reason of a `run.failed` event's data; a failure that names none is the plain one.
    pub fn of(d: &serde_json::Value) -> RecordFailure {
        d["reason"].as_str().and_then(RecordFailure::parse).unwrap_or(RecordFailure::Failed)
    }

    /// The failure in `lang`, with the error that caused it.
    pub fn text(self, lang: Lang, error: &str) -> String {
        match (self, lang) {
            (RecordFailure::NotStarted, Lang::Zh) => format!("任务没能开始：{error}"),
            (RecordFailure::NotStarted, Lang::En) => format!("The run could not start: {error}"),
            (RecordFailure::Failed, Lang::Zh) => format!("任务失败：{error}"),
            (RecordFailure::Failed, Lang::En) => format!("The run failed: {error}"),
            (RecordFailure::SessionEnded, Lang::Zh) => format!("对话的会话结束了：{error}。再发一条消息会重新打开会话"),
            (RecordFailure::SessionEnded, Lang::En) => {
                format!("The conversation's session ended: {error}. Sending another message opens it again")
            }
        }
    }
}

wire_enum! {
    /// Who asked for a goal run (`runs.origin`) or started a Solo (`solos.origin`): the person,
    /// a Loop that dispatched a goal (then `runs.loop_id` names the Loop), or the steward,
    /// handing off what the person asked of it to a team or a chat (then
    /// `steward_dispatches.run_id` names the run or the chat).
    #[derive(Default)]
    pub enum RunOrigin {
        #[default]
        User = "user",
        Loop = "loop",
        Steward = "steward",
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_run_is_worded_from_its_reason() {
        let d = serde_json::json!({ "reason": "session_ended", "error": "进程退出" });
        assert_eq!(RecordFailure::of(&d), RecordFailure::SessionEnded);
        assert_eq!(
            RecordFailure::of(&d).text(Lang::Zh, "进程退出"),
            "对话的会话结束了：进程退出。再发一条消息会重新打开会话"
        );
        assert_eq!(RecordFailure::NotStarted.text(Lang::En, "no team"), "The run could not start: no team");
        // One that names no reason, or one Janus does not know, is the plain failure.
        assert_eq!(RecordFailure::of(&serde_json::json!({ "error": "x" })), RecordFailure::Failed);
        assert_eq!(RecordFailure::of(&serde_json::json!({ "reason": "odd" })), RecordFailure::Failed);
    }

    #[test]
    fn every_state_keeps_its_wire_name() {
        for (s, name) in [
            (RecordStatus::Queued, "queued"),
            (RecordStatus::Starting, "starting"),
            (RecordStatus::Running, "running"),
            (RecordStatus::Delivered, "delivered"),
            (RecordStatus::Accepted, "accepted"),
            (RecordStatus::Cancelled, "cancelled"),
            (RecordStatus::Failed, "failed"),
            (RecordStatus::Interrupted, "interrupted"),
        ] {
            assert_eq!(s.as_str(), name);
            assert_eq!(serde_json::to_string(&s).unwrap(), format!("\"{name}\""));
            assert_eq!(serde_json::from_str::<RecordStatus>(&format!("\"{name}\"")).unwrap(), s);
        }
    }

    #[test]
    fn run_states_only_move_where_the_lifecycle_allows() {
        assert!(RecordStatus::Starting.can_transition_to(RecordStatus::Running));
        assert!(RecordStatus::Queued.can_transition_to(RecordStatus::Starting));
        assert!(!RecordStatus::Queued.can_transition_to(RecordStatus::Running), "a queued run goes through starting");
        assert!(!RecordStatus::Queued.is_active(), "nothing of a queued run is working yet");
        assert!(RecordStatus::Running.can_transition_to(RecordStatus::Delivered));
        assert!(RecordStatus::Delivered.can_transition_to(RecordStatus::Accepted));
        assert!(RecordStatus::Delivered.can_transition_to(RecordStatus::Running), "a retry reopens delivery");
        assert!(!RecordStatus::Cancelled.can_transition_to(RecordStatus::Running));
        assert!(RecordStatus::Accepted.can_transition_to(RecordStatus::Delivered), "a new goal delivers again");
        assert!(RecordStatus::Accepted.can_transition_to(RecordStatus::Running), "new work reopens it");
        assert!(!RecordStatus::Starting.can_transition_to(RecordStatus::Accepted));
        // Only a delivered run is accepted.
        assert!(!RecordStatus::Running.can_transition_to(RecordStatus::Accepted));
        assert!(
            [RecordStatus::Cancelled, RecordStatus::Interrupted, RecordStatus::Failed]
                .iter()
                .all(|to| !RecordStatus::Accepted.can_transition_to(*to))
        );
        assert!(RecordStatus::Running.can_transition_to(RecordStatus::Running));
        // Only these states still have work that could write to the run.
        assert!(RecordStatus::Starting.is_active() && RecordStatus::Running.is_active());
        assert!(
            ![
                RecordStatus::Delivered,
                RecordStatus::Accepted,
                RecordStatus::Cancelled,
                RecordStatus::Failed,
                RecordStatus::Interrupted,
            ]
            .iter()
            .any(|s| s.is_active())
        );
    }
}
