//! What a goal run brought to the person's branch: each merge-back it recorded (`run.merged` at a
//! delivery, `run.accepted` when the person accepted), the commit message of what it left
//! uncommitted, and the runs a commit message names. The project memory's consolidation reads them to
//! tell Janus's commits from the person's.

use crate::run::status::MergeState;
use serde_json::Value;

/// One merge-back that left a result on a branch (an acceptance outside a worktree records none).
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
    /// Where the run's commits on the branch start (`crate::worktrees::Accepted::onto`):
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

/// Delivery `d` (`run.delivered` `data`) once the person put its result on a branch themselves
/// (`put`, that `run.merged`'s `data`): it says it is there, for whoever reads the delivery.
pub fn put_by_person(d: &mut Value, put: &Value) {
    d["merge"] = serde_json::json!({ "state": MergeState::Merged, "note": put["note"] });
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
