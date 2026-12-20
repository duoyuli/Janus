//! The lists of records, goal runs and Solos alike, as the person's clients read them: each row
//! with its title, state, team and whether it can be deleted, and the teams with something at work.

use super::Holding;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::Pill;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::{RecordRow, RecordsPage};
use janus_model::chat::{ChatDir, ChatPlace};
use janus_model::record::LogOwner;
use janus_model::record::RecordKind;
use janus_model::record::ops::{self, OpAnswer, RecordOp};
use janus_model::record::status::RecordStatus;
use janus_session::RecordSnapshot;
use janus_session::{row_title, team_of};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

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
    /// The team it is one of (`team_of`), by id; `None` for a chat, a deleted
    /// team's run, or one whose folder no team has.
    pub team: Option<String>,
    /// That team's name now, or as the run recorded it when the team is gone; `None`
    /// with no team.
    pub team_name: Option<String>,
    /// The name of the project a chat works in (`ChatDir::Project`); `None` for a chat
    /// in a directory of its own and for any other run.
    pub project: Option<String>,
}

/// What a list shows of a run's snapshot (`snapshot`): its team, and its members by name
/// and face. The whole snapshot, every member's instructions and resources, is the run page's
/// (`GET /api/runs/{id}`); a page of thirty runs with it came to hundreds of kilobytes.
fn listed_snapshot(snapshot: &Value) -> Value {
    let pick = |v: &Value, keys: &[&str]| -> Value {
        Value::Object(keys.iter().filter_map(|k| v.get(*k).map(|x| (k.to_string(), x.clone()))).collect())
    };
    let mut out = serde_json::Map::new();
    if snapshot.get("team").is_some() {
        out.insert("team".into(), pick(&snapshot["team"], &["id", "name", "path"]));
    }
    if let Some(members) = snapshot["members"].as_array() {
        let members =
            members.iter().map(|m| pick(m, &["id", "name", "employee", "color", "initials", "lead"])).collect();
        out.insert("members".into(), Value::Array(members));
    }
    if let Some(chat) = snapshot.get("chat") {
        out.insert("chat".into(), chat.clone());
    }
    Value::Object(out)
}

/// The name of the project chat `row` works in, if it works in one of the person's.
// @project-doc docs/domains/20261120-chats.md#chat_app
pub fn chat_project(row: &RecordRow) -> Option<String> {
    ChatPlace::of(&row.snapshot).filter(|c| c.dir == ChatDir::Project)?;
    Some(janus_model::chat::project_name(Path::new(&row.workdir)))
}

impl Holding {
    /// `rows` as the run lists show them, written in `lang`.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
    pub fn listed(&self, rows: Vec<RecordRow>, lang: Lang) -> Result<Vec<ListedRun>> {
        let teams = self.library.teams()?;
        let listed = rows
            .into_iter()
            .map(|row| {
                let facts = self.facts(&row);
                let delete = OpAnswer::of(facts.allowed(RecordOp::Delete), lang);
                let team = team_of(&row, &teams);
                let team_name = team.as_ref().map(|id| {
                    let now = teams.iter().find(|team| &team.id == id).map(|team| team.name.clone());
                    now.unwrap_or_else(|| RecordSnapshot::team_in(&row.snapshot).map(|t| t.name).unwrap_or_default())
                });
                // A paused run is not at work: nothing starts in it until the person continues it.
                let at_work = row.status.is_active() && !self.goals.paused(&row.id);
                let (title, label) = (row_title(&row, lang), self.row_label(&row, lang));
                let project = chat_project(&row);
                let row = RecordRow { snapshot: listed_snapshot(&row.snapshot), ..row };
                ListedRun { owner: row.kind.owner(), title, label, row, delete, at_work, team, team_name, project }
            })
            .collect();
        Ok(listed)
    }

    /// The teams with something at work now: a goal of theirs (`team_of`) that is queued,
    /// starting or running and not paused, or one of their Loops awake. The sidebar marks them.
    // @project-doc docs/architecture/20261206-macos_screens.md#screens_sidebar
    pub fn working_teams(&self) -> Result<Vec<String>> {
        use RecordStatus::*;
        let page = RecordsPage {
            kind: RecordKind::Goal,
            team: None,
            statuses: Some(vec![Queued, Starting, Running]),
            loop_id: None,
            before: None,
            limit: 500,
        };
        let teams = self.library.teams()?;
        let mut out: Vec<String> = self
            .k
            .db
            .records_page(&page)?
            .0
            .iter()
            .filter(|r| !self.goals.paused(&r.id))
            .filter_map(|r| team_of(r, &teams))
            .collect();
        out.extend(self.loops.loops()?.into_iter().filter(|l| l.awake).map(|l| l.team));
        out.sort();
        out.dedup();
        Ok(out)
    }
}
