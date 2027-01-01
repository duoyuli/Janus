//! What a record keeps of how it was set up (`runs.snapshot`, `solos.snapshot`), read once into
//! `RecordSnapshot` instead of by field name at each use. A goal run's snapshot starts with its
//! project when it is queued, and gets its members, base commit and worktree when it is set up
//! (`start_run`): until then `members` is `None`, which is what "taken off the queue but not set
//! up yet" is (`RecordSnapshot::set_up`).

use super::Member;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::text::joined_zh;
use janus_base::tr;
use janus_kernel::records::RecordRow;
use janus_library::project::Project;
use janus_model::record::status::CannotLead;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::who::Who;
use janus_model::worktrees::Carried;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

// @project-doc docs/architecture/20261031-data_model.md#snapshots
#[derive(Deserialize, Default, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RecordSnapshot {
    /// The project it works in, as it was; `None` for a chat in a directory of its own.
    #[serde(default)]
    pub project: Option<ProjectOf>,
    /// Who the person gave a goal run to: a preset or a team put together. A queued run's
    /// members are made of it when it is set up.
    #[serde(default)]
    pub who: Option<Who>,
    /// What a goal run's team was called when it was set up; `None` for a Solo.
    #[serde(default)]
    pub team: Option<TeamOf>,
    /// Who works in it, taken when it is set up, and those who left since (`Member::left`); `None`
    /// while a goal run waits to be.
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
    /// The repository a goal run changes in the person's folder itself, committing there what it did.
    #[serde(default)]
    pub direct: Option<DirectSnap>,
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
    /// The model and effort a chat's agent had, when others were brought in and it leads them: it
    /// goes on with them. Only while the run waits to be set up.
    #[serde(default)]
    pub lead_picks: Option<LeadPicks>,
    /// The Agents its members use in place of ones out of quota (`Sessions::swap_agents`). Only while
    /// the run waits to be set up.
    #[serde(default)]
    pub swap: BTreeMap<String, String>,
}

/// The model and effort of the agent a chat was with, which goes on as the lead.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LeadPicks {
    pub model: String,
    pub effort: String,
}

/// The project a record is made in, as its snapshot keeps it: what a deleted or changed project
/// was for it.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ProjectOf {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub shared_context: String,
}

impl ProjectOf {
    pub fn of(p: &Project) -> ProjectOf {
        ProjectOf {
            id: p.id.clone(),
            name: p.name.clone(),
            path: p.path.clone(),
            shared_context: p.shared_context.clone(),
        }
    }
}

/// The team of a goal run, as its snapshot keeps it.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TeamOf {
    /// The preset's name; empty for a team put together.
    #[serde(default)]
    pub name: String,
    /// Whether it was a preset with other people in it for this once.
    #[serde(default)]
    pub changed: bool,
}

impl TeamOf {
    /// What the pages call it.
    pub fn words(&self, l: Lang) -> String {
        match (self.name.as_str(), self.changed) {
            ("", _) => l.pick("临时队伍", "One-off team").to_string(),
            (name, false) => name.to_string(),
            (name, true) => tr!(l, "{name}（改过）", "{name} (changed)"),
        }
    }
}

/// The worktree a run or a chat works in, as its snapshot keeps it: the repository and the branch it
/// started on (none on a detached `HEAD`).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct WorktreeSnap {
    pub repo: PathBuf,
    #[serde(default)]
    pub branch: Option<String>,
    /// What the person had not committed, which a chat's was made with. A run made of the chat keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried: Option<Carried>,
    /// The same for work dispatched, which was made without it: whoever does it brings it in when what they
    /// were asked goes on from there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offered: Option<Carried>,
}

impl WorktreeSnap {
    /// The commit it was made from, the record's `base` being the one the person had checked out.
    pub fn made_from<'a>(&'a self, base: &'a str) -> &'a str {
        self.carried_commit().unwrap_or(base)
    }

    /// The commit of what the person had not committed.
    pub fn carried_commit(&self) -> Option<&str> {
        self.carried.as_ref().map(|c| c.commit.as_str()).filter(|c| !c.is_empty())
    }

