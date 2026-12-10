//! Agent processes are a machine's memory: each ACP session's runtime and agent take a seat
//! (`seats`) while open, and an idle one gives its seat back. A main session whose turn is over and
//! that nothing needs (a chat, a Loop between wakes, a goal run done and not running subtasks) is
//! parked: its agent process closes, and the next message or wake opens it again from its log.
//! That happens after `idle_after` (not to a chat), at once, idlest first, when someone waits for
//! a seat, or to the chat used longest ago when more than `max_open_chats` are open.
// @project-doc docs/domains/20261031-run_lifecycle.md#agent_seats

use super::*;

impl App {
    /// Whether run `run`'s lead session may close now: between turns, and nothing in the run
    /// needs it (a goal's lead works until its goal ends, and answers its collaborators while they work).
    pub(super) fn parkable(&self, run: &Run) -> bool {
        let st = run.hub.st.lock().unwrap();
        if st.main.idle_since().is_none() || st.cancelled() {
            return false;
        }
        st.lead.phase.ended() && !run.hub.driving.active()
    }

    /// Record that the session closes for `why`; the caller closes it. The run keeps its status.
    /// Until it leaves memory the run is marked parked, so the next message waits for it to go and
    /// opens it anew (`resume_run_by`).
    pub(super) fn park(&self, run: &Run, why: Parked) {
        run.hub.st.lock().unwrap().main.park();
        self.emit(
            run,
            ev(EventKind::SessionParked, "janus", self.parked_text(why)).to("lead").data(json!({ "reason": why })),
        );
    }

    /// What the record says of a main session closing for `why`.
    pub(crate) fn parked_text(&self, why: Parked) -> String {
        match why {
            Parked::Idle => {
                format!(
                    "闲置了 {} 分钟，先关掉 Agent 进程；发消息时重新打开",
                    self.cfg.idle_after.as_secs().div_ceil(60)
                )
            }
            Parked::Full => {
                format!("同时开着的 Agent 满了（{} 个），先关掉闲得最久的这个会话；发消息时重新打开", self.seats.cap())
            }
            Parked::Chats => {
                format!(
                    "同时开着的对话满了（{} 个），先关掉最久没用的这个；打开对话时重新打开",
                    self.cfg.max_open_chats
                )
            }
        }
    }

    /// Ask the idlest parkable main session, a run's or a Solo's, to close, to free a seat.
    pub(crate) fn park_idlest(&self) {
        let runs = self.runs.all().into_iter().filter(|r| self.parkable(r)).map(Holding::Run);
        let solos = self.solos.all().into_iter().filter(|s| s.parkable(self)).map(Holding::Solo);
        let idle_since = |h: &Holding| on_holding!(h, h => h.hub.st.lock().unwrap().main.idle_since());
        if let Some(idlest) = runs.chain(solos).min_by_key(idle_since) {
            let _ = on_holding!(&idlest, h => self.send_steer(&**h, "lead", "", Steer::Park(Parked::Full)));
        }
    }
}
