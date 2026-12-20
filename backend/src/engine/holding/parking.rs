//! Agent processes are a machine's memory: each ACP session's runtime and agent take a seat
//! (`seats`) while open, and an idle one gives its seat back. A main session whose turn is over and
//! that nothing needs (a chat, a Loop between wakes, a goal run done and not running subtasks) is
//! parked: its agent process closes, and the next message or wake opens it again from its log.
//! That happens after `idle_after` (not to a chat), at once, idlest first, when someone waits for
//! a seat, or to the chat used longest ago when more than `max_open_chats` are open.

use super::{Holding, on_holding};
use crate::app::App;
use crate::engine::solo::Solo;
use janus_session::SendTo;
use janus_session::converse::Conversant;
use janus_session::{Parked, Steer};
use std::sync::Arc;

impl App {
    /// Ask the idlest parkable main session, a run's or a Solo's, to close, to free a seat.
    // @project-doc docs/domains/20261031-run_lifecycle.md#agent_seats
    pub(crate) fn park_idlest(&self) {
        let run = self.runs.idlest().map(|(since, r)| (since, Holding::Run(r)));
        let idle_since = |s: &Arc<Solo>| s.hub.st.lock().unwrap().main.idle_since();
        let solos = self.solos.all().into_iter().filter(|s| s.parkable());
        let solo = solos.filter_map(|s| Some((idle_since(&s)?, Holding::Solo(s)))).min_by_key(|(since, _)| *since);
        if let Some((_, idlest)) = run.into_iter().chain(solo).min_by_key(|(since, _)| *since) {
            let _ = on_holding!(&idlest, h => self.sessions.send_steer(&**h, SendTo::LEAD, Steer::Park(Parked::Full)));
        }
    }
}
