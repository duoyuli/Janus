//! `janus-view`: what a record's event log (a goal run's or a Solo's) comes to for the person: its
//! subtasks and their attempts, what each agent is doing, the requests that wait on someone, the
//! messages on their way, the deliveries, the shared board's facts and where a delivery's review
//! stands. One fold over the events, here and nowhere else: the app shows what this serves and
//! computes none of it (docs/decisions/20261223-data_and_state.md#derived_state).
//!
//! The fold takes events one at a time (`Fold::apply`), so a run that gains events is brought up
//! to date from where it stood (`Views`), and a replayed position is the same fold over the first
//! events (`?until=`). The fold holds facts; the words the person reads are written from them, in
//! their language, when a view is served (`words`).
//!
//! A leaf package: only the service depends on it. Goal runs, the Loops and the steward read it
//! through `janus_ports::RecordViews`, which `Views` answers; the session layer asks what the
//! person said last through `janus_session::SaidSource`; where goal runs and Solos meet puts a
//! record's page together from it.

mod acts;
pub mod api;
mod aside;
mod asked;
pub use aside::{commands_in, last_from_person, retractable, session_controls};
mod audit;
mod background;
mod board;
mod card;
mod cards;
mod command;
mod dispatched;
pub mod docs;
mod edits;
pub mod feed;
mod files;
mod folds;
mod handed;
pub use folds::Views;
mod headings;
pub mod inbox;
mod issues;
pub mod lines;
mod links;
mod older;
pub mod outcome;
pub mod output;
mod page;
mod pages;
pub use pages::Pages;
pub mod preview;
pub mod resources;
mod rest;
mod review;
mod sessions;
mod store;
mod stream;
mod subagents;
pub use sessions::Whose;
pub use subagents::SubagentPage;
mod state;
pub mod suggest;
pub mod testkit;
#[cfg(test)]
mod tests;
pub mod timeline;
mod turns;
mod unfold;
mod waiting;
mod words;

use janus_base::lang::Lang;
use janus_base::wire_enum;
use janus_model::json::{list, text, texts, truthy};
use janus_model::record::events::EventKind;
use janus_model::record::goal_title;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::run::event_data::OutputKind;
use janus_model::session::delivery::Delivery;
use janus_model::session::status::{MemberStatus, StatusNote};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub use board::BoardFacts;
use janus_model::pending::{PauseCause, PendingFact, PendingKind};
use janus_model::session::permission::PermissionKind;
use janus_session::messages::visible_text;
pub use review::{Review, ReviewStage};
pub use state::*;
pub use words::{QuotaNow, Words};

/// Everything one fold keeps: the run's state, what the board needs besides it, the events the
/// conversations show, the lines each of their changes shows, and the run's Markdown files.
// @project-doc docs/architecture/20261031-frontend.md#event_derivation
#[derive(Clone, Default)]
pub struct Fold {
    pub state: RunState,
    board: board::BoardFold,
    audit: audit::AuditFold,
    shown: HashMap<i64, Event>,
    diffs: BTreeMap<i64, Vec<DiffView>>,
    docs: docs::DocsFold,
    traces: page::TraceFold,
    /// What a consolidation of the project memory changed, as its last `memory.consolidated` says.
    consolidated: Option<Value>,
    /// The events the group's posts are made from.
    feed: feed::FeedFold,
    /// Every question, approval and form, as its card says it.
    asked: asked::AskedFold,
    /// Who worked when.
    timeline: timeline::TimelineFold,
    /// The usage ledger, kept up to date with the events (`/usage`).
    pub usage: janus_agents::usage::Running,
}

/// One file change an event carries (a tool call's edit, the edit an approval asks about), as it
/// reads.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DiffView {
    pub path: String,
    /// Lines added and removed over the change.
    pub added: usize,
    pub removed: usize,
    /// The changed lines with three lines of context.
    pub lines: Vec<janus_model::run::diff::Mark>,
    /// The changed lines past the last of `lines`.
    #[serde(skip_serializing_if = "feed::is_zero")]
    pub rest: usize,
}

