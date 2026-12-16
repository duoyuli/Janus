//! Agent processes are a machine's memory: each ACP session's runtime and agent take a seat
//! (`seats`) while open, and an idle one gives its seat back. A main session whose turn is over and
//! that nothing needs (a chat, a Loop between wakes, a goal run done and not running subtasks) is
//! parked: its agent process closes, and the next message or wake opens it again from its log.
//! That happens after `idle_after` (not to a chat), at once, idlest first, when someone waits for
//! a seat, or to the chat used longest ago when more than `max_open_chats` are open.

use super::{Holding, on_holding};
use crate::app::App;
use crate::engine::session::SendTo;
use crate::engine::session::converse::Conversant;
use crate::engine::session::{Parked, Steer};

impl App {
    /// Ask the idlest parkable main session, a run's or a Solo's, to close, to free a seat.
    // @project-doc docs/domains/20261031-run_lifecycle.md#agent_seats
    pub(crate) fn park_idlest(&self) {
        let runs = self.runs.all().into_iter().filter(|r| self.parkable(r)).map(Holding::Run);
        let solos = self.solos.all().into_iter().filter(|s| s.parkable(self)).map(Holding::Solo);
        let idle_since = |h: &Holding| on_holding!(h, h => h.hub.st.lock().unwrap().main.idle_since());
        if let Some(idlest) = runs.chain(solos).min_by_key(idle_since) {
            let _ = on_holding!(&idlest, h => self.send_steer(&**h, SendTo::LEAD, Steer::Park(Parked::Full)));
        }
    }
}
