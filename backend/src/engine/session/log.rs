//! A holder's event log as its sessions write to it: an event takes the next seq, is stored, and
//! only then broadcast, so the app never shows what a reload would not find.
// @project-doc docs/interfaces/20261031-events.md#event_shape

use crate::app::App;
use crate::base::util::now_ms;
use crate::engine::record::Actor;
use crate::engine::record::LogOwner;
use crate::engine::record::events::EventKind;
use crate::engine::record::log::{Ev, ev};
use crate::engine::session::registry::Registry;
use crate::engine::session::status::{MemberStatus, StatusNote};
use crate::engine::session::{Ctx, Holder, SessionKey};
use crate::store::db::Event;
use anyhow::{Context, Result};
use serde_json::json;
use std::sync::Mutex;
use std::sync::atomic::{AtomicI64, Ordering};

/// Where a holder's events go.
pub(crate) struct Log {
    /// Whose log it is: a goal run's or a Solo's (`events.owner`).
    owner: LogOwner,
    /// The seq of the newest event in the log, as the database numbered it (`Db::insert_event`):
    /// what a reader asks for when it wants "where the log stands now".
    last_seq: AtomicI64,
    /// Held while an event takes its seq, is stored and broadcast, so the stream carries a log's
    /// events in seq order; the app reads a gap as missed events and reloads. `true` once its
    /// holder is deleted: what its sessions still say on the way out is not written.
    closed: Mutex<bool>,
}

impl Log {
    /// The log of a holder whose newest event so far is `last_seq`.
    pub(crate) fn new(owner: LogOwner, last_seq: i64) -> Log {
        Log { owner, last_seq: AtomicI64::new(last_seq), closed: Mutex::new(false) }
    }

    pub(crate) fn owner(&self) -> LogOwner {
        self.owner
    }

    pub(crate) fn last_seq(&self) -> i64 {
        self.last_seq.load(Ordering::SeqCst)
    }

    /// Whether its holder is being deleted: nothing new is written or opened for it.
    pub(crate) fn closed(&self) -> bool {
        *self.closed.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Its holder is being deleted: from now on nothing is written to it.
    pub(crate) fn close(&self) {
        *self.closed.lock().unwrap_or_else(|p| p.into_inner()) = true;
    }
}

impl App {
    /// Write `e` as the next event of the log of `id`: the event as stored, with its seq, or `None`
    /// when the log is closed or the event could not be stored (then nothing is broadcast either).
    pub(crate) fn write(&self, id: &str, log: &Log, e: Ev) -> Option<Event> {
        let closed = log.closed.lock().unwrap_or_else(|p| p.into_inner());
        if *closed {
            return None;
        }
        let event = self.store(e.into_event(id, log.owner))?;
        log.last_seq.store(event.seq, Ordering::SeqCst);
        Some(event)
    }

    /// Write an event as the next in its log, then broadcast it with the seq it was given. The log
    /// is the source of truth: an event that could not be written is not broadcast either.
    pub(crate) fn store(&self, event: Event) -> Option<Event> {
        match self.db.insert_event(&event) {
            Ok(seq) => {
                let stored = Event { seq, ..event };
                let _ = self.tx.send(stored.clone());
                Some(stored)
            }
            Err(err) => {
                crate::base::config::log(format!(
                    "failed to persist {} event of {}: {err:#}",
                    event.kind, event.record_id
                ));
                None
            }
        }
    }
}

impl Ev {
    /// The event for the log of `id`, whose `owner` it is, stamped now; the database gives it its
    /// seq when it is stored.
    pub(crate) fn into_event(self, id: &str, owner: LogOwner) -> Event {
        Event {
            record_id: id.into(),
            owner,
            seq: 0,
            ts: now_ms(),
            kind: self.kind.as_str().into(),
            actor: self.actor.to_string(),
            to: self.to.map(|to| to.to_string()),
            subtask: self.subtask,
            attempt: self.attempt,
            text: self.text,
            data: self.data,
        }
    }
}

/// A `member.status` event: `member` is in `status` because of `note` (`seats` fills `SeatsFull`'s
/// number); the event's text is the log's, each reader words the note in their own language.
pub(crate) fn status_ev(member: &str, status: MemberStatus, note: StatusNote, seats: u64) -> Ev {
    ev(EventKind::MemberStatus, Actor::of(member), note.text(crate::base::lang::Lang::Zh, seats))
        .data(json!({ "status": status, "note": note }))
}

impl App {
    // @project-doc docs/interfaces/20261031-events.md#event_shape
    pub(crate) fn emit<H: Holder + ?Sized>(&self, h: &H, e: Ev) -> i64 {
        self.emit_kept(h, e).unwrap_or(0)
    }

    /// `emit` for an event that what follows depends on: `None` when it could not be stored (nor
    /// broadcast), so the caller does not act as if it were on record.
    pub(crate) fn emit_kept<H: Holder + ?Sized>(&self, h: &H, e: Ev) -> Option<i64> {
        let hub = h.hub();
        let event = self.write(&hub.id, &hub.log, e)?;
        h.written(&event);
        Some(event.seq)
    }

    /// Write an event to a run or Solo that is not live (queued, interrupted, delivered before a
    /// restart, a chat whose session closed).
    pub(crate) fn record(&self, record_id: &str, e: Ev) -> Result<i64> {
        let owner = self.db.record(record_id)?.with_context(|| format!("没有记录 {record_id}"))?.kind.owner();
        self.store(e.into_event(record_id, owner))
            .map(|e| e.seq)
            .with_context(|| format!("记录 {record_id} 的事件没有写入"))
    }

    /// Write an event to `id`, a holder of `held` (the goal runs or the Solos), live or not.
    pub(crate) fn note<H: Holder>(&self, held: &Registry<H>, id: &str, e: Ev) -> Result<i64> {
        match held.get(id) {
            Some(h) => self.emit_kept(&*h, e).context("事件没有写入"),
            None => self.record(id, e),
        }
    }
}

impl Ev {
    /// The event happens in the session `ctx` speaks in: its subtask and attempt, if it has them.
    pub(crate) fn scope(mut self, ctx: &Ctx<'_>) -> Ev {
        self.subtask = ctx.subtask.filter(|t| !t.is_empty()).map(str::to_owned);
        self.attempt = ctx.attempt.filter(|n| *n > 0);
        self
    }

    /// The event happens in the session in `seat`: a collaborator's is its subtask's, the lead's
    /// belongs to no subtask.
    pub(crate) fn in_session(self, seat: &SessionKey) -> Ev {
        match seat {
            SessionKey::Lead => self,
            SessionKey::Subtask(id) => self.subtask(id),
        }
    }
}
