//! What the person's clients read about records, goal runs and Solos, from the record view
//! (`engine::view`): one record's view at a position of its log, the lists, and what a run asks
//! of the person now (`run_asks`, which the inbox and the steward read).

use crate::app::App;
use crate::engine::holding::store::HoldingDb;
use crate::engine::view::{Asks, Drawn, Fold, Layout, RecordView, Words, row_title};
use crate::engine::view::{resources, suggest};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::Pill;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::{RecordRow, RecordsPage};
use janus_model::chat::{ChatDir, ChatPlace};
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::ops::{self, OpAnswer, RecordOp};
use janus_model::record::status::RecordStatus;
use janus_model::record::{LogOwner, RecordKind, SoloKind};
use janus_session::RecordSnapshot;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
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

/// The team run `row` is one of: the one its record names, or (an older record that names
/// none) the one working in its folder. Every client groups runs by it.
// @project-doc docs/architecture/20261206-macos_screens.md#screens_team_home
pub fn team_of(row: &RecordRow, teams: &[janus_library::team::Team]) -> Option<String> {
    if row.kind == RecordKind::Solo(SoloKind::Chat) {
        return None;
    }
    match RecordSnapshot::team_in(&row.snapshot).map(|t| t.id).filter(|id| !id.is_empty()) {
        Some(id) => Some(id),
        None => teams.iter().find(|team| team.path == row.workdir).map(|team| team.id.clone()),
    }
}

/// The name of the project chat `row` works in, if it works in one of the person's.
// @project-doc docs/domains/20261120-chats.md#chat_app
pub fn chat_project(row: &RecordRow) -> Option<String> {
    ChatPlace::of(&row.snapshot).filter(|c| c.dir == ChatDir::Project)?;
    Some(janus_model::chat::project_name(Path::new(&row.workdir)))
}