/// The lead's words `e` without the marker it confirmed its goal with (`goal_settle::unmarked`), when there is one:
/// Janus asked for it, and it is nothing to the person. With nothing else in it, the conversation leaves it out.
fn without_marker(e: &Event) -> Option<Event> {
    if e.kind() != EventKind::MemberMessage || !e.in_lead_session() {
        return None;
    }
    let said = janus_model::session::goal_settle::unmarked(e.data.as_ref()?["text"].as_str()?)?;
    let mut e = e.clone();
    e.text = said.clone();
    e.data.as_mut()?["text"] = Value::from(said);
    Some(e)
}

impl Fold {
    /// The sessions Janus paused the run for, while its pause holds or a restart kept it
    /// (`board::JanusPause`); none while it is not paused or the person paused it.
    pub fn janus_paused(&self) -> Option<Vec<PauseCause>> {
        self.board.janus_pause.as_ref().map(|p| p.causes.clone())
    }

    pub fn apply(&mut self, e: &Event) {
        self.usage.apply(e);
        self.state.apply(e);
        self.board.apply(&self.state, e);
        self.audit.apply(e, e.data.as_ref().unwrap_or(&Value::Null));
        let null = Value::Null;
        let d = e.data.as_ref().unwrap_or(&null);
        self.docs.apply(e, d);
        self.traces.apply(e, d);
        self.feed.apply(e);
        self.asked.apply(e);
        self.state.subagents.apply(e);
        self.timeline.apply(&self.state, e, d);
        if e.kind() == EventKind::MemoryConsolidated {
            self.consolidated = Some(d.clone());
        }
        if sessions::in_conversation(e, d) {
            // A tool call's edits are its `diffs` (`old`, `new`); an approval's are the diffs in the
            // content of the call it asks about (`oldText`, `newText`).
            let approval = e.kind() == EventKind::ApprovalRequested;
            let items: Vec<&Value> = if approval {
                list(&d["content"]).iter().filter(|c| c["type"] == "diff").collect()
            } else {
                list(&d["diffs"]).iter().collect()
            };
            let changes = edits::views(&items, approval);
            if !changes.is_empty() {
                self.diffs.insert(e.seq, changes);
            }
            self.shown.insert(e.seq, without_marker(e).unwrap_or_else(|| e.clone()));
        }
    }

    /// The run's Markdown files that exist now (`docs`); `work` is where its worktree is or was,
    /// `home` the person's (`~/x` in a message).
    pub fn docs(&self, work: &std::path::Path, home: &std::path::Path) -> Vec<docs::Doc> {
        let run = &self.state.run;
        let exists = |p: &str| std::path::Path::new(p).exists();
        let top = docs::top_of(&run.workdir, work);
        let moved = docs::Moved::of(&top, &run.repo, exists);
        self.docs.existing(docs::Places { workdir: &run.workdir, top: &top, home, moved: moved.as_ref() }, exists)
    }

    /// Where the run's files are counted from, its own directory being `work`.
    pub fn tree(&self, work: &std::path::Path) -> janus_model::run::tree::Tree {
        let workdir = &self.state.run.workdir;
        janus_model::run::tree::Tree::of(workdir.as_ref(), Some(docs::top_of(workdir, work).as_ref()))
    }

    /// The commands the agent of conversation `key` offered and whether its session is open
    /// (`live`: the run is in the service's memory), with the member it talks to, for the
    /// composer's suggestions (`suggest::suggestions`), worked out outside the fold: finding files
    /// after `@` may list the working directory. No member for a conversation the run does not have.
    pub fn menu(&self, key: &str, live: bool) -> (suggest::Menu, Option<String>) {
        let talks = sessions::talks_to(&self.state, key, live);
        let seqs = self.state.sessions.events_of(key);
        let evs: Vec<&Event> = seqs.iter().filter_map(|s| self.shown.get(s)).collect();
        let open = talks.as_ref().is_none_or(|(_, open)| *open);
        let said = if open { suggest::Said::Now } else { suggest::Said::Before };
        (suggest::Menu { commands: aside::commands(&evs), said }, talks.map(|(w, _)| w.member))
    }

