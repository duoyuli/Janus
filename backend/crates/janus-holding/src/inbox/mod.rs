//! The inbox: everything that waits on the person, across every goal run and Solo, from the same
//! facts the run page shows, so the two never disagree. Each record's entries are its view's
//! (`janus_ports::RecordViews::inbox_entries`); here they are gathered, folded by project and by run
//! for the lists and the sidebar, and put off or let go as the person marked them (`inbox_marks`).

pub mod marks;
mod ports;

use janus_model::inbox::{Alert, At, InboxEntry, InboxKind, RecordEntries};
use janus_model::pending::PendingKind;
use janus_model::solo::ops::resumes_after;

use crate::Holding;
use crate::inbox::marks::InboxMark;
use crate::inbox::marks::InboxMarksDb;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::Pill;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::{RecordRow, RecordsPage};
use janus_library::employee::Face;
use janus_model::record::status::RecordStatus;
use janus_model::record::{LogOwner, RecordKind, SoloKind};
use janus_session::label::pending;
use janus_session::project_of;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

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
    /// What waits in each project, by its id: one row per goal or Loop, in `pending`'s order.
    pub by_project: BTreeMap<String, Vec<Waiting>>,
    /// How many of `pending` wait in each project (its goals' and its Loops'), by its id: the
    /// number beside it in the sidebar and on its page.
    pub project_counts: BTreeMap<String, usize>,
    /// What waits in each run with something in `pending`, by its id.
    pub by_run: BTreeMap<String, RunWaiting>,
    /// What the app's system notifications say: each entry of `pending`, and each chat whose reply
    /// waits for the person.
    pub alerts: Vec<Alert>,
}

/// What waits in one run: how many of `pending`, the pill its row in the lists shows instead of
/// its own `label` meanwhile, and who is in it, the lead first.
#[derive(Serialize)]
pub struct RunWaiting {
    pub count: usize,
    pub label: Pill,
    pub people: Vec<Face>,
}

/// One row of a project's 「等你处理」: a goal, or one of its Loops, with what waits there.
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
    /// The most pressing of its entries' colours (`pressing`).
    pub tone: janus_base::pill::Tone,
    /// Its entries in `pending`, by key.
    pub entries: Vec<String>,
}

/// The kinds of record the inbox reads.
const KINDS: [RecordKind; 4] = [
    RecordKind::Goal,
    RecordKind::Solo(SoloKind::Chat),
    RecordKind::Solo(SoloKind::Loop),
    RecordKind::Solo(SoloKind::Consolidation),
];

impl Holding {
    /// Everything that waits on the person, in `lang`, split by what they put off; `now` is the
    /// time a snooze is compared with. A record whose entries cannot be read is left out (and
    /// logged), not the whole inbox. Reading it changes nothing: marks of entries that are gone
    /// are forgotten by `forget_gone_inbox_marks`.
    pub fn inbox(&self, lang: Lang, now: i64) -> Result<Inbox> {
        let mut candidates = vec![];
        // What was delivered stays delivered and piles up: paged apart, it pushes nothing else out.
        let (delivered, others): (Vec<_>, Vec<_>) =
            RecordStatus::ASKING.into_iter().partition(|s| *s == RecordStatus::Delivered);
        for kind in KINDS {
            for statuses in [&others, &delivered] {
                let page = RecordsPage {
                    kind,
                    within: None,
                    statuses: Some(statuses.clone()),
                    loop_id: None,
                    before: None,
                    limit: 500,
                };
                candidates.extend(self.k.db.records_page(&page)?.0);
            }
        }
        let marks = self.k.db.inbox_marks()?;
        let seen = self.seen_deliveries(&marks)?;
        let going = self.going()?;
        candidates.retain(|row| !seen.contains_key(&row.id) && project_of(row).is_none_or(|id| !going.contains(&id)));
        let projects = self.library.projects()?;
        let names: HashMap<String, String> =
            projects.iter().map(|project| (project.id.clone(), project.name.clone())).collect();
        let mut all = vec![];
        let mut replies = vec![];
        let mut read = HashSet::new();
        for row in &candidates {
            match self.record_entries(row, &names, lang) {
                Ok(e) => {
                    if e.read {
                        read.insert(row.id.clone());
                    }
                    all.extend(e.entries);
                    replies.extend(e.reply);
                }
                Err(err) => janus_base::config::log(format!("inbox: {} left out: {err:#}", row.id)),
            }
        }
        self.views.keep_only(&read);
        let (mut pending, mut later) = (vec![], vec![]);
        for mut e in all {
            match marks.get(&e.key) {
                Some(InboxMark::Ignored) => continue,
                Some(InboxMark::Snoozed { until }) if e.can_wait && *until > now => {
                    e.snoozed_until = Some(*until);
                    later.push(e);
                }
                _ => pending.push(e),
            }
        }
        pending.sort_by_key(|e| std::cmp::Reverse(e.ts));
        later.sort_by_key(|e| e.snoozed_until);
        let next_wake = later.first().and_then(|e| e.snoozed_until);
        let by_project = self.waiting_by_project(&pending, &candidates, lang)?;
        let project_counts = by_project
            .iter()
            .map(|(project, rows)| (project.clone(), rows.iter().map(|w| w.entries.len()).sum()))
            .collect();
        let by_run = self.waiting_by_run(&pending, &candidates, lang)?;
        // A chat that left a question to the person says so in its reply: one notice for both.
        let question = InboxKind::Pending(PendingKind::Question);
        let asks_there =
            |run: &str| pending.iter().any(|e| e.kind == question && e.at.as_ref().is_some_and(|at| at.id == run));
        replies.retain(|r: &Alert| !asks_there(&r.run));
        let alerts = pending.iter().map(Alert::of).chain(replies).collect();
        Ok(Inbox { pending, later, next_wake, by_project, project_counts, by_run, alerts })
    }

