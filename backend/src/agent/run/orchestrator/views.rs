//! What the person's clients read about runs, from `run_view`: one run's view at a position of
//! its log, and the inbox across every run, with what the person did with its entries.
// @project-doc docs/interfaces/20261206-http_api_run_views.md#run_view

use crate::agent::record::chat::{ChatDir, ChatPlace};
use crate::agent::record::ops;
use crate::agent::record::ops::RunOp;
use crate::agent::record::status::RunStatus;
use crate::agent::record::{LogOwner, RecordKind, SoloKind};
use crate::agent::run::orchestrator::Run;
use crate::agent::session::events::EventKind;
use crate::agent::view::{
    Alert, Asks, Candidate, Drawn, Fold, InboxEntry, Layout, RunView, Words, fold, inbox_entries, pending, row_label,
    row_title,
};
use crate::agent::view::{resources, suggest};
use crate::app::App;
use crate::base::lang::Lang;
use crate::base::pill::Pill;
use crate::store::db::{Event, InboxMark, RecordRow, RecordsPage};
use anyhow::Result;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// The inbox as `GET /api/inbox` serves it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inbox {
    /// What waits now, newest first.
    pub pending: Vec<InboxEntry>,
    /// What the person put off, the soonest back first.
    pub later: Vec<InboxEntry>,
    /// When the next entry put off comes back (ms): ask again then.
    pub next_wake: Option<i64>,
    /// What waits in each team, by its id: one row per goal or Loop, in `pending`'s order.
    pub by_team: BTreeMap<String, Vec<Waiting>>,
    /// How many of `pending` wait in each team (its goals' and its Loops'), by its id: the
    /// number beside it in the sidebar and on its page.
    pub team_counts: BTreeMap<String, usize>,
    /// What waits in each run with something in `pending`, by its id.
    pub by_run: BTreeMap<String, RunWaiting>,
    /// What the app's system notifications say: each entry of `pending`, and each chat whose reply
    /// waits for the person.
    pub alerts: Vec<Alert>,
}

/// What waits in one run: how many of `pending`, and the pill its row in the lists shows instead of
/// its own `label` meanwhile.
#[derive(Serialize)]
pub struct RunWaiting {
    pub count: usize,
    pub label: Pill,
}

/// One row of a team's 「等你处理」: a goal, or one of its Loops, with what waits there.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    /// The run that waits: a goal, or the Loop's session.
    pub run: String,
    /// Whose it is: where it opens.
    pub owner: LogOwner,
    /// The Loop whose session it is; `None` for a goal.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#loop: Option<String>,
    /// The goal's title, or the Loop's.
    pub title: String,
    /// What it waits on at a glance: the one thing by name, or how many.
    pub label: String,
    /// Red when an agent is held up until the person answers, amber when every entry can wait.
    pub tone: crate::base::pill::Tone,
    /// Its entries in `pending`, by key.
    pub entries: Vec<String>,
}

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
    /// At work now (`RunStatus::is_active`: its lead starting, or running): the lists mark it live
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
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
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
// @project-doc docs/architecture/20261206-macos_screens.md#screens
pub fn team_of(row: &RecordRow, teams: &[crate::team::Team]) -> Option<String> {
    if row.kind == RecordKind::Solo(SoloKind::Chat) {
        return None;
    }
    let id = crate::agent::view::text(&row.snapshot["team"]["id"]);
    if id.is_empty() {
        teams.iter().find(|team| team.path == row.workdir).map(|team| team.id.clone())
    } else {
        Some(id)
    }
}

/// The name of the project chat `row` works in, if it works in one of the person's.
// @project-doc docs/domains/20261120-chats.md#chat_app
pub fn chat_project(row: &RecordRow) -> Option<String> {
    ChatPlace::of(&row.snapshot).filter(|c| c.dir == ChatDir::Project)?;
    Some(crate::chat::project_name(Path::new(&row.workdir)))
}

/// What waits in each run of `pending`: its count, and the pill its row shows while it waits.
fn waiting_by_run(entries: &[InboxEntry], lang: Lang) -> BTreeMap<String, RunWaiting> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for e in entries {
        *counts.entry(e.run.clone()).or_default() += 1;
    }
    counts.into_iter().map(|(run, count)| (run, RunWaiting { count, label: pending(count, lang) })).collect()
}

