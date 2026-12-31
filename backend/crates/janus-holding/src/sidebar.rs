//! The sidebar: every project with what was last done in it and what waits there, the temporary
//! chats, what is left of projects removed long ago, and all but that again by state. It is read
//! again on every notice of the global stream, so it sorts the records by their heads
//! (`RecordsDb::record_heads`) and opens only the ones it shows.

use crate::Holding;
use crate::get_started::GetStarted;
use crate::inbox::Inbox;
use crate::lists::{ListedRecord, Under, in_progress};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::text::Clock;
use janus_base::{tr, wire_enum};
use janus_kernel::records::{RecordHead, RecordsDb};
use janus_library::clone::CloneRow;
use janus_library::deletion::KeptRow;
use janus_model::loops::LoopGlance;
use janus_model::record::LogOwner;
use janus_model::record::status::RecordStatus;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// How many of a project's latest records it lists, besides those waiting on the person.
const OF_PROJECT: usize = 5;
/// The same of what a chat dispatched, below it: `GET /api/records?chat=` has the rest.
const OF_CHAT: usize = 10;
/// The same for the lists that are not a project's: the temporary chats, what is left of removed
/// projects, and the records with nothing going on.
const OF_LIST: usize = 30;

/// `GET /api/sidebar`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sidebar {
    /// The projects on their way from a Git repository, and those that did not come.
    pub cloning: Vec<CloneRow>,
    /// What deleting projects kept, until the person has seen where it is.
    pub kept: Vec<KeptRow>,
    /// The projects, in the order the person put them (`Library::in_order`).
    pub projects: Vec<ProjectRow>,
    /// The temporary chats, and how many more there are.
    pub loose: Vec<ListedRecord>,
    pub loose_more: usize,
    /// What is left of projects removed before removing one deleted what was done in it; `None`
    /// when nothing is.
    pub leftovers: Option<Leftovers>,
    /// The projects' records and the temporary chats by how they stand; a group nothing is in is
    /// left out.
    pub by_state: Vec<StateGroup>,
    /// The steps to the person's first result; `None` once they are done or closed.
    pub get_started: Option<GetStarted>,
}

#[derive(Serialize)]
pub struct ProjectRow {
    pub id: String,
    pub name: String,
    /// How many things in it wait on the person, its Loops' included: its number in the inbox.
    pub waiting: usize,
    /// How many of its records and Loops are at work.
    pub working: usize,
    /// Its Loops in one row; `None` when it has none.
    pub loops: Option<LoopsRow>,
    pub records: Vec<ListedRecord>,
    /// How many of its records are not listed.
    pub more: usize,
}

/// A project's Loops, in one row.
#[derive(Debug, PartialEq, Serialize)]
pub struct LoopsRow {
    pub count: usize,
    /// How many of the project's `waiting` are its Loops'.
    pub waiting: usize,
    /// What the end of the row says: one is at work, or when the first of them wakes.
    pub line: String,
}

/// What is left of the projects removed long ago, all of them in one group.
#[derive(Serialize)]
pub struct Leftovers {
    /// How many things in it wait on the person.
    pub waiting: usize,
    pub records: Vec<ListedRecord>,
    pub more: usize,
}

#[derive(Serialize)]
pub struct StateGroup {
    pub key: Standing,
    pub label: &'static str,
    pub records: Vec<ListedRecord>,
    pub more: usize,
}

wire_enum! {
    /// How a record stands, which the sidebar can group by instead of by project.
    #[derive(PartialOrd, Ord)]
    pub enum Standing {
        /// Something in it waits on the person.
        Waiting = "waiting",
        /// It goes on by itself, or will once its turn on the queue comes.
        Working = "working",
        Other = "other",
    }
}

impl Standing {
    fn label(self, l: Lang) -> &'static str {
        match self {
            Standing::Waiting => l.pick("等你", "Needs you"),
            Standing::Working => in_progress(l),
            Standing::Other => l.pick("其他", "Other"),
        }
    }
}

/// The ids of a list, and how many it leaves out.
#[derive(Default)]
struct Picked {
    ids: Vec<String>,
    more: usize,
}