    /// Whose conversation `key` is, and whether its Agent offers its own `/mcp`: what the session's
    /// resources (`resources::resources`) are read for. None for a conversation the run does not have.
    pub fn whose(&self, key: &str) -> Option<(Whose, bool)> {
        let w = sessions::whose(&self.state, key)?;
        let seqs = self.state.sessions.events_of(key);
        let evs: Vec<&Event> = seqs.iter().filter_map(|s| self.shown.get(s)).collect();
        Some((w, aside::commands(&evs).iter().any(|c| c.name == "mcp")))
    }

    /// The newest event folded in.
    pub fn seq(&self) -> i64 {
        self.state.seq
    }

    /// What the run page shows, written in `words` and laid out as `layout` asks. `live`: the run
    /// is in the service's memory; without it no lead session is there to work or to be held,
    /// whatever the last events said. `replaying`: a past position, where nothing can be sent.
    pub fn view(&self, live: bool, replaying: bool, words: &Words, layout: Layout) -> RecordView {
        let detail = layout.detail;
        let mut board = self.board.facts(&self.state);
        words.board(&mut board, &self.state);
        let mut review = review::review(&self.state, live, words.cannot_lead(self.state.run.kind).is_some());
        if let Some(r) = review.as_mut() {
            words.review(r);
        }
        let counts =
            |seq: i64, i: usize| self.diffs.get(&seq).and_then(|c| c.get(i)).map_or((0, 0), |c| (c.added, c.removed));
        let only = layout.session.as_deref();
        // The group: the lead's conversation with the posts everyone should see in their place.
        let posts = self.feed.posts(&self.state, &self.asked, review.as_ref(), words);
        let news: Vec<i64> = posts.iter().filter(|p| p.is_news()).map(|p| p.seq).collect();
        let clock = janus_base::text::Clock { now: jiff::Timestamp::now().as_millisecond(), zone: words.zone.clone() };
        let drawn = sessions::Drawn {
            events: &self.shown,
            counts: &counts,
            asked: &self.asked,
            news: &news,
            lang: words.lang,
            detail,
            reports: words.reports,
            member: &|id| words.name(id),
            words,
            clock: &clock,
            stopped: words.loop_stopped.as_deref(),
            only,
        };
        let mut sessions = sessions::sessions(&self.state, live, replaying, &drawn);
        let lead_key = sessions::member_key("lead");
        let lead_shown = only.is_none_or(|k| k == lead_key);
        if let Some(lead) = sessions.get_mut(&lead_key).filter(|_| lead_shown) {
            let said = feed::said_by_posts(self.shown.values(), &posts);
            feed::merge(&mut lead.rows, &posts, &said);
            if !detail {
                feed::summarize_results(&mut lead.rows);
            }
            if !detail && self.state.run.kind == RecordKind::Solo(SoloKind::Chat) {
                older::leave_out(&mut lead.rows, &layout.from);
            }
        }
        // The events of the session shown: only their lines and diffs are written out.
        let keep: Option<HashSet<i64>> =
            only.map(|k| sessions.get(k).map(|s| s.events.iter().copied().collect()).unwrap_or_default());
        // With the events (`Layout::events`): only the rows in view at first, and those the person
        // opened, are drawn, so only their events and lines come; a long run's conversation is
        // mostly work folded away. The newest event says how long the session has been quiet.
        let in_view: Option<HashSet<i64>> = only.filter(|_| layout.events).map(|k| {
            let s = sessions.get(k);
            let mut seqs = turns::in_view(s.map_or(&[][..], |s| &s.rows), &layout.open);
            seqs.extend(s.and_then(|s| s.events.last()));
            seqs
        });
        let capsule = card::capsule(&self.state, review.as_ref(), words);
        let status = self.state.run.status;
        let read_only = !live && status == Some(RecordStatus::Cancelled);
        let resume_note = match status {
            _ if replaying => None,
            Some(RecordStatus::Interrupted | RecordStatus::Failed)
                if let Some(off) = words.cannot_lead(self.state.run.kind) =>
            {
                Some(off.text(words.lang))
            }
            // Nothing broke off: Janus closed its session between turns, to open again.
            Some(RecordStatus::Interrupted) if self.state.run.parked => None,
            Some(RecordStatus::Interrupted) => Some(words.resume_note(true, self.state.run.stopped_paused)),
            Some(RecordStatus::Failed) => Some(words.resume_note(false, false)),
            _ => None,
        };
        let queue_note = match status {
            Some(RecordStatus::Queued) => Some(words.queue_note(true)),
            Some(RecordStatus::Cancelled)
                if self.state.run.kind == RecordKind::Goal && self.state.members.is_empty() =>
            {
                Some(words.queue_note(false))
            }
            _ => None,
        };
        // Janus paused the run itself: why, above the run card, with 「继续」.
        let pause_note = board
            .pending
            .iter()
            .find(|o| o.kind == PendingKind::RunPaused)
            .filter(|_| !replaying)
            .map(|o| words.paused_problem(&o.data));
        let timeline = self.timeline.view(&self.state, words, &timeline::At { live, replaying, now: clock.now });
        // What stands by itself in some conversation, not among a turn's calls.
        let own = sessions.values().flat_map(|s| &s.rows).filter_map(|r| match r {
            turns::Row::Item { seq, .. } => Some(*seq),
            _ => None,
        });
        let own: HashSet<i64> = own.collect();
        let lines = lines::lines(&lines::Ctx {
            st: &self.state,
            words,
            events: &self.shown,
            asked: &self.asked,
            own: &own,
            clock,
            live,
            only: in_view.as_ref().or(keep.as_ref()),
        });
        let cards = cards::cards(&self.state, &board.pending, words, live, replaying);
        // A waiting request's card shows its diff wherever it is answered.
        let diffs = match &keep {
            Some(keep) => self
                .diffs
                .iter()
                .filter(|(seq, _)| keep.contains(seq) || cards.iter().any(|c| c.seq == **seq))
                .map(|(seq, d)| (*seq, d.clone()))
                .collect(),
            None => self.diffs.clone(),
        };
        let feed = feed::feed(&posts);
        let events = in_view.map(|seqs| {
            let mut seqs: Vec<i64> = seqs.into_iter().collect();
            seqs.sort_unstable();
            seqs.iter().filter_map(|q| self.shown.get(q).cloned()).collect::<Vec<_>>()
        });
        let mut state = self.state.clone();
        words.pills(&mut state);
        words.problems(&mut state);
        let audit = self.audit.rules(words);
        RecordView {
            state,
            lines,
            cards,
            board,
            review,
            sessions,
            diffs,
            docs: vec![],
            capsule,
            members: card::members(&self.state, words),
            audit_line: audit::line(&audit, self.state.seq, words),
            audit,
            live,
            at_work: status.is_some_and(RecordStatus::is_active),
            actions: BTreeMap::new(),
            title: String::new(),
            read_only,
            resume_note,
            queue_note,
            pause_note,
            token_note: None,
            consolidated: self.consolidated.as_ref().map(|d| Consolidated::of(d, words)),
            page: page::Page::default(),
            timeline,
            feed,
            events,
        }
    }

