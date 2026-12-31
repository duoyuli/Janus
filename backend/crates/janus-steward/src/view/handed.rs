//! What the conversation shows of the records the steward dealt with: under a reply, the work it handed out as
//! cards and what else it did to work as lines; on a run's note, what it asks as a card. Each says how it
//! stands now, as the pages of the chats that hand work out do (`janus_ports::WorkShown`).

use crate::Steward;
use crate::projects::messages::TeamMessageParts;
use crate::store::activity::{Activity, ActivityData, DispatchedLog, PassedTo};
use crate::store::projects::{DispatchState, StewardProjectsDb, TeamMessageKind};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::util::now_ms;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_model::record::LogOwner;
use janus_model::shown::{Act, AfterStop, Span, fill};
use janus_ports::AskNumber;
use janus_session::row_title;
use serde_json::{Value, json};
use std::collections::HashMap;

/// What each reply did to records, by the reply's id.
#[derive(Default)]
pub(super) struct Handed {
    pub dispatched: HashMap<String, Vec<Value>>,
    pub acts: HashMap<String, Vec<Act>>,
}

/// What the notes ask, by the note's id, each with who asks it (`face`), and the cards the person answers with.
#[derive(Default)]
pub(super) struct Asks {
    pub of: HashMap<String, Vec<Value>>,
    pub cards: Vec<Value>,
}

impl Steward {
    pub(super) fn handed_view(&self, entries: &[Activity], l: Lang) -> Result<Handed> {
        let mut ids: Vec<&str> = entries.iter().filter(|e| e.by.is_some()).filter_map(|e| record_of(&e.data)).collect();
        ids.sort_unstable();
        ids.dedup();
        let rows: HashMap<String, RecordRow> =
            self.k.db.records_of(&ids)?.into_iter().map(|r| (r.id.clone(), r)).collect();
        let mut out = Handed::default();
        for e in entries {
            let Some(by) = &e.by else { continue };
            match &e.data {
                ActivityData::Dispatched(d) if rows.contains_key(&d.run) => {
                    let card = self.ports.shown.work(&[(rows[&d.run].clone(), d.to.goes(l))], l)?;
                    out.dispatched.entry(by.clone()).or_default().extend(card);
                }
                _ => {
                    let act = self.act_of(e, record_of(&e.data).and_then(|id| rows.get(id)), l)?;
                    if let Some(act) = act {
                        out.acts.entry(by.clone()).or_default().push(act);
                    }
                }
            }
        }
        Ok(out)
    }

    /// What `e` did to record `row` in one line, which opens the record while it is there; none for what is no
    /// record's.
    fn act_of(&self, e: &Activity, row: Option<&RecordRow>, l: Lang) -> Result<Option<Act>> {
        let work = |to: &PassedTo| match row {
            Some(r) => Span::record(&row_title(r, l), &r.id, r.kind.owner()),
            None => Span::plain(to.words(l)),
        };
        Ok(Some(match &e.data {
            // Deleted since.
            ActivityData::Dispatched(DispatchedLog { to, goal, .. }) => {
                Act::new("arrow.up.right", vec![Span::plain(to.goes(l))])
                    .saying(goal, l)
                    .tail(l.pick("已经删了", "Deleted since"))
            }
            ActivityData::Relayed(r) => Act::told(work(&r.to), &r.text, l),
            ActivityData::Answered(a) => {
                let note = self.k.db.team_message_numbered(a.n)?.map(|(t, ..)| t.kind);
                Act::answered(work(&a.to), note == Some(TeamMessageKind::Approval), &a.answer, l)
            }
            ActivityData::Stopped(s) => {
                let team = match row {
                    Some(r) => r.kind.owner() == LogOwner::Run,
                    None => matches!(&s.to, PassedTo::Team { team, .. } if !team.is_empty()),
                };
                let then = match team {
                    true if s.rework => AfterStop::Delivered,
                    true => AfterStop::Over,
                    false => AfterStop::GoesOn,
                };
                let left = match row.filter(|_| !team) {
                    Some(r) => self.ports.shown.left_going(r, e.at, l)?,
                    None => vec![],
                };
                Act::stopped(work(&s.to), then, s.reason.as_deref().unwrap_or_default(), l).leaving(left, l)
            }
            ActivityData::Retried(r) => {
                Act::new("play", fill(l.pick("重新启动「{}」", "Started “{}” again"), &[work(&r.to)]))
            }
            ActivityData::LoopWoken(w) => {
                let there = self.ports.solos.loops()?.into_iter().find(|d| d.id == w.loop_id);
                Act::woken(
                    match there {
                        Some(of) => Span::record(&of.title, &of.solo, LogOwner::Solo),
                        None => Span::plain(&w.name),
                    },
                    l,
                )
            }
            ActivityData::Drafted(d) => match self.lapsed(&d.dispatch, l)? {
                Some(why) => {
                    let line = tr!(l, "没有派出「{}」", "Did not hand out “{}”", d.goal);
                    Act::new("arrow.up.right", vec![Span::plain(line)]).tail(why)
                }
                None => return Ok(None),
            },
            _ => return Ok(None),
        }))
    }

    /// Why draft `id` waits no more though the person said nothing to it; none for one that waits, which is a
    /// card, and one they decided.
    fn lapsed(&self, id: &str, l: Lang) -> Result<Option<String>> {
        let Some(d) = self.k.db.dispatch(id)? else { return Ok(None) };
        if d.state != DispatchState::Draft || self.draft_open(&d, now_ms()) {
            return Ok(None);
        }
        Ok(Some(match self.place_there(&d.to.project) {
            true => tr!(l, "等了 24 小时没有确认，已经过期", "It waited 24 hours for your go and lapsed"),
            false => tr!(l, "项目已经删了", "Its project was deleted"),
        }))
    }

    /// The questions, approvals and forms the notes `parts` are of, each on the newest note that tells of it.
    pub(super) fn asks_view(&self, parts: &TeamMessageParts, l: Lang) -> Result<Asks> {
        let mut newest: HashMap<(&str, &str), i64> = HashMap::new();
        let asking = || parts.notes().filter(|t| t.kind.asks()).filter_map(|t| Some((t, t.key.as_deref()?)));
        for (t, key) in asking() {
            let n = newest.entry((&t.run, key)).or_default();
            *n = t.n.max(*n);
        }
        let asks: Vec<AskNumber> = newest
            .iter()
            .map(|((run, key), n)| AskNumber { record: run.to_string(), key: key.to_string(), n: *n })
            .collect();
        if asks.is_empty() {
            return Ok(Asks::default());
        }
        let mut shown = self.ports.shown.asked(&asks, l)?;
        let mut out = Asks { cards: shown.cards, ..Asks::default() };
        for (t, _) in asking() {
            if let Some(card) = shown.asked.remove(&t.n) {
                let mut card = json!(card);
                if let Some(face) = shown.faces.remove(&t.n) {
                    card["face"] = face;
                }
                out.of.entry(t.message.clone()).or_default().push(card);
            }
        }
        Ok(out)
    }
}

/// The record `data` did something to.
fn record_of(data: &ActivityData) -> Option<&str> {
    match data {
        ActivityData::Dispatched(d) => Some(&d.run),
        ActivityData::Relayed(r) => Some(&r.run),
        ActivityData::Answered(a) => Some(&a.run),
        ActivityData::Stopped(s) => Some(&s.run),
        ActivityData::Retried(r) => Some(&r.run),
        _ => None,
    }
}