    /// What is there to bring in, when there is a commit of it.
    pub fn on_offer(&self) -> Option<&Carried> {
        self.offered.as_ref().filter(|c| !c.commit.is_empty())
    }
}

/// The repository a run changes in the person's folder itself, as its snapshot keeps it: its top and
/// the branch it started on, where a delivery commits.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DirectSnap {
    pub repo: PathBuf,
    pub branch: String,
}

fn known_lang<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Lang, D::Error> {
    Ok(Option::<String>::deserialize(d)?.as_deref().and_then(Lang::parse).unwrap_or_default())
}

impl RecordSnapshot {
    /// The snapshot `value` reads as; an error when it does not (members that do not read).
    pub fn of(value: &Value) -> Result<RecordSnapshot> {
        RecordSnapshot::deserialize(value).context("这个记录的快照无法读取")
    }

    /// Only the project a snapshot names, for a list of many records, which has no use for the
    /// members (and is not held up by one whose members do not read).
    pub fn project_in(value: &Value) -> Option<ProjectOf> {
        value.get("project").and_then(|t| ProjectOf::deserialize(t).ok())
    }

    /// Whether it was set up: its members are taken.
    pub fn set_up(&self) -> bool {
        self.members.is_some()
    }

    /// Everyone who works or worked in it; none before it is set up.
    pub fn members(&self) -> &[Member] {
        self.members.as_deref().unwrap_or_default()
    }

    /// Why a goal run set up with these members does not go on: its lead runs on a kind of Agent that leads
    /// nothing any more.
    pub fn cannot_lead(&self) -> Option<CannotLead> {
        self.members().iter().find(|m| m.lead)?.kind.cannot_lead()
    }

    /// The id of the project it works for, if any.
    pub fn project_id(&self) -> Option<&str> {
        self.project.as_ref().map(|t| t.id.as_str()).filter(|id| !id.is_empty())
    }
}

/// What a run is called in the lists: the title the person gave it, else its goal's first line; a
/// chat by its first message, before there is one by who it is with.
pub fn row_title(row: &RecordRow, lang: Lang) -> String {
    if !row.title.trim().is_empty() {
        return janus_model::record::goal_title(&row.title);
    }
    if row.kind == RecordKind::Solo(SoloKind::Chat) {
        let snapshot = RecordSnapshot::of(&row.snapshot).unwrap_or_default();
        let name = snapshot.members().first().map(|m| m.name.as_str()).unwrap_or_default();
        return tr!(lang, "{}", "New chat with {}", lang.pick(&joined_zh(&["和", name, "的新对话"]), name));
    }
    janus_model::record::goal_title(&row.goal)
}

impl crate::Sessions {
    /// The records at work in folder `cwd` itself, each with what the lists call it: a goal that
    /// has no copy of its own, a chat open in a project.
    pub fn at_work_in(&self, cwd: &std::path::Path, lang: Lang) -> Result<Vec<(RecordKind, String)>> {
        let rows = janus_kernel::records::RecordsDb::active_in(&self.k.db, &cwd.written())?;
        Ok(rows.iter().map(|r| (r.kind, row_title(r, lang))).collect())
    }
}

/// The project record `row` was made in, by id; `None` for a chat in a directory of its own. Every
/// client groups records by it.
pub fn project_of(row: &RecordRow) -> Option<String> {
    RecordSnapshot::project_in(&row.snapshot).map(|t| t.id).filter(|id| !id.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A queued run's snapshot has its project and no members; once set up it has both.
    #[test]
    fn a_snapshot_reads_whether_it_was_set_up() {
        let queued =
            RecordSnapshot::of(&json!({ "project": { "id": "t", "name": "T", "path": "/p" }, "language": "en" }))
                .unwrap();
        assert!(!queued.set_up() && queued.members().is_empty());
        assert_eq!((queued.project_id(), queued.language), (Some("t"), Lang::En));
        let none = RecordSnapshot::of(&json!({})).unwrap();
        assert!(!none.set_up() && none.project_id().is_none() && none.worktree.is_none());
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
