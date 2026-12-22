//! The lists of records, goal runs and Solos alike, as the person's clients read them: each row
//! with its title, state, project and whether it can be deleted, and the projects with something at work.

use super::Holding;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::Pill;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::{RecordRow, RecordsPage};
use janus_model::record::LogOwner;
use janus_model::record::RecordKind;
use janus_model::record::ops::{self, OpAnswer, RecordOp};
use janus_model::record::status::RecordStatus;
use janus_session::RecordSnapshot;
use janus_session::{project_of, row_title};
use serde::Serialize;
use serde_json::Value;

/// One run as the run lists show it: its record, and whether it can be deleted now.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedRun {
    #[serde(flatten)]
    pub row: RecordRow,
    /// Whose it is: where it opens and is acted on.
    pub owner: LogOwner,
    /// What it is called in the lists.
    pub title: String,
    /// Its state in a word or two.
    pub label: Pill,
    pub delete: ops::OpAnswer,
    /// At work now (`RecordStatus::is_active`: its lead starting, or running): the lists mark it live
    /// and the inbox counts it among those at work.
    pub at_work: bool,
    /// The project it was made in (`project_of`), by id, also when the project was removed since;
    /// `None` for a temporary chat.
    pub project: Option<String>,
    /// That project's name now, or as the run recorded it when the project is gone; `None`
    /// with no project.
    pub project_name: Option<String>,
}

/// What a list shows of a run's snapshot (`snapshot`): its project, and its members by name
/// and face. The whole snapshot, every member's instructions and resources, is the run page's
/// (`GET /api/runs/{id}`); a page of thirty runs with it came to hundreds of kilobytes.
fn listed_snapshot(snapshot: &Value) -> Value {
    let pick = |v: &Value, keys: &[&str]| -> Value {
        Value::Object(keys.iter().filter_map(|k| v.get(*k).map(|x| (k.to_string(), x.clone()))).collect())
    };
    let mut out = serde_json::Map::new();
    if snapshot.get("project").is_some() {
        out.insert("project".into(), pick(&snapshot["project"], &["id", "name", "path"]));
    }
    if let Some(members) = snapshot["members"].as_array() {
        let members =
            members.iter().map(|m| pick(m, &["id", "name", "employee", "color", "initials", "lead"])).collect();
        out.insert("members".into(), Value::Array(members));
    }
    for key in ["who", "team"] {
        if let Some(v) = snapshot.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    Value::Object(out)
}

impl Holding {
    /// `rows` as the run lists show them, written in `lang`.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
    pub fn listed(&self, rows: Vec<RecordRow>, lang: Lang) -> Result<Vec<ListedRun>> {
        let projects = self.library.projects()?;
        let listed = rows
            .into_iter()
            .map(|row| {
                let facts = self.facts(&row);
                let delete = OpAnswer::of(facts.allowed(RecordOp::Delete), lang);
                let project = project_of(&row);
                let project_name = project.as_ref().map(|id| {
                    let now = projects.iter().find(|project| &project.id == id).map(|project| project.name.clone());
                    now.unwrap_or_else(|| RecordSnapshot::project_in(&row.snapshot).map(|t| t.name).unwrap_or_default())
                });
                // A paused run is not at work: nothing starts in it until the person continues it.
                let at_work = row.status.is_active() && !self.goals.paused(&row.id);
                let (title, label) = (row_title(&row, lang), self.row_label(&row, lang));
                let row = RecordRow { snapshot: listed_snapshot(&row.snapshot), ..row };
                ListedRun { owner: row.kind.owner(), title, label, row, delete, at_work, project, project_name }
            })
            .collect();
        Ok(listed)
    }

    /// The projects with something at work now: a goal of theirs (`project_of`) that is queued,
    /// starting or running and not paused, or one of their Loops awake. The sidebar marks them.
    // @project-doc docs/architecture/20261206-macos_screens.md#screens_sidebar
    pub fn working_projects(&self) -> Result<Vec<String>> {
        use RecordStatus::*;
        let page = RecordsPage {
            kind: RecordKind::Goal,
            project: None,
            statuses: Some(vec![Queued, Starting, Running]),
            loop_id: None,
            before: None,
            limit: 500,
        };
        let mut out: Vec<String> = self
            .k
            .db
            .records_page(&page)?
            .0
            .iter()
            .filter(|r| !self.goals.paused(&r.id))
            .filter_map(project_of)
            .collect();
        out.extend(self.loops.loops()?.into_iter().filter(|l| l.awake).map(|l| l.project));
        out.sort();
        out.dedup();
        Ok(out)
    }
}