    /// The runs at rest whose latest delivery the person has seen, by id, each with its entry's key:
    /// the entry is all they ask, so their logs are not read for it. Every run delivered ends here,
    /// and there are more of them every day.
    fn seen_deliveries(&self, marks: &HashMap<String, InboxMark>) -> Result<HashMap<String, String>> {
        let resting = self.k.db.resting_deliveries()?;
        Ok(resting
            .into_iter()
            .map(|(run, n)| (janus_model::inbox::delivered_key(&run, n), run))
            .filter(|(key, run)| marks.get(key) == Some(&InboxMark::Ignored) && !self.live(run))
            .map(|(key, run)| (run, key))
            .collect())
    }

    /// What waits in each of `rows` that has something among `entries`.
    fn waiting_by_run(
        &self,
        entries: &[InboxEntry],
        rows: &[RecordRow],
        lang: Lang,
    ) -> Result<BTreeMap<String, RunWaiting>> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for e in entries {
            *counts.entry(&e.run).or_default() += 1;
        }
        let looks = self.library.looks()?;
        let asking = rows.iter().filter_map(|row| Some((row, *counts.get(row.id.as_str())?)));
        Ok(asking
            .map(|(row, count)| {
                let people = self.library.people_of(&row.snapshot, &looks);
                (row.id.clone(), RunWaiting { count, label: pending(count, lang), people })
            })
            .collect())
    }

    /// Record `row`'s part of the inbox, from its view; nothing for a record the inbox does not
    /// read (a status that asks nothing, a chat that ended in good order). One that broke off asks only
    /// when its Agent is out of quota, which its view says.
    /// `names` are the projects' names by id.
    fn record_entries(&self, row: &RecordRow, names: &HashMap<String, String>, lang: Lang) -> Result<RecordEntries> {
        let chat = row.kind == RecordKind::Solo(SoloKind::Chat);
        if !KINDS.contains(&row.kind)
            || !RecordStatus::ASKING.contains(&row.status)
            || (chat && row.status == RecordStatus::Delivered)
        {
            return Ok(RecordEntries::default());
        }
        let project_id = janus_model::json::text(&row.snapshot["project"]["id"]);
        let project_name = if project_id.is_empty() {
            lang.pick("临时对话", "Temporary chat").to_string()
        } else {
            names.get(&project_id).cloned().unwrap_or_else(|| janus_model::json::text(&row.snapshot["project"]["name"]))
        };
        let mut read = self.views.inbox_entries(row, project_name, self.live(&row.id), lang)?;
        if let Some(chat) = self.taken_care_of_by(row)? {
            // The chat hears how it went and goes on with it, so the person is not told twice.
            read.entries.retain(|e| !e.kind.told_to_dispatcher());
            read.reply = None;
            for e in read.entries.iter_mut().filter(|e| e.kind.shown_by_dispatcher()) {
                e.at = Some(At { id: chat.id.clone(), owner: chat.kind.owner() });
            }
        }
        Ok(read)
    }

    /// The chat that dispatched `row` and hears what comes of it: none once the person stopped or
    /// deleted that chat, or took `row` over.
    fn taken_care_of_by(&self, row: &RecordRow) -> Result<Option<RecordRow>> {
        let Some(chat) = row.origin.chat_id().map(|id| self.k.db.record(id)).transpose()?.flatten() else {
            return Ok(None);
        };
        let hears = chat.kind == RecordKind::Solo(SoloKind::Chat)
            && resumes_after(SoloKind::Chat, chat.status).is_ok()
            && !self.k.db.taken_over(&row.id)?;
        Ok(hears.then_some(chat))
    }

    /// Forget the marks whose entries are gone (answered elsewhere, a run that moved on), so an
    /// entry that comes again under the same key (a run interrupted a second time) is shown
    /// again: `run`'s marks, or every run's. Only the runs that have marks are read, each in full,
    /// however many runs there are; one whose delivery was seen (`seen_deliveries`) is not.
    pub fn forget_gone_inbox_marks(&self, run: Option<&str>) -> Result<()> {
        let names: HashMap<String, String> = self.library.projects()?.into_iter().map(|t| (t.id, t.name)).collect();
        let seen = self.seen_deliveries(&self.k.db.inbox_marks()?)?;
        for (run, keys) in self.k.db.inbox_marks_by_run(run)? {
            let present: HashSet<String> = match (seen.get(&run), self.k.db.record(&run)?) {
                (Some(key), _) => HashSet::from([key.clone()]),
                (None, Some(row)) => {
                    self.record_entries(&row, &names, Lang::Zh)?.entries.into_iter().map(|e| e.key).collect()
                }
                (None, None) => HashSet::new(),
            };
            let gone: Vec<String> = keys.into_iter().filter(|k| !present.contains(k)).collect();
            self.k.db.forget_inbox_marks(&gone)?;
        }
        Ok(())
    }

    /// Forget gone marks in the background: all of them now, then a run's whenever its status
    /// changes, and all again when the stream of changes ran ahead of this.
    pub fn watch_inbox_marks(self: &Arc<Self>) {
        let app = self.clone();
        let mut changes = self.k.changes.subscribe();
        tokio::spawn(async move {
            let mut run: Option<String> = None;
            loop {
                let a = app.clone();
                let what = run.clone();
                let swept = tokio::task::spawn_blocking(move || a.forget_gone_inbox_marks(what.as_deref())).await;
                janus_base::config::logged(
                    swept.map_err(anyhow::Error::from).and_then(|r| r),
                    "inbox marks not tidied",
                );
                run = loop {
                    match changes.recv().await {
                        Ok(janus_kernel::Change::Run { run, .. }) => break Some(run),
                        Ok(_) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => break None,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                    }
                };
            }
        });
    }

    /// What waits in each project: `pending` folded into one row per goal or chat of the project (its
    /// record names the project) or per Loop of it, newest first, so the project's page, its count
    /// in the sidebar and the inbox agree. A consolidation is not a project's row.
    fn waiting_by_project(
        &self,
        pending: &[InboxEntry],
        rows: &[RecordRow],
        lang: Lang,
    ) -> Result<BTreeMap<String, Vec<Waiting>>> {
        let loops = self.loops.loops()?;
        let mut out: BTreeMap<String, Vec<Waiting>> = BTreeMap::new();
        for e in pending {
            let place = match e.run_kind {
                RecordKind::Goal | RecordKind::Solo(SoloKind::Chat) => rows
                    .iter()
                    .find(|r| r.id == e.run)
                    .and_then(project_of)
                    .map(|project| (project, None, e.run_title.clone())),
                RecordKind::Solo(SoloKind::Loop) => loops
                    .iter()
                    .find(|l| l.solo == e.run)
                    .map(|l| (l.project.clone(), Some(l.id.clone()), l.title.clone())),
                RecordKind::Solo(SoloKind::Consolidation) => None,
            };
            let Some((project, r#loop, title)) = place else { continue };
            let list = out.entry(project).or_default();
            match list.iter_mut().find(|w| w.run == e.run) {
                Some(w) => w.entries.push(e.key.clone()),
                None => list.push(Waiting {
                    run: e.run.clone(),
                    owner: e.owner,
                    r#loop,
                    title,
                    label: String::new(),
                    tone: janus_base::pill::Tone::Amber,
                    entries: vec![e.key.clone()],
                }),
            }
        }
        for w in out.values_mut().flatten() {
            // The most pressing of its entries' colours, in the inbox's own words.
            let tones = w.entries.iter().filter_map(|k| pending.iter().find(|e| &e.key == k)).map(|e| e.tone);
            w.tone = tones.max_by_key(|t| pressing(*t)).unwrap_or(janus_base::pill::Tone::Amber);
            w.label = match w.entries.as_slice() {
                [one] => pending.iter().find(|e| &e.key == one).map(|e| e.label.clone()).unwrap_or_default(),
                many => {
                    let n = many.len();
                    janus_base::tr!(lang, "{n} 件事", "{n} Items")
                }
            };
        }
        Ok(out)
    }

    /// What the person did with inbox entry `key`: put it off or stopped being reminded of it
    /// (`Some`), or brought it back (`None`). Only an entry in the inbox now can be marked: the
    /// mark records whose it is.
    pub fn mark_inbox(&self, key: &str, mark: Option<InboxMark>) -> Result<()> {
        match mark {
            Some(mark) => {
                let inbox = self.inbox(Lang::Zh, janus_base::util::now_ms())?;
                let entry = inbox.pending.iter().chain(&inbox.later).find(|e| e.key == key);
                let Some(entry) = entry else { anyhow::bail!(NotInInbox) };
                self.k.db.set_inbox_mark(key, &entry.run, mark)?;
            }
            None => self.k.db.clear_inbox_mark(key)?,
        }
        let _ = self.k.changes.send(janus_kernel::Change::Inbox);
        Ok(())
    }
}

/// The entry to mark is not in the inbox (any more).
#[derive(Debug)]
pub struct NotInInbox;

impl std::fmt::Display for NotInInbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("收件箱里没有这一条")
    }
}

impl std::error::Error for NotInInbox {}

/// How pressing a colour of the inbox is, to pick a project row's from its entries'.
pub(crate) fn pressing(t: janus_base::pill::Tone) -> u8 {
    use janus_base::pill::Tone::*;
    match t {
        Red => 4,
        Amber => 3,
        Green => 2,
        Blue | Violet => 1,
        Gray => 0,
    }
}