    /// The run page's own lines and lists for `view` (`page`), once the service has filled in its
    /// documents and title.
    /// `only`: the session the client shows (`Layout::session`); a subtask's trace is worked out only
    /// for its own session, every one's without.
    pub fn page(&self, view: &RecordView, words: &Words, only: Option<&str>) -> page::Page {
        page::page(&self.state, &self.traces, view, words, only)
    }

    /// Request `key` of this record as its card, for the page of the chat that dispatched it.
    fn asked_elsewhere(&self, key: &str, words: &Words) -> Option<janus_model::shown::Asked> {
        self.asked.of_key(key, &self.state, words)
    }

    /// The cards of what the run waits on the person for, for the page of the chat that dispatched it
    /// (`cards::dispatched_cards`).
    fn cards_elsewhere(
        &self,
        live: bool,
        words: &Words,
        of: &cards::Of,
        asks: impl Fn(&str) -> Option<janus_library::employee::Face>,
    ) -> Vec<cards::RequestCard> {
        let mut open = self.board.yours(&self.state);
        for o in &mut open {
            words.pending_fact(o, &self.state);
        }
        let cards = cards::cards(&self.state, &open, words, live, false);
        cards::dispatched_cards(cards, &self.state, (of, words), &self.diffs, asks)
    }

