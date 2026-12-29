//! What a goal run brought to the person's branch: each merge-back it recorded (`run.merged`: at a
//! delivery, or when the person asked for it), the commit message of what it left
//! uncommitted, and the runs a commit message names. The project memory's consolidation reads them to
//! tell Janus's commits from the person's.

use crate::record::events::EventKind;
use crate::run::status::MergeState;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// One merge-back that left a result on a branch.
#[derive(Clone, Debug, PartialEq)]
pub struct MergeBack {
    /// The run whose result it brought.
    pub run: String,
    /// When, in milliseconds.
    pub at: i64,
    /// The repository's top folder.
    pub repo: String,
    pub branch: String,
    /// The commit holding the result, which the branch has now.
    pub result: String,
    /// Where the run's commits on the branch start (`crate::worktrees::BroughtBack::onto`):
    /// `onto..result` are the commits it put there.
    pub onto: Option<String>,
    /// Whether it moved the branch (`commit`); not when the branch had the result already.
    pub brought: bool,
}

impl MergeBack {
    /// The merge-back run `run`'s event at `at` recorded (`data`); none without a result.
    pub fn of(run: String, at: i64, data: &Value) -> Option<MergeBack> {
        let text = |k: &str| data[k].as_str().map(str::to_owned);
        Some(MergeBack {
            run,
            at,
            repo: text("repo").unwrap_or_default(),
            branch: text("branch").unwrap_or_default(),
            result: text("result")?,
            onto: text("onto"),
            brought: data["commit"].is_string(),
        })
    }
}

/// What names the run in the message of the commit Janus makes of what it left uncommitted.
const RUN_IN_MESSAGE: &str = "Janus 任务 ";

/// The commit message for what the run left uncommitted: the goal's first line, and the run.
pub fn commit_message(goal: &str, run_id: &str) -> String {
    let title: String = goal.lines().next().unwrap_or_default().chars().take(72).collect();
    format!("{title}\n\n{RUN_IN_MESSAGE}{run_id}")
}

/// The runs a commit message names as `commit_message` writes them: a commit Janus made, or one
/// that took such a commit in (a squash merge keeps the messages it squashed).
pub fn runs_named(message: &str) -> Vec<&str> {
    message
        .match_indices(RUN_IN_MESSAGE)
        .filter_map(|(at, _)| {
            let rest = &message[at + RUN_IN_MESSAGE.len()..];
            let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(rest.len());
            (end > 0).then(|| &rest[..end])
        })
        .collect()
}

/// The person's own words a merge-back goes by: what they said in the run's conversation after
/// looking at a delivery (`run.merged`, `run.merge_asked`, `data.asked`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    /// The message's id, or the key of the question they answered.
    pub message: String,
    pub text: String,
}

impl Asked {
    /// What event data `d` says a merge-back goes by.
    pub fn of(d: &Value) -> Option<Asked> {
        Asked::deserialize(&d["asked"]).ok()
    }
}

/// The issues event `d` (`run.merged`, `run.merge_asked`) says the person let be: those open when
/// they asked for the result on their branch. None for a merge-back they did not ask for.
pub fn accepted_issues(d: &Value) -> Option<Vec<&str>> {
    Some(d["acceptedIssues"].as_array()?.iter().filter_map(Value::as_str).collect())
}

/// Delivery `d` (`run.delivered` `data`) once event `kind` after it said more of its result
/// (`data`): the person asked for it on their branch, so nothing in it waits for them
/// (`merge.settled`), and one that was on no branch says where it is now, or what else keeps it off
/// (`data.merge`).
pub fn follow_up(d: &mut Value, kind: EventKind, data: &Value) {
    if !matches!(kind, EventKind::RunMerged | EventKind::RunMergeAsked | EventKind::RunMergeHandedBack) {
        return;
    }
    // A delivery from before a delivery merged says nothing of a merge; taken as it is all the same.
    if accepted_issues(data).is_some() {
        d["merge"]["settled"] = json!(true);
    }
    if !d["merge"].is_object() {
        return;
    }
    if let Some(said) = data["merge"].as_object() {
        d["merge"]["state"] = said["state"].clone();
        d["merge"]["note"] = said["note"].clone();
    }
    if kind == EventKind::RunMerged && data["note"].is_string() {
        d["merge"]["state"] = json!(MergeState::Merged);
        d["merge"]["note"] = data["note"].clone();
        if let Some(asked) = Asked::of(data) {
            d["merge"]["asked"] = json!(asked.text);
        }
    }
}

/// A delivery (`run.delivered` `data`) as one text for an agent that reads it later (the lead
/// reopened, a Loop, the project memory's consolidation, the steward): the conclusion, the report and
/// where the result is.
pub fn delivery_text(d: &Value) -> String {
    let mut parts: Vec<&str> = vec![];
    for key in ["headline", "summary"] {
        let t = d[key].as_str().unwrap_or("").trim();
        if !t.is_empty() && !parts.contains(&t) {
            parts.push(t);
        }
    }
    if let Some(note) = d["merge"]["note"].as_str().filter(|n| !n.trim().is_empty()) {
        parts.push(note.trim());
    }
    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::unfinished::left_unfinished;

    /// A delivery from before a delivery merged says nothing of a merge; the person took it as it
    /// was, so nothing in it waits for them.
    #[test]
    fn an_old_delivery_taken_as_it_is_waits_for_nobody() {
        let mut d = json!({ "summary": "做了", "notDone": [{ "subtask": "T1", "title": "t", "status": "failed" }] });
        assert!(left_unfinished(&d));
        follow_up(&mut d, EventKind::RunMergeAsked, &json!({ "acceptedIssues": [] }));
        assert!(!left_unfinished(&d), "{d}");
    }
}
