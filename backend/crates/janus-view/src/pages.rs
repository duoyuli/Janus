//! A record's pages as the person's clients read them (`Pages`): its view at a position of its
//! log, the rows a newly opened one draws, what the composer suggests and what reaches a session
//! from the resource library. Whether the record is in memory and what can be done to it are asked
//! where goal runs and Solos meet (`janus_ports::Records`); a Loop's title of the Loops
//! (`janus_ports::SoloStarts`).

use crate::aside::Waiting;
use crate::cards::{Of, RequestCard};
use crate::dispatched::Dispatcher;
use crate::lines::SentBy;
use crate::sessions::member_key;
use crate::store::ViewsDb;
use crate::words::Given;
use crate::{Drawn, Fold, Layout, RecordView, Views, Words, resources, suggest};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_kernel::Kernel;
use janus_kernel::records::numbers::NumbersDb;
use janus_kernel::records::{RecordOrigin, RecordRow, RecordsDb};
use janus_library::Library;
use janus_library::employee::Face;
use janus_library::employee::looks::Looks;
use janus_model::employee::fixed::Fixed;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::ops;
use janus_model::record::{Actor, LogOwner, RecordKind, SoloKind};
use janus_model::shown::{self, Asked, Span};
use janus_model::worktrees::{PlaceWhy, Placed};
use janus_ports::{Records, SoloStarts};
use janus_session::{RecordSnapshot, Sessions, row_title};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// How many of the latest pieces a Loop handed out its page shows.
const LOOP_SHOWS: usize = 100;

/// A record's pages, put together from its fold (`Views`) and what the parts beside it answer.
/// The service holds it (`app.pages`) and serves its routes (`api::record_pages`).
pub struct Pages {
    pub(crate) k: Arc<Kernel>,
    pub(crate) views: Arc<Views>,
    pub(crate) library: Arc<Library>,
    sessions: Arc<Sessions>,
    pub(crate) records: Arc<dyn Records>,
    loops: Arc<dyn SoloStarts>,
}

/// The face among `people`, who work on `row`, of its member `member`: an employee's has their id, an Agent's
/// own its Agent's.
pub(super) fn face_of(row: &RecordRow, member: &str, people: &[Face]) -> Option<Face> {
    let members = super::list(&row.snapshot["members"]);
    let m = members.iter().find(|m| m["id"] == member || (member == "lead" && m["lead"] == true))?;
    let id = [&m["employee"], &m["agent"]].into_iter().find_map(|v| v.as_str().filter(|v| !v.is_empty()))?;
    people.iter().find(|f| f.id == id).cloned()
}

impl Pages {
    pub fn new(
        views: Arc<Views>,
        library: Arc<Library>,
        sessions: Arc<Sessions>,
        records: Arc<dyn Records>,
        loops: Arc<dyn SoloStarts>,
    ) -> Arc<Pages> {
        let k = views.k.clone();
        Arc::new(Pages { k, views, library, sessions, records, loops })
    }

