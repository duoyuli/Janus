//! What a delivery left unfinished, read from the subtasks nobody finished and its issues: the run
//! page colours the delivery by it, the inbox counts it, and bringing the result back says it to
//! the lead.

use crate::json::list;
use crate::run::status::{MergeState, SubtaskStatus};
use janus_base::lang::Lang;
use janus_base::tr;
use serde::{Deserialize, Serialize};

/// A subtask of a delivery's round that has no result (`run.delivered` `data.notDone`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotDone {
    pub subtask: String,
    pub title: String,
    pub status: SubtaskStatus,
    /// Whoever was to do it left the team, and nobody else got it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nobody: bool,
    /// Why the lead cancelled it, in its words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl NotDone {
    /// Those delivery `d` lists.
    pub fn of(d: &serde_json::Value) -> Vec<NotDone> {
        list(&d["notDone"]).iter().filter_map(|u| NotDone::deserialize(u).ok()).collect()
    }

    /// It holds the result off the branch: one the lead cancelled was decided on.
    pub fn holds(&self) -> bool {
        match self.status {
            SubtaskStatus::Failed | SubtaskStatus::Pending | SubtaskStatus::Running | SubtaskStatus::Blocked => true,
            SubtaskStatus::Succeeded | SubtaskStatus::Cancelled | SubtaskStatus::SkippedByDecision => false,
        }
    }

    /// 「T2「文档」没有做成」, for the person.
    pub fn words(&self, l: Lang) -> String {
        let what = match self.status {
            _ if self.nobody => l.pick("做它的人离开了，没有另派", "whoever had it left, and nobody else got it"),
            SubtaskStatus::Failed => l.pick("没有做成", "failed"),
            SubtaskStatus::Blocked => {
                l.pick("依赖的子任务失败，没有开始", "never started: a subtask it depends on failed")
            }
            SubtaskStatus::Cancelled | SubtaskStatus::SkippedByDecision => {
                l.pick("取消了，没有做", "cancelled, not done")
            }
            SubtaskStatus::Pending | SubtaskStatus::Running | SubtaskStatus::Succeeded => {
                l.pick("没有做完", "not finished")
            }
        };
        let (id, title) = (&self.subtask, &self.title);
        tr!(l, "{id}「{title}」：{what}", "{id} \"{title}\": {what}")
    }
}

/// What a delivery left unfinished: what colours its status and is counted in the inbox, and
/// holds its result off the branch. What the lead cancelled is listed and colours nothing.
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
}

impl Unfinished {
    pub fn any(&self) -> bool {
        self.failed + self.not_run + self.issues > 0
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

    /// From delivery `d` (`run.delivered`): the subtasks its round has no result of, and the issues
    /// it was delivered with.
    pub fn of(d: &serde_json::Value) -> Unfinished {
        Unfinished::from(NotDone::of(d).iter().map(|u| u.status), list(&d["issues"]).len())
    }

    /// From the status of each subtask, and how many issues are open. A delivery counts its
    /// round's; bringing the result back counts every subtask since the last merge-back.
    pub fn from(subtasks: impl IntoIterator<Item = SubtaskStatus>, issues: usize) -> Unfinished {
        let mut u = Unfinished { issues, ..Unfinished::default() };
        for status in subtasks {
            match status {
                SubtaskStatus::Failed => u.failed += 1,
                SubtaskStatus::Pending | SubtaskStatus::Running | SubtaskStatus::Blocked => u.not_run += 1,
                SubtaskStatus::Succeeded | SubtaskStatus::Cancelled | SubtaskStatus::SkippedByDecision => {}
            }
        }
        u
    }
}

/// Whether delivery `d` left work unfinished the person has not taken as it is
/// (`merge::follow_up`), or its result held off the branch: what turns a delivery waiting for acceptance amber (`Review::left_unfinished`), for a
/// list that reads the delivery alone.
pub fn left_unfinished(d: &serde_json::Value) -> bool {
    let settled = d["merge"]["settled"] == true;
    !settled && Unfinished::of(d).any() || MergeState::of_delivery(d) == Some(MergeState::Held)
}
