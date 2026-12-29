//! The list of what was done, goal runs and chats alike, as the person's clients read it: each row
//! with its title, who does it, its state, what waits in it, its project and whether it can be
//! deleted. A Loop's own session and the consolidations are on their project's pages, not here.

use super::Holding;
use crate::inbox::{Inbox, pressing};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::Pill;
use janus_kernel::records::{RecordRow, RecordsDb, RecordsPage, Within};
use janus_library::employee::Face;
use janus_library::project::Project;
use janus_model::chat::ChatChanges;
use janus_model::inbox::InboxEntry;
use janus_model::record::events::EventKind;
use janus_model::record::glance::RecordGlance;
use janus_model::record::ops::{self, OpAnswer, RecordOp};
use janus_model::record::status::RecordStatus;
use janus_model::record::{LogOwner, RecordKind, SoloKind};
use janus_session::RecordSnapshot;
use janus_session::{project_of, row_title};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// One goal run or chat as the lists show it.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListedRecord {
    #[serde(flatten)]
    pub row: RecordRow,
    /// Whose it is: where it opens and is acted on.
    pub owner: LogOwner,
    /// What it is called in the lists.
    pub title: String,
    /// Who does it: the one person, or the team with its lead first.
    pub people: Vec<Face>,
    /// Its state in a word or two.
    pub label: Pill,
    /// How many things in it wait on the person: its entries in the inbox.
    pub waiting: usize,
    /// What the end of its row says: what waits on the person, how it goes, or when it last moved.
    pub time: String,
    pub delete: ops::OpAnswer,
    /// At work now (`Holding::working`).
    pub at_work: bool,
    /// The project it was made in (`project_of`), by id, also of one left from a removed project;
    /// `None` for a temporary chat.
    pub project: Option<String>,
    /// That project's name now, or as the record keeps it when the project is gone; `None`
    /// with no project.
    pub project_name: Option<String>,
    /// For a chat whose copy has changes the person's branch does not.
    pub in_copy: Option<InCopy>,
    /// In the sidebar, what the chat's digital employee dispatched, which is listed below it instead
    /// of beside it; `None` for a record that dispatched nothing, and in the other lists.
    pub under: Option<Under>,
}

/// What a chat dispatched, below its row in the sidebar.
#[derive(Clone, Serialize)]
pub struct Under {
    /// How many things in all of it wait on the person.
    pub waiting: usize,
    /// What waits on the person there, in its own words when it is one record's: 「等你审批」,
    /// 「2 件等你」; empty when nothing does. The end of the chat's row says it while these are folded.
    pub label: String,
    pub records: Vec<ListedRecord>,
    /// How many of it are not listed.
    pub more: usize,
}

/// What a chat's row says of the changes still in its copy.
#[derive(Clone, Serialize)]
pub struct InCopy {
    pub files: usize,
    /// What pointing at the row says: its title, and 「5 个文件还在副本里，没进 main」.
    pub hint: String,
}

/// Which page of the records a client asks for.
pub struct ListQuery {
    pub within: Option<Within>,
    /// Only what this Loop dispatched.
    pub loop_id: Option<String>,
    /// The creation time and id of the last one already listed.
    pub before: Option<(i64, String)>,
    pub limit: usize,
}

/// A page of the records, and the cursor of the next, if there is one.
#[derive(Serialize)]
pub struct Listed {
    pub records: Vec<ListedRecord>,
    pub next: Option<String>,
}

/// What a list shows of a record's snapshot: its project and who it was given to. Who is in it is
/// `people`; the whole snapshot, every member's instructions and resources, is the record page's
/// (`GET /api/runs/{id}`); a page of thirty runs with it came to hundreds of kilobytes.
fn listed_snapshot(snapshot: &Value) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(project) = snapshot["project"].as_object() {
        let kept = ["id", "name", "path"].iter().filter_map(|k| project.get_key_value(*k));
        out.insert("project".into(), Value::Object(kept.map(|(k, v)| (k.clone(), v.clone())).collect()));
    }
    for key in ["who", "team"] {
        if let Some(v) = snapshot.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    Value::Object(out)
}

impl Holding {
    /// One page of the goal runs and the chats together, newest first, written in `lang`.
    pub fn records(&self, q: ListQuery, lang: Lang) -> Result<Listed> {
        let ListQuery { within, loop_id, before, limit } = q;
        let mut rows = vec![];
        let mut more = false;
        for kind in [RecordKind::Goal, RecordKind::Solo(SoloKind::Chat)] {
            let page = RecordsPage {
                kind,
                within: within.clone(),
                statuses: None,
                loop_id: loop_id.clone(),
                before: before.clone(),
                limit,
            };
            let (found, further) = self.k.db.records_page(&page)?;
            rows.extend(found);
            more |= further;
        }
        self.loops.lists_read();
        rows.sort_by(|a, b| (b.created_at, &b.id).cmp(&(a.created_at, &a.id)));
        more |= rows.len() > limit;
        rows.truncate(limit);
        let next = rows.last().filter(|_| more).map(|r| format!("{}:{}", r.created_at, r.id));
        let going = self.going()?;
        rows.retain(|r| project_of(r).is_none_or(|id| !going.contains(&id)));
        Ok(Listed { records: self.listed(rows, lang)?, next })
    }

