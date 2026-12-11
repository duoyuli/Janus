//! The inbox: everything that waits on the person, across every goal run and Solo, from the same
//! facts the run page shows (`engine::view`), so the two never disagree. Each record's entries are
//! `entries`; here they are gathered, folded by team and by run for the lists and the sidebar, and
//! put off or let go as the person marked them (`inbox_marks`).
// @project-doc docs/architecture/20261206-macos_screens.md#inbox

pub(crate) mod entries;
#[cfg(test)]
mod tests;

pub use entries::{Alert, Candidate, InboxEntry, inbox_entries};

use crate::app::App;
use crate::base::lang::Lang;
use crate::base::pill::Pill;
use crate::engine::holding::views::team_of;
use crate::engine::record::status::RecordStatus;
use crate::engine::record::{LogOwner, RecordKind, SoloKind};
use crate::engine::view::{Words, pending};
use crate::store::db::{InboxMark, RecordRow, RecordsPage};
use anyhow::Result;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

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

/// What waits in each run of `pending`: its count, and the pill its row shows while it waits.
fn waiting_by_run(entries: &[InboxEntry], lang: Lang) -> BTreeMap<String, RunWaiting> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for e in entries {
        *counts.entry(e.run.clone()).or_default() += 1;
    }
    counts.into_iter().map(|(run, count)| (run, RunWaiting { count, label: pending(count, lang) })).collect()
}

impl App {
    /// Everything that waits on the person, in `lang`, split by what they put off; `now` is the
    /// time a snooze is compared with. Marks of entries that are gone are forgotten.
    // @project-doc docs/architecture/20261206-macos_screens.md#inbox
    pub fn inbox(&self, lang: Lang, now: i64) -> Result<Inbox> {
        use RecordStatus::*;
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
            let team_id = crate::engine::view::text(&row.snapshot["team"]["id"]);
            let team_name = if row.kind == RecordKind::Solo(SoloKind::Chat) {
                lang.pick("对话", "Chat").to_string()
            } else {
                names.get(&team_id).cloned().unwrap_or_else(|| crate::engine::view::text(&row.snapshot["team"]["name"]))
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
                    let text = |k: &str| crate::engine::view::text(&l[k]);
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
