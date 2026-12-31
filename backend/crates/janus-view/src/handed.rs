//! What the steward's conversation shows of the records it tells of (`janus_ports::WorkShown`): the work it
//! handed out and what a record asks, drawn as a chat's page draws the work it dispatched.

use crate::Words;
use crate::dispatched::{Dispatcher, Item, Standing};
use crate::pages::{Pages, face_of};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::pill::Pill;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_model::record::status::RecordStatus;
use janus_model::shown::{Asked, LeftWork};
use janus_ports::{AskNumber, AsksShown, WorkShown};
use serde_json::{Value, json};
use std::collections::HashMap;

/// What was read off a record that is not in memory, kept while its log stays as it was. The conversation
/// goes a week back, and a record's fold is forgotten soon after its last event (`Folds::RECENT`): without
/// this, each look at the page would fold the whole log of everything it names again.
pub(crate) struct Seen {
    /// Its newest event, its status and the language.
    at: (i64, RecordStatus, Lang),
    standing: Option<Standing>,
    /// The requests asked about last, and their cards.
    asks: Vec<AskNumber>,
    asked: HashMap<i64, Asked>,
}

impl Pages {
    /// What `keep` finds in what was read off `row` before, or else `read` now and kept with `put`; read anew
    /// each time while `row` is in memory.
    fn seen<T: Clone>(
        &self,
        row: &RecordRow,
        l: Lang,
        keep: impl Fn(&Seen) -> Option<T>,
        read: impl FnOnce() -> Result<T>,
        put: impl FnOnce(&mut Seen, T),
    ) -> Result<T> {
        if self.records.live(&row.id) {
            return read();
        }
        let at = (self.k.db.max_seq(&row.id)?, row.status, l);
        if let Some(kept) = self.views.seen.lock().unwrap().get(&row.id).filter(|s| s.at == at).and_then(keep) {
            return Ok(kept);
        }
        let now = read()?;
        let mut seen = self.views.seen.lock().unwrap();
        let empty = || Seen { at, standing: None, asks: vec![], asked: HashMap::new() };
        let s = seen.entry(row.id.clone()).or_insert_with(empty);
        if s.at != at {
            *s = empty();
        }
        put(s, now.clone());
        Ok(now)
    }

    /// How `row` stands to the person, whom nobody stands before: one that hands work out stands as that
    /// does once its own turn is over.
    fn stands_for_person(&self, row: &RecordRow, l: Lang) -> Result<Standing> {
        let by = Dispatcher { name: String::new(), in_turn: false };
        let own =
            self.seen(row, l, |s| s.standing.clone(), || self.standing(row, &by, l), |s, now| s.standing = Some(now))?;
        if !row.dispatches() {
            return Ok(own);
        }
        let below = self.k.db.dispatched_by_chat(&row.id)?;
        let below = below.iter().map(|r| self.stands_for_person(r, l)).collect::<Result<Vec<_>>>()?;
        Ok(own.over(&below, l))
    }

    fn handed_items(&self, work: &[(RecordRow, String)], l: Lang) -> Result<Vec<Item>> {
        let looks = self.library.looks()?;
        work.iter()
            .map(|(row, to)| {
                let who = self.library.who_does(row, l)?;
                Ok(self.item(row, self.stands_for_person(row, l)?, (who, to.clone()), &looks, l))
            })
            .collect()
    }
}

impl WorkShown for Pages {
    fn work(&self, work: &[(RecordRow, String)], l: Lang) -> Result<Vec<Value>> {
        Ok(self.handed_items(work, l)?.into_iter().map(|i| json!(i)).collect())
    }

    fn states(&self, rows: &[&RecordRow], l: Lang) -> Result<Vec<Pill>> {
        rows.iter().map(|row| Ok(self.stands_for_person(row, l)?.state)).collect()
    }

    fn left_going(&self, row: &RecordRow, until: i64, l: Lang) -> Result<Vec<LeftWork>> {
        let mut work = vec![];
        for r in self.k.db.dispatched_by_chat(&row.id)?.into_iter().filter(|r| r.created_at <= until) {
            if !self.k.db.taken_over(&r.id)? {
                work.push((r, String::new()));
            }
        }
        let left: Vec<_> = self.handed_items(&work, l)?.into_iter().filter(|i| i.can_stop).collect();
        if left.is_empty() {
            return Ok(vec![]);
        }
        let told = self.library.who_does(row, l)?;
        let of = |i: Item| {
            let told = told.clone();
            LeftWork { id: i.id, owner: i.owner, title: i.title, state: i.state, can_stop: i.can_stop, told }
        };
        Ok(left.into_iter().map(of).collect())
    }

    fn asked(&self, asks: &[AskNumber], l: Lang) -> Result<AsksShown> {
        let mut of: HashMap<&str, Vec<AskNumber>> = HashMap::new();
        for a in asks {
            of.entry(&a.record).or_default().push(a.clone());
        }
        let mut out = AsksShown::default();
        let looks = self.library.looks()?;
        for row in self.k.db.records_of(&of.keys().copied().collect::<Vec<_>>())? {
            let Some(asks) = of.remove(row.id.as_str()) else { continue };
            // As on a page of its own, where only these have a number.
            let mut page = Words::of(l, &Value::Null, self.k.time_zone());
            page.numbers = asks.iter().map(|a| ((a.record.clone(), a.key.clone()), a.n)).collect();
            let rows = std::slice::from_ref(&row);
            let read = || {
                let mut by_key = self.asked_of(rows, &page)?;
                let numbered = page.numbers.iter().filter_map(|(key, n)| Some((*n, by_key.remove(key)?)));
                Ok(numbered.collect::<HashMap<i64, Asked>>())
            };
            let put = |s: &mut Seen, now| (s.asks, s.asked) = (asks.clone(), now);
            let asked = self.seen(&row, l, |s| (s.asks == asks).then(|| s.asked.clone()), read, put)?;
            if asked.values().any(|a| a.you) {
                let ours = |key: &str| asked.values().any(|a| a.you && key == format!("{}/{}", row.id, a.key));
                out.cards.extend(self.cards_of(rows, &page)?.iter().filter(|c| ours(&c.key)).map(|c| json!(c)));
            }
            let people = self.library.people_of(&row.snapshot, &looks);
            out.faces.extend(asked.iter().filter_map(|(n, a)| Some((*n, json!(face_of(&row, &a.by, &people)?)))));
            out.asked.extend(asked);
        }
        Ok(out)
    }
}