impl App {
    /// `rows` as the run lists show them, written in `lang`.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_list
    pub fn listed(&self, rows: Vec<RecordRow>, lang: Lang) -> Result<Vec<ListedRun>> {
        let teams = self.teams()?;
        let listed = rows
            .into_iter()
            .map(|row| {
                let facts = self.facts(&row);
                let delete = ops::answer(&facts, RunOp::Delete, lang);
                let team = team_of(&row, &teams);
                let team_name = team.as_ref().map(|id| {
                    let now = teams.iter().find(|team| &team.id == id).map(|team| team.name.clone());
                    now.unwrap_or_else(|| crate::agent::view::text(&row.snapshot["team"]["name"]))
                });
                let at_work = row.status.is_active();
                let (title, label) = (row_title(&row, lang), row_label(&row, lang));
                let project = chat_project(&row);
                let row = RecordRow { snapshot: listed_snapshot(&row.snapshot), ..row };
                ListedRun { owner: row.kind.owner(), title, label, row, delete, at_work, team, team_name, project }
            })
            .collect();
        Ok(listed)
    }

    /// The teams with something at work now: a goal of theirs (`team_of`) that is queued,
    /// starting or running, or one of their Loops awake. The sidebar marks them.
    // @project-doc docs/architecture/20261206-macos_screens.md#screens
    pub fn working_teams(&self) -> Result<Vec<String>> {
        use RunStatus::*;
        let page = RecordsPage {
            kind: RecordKind::Goal,
            team: None,
            statuses: Some(vec![Queued, Starting, Running]),
            loop_id: None,
            before: None,
            limit: 500,
        };
        let teams = self.teams()?;
        let mut out: Vec<String> = self.db.records_page(&page)?.0.iter().filter_map(|r| team_of(r, &teams)).collect();
        for l in self.loops(None)? {
            if l["status"]["phase"] == "awake" {
                out.push(crate::agent::view::text(&l["team"]));
            }
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    /// Run `id`'s view written in `lang`, up to and including seq `until` (all of it without),
    /// laid out as `layout` asks. `None` when there is no such run.
    pub fn run_view(&self, id: &str, until: Option<i64>, lang: Lang, layout: Layout) -> Result<Option<RunView>> {
        let Some(row) = self.db.record(id)? else { return Ok(None) };
        let mut words = Words::of(lang, &row.snapshot, self.time_zone());
        words.title = row_title(&row, lang);
        if row.kind == RecordKind::Solo(SoloKind::Loop) {
            words.loop_title = self.loop_of(id).map(|def| def.title());
        }
        // A replayed position has no live session to work or to be held.
        let live = until.is_none() && self.holding(id).is_some();
        let facts = self.facts(&row);
        let work = self.cfg.layout.run(row.kind, id).work;
        let show = |f: &Fold, replaying: bool| {
            let mut view = f.view(live, replaying, &words, layout.clone());
            view.state.report_problems_with_logs(id);
            view.docs = f.docs(&work, &self.cfg.host_home);
            view.title = words.title.clone();
            view.token_note = words.token_note(&row.snapshot);
            view.page = f.page(&view, &words, layout.session.as_deref());
            view
        };
        let mut view = match until {
            Some(until) => show(&self.fold_until(id, until)?, true),
            None => self.views.current(id, |after| self.db.events(id, after), |f| show(f, false))?,
        };
        view.actions = ops::answers(&facts, until.is_some(), lang);
        Ok(Some(view))
    }

    /// What opening the rows `layout.open` of the shown session brings besides the rows `had`
    /// open before: their events and lines (`run_view::Drawn`); `None` when there is no such run.
    pub fn drawn(
        &self,
        id: &str,
        until: Option<i64>,
        lang: Lang,
        layout: Layout,
        had: &[i64],
    ) -> Result<Option<Drawn>> {
        let key = layout.session.clone().unwrap_or_default();
        Ok(self.run_view(id, until, lang, layout)?.map(|view| Drawn::of(view, &key, had)))
    }

    /// Run `id`'s usage ledger, up to and including seq `until` (all of it without); `None` when
    /// there is no such run. The whole log is read only for a replayed position, or when the
    /// running ledger must be made again (`usage::Running`). A live page asks with `until` its
    /// newest event: that is the kept fold's position, and its running ledger answers.
    pub fn usage_ledger(&self, id: &str, until: Option<i64>) -> Result<Option<crate::usage::Ledger>> {
        if self.db.record(id)?.is_none() {
            return Ok(None);
        }
        let ledger = self.views.current_mut(
            id,
            |after| self.db.events(id, after),
            |f| -> Result<Option<crate::usage::Ledger>> {
                // Events written since the position asked for: the ledger at it is not this one.
                if until.is_some_and(|until| until != f.seq()) {
                    return Ok(None);
                }
                if let Some(l) = f.usage.ledger() {
                    return Ok(Some(l));
                }
                // Made again from the log up to the fold's own position, and kept: exactly the
                // ledger asked for, and the next ask (the live page's always names a position)
                // reads it instead of the whole log again.
                f.usage = crate::usage::Running::of(&self.db.events_until(id, f.seq())?);
                Ok(f.usage.ledger())
            },
        )??;
        if let Some(ledger) = ledger {
            return Ok(Some(ledger));
        }
        let events = match until {
            Some(until) => self.db.events_until(id, until)?,
            None => self.db.events(id, 0)?,
        };
        Ok(Some(crate::usage::ledger(&events)))
    }

    /// Run `id`'s fold up to and including seq `until`.
    fn fold_until(&self, id: &str, until: i64) -> Result<Fold> {
        Ok(fold(&self.db.events_until(id, until)?))
    }

    /// `with` over run `id`'s fold now, or at seq `until`; `None` when there is no such run.
    pub fn with_fold<R>(&self, id: &str, until: Option<i64>, with: impl FnOnce(&Fold) -> R) -> Result<Option<R>> {
        if self.db.record(id)?.is_none() {
            return Ok(None);
        }
        Ok(Some(match until {
            Some(until) => with(&self.fold_until(id, until)?),
            None => self.views.current(id, |after| self.db.events(id, after), with)?,
        }))
    }

    /// What the composer of conversation `key` in run `id` offers for `draft`
    /// (`suggest::suggestions`): the commands its session offered, or, before it offered any, the
    /// newest its Agent offered in any run; and the working directory's files. `None` for a run or a
    /// conversation that is not there.
    // @project-doc docs/interfaces/20261206-http_api_run_views.md#run_suggest
    pub fn suggest(&self, id: &str, key: &str, draft: &str, lang: Lang) -> Result<Option<suggest::Suggestions>> {
        let Some(row) = self.db.record(id)? else { return Ok(None) };
        let live = self.holding(id).is_some();
        // The run's fold only for the agent's commands: a working directory listed after `@` does not
        // hold up the run's view.
        let Some((mut menu, member)) = self.with_fold(id, None, |f| f.menu(key, live))? else { return Ok(None) };
        if menu.commands.is_empty()
            && let Some(member) = member
        {
            let snapshot = row.snapshot["members"].as_array().map(Vec::as_slice).unwrap_or_default();
            let agent = snapshot.iter().find(|m| m["id"] == member.as_str()).and_then(|m| m["agent"].as_str());
            if let Some(d) = agent.map(|c| self.db.last_commands(c)).transpose()?.flatten() {
                menu = suggest::Menu { commands: crate::agent::view::commands_in(&d), said: suggest::Said::Elsewhere };
            }
        }
        let cwd = Path::new(&row.workdir);
        Ok(Some(suggest::suggestions(&menu, draft, lang, |q| self.files.search(cwd, q, 20))))
    }

    /// What reaches conversation `key` of run `id` from the resource library, for `/janus:mcp` and
    /// `/janus:skills`: what its session's opening recorded it was given, its own calls and reads,
    /// and each item as the library has it now. `None` for a run or a conversation that is not there.
    // @project-doc docs/interfaces/20261206-http_api_run_views.md#run_resources
    pub fn session_resources(&self, id: &str, key: &str, lang: Lang) -> Result<Option<resources::Resources>> {
        let Some(Some((whose, agent_mcp))) = self.with_fold(id, None, |f| f.whose(key))? else { return Ok(None) };
        use EventKind::{AttemptStarted, McpRouted, MemberStatus, SkillUsed};
        let evs = self.db.events_of_kinds(id, &[AttemptStarted, MemberStatus, McpRouted, SkillUsed])?;
        let own: Vec<&Event> = evs.iter().filter(|e| whose.holds(e)).collect();
        // The newest opening of this session says what it was given.
        let delivered = own
            .iter()
            .rev()
            .filter(|e| matches!(e.kind(), AttemptStarted | MemberStatus))
            .find_map(|e| e.data.as_ref().map(|d| &d["config"]["resources"]).filter(|r| r.is_array()));
        let library: HashMap<String, Value> = match self.library_view()?["resources"].take() {
            Value::Array(items) => {
                items.into_iter().map(|i| (i["id"].as_str().unwrap_or_default().to_string(), i)).collect()
            }
            _ => HashMap::new(),
        };
        Ok(Some(resources::resources(delivered, &own, &library, agent_mcp, lang)))
    }

    /// What run `row` asks of the person now, worded in `lang`, as the inbox reads it
    /// (`Fold::asks`); the steward reads it for the runs it dispatched.
    pub(crate) fn run_asks(&self, row: &RecordRow, lang: Lang) -> Result<Asks> {
        let words = Words::of(lang, &row.snapshot, self.time_zone());
        let live = self.holding(&row.id).is_some();
        self.views.current(&row.id, |after| self.db.events(&row.id, after), |f| f.asks(live, &words))
    }

    /// Everything that waits on the person, in `lang`, split by what they put off; `now` is the
    /// time a snooze is compared with. Marks of entries that are gone are forgotten.
    // @project-doc docs/architecture/20261206-macos_screens.md#inbox
    pub fn inbox(&self, lang: Lang, now: i64) -> Result<Inbox> {
        use RunStatus::*;
        let rows = |kind: RecordKind| -> Result<Vec<RecordRow>> {
            let page = RecordsPage {
                kind,
                team: None,
                statuses: Some(vec![Starting, Running, Delivered, Interrupted, Failed]),
                loop_id: None,
                before: None,
                limit: 500,
            };
            Ok(self.db.records_page(&page)?.0)
        };
        // A chat with no open session asks nothing (the next message reopens it); a Loop asks
        // whether or not its session is open.
        let mut candidates = rows(RecordKind::Goal)?;
        candidates.extend(rows(RecordKind::Solo(SoloKind::Chat))?.into_iter().filter(|r| r.status.is_active()));
        candidates.extend(rows(RecordKind::Solo(SoloKind::Loop))?);
        candidates.extend(rows(RecordKind::Solo(SoloKind::Consolidation))?);
        let teams = self.teams()?;
        let names: HashMap<String, String> = teams.iter().map(|team| (team.id.clone(), team.name.clone())).collect();
        let mut all = vec![];
        let mut replies = vec![];
        let mut read = HashSet::new();
        for row in &candidates {
            let team_id = crate::agent::view::text(&row.snapshot["team"]["id"]);
            let team_name = if row.kind == RecordKind::Solo(SoloKind::Chat) {
                lang.pick("对话", "Chat").to_string()
            } else {
                names.get(&team_id).cloned().unwrap_or_else(|| crate::agent::view::text(&row.snapshot["team"]["name"]))
            };
            let c = Candidate { row, team_name };
            let words = Words::of(lang, &row.snapshot, self.time_zone());
            let asks = if c.reads_events() {
                read.insert(row.id.clone());
                Some(self.run_asks(row, lang)?)
            } else {
                None
            };
            all.extend(inbox_entries(&c, asks.as_ref(), &words));
            replies.extend(asks.as_ref().and_then(|a| Alert::reply(row, a, lang)));
        }
        self.views.keep_only(&read);
        let keys: HashSet<String> = all.iter().map(|e| e.key.clone()).collect();
        self.db.keep_inbox_marks(&keys)?;
        let marks = self.db.inbox_marks()?;
        let (mut pending, mut later) = (vec![], vec![]);
        for mut e in all {
            let mark = marks.get(&e.key).copied().unwrap_or_default();
            if mark.ignored {
                continue;
            }
            match mark.snoozed_until.filter(|until| e.can_wait && *until > now) {
                Some(until) => {
                    e.snoozed_until = Some(until);
                    later.push(e);
                }
                None => pending.push(e),
            }
        }
        pending.sort_by_key(|e| std::cmp::Reverse(e.ts));
        later.sort_by_key(|e| e.snoozed_until);
        let next_wake = later.first().and_then(|e| e.snoozed_until);
        let by_team = self.waiting_by_team(&pending, &candidates, &teams, lang)?;
        let team_counts =
            by_team.iter().map(|(team, rows)| (team.clone(), rows.iter().map(|w| w.entries.len()).sum())).collect();
        let by_run = waiting_by_run(&pending, lang);
        let alerts = pending.iter().map(Alert::of).chain(replies).collect();
        Ok(Inbox { pending, later, next_wake, by_team, team_counts, by_run, alerts })
    }

    /// What waits in each team: `pending` folded into one row per goal of the team (its
    /// record names the team, or works in its folder) or per Loop of it, newest first, so the
    /// team's page, its count in the sidebar and the inbox agree. Chats and consolidations
    /// are not a team's rows.
    // @project-doc docs/architecture/20261206-macos_screens.md#screens
    fn waiting_by_team(
        &self,
        pending: &[InboxEntry],
        rows: &[RecordRow],
        teams: &[crate::team::Team],
        lang: Lang,
    ) -> Result<BTreeMap<String, Vec<Waiting>>> {
        let loops = self.loops(None)?;
        let mut out: BTreeMap<String, Vec<Waiting>> = BTreeMap::new();
        for e in pending {
            let place = match e.run_kind {
                RecordKind::Goal => rows
                    .iter()
                    .find(|r| r.id == e.run)
                    .and_then(|r| team_of(r, teams))
                    .map(|team| (team, None, e.run_title.clone())),
                RecordKind::Solo(SoloKind::Loop) => loops.iter().find(|l| l["solo"] == e.run.as_str()).map(|l| {
                    let text = |k: &str| crate::agent::view::text(&l[k]);
                    (text("team"), Some(text("id")), text("title"))
                }),
                RecordKind::Solo(SoloKind::Chat) | RecordKind::Solo(SoloKind::Consolidation) => None,
            };
            let Some((team, r#loop, title)) = place else { continue };
            let list = out.entry(team).or_default();
            match list.iter_mut().find(|w| w.run == e.run) {
                Some(w) => w.entries.push(e.key.clone()),
                None => list.push(Waiting {
                    run: e.run.clone(),
                    owner: e.owner,
                    r#loop,
                    title,
                    label: String::new(),
                    tone: crate::base::pill::Tone::Amber,
                    entries: vec![e.key.clone()],
                }),
            }
        }
        for w in out.values_mut().flatten() {
            // The most pressing of its entries' colours, in the inbox's own words.
            let tones = w.entries.iter().filter_map(|k| pending.iter().find(|e| &e.key == k)).map(|e| e.tone);
            w.tone = tones.max_by_key(|t| pressing(*t)).unwrap_or(crate::base::pill::Tone::Amber);
            w.label = match w.entries.as_slice() {
                [one] => pending.iter().find(|e| &e.key == one).map(|e| e.label.clone()).unwrap_or_default(),
                many => {
                    let n = many.len();
                    crate::base::lang::tr!(lang, "{n} 件事", "{n} Items")
                }
            };
        }
        Ok(out)
    }

    /// What the person did with inbox entry `key`: put it off until a time (`None` brings it
    /// back), or stopped being reminded of it.
    pub fn mark_inbox(&self, key: &str, mark: InboxMark) -> Result<()> {
        self.db.set_inbox_mark(key, mark)?;
        let _ = self.changes.send(crate::app::Change::Inbox);
        Ok(())
    }
}

/// How pressing a colour of the inbox is, to pick a team row's from its entries'.
fn pressing(t: crate::base::pill::Tone) -> u8 {
    use crate::base::pill::Tone::*;
    match t {
        Red => 4,
        Amber => 3,
        Green => 2,
        Blue | Violet => 1,
        Gray => 0,
    }
}

impl App {
    /// The run's usage ledger, from its events (rules live in `usage`). Read-only: a failure to
    /// read the log gives an empty ledger, never an error, so nothing a person or the lead does
    /// depends on usage being available.
    pub(crate) fn usage(&self, run: &Run) -> crate::usage::Ledger {
        match self.usage_ledger(&run.hub.id, None) {
            Ok(Some(ledger)) => ledger,
            Ok(None) => crate::usage::ledger(&[]),
            Err(err) => {
                crate::base::config::log(format!("usage of {} unavailable: {err:#}", run.hub.id));
                crate::usage::ledger(&[])
            }
        }
    }

    /// Agent ids to display names, for the usage text. Empty when the run is gone (history).
    pub(crate) fn usage_names(run: &Run) -> crate::usage::Names {
        run.hub.members.iter().map(|m| (m.id.clone(), m.name.clone())).collect()
    }
}
