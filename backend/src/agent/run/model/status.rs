//! The states a goal run's parts move through (who asked for it, its subtasks and attempts, how its
//! result reached the branch), as types instead of strings. Where a whole record stands is
//! `agent::record::status`.
//!
//! Every value here is stored and sent as the same snake_case string the database, the events
//! and the app already use (`SubtaskStatus::Running.as_str() == "running"`), written once in its
//! `wire_enum!`. This module changes where a state is allowed to change, not the wire format. The
//! allowed moves are stated once, in `can_transition_to`; a call that does not fit is a bug in the
//! caller.

use crate::agent::session::events::EventKind;
use crate::base::lang::Lang;
use crate::base::wire::wire_enum;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::session::status::MemberStatus;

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
    fn every_subtask_state_keeps_its_wire_name() {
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
