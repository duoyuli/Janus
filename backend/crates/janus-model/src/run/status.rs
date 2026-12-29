//! The states a goal run's parts move through (its subtasks and how its result reached the
//! branch), as types instead of strings. Where a whole record stands, who asked for a run and
//! where one attempt stands are the stored columns' types, in `crate::record::status`.
//!
//! Every value here is stored and sent as the same snake_case string the database, the events
//! and the app already use (`SubtaskStatus::Running.as_str() == "running"`), written once in its
//! `wire_enum!`. This module changes where a state is allowed to change, not the wire format. The
//! allowed moves are stated once, in `can_transition_to`; a call that does not fit is a bug in the
//! caller.

use crate::record::events::EventKind;
use janus_base::lang::Lang;
use janus_base::wire_enum;

wire_enum! {
    /// A subtask on the shared board. These are the states the scheduler writes; the run view derives
    /// display states (`ready`, `assigned`, `waiting_for_input`, `waiting_for_approval`) from events (`view::state::SubtaskShown`).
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

    /// No further work starts from this state without an explicit retry.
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
            // Sent back with issues and none is left to fix by the time it would start: it keeps its
            // result.
            (Pending, Running | Blocked | Succeeded | Cancelled | SkippedByDecision)
                | (Running, Pending | Succeeded | Failed | Cancelled | SkippedByDecision)
                | (Blocked, Pending | Succeeded | Cancelled | SkippedByDecision)
                // The lead's retry (subtask.reopened) reopens failed and cancelled subtasks, and a
                // finished one goes back for rework, on its word or for the issues found in it.
                | (Succeeded, Pending)
                | (Failed, Pending | SkippedByDecision)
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
    /// How a delivery's result reached the person's branch, for the app (`run.delivered`
    /// `merge.state`).
    pub enum MergeState {
        /// On the branch now.
        Merged = "merged",
        /// Nothing new since the last merge-back.
        Nothing = "nothing",
        /// Something that takes judgement (a conflict, the person's uncommitted changes in the
        /// way) that the lead is dealing with now.
        Resolving = "resolving",
        /// The same stop again after the lead's turn: the person tells the lead what to do.
        Conflict = "conflict",
        /// Nobody in the run can deal with it (the worktree or the repository gone).
        Blocked = "blocked",
        /// Not brought back: the work since the last merge-back leaves something unfinished
        /// (failed, not run, or an issue still open, by the rule that colours a delivery),
        /// so it waits in the worktree until the person asks for it.
        Held = "held",
        /// Not brought back yet: another run works in the folder the branch is checked out in, and
        /// Janus brings it once that one is done.
        Waiting = "waiting",
        /// Not a Git repository: the run changed the person's folder directly.
        InPlace = "in_place",
    }
}

impl MergeState {
    /// Where delivery `d` (`run.delivered` `data`) says its result is.
    pub fn of_delivery(d: &serde_json::Value) -> Option<MergeState> {
        MergeState::parse(d["merge"]["state"].as_str()?)
    }

    /// The run has a result that is on no branch: it waits in the run's worktree, or uncommitted in
    /// the person's folder.
    pub fn off_branch(self) -> bool {
        self.waits_for_person() || matches!(self, MergeState::Resolving | MergeState::Waiting)
    }

    /// Its result is on no branch until the person says or does something. One the lead sees to, or that
    /// waits for another run, asks nothing of them.
    pub fn waits_for_person(self) -> bool {
        matches!(self, MergeState::Conflict | MergeState::Blocked | MergeState::Held)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::status::MemberStatus;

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
        assert!(
            SubtaskStatus::Succeeded.can_transition_to(SubtaskStatus::Pending),
            "the lead sends it back for rework"
        );
        assert!(!SubtaskStatus::Succeeded.can_transition_to(SubtaskStatus::Running));
        assert!(!SubtaskStatus::Succeeded.can_transition_to(SubtaskStatus::Failed));
        assert!(!SubtaskStatus::Failed.can_transition_to(SubtaskStatus::Succeeded), "only another attempt does it");
        assert!(SubtaskStatus::Pending.can_transition_to(SubtaskStatus::Succeeded), "nothing is left to redo");
        assert!(!SubtaskStatus::Blocked.terminal());
        assert!(SubtaskStatus::Failed.terminal());
        assert!(SubtaskStatus::Failed.failed_dependency());
    }
}
