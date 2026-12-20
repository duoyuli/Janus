//! What a delivery left unfinished, read from its acceptance records: the run page colours the
//! delivery by it, the inbox counts it, and bringing the result back says it to the lead.

use crate::json::{list, text};
use crate::run::status::{MergeState, SubtaskStatus};
use janus_base::lang::Lang;
use janus_base::tr;
use serde::Serialize;
use std::collections::BTreeSet;

/// What a delivery left unfinished, from its acceptance records: the reminders that colour its
/// status and are counted in the inbox. The others (no independent verification, the lead's own
/// edits, files outside the working directory, …) are listed and colour nothing.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unfinished {
    /// Subtasks that failed (a verification's own subtask counts among `verifications`).
    pub failed: usize,
    /// Subtasks that never ran: still waiting, or blocked by a dependency.
    pub not_run: usize,
    /// Independent verifications that did not pass: rejected, inconclusive, or not done. One the
    /// lead cancelled (with the subtask it checks, or on its own) is the lead's call, not work left.
    pub verifications: usize,
    /// The three in the person's words (`Unfinished::words`); empty when there is nothing.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The subtasks they are about: a risk or a failed check about one of them is serious.
    #[serde(skip)]
    subtasks: BTreeSet<String>,
}

impl Unfinished {
    pub fn any(&self) -> bool {
        self.failed + self.not_run + self.verifications > 0
    }

    /// Whether subtask `id` is among those it is about: a risk or a failed check about it is
    /// serious.
    pub fn is_about(&self, id: &str) -> bool {
        self.subtasks.contains(id)
    }

    /// What it left unfinished in words: 「1 个子任务失败、1 个验证没通过」;
    /// empty when there is nothing.
    pub fn words(&self, l: Lang) -> String {
        [
            (self.failed, tr!(l, "{} 个子任务失败", "Subtasks failed: {}", self.failed)),
            (self.not_run, tr!(l, "{} 个子任务没执行", "Subtasks not run: {}", self.not_run)),
            (self.verifications, tr!(l, "{} 个验证没通过", "Verifications not passed: {}", self.verifications)),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(_, t)| t)
        .collect::<Vec<_>>()
        .join(l.pick("、", " · "))
    }

    /// From delivery `d` (`run.delivered`): its round's acceptance records.
    pub fn of(d: &serde_json::Value) -> Unfinished {
        Unfinished::of_records(list(&d["acceptance"]))
    }

    /// From acceptance records as a delivery writes them (`subtask`, `status`, and each of its
    /// `verifications` with its `subtask`, `status` and whether it `passed`). A delivery counts its round's;
    /// bringing the result back counts every subtask since the last merge-back.
    pub fn of_records(records: &[serde_json::Value]) -> Unfinished {
        let verifiers: BTreeSet<String> =
            records.iter().flat_map(|a| list(&a["verifications"]).iter().map(|v| text(&v["subtask"]))).collect();
        let mut u = Unfinished::default();
        let mut unpassed = BTreeSet::new();
        for a in records {
            let id = text(&a["subtask"]);
            if !verifiers.contains(&id) {
                let counted = match SubtaskStatus::parse(&text(&a["status"])) {
                    Some(SubtaskStatus::Failed) => Some(&mut u.failed),
                    Some(SubtaskStatus::Pending | SubtaskStatus::Running | SubtaskStatus::Blocked) => {
                        Some(&mut u.not_run)
                    }
                    _ => None,
                };
                if let Some(n) = counted {
                    *n += 1;
                    u.subtasks.insert(id.clone());
                }
            }
            let cancelled = |v: &serde_json::Value| {
                SubtaskStatus::parse(&text(&v["status"])) == Some(SubtaskStatus::SkippedByDecision)
            };
            for v in list(&a["verifications"]).iter().filter(|v| v["passed"] != true && !cancelled(v)) {
                unpassed.insert(text(&v["subtask"]));
                u.subtasks.insert(id.clone());
            }
        }
        u.verifications = unpassed.len();
        u
    }
}

/// Whether delivery `d`, not accepted yet, left work unfinished or its result held off the
/// branch: what turns a delivery waiting for acceptance amber (`Review::left_unfinished`), for a
/// list that reads the delivery alone.
pub fn left_unfinished(d: &serde_json::Value) -> bool {
    Unfinished::of(d).any() || MergeState::parse(&text(&d["merge"]["state"])) == Some(MergeState::Held)
}