    /// Run `id`'s view written in `lang`, up to and including seq `until` (all of it without),
    /// laid out as `layout` asks. `None` when there is no such run.
    // @project-doc docs/interfaces/20261031-http_api.md#views
    pub fn record_view(&self, id: &str, until: Option<i64>, lang: Lang, layout: Layout) -> Result<Option<RecordView>> {
        let Some(row) = self.k.db.record(id)? else { return Ok(None) };
        let mut words = Words::of(lang, &row.snapshot, self.k.time_zone());
        let token_reference =
            janus_base::config::logged(RecordSnapshot::of(&row.snapshot), &format!("reading run {id}"))
                .and_then(|s| s.token_reference);
        words.title = row_title(&row, lang);
        let of_loop = (row.kind == RecordKind::Solo(SoloKind::Loop)).then(|| self.loops.loop_of(id)).flatten();
        words.loop_title = of_loop.as_ref().map(|l| l.title.clone());
        // One at work or paused by the person says that instead, as on the Loops' page.
        if of_loop.as_ref().is_some_and(|l| l.stopped && !l.awake && !l.paused) {
            words.loop_stopped = self.loops.loops_stopped(lang).map(|p| p.line());
        }
        words.look(&row.snapshot, self.looks(&row.snapshot)?);
        // A replayed position has no live session to work or to be held.
        let live = until.is_none() && self.records.live(id);
        let facts = self.records.facts(&row);
        let from = self.dispatched_from(&row, lang)?;
        words.sent_by = from.as_ref().map(|f| f.sent_by.clone());
        words.told_by = from.as_ref().map(|f| f.told_by.clone());
        words.dispatches = row.dispatches();
        words.sender_deleted = from.as_ref().is_some_and(|f| f.record.is_none());
        words.reports = row.origin.chat_id().is_some() && !words.sender_deleted && !self.k.db.taken_over(id)?;
        words.id = id.to_string();
        words.numbers = self.k.db.numbers_in(id)?.into_iter().map(|(n, r)| ((r.record_id, r.key), n)).collect();
        // What its lines name of the work it dispatched, before they are written.
        let given = match &of_loop {
            Some(l) => self.k.db.dispatched_by(&l.id, 0, LOOP_SHOWS)?,
            None if row.dispatches() => self.k.db.dispatched_by_chat(id)?,
            None => vec![],
        };
        if !given.is_empty() {
            let looks = self.library.looks()?;
            for r in &given {
                let at = self.views.current(&r.id, |f| f.state.deliveries.first().map(|d| d.ts))?;
                let given = Given {
                    title: row_title(r, lang),
                    owner: r.kind.owner(),
                    people: self.library.people_of(&r.snapshot, &looks),
                    agent: Words::of(lang, &r.snapshot, self.k.time_zone()).leads_agent(),
                    delivered: at.filter(|_| r.kind.owner() == LogOwner::Run),
                };
                words.dispatched.insert(r.id.clone(), given);
            }
            words.asked = self.asked_of(&given, &words)?;
        }
        let work = row.kind.copy_dir(&self.k.cfg.layout, id);
        let mut show = |f: &Fold, replaying: bool| -> Result<RecordView> {
            self.views.quota_choices(&row, &f.state, &mut words)?;
            let steward = matches!(row.origin, RecordOrigin::Steward { .. });
            if steward || f.state.msgs.iter().any(|m| m.of_steward) {
                let (sent, told) = self.steward_in(&row, lang)?;
                (words.steward_sent, words.steward_told) = (Some(sent), Some(told));
            }
            let mut view = f.view(live, replaying, &words, layout.clone());
            view.state.report_problems_with_logs(id);
            view.docs = f.docs(&work, &self.k.cfg.host_home);
            view.title = words.title.clone();
            view.token_note = words.token_note(token_reference);
            view.page = f.page(&view, &words, layout.session.as_deref());
            if row.kind == RecordKind::Goal {
                let own = f.state.run.passed.as_ref().map(|p| p.words.clone()).unwrap_or_default();
                let by_steward = words.steward_sent.clone().filter(|_| steward);
                view.page.goal_by = words.sent_by.clone().or(by_steward.map(|by| SentBy { words: own, ..by }));
            }
            Ok(view)
        };
        let mut view = match until {
            Some(until) => show(&self.views.fold_until(id, until)?, true)?,
            None => self.views.current(id, |f| show(f, false))??,
        };
        view.actions = ops::answers(|op| facts.allowed(op), until.is_some(), lang);
        view.page.from = from.and_then(|f| f.record);
        if row.dispatches() {
            view.page.note = Some(Placed::from(PlaceWhy::Dispatcher).words(lang));
        }
        if until.is_none() && !given.is_empty() {
            let turn = view.state.lead_turn();
            let by = Dispatcher { name: words.name(Actor::Lead.as_str()), in_turn: live && !turn.idle };
            view.page.dispatched = Some(self.dispatched(&given, &by, lang)?);
            let cards = self.cards_of(&given, &words)?;
            if let Some(lead) = view.sessions.get_mut(&member_key("lead")) {
                lead.requests.extend(cards.iter().map(|c| Waiting { key: c.key.clone(), row: None }));
            }
            view.cards.extend(cards);
        }
        Ok(Some(view))
    }

    /// The words of `row` on page `page`: its requests go by the numbers they have there.
    fn elsewhere(&self, row: &RecordRow, page: &Words) -> Words {
        let mut words = Words::of(page.lang, &row.snapshot, self.k.time_zone());
        words.id = row.id.clone();
        words.numbers = page.numbers.clone();
        words
    }

