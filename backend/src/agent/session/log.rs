//! A holder's event log as its sessions write to it: an event takes the next seq, is stored, and
//! only then broadcast, so the app never shows what a reload would not find.
// @project-doc docs/interfaces/20261031-events.md#event_shape

use crate::agent::record::LogOwner;
use crate::agent::session::events::EventKind;
use crate::agent::session::status::{MemberStatus, StatusNote};
use crate::agent::session::{Holder, SessionKey};
use crate::app::App;
use crate::base::util::now_ms;
use crate::store::db::Event;
use serde_json::{Value, json};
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

/// Builder for an event before it is stamped with its seq and time.
pub struct Ev {
    kind: EventKind,
    actor: String,
    pub(crate) text: String,
    to: Option<String>,
    pub(crate) subtask: Option<String>,
    pub(crate) attempt: Option<i64>,
    pub(crate) data: Option<Value>,
}

pub fn ev(kind: EventKind, actor: &str, text: impl Into<String>) -> Ev {
    Ev { kind, actor: actor.into(), text: text.into(), to: None, subtask: None, attempt: None, data: None }
}

impl Ev {
    pub(crate) fn to(mut self, to: &str) -> Ev {
        self.to = Some(to.into());
        self
    }
    pub(crate) fn subtask(mut self, subtask: &str) -> Ev {
        self.subtask = (!subtask.is_empty()).then(|| subtask.into());
        self
    }
    pub(crate) fn attempt(mut self, n: i64) -> Ev {
        self.attempt = (n > 0).then_some(n);
        self
    }
    pub(crate) fn data(mut self, data: Value) -> Ev {
        self.data = Some(data);
        self
    }
    /// Add the fields of `more` (an object) to the event's data.
    pub(crate) fn also(mut self, more: Value) -> Ev {
        let data = self.data.get_or_insert_with(|| json!({}));
        if let (Some(data), Value::Object(more)) = (data.as_object_mut(), more) {
            data.extend(more);
        }
        self
    }
    /// The event for the log of `id`, whose `owner` it is, stamped now; the database gives it its
    /// seq when it is stored.
    pub(crate) fn into_event(self, id: &str, owner: LogOwner) -> Event {
        Event {
            record_id: id.into(),
            owner,
            seq: 0,
            ts: now_ms(),
            kind: self.kind.as_str().into(),
            actor: self.actor,
            to: self.to,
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
    ev(EventKind::MemberStatus, member, note.text(crate::base::lang::Lang::Zh, seats))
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
}

impl Ev {
    /// The event happens in the session in `seat`: a collaborator's is its subtask's, the lead's
    /// belongs to no subtask.
    pub(crate) fn in_session(self, seat: &SessionKey) -> Ev {
        match seat {
            SessionKey::Lead => self,
            SessionKey::Subtask(id) => self.subtask(id),
        }
    }
}

/// A record failing for `reason` with `error`: the reason is kept apart, so each reader words it in
/// their own language (`RecordFailure::text`); the event's text is the log's.
pub(crate) fn failed_event(reason: crate::agent::record::status::RecordFailure, error: &str) -> Ev {
    ev(EventKind::RunFailed, "janus", reason.text(crate::base::lang::Lang::Zh, error))
        .data(json!({ "error": error, "reason": reason }))
}