/// The `most` newest of `heads` (newest first) and every one waiting on the person.
fn pick(heads: &[&RecordHead], most: usize, waits: impl Fn(&str) -> bool) -> Picked {
    let shown = heads.iter().enumerate().filter(|(i, h)| *i < most || waits(&h.id));
    let ids: Vec<String> = shown.map(|(_, h)| h.id.clone()).collect();
    Picked { more: heads.len() - ids.len(), ids }
}

impl Holding {
    /// The sidebar, written in `lang`.
    pub fn sidebar(&self, lang: Lang) -> Result<Sidebar> {
        self.loops.lists_read();
        let clock = self.k.clock();
        let inbox = self.inbox(lang, clock.now)?;
        let heads = self.k.db.record_heads()?;
        let busy: HashSet<String> = self.at_work().into_iter().collect();
        let under = under_chats(&heads);
        let below = |id: &str| under.get(id).into_iter().flatten();
        let asks = |id: &str| inbox.by_run.contains_key(id);
        // A chat stands as what it dispatched does: that has no row beside it.
        let waits = |id: &str| asks(id) || below(id).any(|h| asks(&h.id));
        let nested: HashSet<&str> = under.values().flatten().map(|h| h.id.as_str()).collect();

        let current = self.library.projects()?;
        let going = self.going()?;
        let known: HashSet<&str> = current.iter().map(|p| p.id.as_str()).collect();
        let mut of_project: HashMap<&str, Vec<&RecordHead>> = HashMap::new();
        let mut loose: Vec<&RecordHead> = vec![];
        let mut left: Vec<&RecordHead> = vec![];
        let mut by_standing: BTreeMap<Standing, Vec<&RecordHead>> = BTreeMap::new();
        for h in heads.iter().filter(|h| !nested.contains(h.id.as_str())) {
            match h.project.as_deref() {
                Some(id) if known.contains(id) => of_project.entry(id).or_default().push(h),
                Some(id) if going.contains(id) => continue,
                Some(_) => {
                    left.push(h);
                    continue;
                }
                None => loose.push(h),
            }
            let stands = below(&h.id).map(|b| self.standing(b, &waits, &busy));
            let stands = stands.chain([self.standing(h, &waits, &busy)]).min().unwrap_or(Standing::Other);
            by_standing.entry(stands).or_default().push(h);
        }

        let ids: Vec<&str> = current.iter().map(|p| p.id.as_str()).collect();
        // The rest of the sidebar shows without it.
        let get_started =
            janus_base::config::logged(self.get_started(&ids, &heads, &busy, lang), "reading the first steps")
                .flatten();
        let loops = self.loops.loops()?;
        let picked_of = |id: &str, most: usize| of_project.get(id).map(|h| pick(h, most, waits)).unwrap_or_default();
        let ordered = self.library.in_order(&current);
        let projects: Vec<_> = ordered.into_iter().map(|p| (p, picked_of(&p.id, OF_PROJECT))).collect();
        let loose = pick(&loose, OF_LIST, waits);
        let left_picked = pick(&left, OF_LIST, waits);
        let by_standing: Vec<_> = by_standing
            .into_iter()
            .map(|(standing, heads)| {
                let most = if standing == Standing::Other { OF_LIST } else { usize::MAX };
                (standing, pick(&heads, most, waits))
            })
            .collect();

        let under_picked: HashMap<&str, Picked> =
            under.iter().map(|(id, heads)| (*id, pick(heads, OF_CHAT, asks))).collect();

        let shown: HashSet<&str> = projects
            .iter()
            .map(|(_, p)| p)
            .chain(by_standing.iter().map(|(_, p)| p))
            .chain([&loose, &left_picked])
            .chain(under_picked.values())
            .flat_map(|p| p.ids.iter().map(String::as_str))
            .collect();
        let rows = self.k.db.records_of(&shown.into_iter().collect::<Vec<_>>())?;
        let mut listed: HashMap<String, ListedRecord> =
            self.listed_with(rows, &inbox, lang)?.into_iter().map(|r| (r.row.id.clone(), r)).collect();
        for (id, picked) in &under_picked {
            let records: Vec<ListedRecord> = picked.ids.iter().filter_map(|id| listed.get(id)).cloned().collect();
            let waiting = below(id).filter_map(|h| inbox.by_run.get(&h.id)).map(|w| w.count).sum();
            let mut asking = records.iter().filter(|r| r.waiting > 0);
            let label = match (asking.next(), asking.count()) {
                (None, _) => String::new(),
                (Some(one), 0) => one.time.clone(),
                (Some(_), more) => tr!(lang, "{} 件等你", "{} waiting for you", more + 1),
            };
            if let Some(chat) = listed.get_mut(*id).filter(|_| !records.is_empty()) {
                chat.under = Some(Under { waiting, label, records, more: picked.more });
            }
        }
        // One deleted since the heads were read is left out.
        let records =
            |p: &Picked| -> Vec<ListedRecord> { p.ids.iter().filter_map(|id| listed.get(id)).cloned().collect() };

        let at_work = |id: &str| {
            let of = heads.iter().filter(|h| h.project.as_deref() == Some(id));
            of.filter(|h| self.working(&h.id, h.owner, h.status, &busy)).count()
        };
        Ok(Sidebar {
            get_started,
            cloning: self.library.clone_rows(lang)?,
            kept: self.library.kept_rows(lang)?,
            projects: projects
                .iter()
                .map(|(p, picked)| {
                    let its: Vec<&LoopGlance> = loops.iter().filter(|l| l.project == p.id).collect();
                    ProjectRow {
                        id: p.id.clone(),
                        name: p.name.clone(),
                        waiting: inbox.project_counts.get(&p.id).copied().unwrap_or(0),
                        working: at_work(&p.id) + its.iter().filter(|l| l.awake).count(),
                        loops: loops_row(&its, loops_waiting(&inbox, &p.id), &clock, lang),
                        records: records(picked),
                        more: picked.more,
                    }
                })
                .collect(),
            loose: records(&loose),
            loose_more: loose.more,
            leftovers: (!left.is_empty()).then(|| Leftovers {
                waiting: left.iter().filter_map(|h| inbox.by_run.get(&h.id)).map(|w| w.count).sum(),
                records: records(&left_picked),
                more: left_picked.more,
            }),
            by_state: by_standing
                .iter()
                .map(|(key, picked)| StateGroup {
                    key: *key,
                    label: key.label(lang),
                    records: records(picked),
                    more: picked.more,
                })
                .collect(),
        })
    }