    /// Only what the inbox reads: what waits on the person and the latest delivery's review,
    /// without copying the run's state or working out the rest of the board and the sessions.
    pub fn asks(&self, live: bool, words: &Words) -> Asks {
        let mut pending = self.board.yours(&self.state);
        for o in &mut pending {
            words.pending_fact(o, &self.state);
        }
        let mut review = review::review(&self.state, live, words.cannot_lead(self.state.run.kind).is_some());
        if let Some(r) = review.as_mut() {
            words.review(r);
        }
        Asks { pending, review, result: self.state.result().cloned(), reply: self.state.reply_waiting().cloned() }
    }
}

/// How a client lays the run page out.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    /// The conversations at the detail level: every tool call shown.
    pub detail: bool,
    /// The one session the client shows (`member:lead`, `subtask:T1`): only it is laid out in rows,
    /// with its events' lines, diffs and (a subtask's) trace; the others keep their state without
    /// rows. `None`: everything.
    pub session: Option<String>,
    /// With the events the shown session's rows are made of (`RecordView::events`), so a client
    /// draws the conversation without reading the run's whole log.
    pub events: bool,
    /// The rows of the shown session the person opened (by id): what they show comes with the
    /// events too.
    pub open: Vec<i64>,
    /// The rows a chat's turns are read from further up than their newest (`older`), by id.
    pub from: Vec<i64>,
}

/// What a run asks of the person, as the inbox reads it (`Fold::asks`).
pub struct Asks {
    /// What waits on the person, worded.
    pub pending: Vec<PendingFact>,
    pub review: Option<Review>,
    /// The latest delivery.
    pub result: Option<DeliveryView>,
    /// The lead's reply waiting for the person (`RunState::reply_waiting`).
    pub reply: Option<LeadReply>,
}

/// The fold over a whole log.
pub fn fold(events: &[Event]) -> Fold {
    let mut f = Fold::default();
    for e in events {
        f.apply(e);
    }
    f
}

/// What rows the person just opened bring (`GET /api/runs/{id}/drawn`): the events and lines of
/// the shown session that the view now draws and did not with the rows open before.
#[derive(Serialize)]
pub struct Drawn {
    /// The newest event the view was worked out at.
    pub seq: i64,
    pub events: Vec<Event>,
    pub lines: BTreeMap<i64, lines::Line>,
}

impl Drawn {
    /// What `view` (worked out with the rows open now, `Layout::events`) draws of session `key`
    /// beyond what it drew with the rows `had` open.
    pub fn of(view: RecordView, key: &str, had: &[i64]) -> Drawn {
        let before = view.sessions.get(key).map(|s| turns::in_view(&s.rows, had)).unwrap_or_default();
        let new = |seq: &i64| !before.contains(seq);
        Drawn {
            seq: view.state.seq,
            events: view.events.unwrap_or_default().into_iter().filter(|e| new(&e.seq)).collect(),
            lines: view.lines.into_iter().filter(|(seq, _)| new(seq)).collect(),
        }
    }
}

/// What became of a chat's proposals of digital employees (`employees.proposed`): the newest one, and
/// each one the person created from or declined, by its seq. Only the newest one still open can be
/// acted on (`Solos::open_proposal`); an older one open was replaced.
#[derive(Clone, Debug, Default)]
pub struct Proposals {
    pub newest: i64,
    pub settled: HashMap<i64, Settled>,
}

/// How the person settled a proposal.
#[derive(Clone, Debug)]
pub enum Settled {
    /// The employees made from it and those changed, `(id, name)`.
    Created {
        made: Vec<(String, String)>,
        updated: Vec<(String, String)>,
    },
    Declined,
}

impl Proposals {
    fn apply(&mut self, e: &Event, d: &Value) {
        let of = d["proposal"].as_i64().unwrap_or_default();
        match e.kind() {
            EventKind::EmployeesProposed => self.newest = e.seq,
            EventKind::EmployeesCreated => {
                let people = |k: &str| list(&d[k]).iter().map(|r| (text(&r["id"]), text(&r["name"]))).collect();
                self.settled.insert(of, Settled::Created { made: people("employees"), updated: people("updated") });
            }
            EventKind::EmployeesDeclined => {
                self.settled.insert(of, Settled::Declined);
            }
            _ => {}
        }
    }
}

