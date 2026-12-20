//! When a goal run's lead session may close to give its seat back, and recording that it does.
//! Which held session closes, a run's or a Solo's, is `holding::parking`.

use super::*;

impl Runs {
    /// Whether run `run`'s lead session may close now: between turns, and nothing in the run
    /// needs it (a goal's lead works until its goal ends, and answers its collaborators while they work).
    // @project-doc docs/domains/20261031-run_lifecycle.md#agent_seats
    pub(crate) fn parkable(&self, run: &Run) -> bool {
        let st = run.hub.st.lock().unwrap();
        if st.main.idle_since().is_none() || st.cancelled() {
            return false;
        }
        st.lead.phase().ended() && !run.hub.driving.active()
    }

    /// Record that the session closes for `why`; the caller closes it. The run keeps its status.
    /// Until it leaves memory the run is marked parked, so the next message waits for it to go and
    /// opens it anew (`resume_run_by`).
    pub(super) fn park(&self, run: &Run, why: Parked) {
        run.hub.st.lock().unwrap().main.park();
        self.sessions.emit(
            run,
            ev(EventKind::SessionParked, Actor::Janus, self.sessions.parked_text(why))
                .to(Actor::Lead)
                .data(json!({ "reason": why })),
        );
    }
}