    /// How the record of head `h` stands.
    fn standing(&self, h: &RecordHead, waits: &impl Fn(&str) -> bool, busy: &HashSet<String>) -> Standing {
        if waits(&h.id) {
            Standing::Waiting
        } else if h.status == RecordStatus::Queued && !self.goals.paused(&h.id)
            || self.working(&h.id, h.owner, h.status, busy)
        {
            Standing::Working
        } else {
            Standing::Other
        }
    }
}

/// What each chat among `heads` dispatched, by the chat's id, newest first as `heads` are. What a
/// chat that is gone dispatched, or one others were brought into since, stands for itself.
fn under_chats(heads: &[RecordHead]) -> HashMap<&str, Vec<&RecordHead>> {
    let chats: HashSet<&str> = heads.iter().filter(|h| h.owner == LogOwner::Solo).map(|h| h.id.as_str()).collect();
    let mut under: HashMap<&str, Vec<&RecordHead>> = HashMap::new();
    for h in heads {
        if let Some(chat) = h.chat_id.as_deref().filter(|id| chats.contains(id)) {
            under.entry(chat).or_default().push(h);
        }
    }
    under
}

/// How many things wait on the person in the Loops of project `id`.
fn loops_waiting(inbox: &Inbox, id: &str) -> usize {
    let rows = inbox.by_project.get(id).into_iter().flatten();
    rows.filter(|w| w.r#loop.is_some()).map(|w| w.entries.len()).sum()
}

/// A project's Loops in one row; `None` without any.
fn loops_row(loops: &[&LoopGlance], waiting: usize, clock: &Clock, l: Lang) -> Option<LoopsRow> {
    if loops.is_empty() {
        return None;
    }
    let on = || loops.iter().filter(|x| !x.paused);
    let line = if loops.iter().any(|x| x.awake) {
        in_progress(l).to_string()
    } else if on().any(|x| x.stopped) {
        l.pick("停了", "Stopped").into()
    } else if let Some(at) = on().filter_map(|x| x.next).min() {
        clock.brief(at, l)
    } else if on().next().is_some() {
        l.pick("等你叫它", "When you call it").into()
    } else {
        l.pick("已暂停", "Paused").into()
    };
    Some(LoopsRow { count: loops.len(), waiting, line })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The newest are listed with every one that waits on the person, however old; the rest are
    /// counted.
    #[test]
    fn what_waits_is_listed_however_old() {
        let heads: Vec<RecordHead> = (0..9)
            .map(|i| RecordHead {
                id: format!("r{i}"),
                owner: LogOwner::Run,
                project: None,
                status: RecordStatus::Delivered,
                chat_id: None,
            })
            .collect();
        let picked = pick(&heads.iter().collect::<Vec<_>>(), 5, |id| id == "r1" || id == "r7");
        assert_eq!(picked.ids, ["r0", "r1", "r2", "r3", "r4", "r7"]);
        assert_eq!(picked.more, 3);
    }

    /// What a chat dispatched goes below it, unless the chat is gone or a goal run by now.
    #[test]
    fn dispatched_work_is_under_its_chat() {
        let head = |id: &str, owner, chat: Option<&str>| RecordHead {
            id: id.into(),
            owner,
            project: Some("p".into()),
            status: RecordStatus::Running,
            chat_id: chat.map(Into::into),
        };
        let heads = [
            head("team", LogOwner::Run, Some("hub")),
            head("one", LogOwner::Solo, Some("hub")),
            head("alone", LogOwner::Solo, Some("deleted")),
            head("grown", LogOwner::Solo, Some("crew")),
            head("crew", LogOwner::Run, None),
            head("hub", LogOwner::Solo, None),
        ];
        let under = under_chats(&heads);
        assert_eq!(under.keys().collect::<Vec<_>>(), [&"hub"]);
        assert_eq!(under["hub"].iter().map(|h| h.id.as_str()).collect::<Vec<_>>(), ["team", "one"]);
    }

    /// A project's Loops say the most of what there is to say: one at work, else the first to wake,
    /// else that they wait to be called, else that they are all paused. Stopped, none wakes when its time comes.
    #[test]
    fn a_projects_loops_are_one_row() {
        let clock = Clock { now: 0, zone: jiff::tz::TimeZone::UTC };
        let l = |paused, awake, next| LoopGlance {
            id: "l".into(),
            project: "p".into(),
            solo: "s".into(),
            title: "t".into(),
            paused,
            stopped: false,
            awake,
            next,
        };
        let line = |loops: &[LoopGlance]| {
            loops_row(&loops.iter().collect::<Vec<_>>(), 0, &clock, Lang::Zh).map(|r| (r.count, r.line))
        };
        assert_eq!(line(&[]), None);
        assert_eq!(line(&[l(true, false, None)]), Some((1, "已暂停".into())));
        assert_eq!(line(&[l(true, false, None), l(false, false, None)]), Some((2, "等你叫它".into())));
        let two = [l(false, false, Some(7_200_000)), l(false, false, Some(3_600_000))];
        assert_eq!(line(&two), Some((2, "01:00".into())));
        assert_eq!(line(&[l(false, false, Some(1)), l(false, true, None)]), Some((2, "进行中".into())));
        let stopped = |paused| LoopGlance { stopped: true, ..l(paused, false, Some(3_600_000)) };
        assert_eq!(line(&[stopped(true), stopped(false)]), Some((2, "停了".into())));
        assert_eq!(line(&[stopped(true)]), Some((1, "已暂停".into())));
    }
}