impl App {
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
                let at_work = row.status.is_active() && !self.paused(&row.id);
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
            .filter(|r| !self.paused(&r.id))
            .filter_map(|r| team_of(r, &teams))
            .collect();
        for l in self.loops(None)? {
            if l["status"]["phase"] == "awake" {
                out.push(crate::engine::view::text(&l["team"]));
            }
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    /// Run `id`'s view written in `lang`, up to and including seq `until` (all of it without),
    /// laid out as `layout` asks. `None` when there is no such run.
    // @project-doc docs/interfaces/20261206-http_api_run_views.md#run_view
    pub fn record_view(&self, id: &str, until: Option<i64>, lang: Lang, layout: Layout) -> Result<Option<RecordView>> {
        let Some(row) = self.k.db.record(id)? else { return Ok(None) };
        let mut words = Words::of(lang, &row.snapshot, self.k.time_zone());
        let token_reference =
            janus_base::config::logged(RecordSnapshot::of(&row.snapshot), &format!("reading run {id}"))
                .and_then(|s| s.token_reference);
        words.title = row_title(&row, lang);
        if row.kind == RecordKind::Solo(SoloKind::Loop) {
            words.loop_title = self.loop_of(id).map(|def| def.title());
        }
        // A replayed position has no live session to work or to be held.
        let live = until.is_none() && self.holding(id).is_some();
        let facts = self.facts(&row);
        let work = row.kind.dirs(&self.k.cfg.layout, id).work;
        let show = |f: &Fold, replaying: bool| {
            let mut view = f.view(live, replaying, &words, layout.clone());
            view.state.report_problems_with_logs(id);
            view.docs = f.docs(&work, &self.k.cfg.host_home);
            view.title = words.title.clone();
            view.token_note = words.token_note(token_reference);
            view.page = f.page(&view, &words, layout.session.as_deref());
            view
        };
        let mut view = match until {
            Some(until) => show(&self.fold_until(id, until)?, true),
            None => self.views.current(id, |after| self.k.db.events(id, after), |f| show(f, false))?,
        };
        view.actions = ops::answers(|op| facts.allowed(op), until.is_some(), lang);
        Ok(Some(view))
    }

    /// What opening the rows `layout.open` of the shown session brings besides the rows `had`
    /// open before: their events and lines (`view::Drawn`); `None` when there is no such run.
    pub fn drawn(
        &self,
        id: &str,
        until: Option<i64>,
        lang: Lang,
        layout: Layout,
        had: &[i64],
    ) -> Result<Option<Drawn>> {
        let key = layout.session.clone().unwrap_or_default();
        Ok(self.record_view(id, until, lang, layout)?.map(|view| Drawn::of(view, &key, had)))
    }

    /// What the composer of conversation `key` in run `id` offers for `draft`
    /// (`suggest::suggestions`): the commands its session offered, or, before it offered any, the
    /// newest its Agent offered in any run; and the working directory's files. `None` for a run or a
    /// conversation that is not there.
    // @project-doc docs/interfaces/20261206-http_api_run_views.md#run_suggest
    pub fn suggest(&self, id: &str, key: &str, draft: &str, lang: Lang) -> Result<Option<suggest::Suggestions>> {
        let Some(row) = self.k.db.record(id)? else { return Ok(None) };
        let live = self.holding(id).is_some();
        // The run's fold only for the agent's commands: a working directory listed after `@` does not
        // hold up the run's view.
        let Some((mut menu, member)) = self.with_fold(id, None, |f| f.menu(key, live))? else { return Ok(None) };
        if menu.commands.is_empty()
            && let Some(member) = member
        {
            let snapshot = RecordSnapshot::of(&row.snapshot)?;
            let agent = snapshot.members().iter().find(|m| m.id == member).map(|m| m.agent.as_str());
            if let Some(d) = agent.map(|c| self.k.db.last_commands(c)).transpose()?.flatten() {
                menu = suggest::Menu { commands: crate::engine::view::commands_in(&d), said: suggest::Said::Elsewhere };
            }
        }
        let cwd = Path::new(&row.workdir);
        Ok(Some(suggest::suggestions(&menu, draft, lang, |q| self.sessions.files.search(cwd, q, 20))))
    }

    /// What reaches conversation `key` of run `id` from the resource library, for `/janus:mcp` and
    /// `/janus:skills`: what its session's opening recorded it was given, its own calls and reads,
    /// and each item as the library has it now. `None` for a run or a conversation that is not there.
    // @project-doc docs/interfaces/20261206-http_api_run_views.md#run_resources
    pub fn session_resources(&self, id: &str, key: &str, lang: Lang) -> Result<Option<resources::Resources>> {
        let Some(Some((whose, agent_mcp))) = self.with_fold(id, None, |f| f.whose(key))? else { return Ok(None) };
        use EventKind::{AttemptStarted, McpRouted, MemberStatus, SkillUsed};
        let evs = self.k.db.events_of_kinds(id, &[AttemptStarted, MemberStatus, McpRouted, SkillUsed])?;
        let own: Vec<&Event> = evs.iter().filter(|e| whose.holds(e)).collect();
        // The newest opening of this session says what it was given.
        let delivered = own
            .iter()
            .rev()
            .filter(|e| matches!(e.kind(), AttemptStarted | MemberStatus))
            .find_map(|e| e.data.as_ref().map(|d| &d["config"]["resources"]).filter(|r| r.is_array()));
        let library: HashMap<String, Value> = match self.library.library_view()?["resources"].take() {
            Value::Array(items) => {
                items.into_iter().map(|i| (i["id"].as_str().unwrap_or_default().to_string(), i)).collect()
            }
            _ => HashMap::new(),
        };
        let warm = |id: &str, revision: &str| self.library.warm_at(id, revision);
        Ok(Some(resources::resources(delivered, &own, &library, &warm, agent_mcp, lang)))
    }

    /// What run `row` asks of the person now, worded in `lang`, as the inbox reads it
    /// (`Fold::asks`); the steward reads it for the runs it dispatched.
    pub(crate) fn run_asks(&self, row: &RecordRow, lang: Lang) -> Result<Asks> {
        let words = Words::of(lang, &row.snapshot, self.k.time_zone());
        let live = self.holding(&row.id).is_some();
        self.views.current(&row.id, |after| self.k.db.events(&row.id, after), |f| f.asks(live, &words))
    }
}
