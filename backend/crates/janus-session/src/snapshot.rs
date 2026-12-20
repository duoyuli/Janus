//! What a record keeps of how it was set up (`runs.snapshot`, `solos.snapshot`), read once into
//! `RecordSnapshot` instead of by field name at each use. A goal run's snapshot starts with its
//! team when it is queued, and gets its members, base commit and worktree when it is set up
//! (`start_run`): until then `members` is `None`, which is what "taken off the queue but not set
//! up yet" is (`RecordSnapshot::set_up`).

use super::Member;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::records::RecordRow;
use janus_library::team::Team;
use janus_model::record::{RecordKind, SoloKind};
use serde::Deserialize;
use serde_json::Value;
use std::path::PathBuf;

// @project-doc docs/architecture/20261031-data_model.md#snapshots
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RecordSnapshot {
    /// The team it works for, as it was (a goal run, a Loop's session, a consolidation); `None`
    /// for a chat.
    #[serde(default)]
    pub team: Option<TeamOf>,
    /// Who works in it, taken when it is set up; `None` while a goal run waits to be.
    #[serde(default)]
    pub members: Option<Vec<Member>>,
    /// Whether its directory was a git repository when it was set up, and the commit it started on.
    #[serde(default)]
    pub git: bool,
    #[serde(default)]
    pub base_ref: String,
    /// The worktree it works in, when it has one.
    #[serde(default)]
    pub worktree: Option<WorktreeSnap>,
    /// Images pasted with the goal (`attachments`).
    #[serde(default)]
    pub goal_images: Vec<Value>,
    /// The language it speaks to the person in; one this build does not know reads as the default.
    #[serde(default, deserialize_with = "known_lang")]
    pub language: Lang,
    /// The display-only token usage reference it was given.
    #[serde(default)]
    pub token_reference: Option<i64>,
    /// Whether it starts from the person's uncommitted changes too (`worktrees::carry`).
    #[serde(default)]
    pub carry: bool,
}

/// The team a record works for, as its snapshot keeps it.
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TeamOf {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub shared_context: String,
}

/// The worktree a run works in, as its snapshot keeps it: the repository and the branch it
/// started on (none on a detached `HEAD`).
#[derive(Deserialize, Clone, Debug)]
pub struct WorktreeSnap {
    pub repo: PathBuf,
    #[serde(default)]
    pub branch: Option<String>,
}

fn known_lang<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Lang, D::Error> {
    Ok(Option::<String>::deserialize(d)?.as_deref().and_then(Lang::parse).unwrap_or_default())
}

impl RecordSnapshot {
    /// The snapshot `value` reads as; an error when it does not (members that do not read).
    pub fn of(value: &Value) -> Result<RecordSnapshot> {
        RecordSnapshot::deserialize(value).context("这个记录的团队快照无法读取")
    }

    /// Only the team a snapshot names, for a list of many records, which has no use for the
    /// members (and is not held up by one whose members do not read).
    pub fn team_in(value: &Value) -> Option<TeamOf> {
        value.get("team").and_then(|t| TeamOf::deserialize(t).ok())
    }

    /// Whether it was set up: its members are taken.
    pub fn set_up(&self) -> bool {
        self.members.is_some()
    }

    /// Its members; none before it is set up.
    pub fn members(&self) -> &[Member] {
        self.members.as_deref().unwrap_or_default()
    }

    /// The id of the team it works for, if any.
    pub fn team_id(&self) -> Option<&str> {
        self.team.as_ref().map(|t| t.id.as_str()).filter(|id| !id.is_empty())
    }
}

/// What a run is called in the lists: the title the person gave it, else its goal's first line; a
/// chat by its first message, before there is one by who it is with.
// @project-doc docs/domains/20261031-run_lifecycle.md#record_title
pub fn row_title(row: &RecordRow, lang: Lang) -> String {
    if !row.title.trim().is_empty() {
        return janus_model::record::goal_title(&row.title);
    }
    if row.kind == RecordKind::Solo(SoloKind::Chat) {
        let snapshot = RecordSnapshot::of(&row.snapshot).unwrap_or_default();
        let name = snapshot.members().first().map(|m| m.name.as_str()).unwrap_or_default();
        return tr!(lang, "和 {name} 的新对话", "New chat with {name}");
    }
    janus_model::record::goal_title(&row.goal)
}

impl crate::Sessions {
    /// The records at work in folder `cwd` itself, each with what the lists call it: a goal of a
    /// team outside Git, a chat open in a project. (A goal in a Git repository works in its own
    /// copy, not in the folder.)
    pub fn at_work_in(&self, cwd: &std::path::Path, lang: Lang) -> Result<Vec<(RecordKind, String)>> {
        let rows = janus_kernel::records::RecordsDb::active_in(&self.k.db, &cwd.to_string_lossy())?;
        Ok(rows.iter().map(|r| (r.kind, row_title(r, lang))).collect())
    }
}

/// The team run `row` is one of: the one its record names, or (an older record that names
/// none) the one working in its folder. Every client groups runs by it.
// @project-doc docs/architecture/20261206-macos_screens.md#screens_team_home
pub fn team_of(row: &RecordRow, teams: &[Team]) -> Option<String> {
    if row.kind == RecordKind::Solo(SoloKind::Chat) {
        return None;
    }
    match RecordSnapshot::team_in(&row.snapshot).map(|t| t.id).filter(|id| !id.is_empty()) {
        Some(id) => Some(id),
        None => teams.iter().find(|team| team.path == row.workdir).map(|team| team.id.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A queued run's snapshot has its team and no members; once set up it has both.
    #[test]
    fn a_snapshot_reads_whether_it_was_set_up() {
        let queued =
            RecordSnapshot::of(&json!({ "team": { "id": "t", "name": "T", "path": "/p" }, "language": "en" })).unwrap();
        assert!(!queued.set_up() && queued.members().is_empty());
        assert_eq!((queued.team_id(), queued.language), (Some("t"), Lang::En));
        let none = RecordSnapshot::of(&json!({})).unwrap();
        assert!(!none.set_up() && none.team_id().is_none() && none.worktree.is_none());
        let set = RecordSnapshot::of(
            &json!({ "members": [], "baseRef": "abc", "worktree": { "repo": "/r", "branch": null } }),
        )
        .unwrap();
        assert!(set.set_up());
        assert_eq!(set.base_ref, "abc");
        assert_eq!(set.worktree.unwrap().repo, PathBuf::from("/r"));
        assert!(RecordSnapshot::of(&json!({ "members": [{ "id": 1 }] })).is_err(), "members that do not read");
    }
}