    /// Every request of the work a chat dispatched, `rows`, that has a number on the chat's page `words`
    /// is of, as its card there.
    pub(crate) fn asked_of(&self, rows: &[RecordRow], words: &Words) -> Result<HashMap<(String, String), Asked>> {
        let mut out = HashMap::new();
        for row in rows {
            let numbered: Vec<&(String, String)> = words.numbers.keys().filter(|(id, _)| *id == row.id).collect();
            if numbered.is_empty() {
                continue;
            }
            let theirs = self.elsewhere(row, words);
            let from = shown::fill(
                words.lang.pick("来自「{}」", "From “{}”"),
                &[Span::record(&row_title(row, words.lang), &row.id, row.kind.owner())],
            );
            let asked = self.views.current(&row.id, |f| {
                numbered
                    .into_iter()
                    .filter_map(|r| Some((r.clone(), f.asked_elsewhere(&r.1, &theirs)?)))
                    .collect::<Vec<_>>()
            })?;
            out.extend(asked.into_iter().map(|(r, asked)| (r, Asked { from: from.clone(), ..asked })));
        }
        Ok(out)
    }

    /// What the work a chat dispatched, `rows`, waits on the person for, as cards of the chat's own page.
    /// Work the person took over still asks here: taking it over answers nothing.
    pub(crate) fn cards_of(&self, rows: &[RecordRow], page: &Words) -> Result<Vec<RequestCard>> {
        let lang = page.lang;
        let looks = self.library.looks()?;
        let mut out = vec![];
        for row in rows {
            let live = self.records.live(&row.id);
            if !self.views.asks_of(row, live, lang)?.pending.iter().any(|p| p.you) {
                continue;
            }
            let of = Of {
                id: row.id.clone(),
                owner: row.kind.owner(),
                title: row_title(row, lang),
                people: self.library.people_of(&row.snapshot, &looks),
                by: None,
                folder: row.workdir.clone(),
            };
            let asks = |member: &str| face_of(row, member, &of.people);
            let words = self.elsewhere(row, page);
            out.extend(self.views.current(&row.id, |f| f.cards_elsewhere(live, &words, &of, asks))?);
        }
        Ok(out)
    }

    /// How the digital employees a record of `snapshot` can name look now: its members, and in a chat
    /// that proposes changes to digital employees, everyone.
    fn looks(&self, snapshot: &Value) -> Result<Looks> {
        let members = super::list(&snapshot["members"]);
        if Fixed::among(&snapshot["members"]).any(Fixed::proposes) {
            return self.library.looks();
        }
        self.library.looks_of(members.iter().filter_map(|m| m["employee"].as_str()).filter(|id| !id.is_empty()))
    }

    /// What opening the rows `layout.open` of the shown session brings besides the rows `had`
    /// open before: their events and lines (`Drawn`); `None` when there is no such run.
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
    pub fn suggest(&self, id: &str, key: &str, draft: &str, lang: Lang) -> Result<Option<suggest::Suggestions>> {
        let Some(row) = self.k.db.record(id)? else { return Ok(None) };
        let live = self.records.live(id);
        // The run's fold only for the agent's commands: a working directory listed after `@` does not
        // hold up the run's view.
        let Some((mut menu, member)) = self.views.with_fold(id, None, |f| f.menu(key, live))? else { return Ok(None) };
        if menu.commands.is_empty()
            && let Some(member) = member
        {
            let snapshot = RecordSnapshot::of(&row.snapshot)?;
            let agent = snapshot.members().iter().find(|m| m.id == member).map(|m| m.agent.as_str());
            if let Some(d) = agent.map(|c| self.k.db.last_commands(c)).transpose()?.flatten() {
                menu = suggest::Menu { commands: crate::commands_in(&d), said: suggest::Said::Elsewhere };
            }
        }
        let cwd = Path::new(&row.workdir);
        Ok(Some(suggest::suggestions(&menu, draft, lang, |q| self.sessions.files.search(cwd, q, 20))))
    }

    /// What reaches conversation `key` of run `id` from the resource library, for `/janus:mcp` and
    /// `/janus:skills`: what its session's opening recorded it was given, its own calls and reads,
    /// and each item as the library has it now. `None` for a run or a conversation that is not there.
    pub fn session_resources(&self, id: &str, key: &str, lang: Lang) -> Result<Option<resources::Resources>> {
        let Some(Some((whose, agent_mcp))) = self.views.with_fold(id, None, |f| f.whose(key))? else { return Ok(None) };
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
}
