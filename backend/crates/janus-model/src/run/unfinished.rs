//! What a delivery left unfinished, read from its acceptance records and its issues: the run page colours the
//! delivery by it, the inbox counts it, and bringing the result back says it to the lead.

use crate::json::{list, text};
use crate::run::status::{MergeState, SubtaskStatus};
use janus_base::lang::Lang;
use janus_base::tr;
use serde::Serialize;
use std::collections::BTreeSet;

/// What a delivery left unfinished: what colours its status and is counted in the inbox, and
/// holds its result off the branch. The others (the lead's own edits, files outside the working
/// directory, what the lead cancelled, …) are listed and colour nothing.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unfinished {
    /// Subtasks that failed.
    pub failed: usize,
    /// Subtasks that never ran: still waiting, or blocked by a dependency.
    pub not_run: usize,
    /// Issues still open, those the lead leaves as they are among them.
    pub issues: usize,
    /// The three in the person's words (`Unfinished::words`); empty when there is nothing.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The subtasks they are about: a risk or a failed check about one of them is serious.
    #[serde(skip)]
    subtasks: BTreeSet<String>,
}

impl Unfinished {
    pub fn any(&self) -> bool {
        self.failed + self.not_run + self.issues > 0
    }

    /// Whether subtask `id` is among those it is about: a risk or a failed check about it is
    /// serious.
    pub fn is_about(&self, id: &str) -> bool {
        self.subtasks.contains(id)
    }

    /// What it left unfinished in words: 「1 个子任务失败、1 个问题没解决」;
    /// empty when there is nothing.
    pub fn words(&self, l: Lang) -> String {
        [
            (self.failed, tr!(l, "{} 个子任务失败", "Subtasks failed: {}", self.failed)),
            (self.not_run, tr!(l, "{} 个子任务没执行", "Subtasks not run: {}", self.not_run)),
            (self.issues, tr!(l, "{} 个问题没解决", "Issues still open: {}", self.issues)),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(_, t)| t)
        .collect::<Vec<_>>()
        .join(l.pick("、", " · "))
    }

    /// From delivery `d` (`run.delivered`): its round's acceptance records, and the issues it was
    /// delivered with.
    pub fn of(d: &serde_json::Value) -> Unfinished {
        Unfinished::of_records(list(&d["acceptance"]), list(&d["issues"]).iter().map(|i| i["subtask"].as_str()))
    }

    /// From acceptance records as a delivery writes them (`subtask`, `status`), and the subtask of
    /// each issue still open, where it is about one. A delivery counts its round's; bringing the
    /// result back counts every subtask since the last merge-back.
    pub fn of_records<'a>(
        records: &[serde_json::Value],
        issues: impl IntoIterator<Item = Option<&'a str>>,
    ) -> Unfinished {
        let mut u = Unfinished::default();
        for a in records {
            let counted = match SubtaskStatus::parse(&text(&a["status"])) {
                Some(SubtaskStatus::Failed) => &mut u.failed,
                Some(SubtaskStatus::Pending | SubtaskStatus::Running | SubtaskStatus::Blocked) => &mut u.not_run,
                _ => continue,
            };
            *counted += 1;
            u.subtasks.insert(text(&a["subtask"]));
        }
        for subtask in issues {
            u.issues += 1;
            u.subtasks.extend(subtask.map(str::to_owned));
        }
        u
    }
}

/// Whether delivery `d`, not accepted yet, left work unfinished or its result held off the
/// branch: what turns a delivery waiting for acceptance amber (`Review::left_unfinished`), for a
/// list that reads the delivery alone.
pub fn left_unfinished(d: &serde_json::Value) -> bool {
    Unfinished::of(d).any() || MergeState::of_delivery(d) == Some(MergeState::Held)
}
