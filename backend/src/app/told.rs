//! What happened in a part, told to whoever listens. A part says what happened
//! (`App::tell` with a `Happened`) and names none of the parts that act on it; each of those
//! listens (`Listener`), and `LISTENERS` lists them. A new reaction is a new listener: neither the
//! part that tells nor the others change. A listener acts at once, in the order listed; long work
//! goes in the background (`App::me`), out of the teller's way, since the teller may hold locks.

use crate::app::App;
use crate::engine::record::LogOwner;
use crate::engine::record::status::RecordStatus;
use crate::store::db::RecordRow;

/// Something that happened, as a part tells it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Happened<'a> {
    /// Record `id`, a goal run's or a Solo's (`owner`), is now `status`, stored.
    Status { id: &'a str, owner: LogOwner, status: RecordStatus },
    /// Record `row` was deleted, with everything Janus kept for it.
    Gone(&'a RecordRow),
    /// Record `id` shows differently in the lists while its status stays: it was just made, it
    /// got another title (a chat's first message, or none again once that is taken back; a Loop's
    /// name), a goal run was paused or continued, or it left memory after its last event (its
    /// session ended: stopped, closed for a seat, its agent gone).
    Relisted(&'a str),
    /// Consolidation `id` was undone: what it changed in the team's memory went back.
    ConsolidationUndone(&'a str),
    /// Team `id` was made (saved for the first time).
    TeamMade(&'a str),
    /// Team `id` was saved, new or changed.
    TeamSaved(&'a str),
    /// Team `id` was deleted.
    TeamGone(&'a str),
    /// Agent `id` was deleted.
    AgentGone(&'a str),
    /// Library item `id` changed or was deleted.
    ItemChanged(&'a str),
    /// A session waits for a seat.
    SeatWanted,
    /// The person chose another time zone.
    TimeZoneChanged,
}

/// A part that acts on what happened elsewhere.
// @project-doc docs/architecture/20261116-modules.md#agent_parts
pub(crate) trait Listener: Send + Sync {
    fn heard(&self, app: &App, what: Happened<'_>);
}

/// Every listener, in the order each hears: the lists, the inbox and the sessions first
/// (`engine::holding`), then the employees, the Loops, team memory and its consolidation, and the
/// steward.
static LISTENERS: &[&dyn Listener] = &[
    &crate::engine::holding::HoldingListener,
    &crate::employee::EmployeeListener,
    &crate::team::loops::LoopListener,
    &crate::team::memory::MemoryListener,
    &crate::team::memory::consolidation::ConsolidationListener,
    &crate::steward::StewardListener,
];

impl App {
    /// Tell every listener what happened.
    pub(crate) fn tell(&self, what: Happened<'_>) {
        for listener in LISTENERS {
            listener.heard(self, what);
        }
    }
}
