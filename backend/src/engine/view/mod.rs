//! What a record's event log (a goal run's or a Solo's) comes to for the person: its subtasks and their attempts, what each agent
//! is doing, the requests that wait on someone, the messages on their way, the deliveries, the
//! shared board's facts and where a delivery's review stands. One fold over the events, here and
//! nowhere else: the app shows what this serves and computes none of it
//! (docs/decisions/20261126-backend_owns_derived_state.md).
//!
//! The fold takes events one at a time (`Fold::apply`), so a run that gains events is brought up
//! to date from where it stood (`Views`), and a replayed position is the same fold over the first
//! events (`?until=`). It serves facts, not wording: kinds, ids, numbers and the agents' own text;
//! the app writes them in the person's language.

mod aside;
pub use aside::{commands_in, last_from_person, retractable, session_controls};
mod audit;
mod board;
mod card;
mod cards;
pub mod checks;
pub mod docs;
mod evidence;
pub mod feed;
mod folds;
pub mod lines;
mod page;
pub mod preview;
pub mod resources;
mod review;
mod sessions;
pub use sessions::{Whose, member_key};
mod state;
pub mod suggest;
#[cfg(test)]
pub(crate) mod testkit;
#[cfg(test)]
mod tests;
mod turns;
mod words;

use crate::base::lang::Lang;
use crate::base::wire::wire_enum;
use crate::engine::record::events::EventKind;
use crate::engine::record::status::RecordStatus;
use crate::engine::record::{RecordKind, SoloKind};
use crate::engine::session::delivery::{Delivery, PromptChannel};
use crate::engine::session::status::{MemberStatus, StatusNote};
use crate::store::db::Event;
use crate::team::run::model::event_data::OutputKind;
use crate::team::run::model::evidence::Verdict;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub use crate::engine::session::messages::visible_text;
pub use crate::engine::session::requests::PermissionKind;
pub use board::{BoardFacts, InputMode, PauseCause, PendingFact, PendingKind, QuickAction};
pub use card::{delivered_unfinished, pending, row_label, row_title};
pub use review::{Review, ReviewStage, Unfinished, left_unfinished};
pub use state::*;
pub use words::{Words, said, unfinished};

