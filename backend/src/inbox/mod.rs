//! The inbox: everything that waits on the person, across every goal run and Solo, from the same
//! facts the run page shows (`engine::view`), so the two never disagree. Each record's entries are
//! `entries`; here they are gathered, folded by team and by run for the lists and the sidebar, and
//! put off or let go as the person marked them (`inbox_marks`).

pub(crate) mod entries;
pub(crate) mod marks;
pub(crate) mod ports;
#[cfg(test)]
mod tests;

pub use entries::{Alert, Candidate, inbox_entries, reads_events};
use janus_model::inbox::InboxEntry;

use crate::app::App;
use crate::engine::view::{Words, pending};
use crate::inbox::marks::InboxMark;
use crate::inbox::marks::InboxMarksDb;
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::Pill;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::{RecordRow, RecordsPage};
use janus_model::record::events::EventKind;
use janus_model::record::status::RecordStatus;
use janus_model::record::{LogOwner, RecordKind, SoloKind};
use janus_session::team_of;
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
    pub tone: janus_base::pill::Tone,
    /// Its entries in `pending`, by key.
    pub entries: Vec<String>,
}

/// What waits in each run of `pending`: its count, and the pill its row shows while it waits.
fn waiting_by_run(entries: &[InboxEntry], lang: Lang) -> BTreeMap<String, RunWaiting> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for e in entries {
        *counts.entry(e.run.clone()).or_default() += 1;
    }
    counts.into_iter().map(|(run, count)| (run, RunWaiting { count, label: pending(count, lang) })).collect()
}

/// The kinds of record the inbox reads.
const KINDS: [RecordKind; 4] = [
    RecordKind::Goal,
    RecordKind::Solo(SoloKind::Chat),
    RecordKind::Solo(SoloKind::Loop),
    RecordKind::Solo(SoloKind::Consolidation),
];

impl App {
    /// Everything that waits on the person, in `lang`, split by what they put off; `now` is the
    /// time a snooze is compared with. A record whose entries cannot be read is left out (and
    /// logged), not the whole inbox. Reading it changes nothing: marks of entries that are gone
    /// are forgotten by `forget_gone_inbox_marks`.
    // @project-doc docs/architecture/20261206-macos_screens.md#inbox
    pub fn inbox(&self, lang: Lang, now: i64) -> Result<Inbox> {
        let mut candidates = vec![];
        for kind in KINDS {
            let page = RecordsPage {
                kind,
                team: None,
                statuses: Some(RecordStatus::ASKING.to_vec()),
                loop_id: None,
                before: None,
                limit: 500,
            };
            candidates.extend(self.k.db.records_page(&page)?.0);
        }
        let teams = self.library.teams()?;
        let names: HashMap<String, String> = teams.iter().map(|team| (team.id.clone(), team.name.clone())).collect();
        let mut all = vec![];
        let mut replies = vec![];
        let mut read = HashSet::new();
        for row in &candidates {
            if reads_events(row) {
                read.insert(row.id.clone());
            }
            match self.record_entries(row, &names, lang) {
                Ok((entries, reply)) => {
                    all.extend(entries);
                    replies.extend(reply);
                }
                Err(err) => janus_base::config::log(format!("inbox: {} left out: {err:#}", row.id)),
            }
        }
        self.views.keep_only(&read);
        let marks = self.k.db.inbox_marks()?;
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
        let by_team = self.waiting_by_team(&pending, &candidates, &teams, lang)?;
        let team_counts =
            by_team.iter().map(|(team, rows)| (team.clone(), rows.iter().map(|w| w.entries.len()).sum())).collect();
        let by_run = waiting_by_run(&pending, lang);
        let alerts = pending.iter().map(Alert::of).chain(replies).collect();
        Ok(Inbox { pending, later, next_wake, by_team, team_counts, by_run, alerts })
    }

    /// Record `row`'s entries in the inbox, and the reply of a chat waiting for the person; nothing
    /// for a record the inbox does not read (a status that asks nothing, a chat with no open
    /// session: the next message reopens it). `names` are the teams' names by id.
    fn record_entries(
        &self,
        row: &RecordRow,
        names: &HashMap<String, String>,
        lang: Lang,
    ) -> Result<(Vec<InboxEntry>, Option<Alert>)> {
        let chat = row.kind == RecordKind::Solo(SoloKind::Chat);
        if !KINDS.contains(&row.kind)
            || !RecordStatus::ASKING.contains(&row.status)
            || (chat && !row.status.is_active())
        {
            return Ok((vec![], None));
        }
        let team_id = janus_model::json::text(&row.snapshot["team"]["id"]);
        let team_name = if chat {
            lang.pick("对话", "Chat").to_string()
        } else {
            names.get(&team_id).cloned().unwrap_or_else(|| janus_model::json::text(&row.snapshot["team"]["name"]))
        };
        let why = match (row.kind, row.status) {
            (RecordKind::Goal, RecordStatus::Failed | RecordStatus::Interrupted) => self
                .k
                .db
                .last_event_of(&row.id, &[EventKind::RunFailed, EventKind::RunInterrupted])?
                .map(|e| janus_model::record::said::said(&e, lang))
                .unwrap_or_default(),
            _ => String::new(),
        };
        let c = Candidate { row, team_name, why };
        let words = Words::of(lang, &row.snapshot, self.k.time_zone());
        let asks = if reads_events(row) { Some(self.run_asks(row, lang)?) } else { None };
        let reply = asks.as_ref().and_then(|a| Alert::reply(row, a, lang));
        Ok((inbox_entries(&c, asks.as_ref(), &words), reply))
    }

    /// Forget the marks whose entries are gone (answered elsewhere, a run that moved on), so an
    /// entry that comes again under the same key (a run interrupted a second time) is shown
    /// again: `run`'s marks, or every run's. Only the runs that have marks are read, each in full,
    /// however many runs there are.
    pub fn forget_gone_inbox_marks(&self, run: Option<&str>) -> Result<()> {
        let names: HashMap<String, String> = self.library.teams()?.into_iter().map(|t| (t.id, t.name)).collect();
        for (run, keys) in self.k.db.inbox_marks_by_run(run)? {
            let present: HashSet<String> = match self.k.db.record(&run)? {
                Some(row) => self.record_entries(&row, &names, Lang::Zh)?.0.into_iter().map(|e| e.key).collect(),
                None => HashSet::new(),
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

    /// What waits in each team: `pending` folded into one row per goal of the team (its
    /// record names the team, or works in its folder) or per Loop of it, newest first, so the
    /// team's page, its count in the sidebar and the inbox agree. Chats and consolidations
    /// are not a team's rows.
    // @project-doc docs/architecture/20261206-macos_screens.md#screens_team_home
    fn waiting_by_team(
        &self,
        pending: &[InboxEntry],
        rows: &[RecordRow],
        teams: &[janus_library::team::Team],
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
                    let text = |k: &str| janus_model::json::text(&l[k]);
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

/// How pressing a colour of the inbox is, to pick a team row's from its entries'.
fn pressing(t: janus_base::pill::Tone) -> u8 {
    use janus_base::pill::Tone::*;
    match t {
        Red => 4,
        Amber => 3,
        Green => 2,
        Blue | Violet => 1,
        Gray => 0,
    }
}
