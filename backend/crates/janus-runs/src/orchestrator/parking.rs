//! When a goal run's lead session may close to give its seat back, and recording that it does.
//! Which held session closes, a run's or a Solo's, is `holding::parking`.

use super::*;

impl Runs {
    /// Whether run `run`'s lead session may close now: between turns, and nothing in the run
    /// needs it (a goal's lead works until its goal ends, and answers its collaborators while they work).
    // @project-doc docs/domains/20261031-run_lifecycle.md#agent_seats
    pub fn parkable(&self, run: &Run) -> bool {
        let st = run.hub.st.lock().unwrap();
        if st.main.idle_since().is_none() || st.cancelled() {
            return false;
        }
        st.lead.phase().ended() && !run.hub.driving.active()
    }

    /// The parkable run whose lead has been idle longest, with when it went idle: the one to close
    /// first when someone waits for a seat.
    pub fn idlest(&self) -> Option<(i64, Arc<Run>)> {
        let idle_since = |r: &Arc<Run>| r.hub.st.lock().unwrap().main.idle_since();
        self.all()
            .into_iter()
            .filter(|r| self.parkable(r))
            .filter_map(|r| Some((idle_since(&r)?, r)))
            .min_by_key(|(t, _)| *t)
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