/// Everything one fold keeps: the run's state, what the board needs besides it, the events the
/// conversations show, the lines each of their changes shows, and the run's Markdown files.
// @project-doc docs/architecture/20261031-frontend.md#event_derivation
#[derive(Clone, Default)]
pub struct Fold {
    pub state: RunState,
    board: board::BoardFold,
    /// How many of each subtask's verifications failed (`verification.failed`).
    failed_checks: BTreeMap<String, usize>,
    audit: audit::AuditFold,
    shown: HashMap<i64, Event>,
    diffs: BTreeMap<i64, Vec<DiffView>>,
    docs: docs::DocsFold,
    traces: page::TraceFold,
    /// The checks events carry (a result, a verification), by seq.
    checks: BTreeMap<i64, Vec<Value>>,
    /// What a consolidation of the team memory changed, as its last `memory.consolidated` says.
    consolidated: Option<Value>,
    /// The events the group's posts are made from.
    feed: feed::FeedFold,
    /// The usage ledger, kept up to date with the events (`/usage`).
    pub usage: crate::usage::Running,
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
    pub lines: Vec<crate::team::run::model::diff::Mark>,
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
        if let (EventKind::VerificationFailed, Some(t)) = (e.kind(), &e.subtask) {
            *self.failed_checks.entry(t.clone()).or_default() += 1;
        }
        let null = Value::Null;
        let d = e.data.as_ref().unwrap_or(&null);
        self.docs.apply(e, d);
        self.traces.apply(e, d);
        self.feed.apply(e);
        if e.kind() == EventKind::MemoryConsolidated {
            self.consolidated = Some(d.clone());
        }
        let checks = list(&d["checks"]);
        if !checks.is_empty() {
            self.checks.insert(e.seq, checks.to_vec());
        }
        if sessions::in_conversation(e, d) {
            // A tool call's edits are its `diffs` (`old`, `new`); an approval's are the diffs in the
            // content of the call it asks about (`oldText`, `newText`).
            let approval = e.kind() == EventKind::ApprovalRequested;
            let (old, new) = if approval { ("oldText", "newText") } else { ("old", "new") };
            let items: Vec<&Value> = if approval {
                list(&d["content"]).iter().filter(|c| c["type"] == "diff").collect()
            } else {
                list(&d["diffs"]).iter().collect()
            };
            let changes: Vec<DiffView> = items
                .into_iter()
                .map(|x| {
                    let (a, b) = (text(&x[old]), text(&x[new]));
                    let (mut lines, (added, removed)) = crate::team::run::model::diff::edit(&a, &b);
                    let mut path = text(&x["path"]);
                    // What the person approves reads as what it is: characters that do not show
                    // are spelled out (`cards`, `text::show_hidden`).
                    if approval {
                        path = crate::base::text::show_hidden(&path);
                        for m in &mut lines {
                            m.text = crate::base::text::show_hidden(&m.text);
                        }
                    }
                    DiffView { path, added, removed, lines }
                })
                .collect();
            if !changes.is_empty() {
                self.diffs.insert(e.seq, changes);
            }
            self.shown.insert(e.seq, e.clone());
        }
    }

    /// The run's Markdown files that exist now (`docs`); `work` is where its worktree is or was,
    /// `home` the person's (`~/x` in a message).
    pub fn docs(&self, work: &std::path::Path, home: &std::path::Path) -> Vec<docs::Doc> {
        let run = &self.state.run;
        let exists = |p: &str| std::path::Path::new(p).exists();
        let moved = docs::Moved::of(&run.workdir, &run.repo, work, exists);
        self.docs.existing(&run.workdir, home, moved.as_ref(), exists)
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
        let mut review = review::review(&self.state, live);
        if let Some(r) = review.as_mut() {
            words.review(r);
        }
        let counts =
            |seq: i64, i: usize| self.diffs.get(&seq).and_then(|c| c.get(i)).map_or((0, 0), |c| (c.added, c.removed));
        let name = if self.state.run.kind == RecordKind::Solo(SoloKind::Loop) {
            words.title.clone()
        } else {
            words.name("lead")
        };
        let only = layout.session.as_deref();
        let drawn =
            sessions::Drawn { events: &self.shown, counts: &counts, lang: words.lang, detail, name: &name, only };
        let mut sessions = sessions::sessions(&self.state, live, replaying, &drawn);
        // The group: the lead's conversation with the posts everyone should see in their place.
        let posts = self.feed.posts(&self.state, review.as_ref(), words);
        let lead_key = sessions::member_key("lead");
        let lead_shown = only.is_none_or(|k| k == lead_key);
        if let Some(lead) = sessions.get_mut(&lead_key).filter(|_| lead_shown) {
            let pushes: Vec<i64> = self
                .shown
                .values()
                .filter(|e| e.kind() == EventKind::SessionPrompt && e.subtask.is_none())
                .filter(|e| e.data.as_ref().and_then(PromptChannel::of) == Some(PromptChannel::Board))
                .map(|e| e.seq)
                .collect();
            feed::merge(&mut lead.rows, &posts, &pushes);
            if !detail {
                feed::summarize_results(&mut lead.rows, |seq| self.checks.contains_key(&seq));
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
            Some(RecordStatus::Interrupted) => Some(words.resume_note(true)),
            Some(RecordStatus::Failed) => Some(words.resume_note(false)),
            _ => None,
        };
        // Janus paused the run itself: why, above the run card, with 「继续」.
        let pause_note = board
            .pending
            .iter()
            .find(|o| o.kind == PendingKind::RunPaused)
            .filter(|_| !replaying)
            .map(|o| words.paused_problem(&o.data));
        let clock = crate::base::text::Clock { now: jiff::Timestamp::now().as_millisecond(), zone: words.zone.clone() };
        let lines = lines::lines(&lines::Ctx {
            st: &self.state,
            words,
            events: &self.shown,
            clock,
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
        let mut check_table = checks::CheckTable::default();
        let checks = self.checks.iter().map(|(seq, c)| (*seq, check_table.lines(c, words.lang))).collect();
        let evidence = evidence::subtasks(&self.state, words, &mut check_table);
        let delivery = evidence::delivery(&self.state, words, &mut check_table);
        let audit = self.audit.rules(words);
        RecordView {
            state,
            lines,
            cards,
            checks,
            board,
            review,
            sessions,
            diffs,
            docs: vec![],
            capsule,
            members: card::members(&self.state, &self.failed_checks, words),
            audit_line: audit::line(&audit, self.state.seq, words),
            audit,
            evidence,
            delivery,
            check_table,
            live,
            at_work: status.is_some_and(RecordStatus::is_active),
            actions: BTreeMap::new(),
            title: String::new(),
            read_only,
            resume_note,
            pause_note,
            token_note: None,
            consolidated: self.consolidated.as_ref().map(|d| Consolidated::of(d, words)),
            page: page::Page::default(),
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

    /// Only what the inbox reads: what waits on the person and the latest delivery's review,
    /// without copying the run's state or working out the rest of the board and the sessions.
    pub fn asks(&self, live: bool, words: &Words) -> Asks {
        let mut pending = self.board.yours(&self.state);
        for o in &mut pending {
            words.pending_fact(o, &self.state);
        }
        let mut review = review::review(&self.state, live);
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
}

/// What a run asks of the person, as the inbox reads it (`Fold::asks`).
pub struct Asks {
    /// What waits on the person, worded.
    pub pending: Vec<board::PendingFact>,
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
/// acted on (`App::open_proposal`); an older one open was replaced.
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
    /// The checks events carry (a result, a verification), by seq: each a line of `check_table`.
    pub checks: BTreeMap<i64, Vec<usize>>,
    /// Every check line `checks`, `evidence` and `delivery` show, each once, and their methods.
    #[serde(flatten)]
    pub check_table: checks::CheckTable,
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
    pub capsule: crate::base::pill::Pill,
    /// The members panel: each member's row.
    pub members: Vec<card::MemberLine>,
    /// The audit page's system rules over the log, each kept or not.
    pub audit: Vec<audit::Rule>,
    /// The audit page's line over those rules: whether they all hold and how many do not.
    pub audit_line: audit::RulesLine,
    /// Each subtask's acceptance evidence, by its id.
    pub evidence: BTreeMap<String, evidence::SubtaskEvidence>,
    /// The latest delivery's evidence: the round's numbers and each subtask's row.
    pub delivery: Option<evidence::DeliveryEvidence>,
    /// The run is in the service's memory.
    pub live: bool,
    /// At work at this position (`RecordStatus::is_active`: its lead starting, or running): its
    /// elapsed time ticks and the lists mark it live.
    pub at_work: bool,
    /// What can be done to the whole run now, by `RecordOp` (`engine::record::ops::answers`); filled in by the
    /// service, which knows its memory of the run.
    pub actions: BTreeMap<&'static str, crate::engine::record::ops::OpAnswer>,
    /// What the run is called, as the lists call it (`card::row_title`); filled in by the service,
    /// which has its record.
    pub title: String,
    /// Nothing can be done in it any more: a stopped run the service no longer holds.
    pub read_only: bool,
    /// Above the run card while it stopped short and can go on: what happened and what to do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_note: Option<String>,
    /// Above the run card while Janus has paused the run itself: who broke off again, why, and
    /// 「继续」 (`Words::paused_problem`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pause_note: Option<crate::base::problem::Problem>,
    /// Under the run card: the token usage reference it was given (`Words::token_note`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_note: Option<String>,
    /// A consolidation of the team memory that finished: how many memories it changed and
    /// removed, and its summary in a sentence (`text`); `null` before it finishes and for other runs.
    pub consolidated: Option<Consolidated>,
    /// The run page's lines and lists around the board (`page`).
    pub page: page::Page,
    /// The group's topics and who is at work (`feed`); the group itself is the lead's
    /// conversation in `sessions`.
    pub feed: feed::Feed,
    /// Asked for (`Layout::events`) with a session: the events its rows are made of and its newest
    /// one, by seq. A long run's log is megabytes, its conversation's rows a fraction of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<Event>>,
}

/// What a consolidation of the team memory changed (`memory.consolidated`), as its page says it.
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

/// The folds of the runs someone asked about, each kept at the newest event it has seen, so the
/// next ask reads only the events after it.
#[derive(Default)]
/// Each run's fold behind a lock of its own: the map's lock is held only to find it, so one run's
/// view being worked out (a big run takes tens of milliseconds) does not hold up another's or the
/// inbox.
pub struct Views {
    kept: std::sync::Mutex<HashMap<String, Kept>>,
    /// Counts the asks, so the last one is the highest.
    asks: std::sync::atomic::AtomicU64,
}

/// A run's fold and which ask last asked about it.
struct Kept {
    fold: std::sync::Arc<std::sync::Mutex<Fold>>,
    used: u64,
}

impl Views {
    /// Runs kept besides the ones the inbox reads: the last asked about, such as a finished run
    /// whose page is open. Forgotten at every read of the inbox, such a run's next view folded its
    /// whole log again, six times the time of the kept fold's.
    pub const RECENT: usize = 8;

    /// `with` over run `id`'s fold, brought up to its newest stored event by `read` (the events
    /// after a seq) first. The fold is not copied.
    pub fn current<R>(
        &self,
        id: &str,
        read: impl FnOnce(i64) -> anyhow::Result<Vec<Event>>,
        with: impl FnOnce(&Fold) -> R,
    ) -> anyhow::Result<R> {
        self.current_mut(id, read, |f| with(f))
    }

    /// As `current`, able to change what the fold keeps (a ledger made again from the log).
    pub fn current_mut<R>(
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
    pub fn keep_only(&self, keep: &std::collections::HashSet<String>) {
        let mut map = self.kept.lock().unwrap();
        let mut others: Vec<(u64, String)> =
            map.iter().filter(|(id, _)| !keep.contains(*id)).map(|(id, k)| (k.used, id.clone())).collect();
        others.sort_by_key(|a| std::cmp::Reverse(a.0));
        let recent: std::collections::HashSet<String> =
            others.into_iter().take(Self::RECENT).map(|(_, id)| id).collect();
        map.retain(|id, _| keep.contains(id) || recent.contains(id));
    }

    /// Forget run `id` (deleted).
    pub fn forget(&self, id: &str) {
        self.kept.lock().unwrap().remove(id);
    }
}

// JSON as the events carry it, read as the app used to: a missing field is empty.

/// A field as text: a string as it is, a number or a boolean written out, null empty.
pub fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Number(n) => n.as_i64().map_or_else(|| n.to_string(), |i| i.to_string()),
        Value::Bool(b) => b.to_string(),
        other => other.to_string(),
    }
}

/// An event's data, null when it has none.
fn data(e: &Event) -> &Value {
    e.data.as_ref().unwrap_or(&Value::Null)
}

/// An array field's items as text.
pub fn texts(v: &Value) -> Vec<String> {
    list(v).iter().map(text).collect()
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}

/// Present and not empty, zero or false (an array or object counts whatever it holds).
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// A verdict an independent verification may give.
fn verdict(v: &Value) -> Option<Verdict> {
    v.as_str().and_then(Verdict::parse)
}

/// Whether a `member.status` says the session's turn is over and it waits for the next message:
/// Janus writes `waiting_for_input` only then.
pub(crate) fn turn_over(d: &Value) -> bool {
    d["status"].as_str().and_then(MemberStatus::parse) == Some(MemberStatus::WaitingForInput)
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

/// `t` with its Markdown marks dropped (links to their text, `**`, backticks, heading marks), for
/// a preview cut to a length.
pub(crate) fn plain(t: &str) -> String {
    // A link `[text](target)` keeps its text: the target has no whitespace, the text no newline.
    let mut s = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let link = after.find(']').filter(|&close| close > 0 && !after[..close].contains('\n')).and_then(|close| {
            let target = after[close + 1..].strip_prefix('(')?;
            let end = target.find(')').filter(|&e| e > 0 && !target[..e].contains(char::is_whitespace))?;
            Some((close, close + 2 + end + 1))
        });
        match link {
            Some((close, len)) => {
                s.push_str(&rest[..open]);
                s.push_str(&after[..close]);
                rest = &after[len..];
            }
            None => {
                s.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    s.push_str(rest);
    let s = s.replace("**", "").replace('`', "");
    s.split('\n')
        .map(|line| {
            let marks = line.len() - line.trim_start_matches('#').len();
            if marks > 0 { line[marks..].trim_start() } else { line }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A goal as lists and headers show it: its first line with any text, without Markdown marks (a
/// goal can be a long pasted brief).
pub fn goal_title(g: &str) -> String {
    let first = g.split('\n').map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    plain(first).trim().to_string()
}