/// What `GET /api/runs/{id}/view` serves: the state, the board and the review at one position.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordView {
    #[serde(flatten)]
    pub state: RunState,
    /// Each event of the conversations in one line, by seq (`lines`).
    pub lines: BTreeMap<i64, lines::Line>,
    /// The card each request waiting on the person is answered with, in the order they wait.
    pub cards: Vec<cards::RequestCard>,
    pub board: BoardFacts,
    pub review: Option<Review>,
    /// Each conversation's events and what its composer offers, by `subtask:<id>` or `member:<id>`.
    pub sessions: std::collections::BTreeMap<String, sessions::SessionView>,
    /// The file changes the conversations' events carry, by event seq, in their order there.
    pub diffs: BTreeMap<i64, Vec<DiffView>>,
    /// The run's Markdown files that exist (`docs`): what `page.inspector` lists them from.
    #[serde(skip)]
    pub docs: Vec<docs::Doc>,
    /// The run card's status.
    pub capsule: janus_base::pill::Pill,
    /// The members panel: each member's row.
    pub members: Vec<card::MemberLine>,
    /// The audit page's system rules over the log, each kept or not.
    pub audit: Vec<audit::Rule>,
    /// The audit page's line over those rules: whether they all hold and how many do not.
    pub audit_line: audit::RulesLine,
    /// The run is in the service's memory.
    pub live: bool,
    /// At work at this position (`RecordStatus::is_active`: its lead starting, or running): its
    /// elapsed time ticks and the lists mark it live.
    pub at_work: bool,
    /// What can be done to the whole run now, by `RecordOp` (`janus_model::record::ops`); filled in by the
    /// service, which knows its memory of the run.
    pub actions: BTreeMap<&'static str, janus_model::record::ops::OpAnswer>,
    /// What the run is called, as the lists call it (`janus_session::row_title`); filled in by the service,
    /// which has its record.
    pub title: String,
    /// Nothing can be done in it any more: a stopped run the service no longer holds.
    pub read_only: bool,
    /// Above the run card while it stopped short and can go on: what happened and what to do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_note: Option<String>,
    /// Of a run in the dispatch queue, or stopped while it was there: what it waits for, or that nobody had begun.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queue_note: Option<String>,
    /// Above the run card while Janus has paused the run itself: who broke off again, why, and
    /// 「继续」 (`Words::paused_problem`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pause_note: Option<janus_base::problem::Problem>,
    /// Under the run card: the token usage reference it was given (`Words::token_note`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_note: Option<String>,
    /// A consolidation of the project memory that finished: how many memories it changed and
    /// removed, and its summary in a sentence (`text`); `null` before it finishes and for other runs.
    pub consolidated: Option<Consolidated>,
    /// The run page's lines and lists around the board (`page`).
    pub page: page::Page,
    /// Who worked on what, when: one track for each member; `null` for a record that is no goal run.
    pub timeline: Option<timeline::Timeline>,
    /// The group's topics and who is at work (`feed`); the group itself is the lead's
    /// conversation in `sessions`.
    pub feed: feed::Feed,
    /// Asked for (`Layout::events`) with a session: the events its rows are made of and its newest
    /// one, by seq. A long run's log is megabytes, its conversation's rows a fraction of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<Event>>,
}

/// What a consolidation of the project memory changed (`memory.consolidated`), as its page says it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Consolidated {
    pub saved: i64,
    pub forgotten: i64,
    pub summary: String,
    pub text: String,
}

impl Consolidated {
    fn of(d: &Value, words: &Words) -> Self {
        let (saved, forgotten, summary) =
            (d["saved"].as_i64().unwrap_or(0), d["forgotten"].as_i64().unwrap_or(0), text(&d["summary"]));
        let text = words.consolidated(saved, forgotten, &summary);
        Consolidated { saved, forgotten, summary, text }
    }
}