    /// `rows` as the lists show them, written in `lang`.
    pub fn listed(&self, rows: Vec<RecordRow>, lang: Lang) -> Result<Vec<ListedRecord>> {
        let inbox = self.inbox(lang, janus_base::util::now_ms())?;
        self.listed_with(rows, &inbox, lang)
    }

    /// `listed`, with the inbox read already.
    pub(crate) fn listed_with(&self, rows: Vec<RecordRow>, inbox: &Inbox, lang: Lang) -> Result<Vec<ListedRecord>> {
        let projects = self.library.projects()?;
        let looks = self.library.looks()?;
        let busy: HashSet<String> = self.at_work().into_iter().collect();
        let clock = self.k.clock();
        let mut waiting: HashMap<&str, Vec<&InboxEntry>> = HashMap::new();
        for e in &inbox.pending {
            waiting.entry(&e.run).or_default().push(e);
        }
        let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
        let logged = self.k.db.last_logged(&ids.iter().map(String::as_str).collect::<Vec<_>>())?;
        let in_copies: Vec<&str> = rows
            .iter()
            .filter(|r| r.kind == RecordKind::Solo(SoloKind::Chat) && r.snapshot["worktree"].is_object())
            .map(|r| r.id.as_str())
            .collect();
        let mut left: HashMap<String, ChatChanges> = HashMap::new();
        for (id, e) in self.k.db.latest_events(&in_copies, EventKind::ChatChanges)? {
            left.extend(e.data.and_then(|d| ChatChanges::deserialize(d).ok()).map(|c| (id, c)));
        }
        let listed = rows
            .into_iter()
            .map(|row| {
                let RecordGlance { title, label, project, project_name, .. } = self.glance(&row, &projects, lang);
                let facts = self.facts(&row);
                let delete = OpAnswer::of(facts.allowed(RecordOp::Delete), lang);
                let at_work = self.working(&row.id, row.kind.owner(), row.status, &busy);
                let asked = waiting.get(row.id.as_str()).map(Vec::as_slice).unwrap_or_default();
                let time = match asked.iter().max_by_key(|e| pressing(e.tone)) {
                    Some(e) => e.label.clone(),
                    None if at_work => in_progress(lang).into(),
                    None => self
                        .resting(&row, &label, lang)
                        .unwrap_or_else(|| clock.brief(logged.get(&row.id).copied().unwrap_or(row.created_at), lang)),
                };
                let people = self.library.people_of(&row.snapshot, &looks);
                let (owner, waiting) = (row.kind.owner(), asked.len());
                let in_copy = left
                    .get(&row.id)
                    .and_then(|c| Some(InCopy { files: c.files, hint: format!("{title}\n{}", c.words(lang)?) }));
                let row = RecordRow { snapshot: listed_snapshot(&row.snapshot), ..row };
                ListedRecord {
                    row,
                    owner,
                    title,
                    people,
                    label,
                    waiting,
                    time,
                    delete,
                    at_work,
                    project,
                    project_name,
                    in_copy,
                    under: None,
                }
            })
            .collect();
        Ok(listed)
    }

    /// What a record that nothing waits in and nobody works on says of itself at the end of its
    /// row; `None` for one that is done, which says when it last moved.
    fn resting(&self, row: &RecordRow, label: &Pill, lang: Lang) -> Option<String> {
        if row.kind != RecordKind::Goal {
            return None;
        }
        match row.status {
            // Its place in the queue is on its page: here the row has no room for it.
            RecordStatus::Queued if !self.goals.paused(&row.id) => Some(lang.pick("排队中", "Queued").into()),
            RecordStatus::Delivered => None,
            _ => Some(label.text.clone()),
        }
    }

    /// Whether a record is at work now: a goal that goes on, or a lead, a chat's agent in a turn
    /// (`busy`, `Holding::at_work`). A chat that is open between messages is not, nor is a paused
    /// goal, in which nothing starts until the person continues it.
    pub(crate) fn working(&self, id: &str, owner: LogOwner, status: RecordStatus, busy: &HashSet<String>) -> bool {
        (busy.contains(id) || owner == LogOwner::Run && status.is_active()) && !self.goals.paused(id)
    }

    /// Record `row` in short: its title, state and project (its name now when it is among
    /// `projects`), written in `lang`.
    pub(crate) fn glance(&self, row: &RecordRow, projects: &[Project], lang: Lang) -> RecordGlance {
        let project = project_of(row);
        let project_name = project.as_ref().map(|id| {
            let now = projects.iter().find(|project| &project.id == id).map(|project| project.name.clone());
            now.unwrap_or_else(|| project_was(row))
        });
        RecordGlance {
            id: row.id.clone(),
            title: row_title(row, lang),
            label: self.row_label(row, lang),
            paused: self.paused(row),
            project,
            project_name,
        }
    }
}

/// What a row at work says, and the group of them.
pub(crate) fn in_progress(lang: Lang) -> &'static str {
    lang.pick("进行中", "In progress")
}

/// What `row`'s project was called when it was made.
pub(crate) fn project_was(row: &RecordRow) -> String {
    RecordSnapshot::project_in(&row.snapshot).map(|t| t.name).unwrap_or_default()
}