/// The folds of the records someone asked about, each kept at the newest event it has seen, so
/// the next ask reads only the events after it (`Views` holds them). Each record's fold is behind
/// a lock of its own: the map's lock is held only to find it, so one record's view being worked
/// out (a big run takes tens of milliseconds) does not hold up another's or the inbox.
#[derive(Default)]
pub(crate) struct Folds {
    kept: std::sync::Mutex<HashMap<String, Kept>>,
    /// Counts the asks, so the last one is the highest.
    asks: std::sync::atomic::AtomicU64,
}

/// A run's fold and which ask last asked about it.
struct Kept {
    fold: std::sync::Arc<std::sync::Mutex<Fold>>,
    used: u64,
}

impl Folds {
    /// Runs kept besides the ones the inbox reads: the last asked about, such as a finished run
    /// whose page is open. Forgotten at every read of the inbox, such a run's next view folded its
    /// whole log again, six times the time of the kept fold's.
    pub const RECENT: usize = 8;

    /// `with` over run `id`'s fold, brought up to its newest stored event by `read` (the events
    /// after a seq) first. The fold is not copied.
    pub(crate) fn current<R>(
        &self,
        id: &str,
        read: impl FnOnce(i64) -> anyhow::Result<Vec<Event>>,
        with: impl FnOnce(&Fold) -> R,
    ) -> anyhow::Result<R> {
        self.current_mut(id, read, |f| with(f))
    }

    /// As `current`, able to change what the fold keeps (a ledger made again from the log).
    pub(crate) fn current_mut<R>(
        &self,
        id: &str,
        read: impl FnOnce(i64) -> anyhow::Result<Vec<Event>>,
        with: impl FnOnce(&mut Fold) -> R,
    ) -> anyhow::Result<R> {
        let fold = {
            let mut map = self.kept.lock().unwrap();
            let now = self.asks.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let kept = map.entry(id.to_string()).or_insert_with(|| Kept { fold: Default::default(), used: now });
            kept.used = now;
            kept.fold.clone()
        };
        let mut f = fold.lock().unwrap();
        for e in read(f.seq())? {
            f.apply(&e);
        }
        Ok(with(&mut f))
    }

    /// Forget the runs `keep` does not name, but for the `RECENT` last asked about.
    pub(crate) fn keep_only(&self, keep: &std::collections::HashSet<String>) {
        let mut map = self.kept.lock().unwrap();
        let mut others: Vec<(u64, String)> =
            map.iter().filter(|(id, _)| !keep.contains(*id)).map(|(id, k)| (k.used, id.clone())).collect();
        others.sort_by_key(|a| std::cmp::Reverse(a.0));
        let recent: std::collections::HashSet<String> =
            others.into_iter().take(Self::RECENT).map(|(_, id)| id).collect();
        map.retain(|id, _| keep.contains(id) || recent.contains(id));
    }

    /// Forget run `id` (deleted).
    pub(crate) fn forget(&self, id: &str) {
        self.kept.lock().unwrap().remove(id);
    }
}

/// An event's data, null when it has none.
fn data(e: &Event) -> &Value {
    e.data.as_ref().unwrap_or(&Value::Null)
}

/// Whether a `member.status` says the session's turn is over and it waits for the next message:
/// Janus writes `waiting_for_input` only then.
pub(crate) fn turn_over(d: &Value) -> bool {
    d["status"].as_str().and_then(MemberStatus::parse) == Some(MemberStatus::WaitingForInput)
}

/// Whether a `member.status` says a collaborator's turn is over and it waits for the answer to its question
/// again (`StatusNote::StillAsking`).
pub(crate) fn still_asking(d: &Value) -> bool {
    d["note"].as_str().and_then(StatusNote::parse) == Some(StatusNote::StillAsking)
}

/// How a message went into a session (`messages::Delivery`).
/// How a message went in, as its event records it; none when it names no way Janus knows.
pub(crate) fn delivery_of(d: &Value) -> Option<Delivery> {
    d["delivery"].as_str().and_then(Delivery::parse)
}

/// The stored paths of a goal's or a message's images.
fn image_paths(d: &Value) -> Vec<String> {
    list(&d["images"]).iter().map(|i| text(&i["path"])).filter(|p| !p.is_empty()).collect()
}
