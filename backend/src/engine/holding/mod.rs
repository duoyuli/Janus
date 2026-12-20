//! What holds sessions in memory: a goal run or a Solo. The session layer serves both through
//! `Holder`; the HTTP API and the MCP servers reach one by its id, which names either, and act on
//! it with a `match` over the two (`on_holding!` for what both do the same way). Where the two
//! meet is here too: where an action on either goes (`dispatch`) and the `janus` MCP server of
//! their sessions (`janus`).

pub(crate) mod delete;
pub(crate) mod dispatch;
pub(crate) mod janus;
#[cfg(test)]
mod janus_tests;
pub(crate) mod parking;
pub(crate) mod router;
pub(crate) mod store;
pub(crate) mod views;

use crate::app::App;
use crate::engine::solo::Solo;
use crate::engine::solo::ops::SoloFacts;
use anyhow::{Context, Result, bail};
use janus_kernel::Change;
use janus_kernel::records::RecordRow;
use janus_kernel::told::{Happened, Listener};
use janus_model::record::LogOwner;
use janus_model::record::RecordKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::Ev;
use janus_model::record::ops::{RecordOp, Why};
use janus_model::record::status::RecordStatus;
use janus_model::run::ops::GoalFacts;
use janus_model::run::status::SubtaskStatus;
use janus_model::session::SessionKey;
use janus_runs::orchestrator::Run;
use janus_session::mcp::session_token;
use std::sync::Arc;

/// A live holder of sessions.
#[derive(Clone)]
pub(crate) enum Holding {
    Run(Arc<Run>),
    Solo(Arc<Solo>),
}

/// `$body` with `$h` bound to the holder inside `$holding`, whichever it is: for what a run and a
/// Solo do the same way, through code generic over `Holder`.
macro_rules! on_holding {
    ($holding:expr, $h:ident => $body:expr) => {
        match $holding {
            $crate::engine::holding::Holding::Run($h) => $body,
            $crate::engine::holding::Holding::Solo($h) => $body,
        }
    };
}
use janus_kernel::records::RecordsDb;
pub(crate) use on_holding;

/// What the action rule reads about a record, for the rule of its kind.
pub(crate) enum OpFacts {
    Goal(GoalFacts),
    Solo(SoloFacts),
}

impl OpFacts {
    /// Whether `op` can be done to it now, or why not, as its kind's rule says.
    pub(crate) fn allowed(&self, op: RecordOp) -> Result<(), Why> {
        match self {
            OpFacts::Goal(f) => f.allowed(op),
            OpFacts::Solo(f) => f.allowed(op),
        }
    }
}

impl Holding {
    /// Whose log its events are in: a run's or a Solo's.
    pub(crate) fn owner(&self) -> LogOwner {
        match self {
            Holding::Run(_) => LogOwner::Run,
            Holding::Solo(_) => LogOwner::Solo,
        }
    }

    pub(crate) fn lang(&self) -> janus_base::lang::Lang {
        on_holding!(self, h => h.hub.lang)
    }
}

/// What holding does on what happened (`Happened`): the global stream and the steward hear of a
/// record's status and of its deletion, a library item's servers stop in every router, and a
/// session waiting for a seat gets one from the idlest.
pub(crate) struct HoldingListener(pub(crate) std::sync::Weak<App>);

impl Listener for HoldingListener {
    fn heard(&self, what: Happened<'_>) {
        let Some(app) = self.0.upgrade() else { return };
        match what {
            Happened::Status { id, status, .. } => app.record_changed(id, status),
            Happened::Gone(row) => app.status_told(row, row.status),
            Happened::Relisted(id) => app.relisted(id),
            Happened::ItemChanged(id) => app.stop_item_servers(id),
            Happened::SeatWanted => app.park_idlest(),
            Happened::ConsolidationUndone(_)
            | Happened::TeamMade(_)
            | Happened::TeamSaved(_)
            | Happened::TeamGone(_)
            | Happened::AgentGone(_)
            | Happened::TimeZoneChanged => {}
        }
    }
}

impl App {
    /// Tell the global stream a record's status changed, with the Loop that dispatched it.
    pub(crate) fn record_changed(&self, record_id: &str, status: RecordStatus) {
        if let Some(row) = self.k.db.record(record_id).ok().flatten() {
            self.status_told(&row, status);
        }
    }

    /// Tell the global stream record `row` is now `status` (or gone, after its deletion).
    pub(crate) fn status_told(&self, row: &RecordRow, status: RecordStatus) {
        let (run, owner, loop_id) = (row.id.to_string(), row.kind.owner(), row.origin.loop_id().map(str::to_string));
        let _ = self.k.changes.send(Change::Run { run, owner, status, loop_id });
    }

    /// Tell the global stream the lists show record `id` differently while its status stays
    /// (`Happened::Relisted`). The clients read the lists again on it instead of guessing from its
    /// events.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#global_stream
    fn relisted(&self, id: &str) {
        if let Some(row) = self.k.db.record(id).ok().flatten() {
            self.status_told(&row, row.status);
        }
    }

    /// The runs whose agents are at work now, which restarting the server (an app update) would
    /// cut off: a goal not delivered yet (starting, or running, paused too), a subtask running or
    /// waiting for its automatic retry, or a session in a turn (the lead after delivery, a chat, a Loop, a consolidation). A
    /// session open but waiting for the person is not at work.
    // @project-doc docs/architecture/20261031-frontend.md#auto_update
    pub fn at_work(&self) -> Vec<String> {
        let runs = self.runs.all();
        let mut ids: Vec<String> = runs
            .iter()
            .filter(|r| {
                let st = r.hub.st.lock().unwrap();
                st.main.in_turn()
                    || st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running || t.retry_at.is_some())
                    || matches!(st.status, RecordStatus::Starting | RecordStatus::Running)
            })
            .map(|r| r.hub.id.clone())
            .collect();
        ids.extend(
            self.solos.all().iter().filter(|s| s.hub.st.lock().unwrap().main.in_turn()).map(|s| s.hub.id.clone()),
        );
        ids.sort();
        ids
    }

    /// What the action rule of its kind reads about the run or Solo `row` records: the service's
    /// memory of it when it is live, its record otherwise.
    pub(crate) fn facts(&self, row: &RecordRow) -> OpFacts {
        match self.holding(&row.id) {
            Some(Holding::Run(run)) => OpFacts::Goal(self.runs.live_facts(&run)),
            Some(Holding::Solo(solo)) => OpFacts::Solo(solo.facts(&solo.hub.st.lock().unwrap())),
            None => self.stored_facts(row),
        }
    }

    /// Record `row`'s state as the lists show it (`row_label`), paused or not; a delivery that left
    /// work unfinished says so as its card does (`delivered_unfinished`).
    pub(crate) fn row_label(&self, row: &RecordRow, lang: janus_base::lang::Lang) -> janus_base::pill::Pill {
        match row.status == RecordStatus::Delivered && self.delivery_left_unfinished(&row.id) {
            true => janus_view::delivered_unfinished(lang),
            false => janus_view::row_label(row, self.runs.paused(&row.id), lang),
        }
    }

    /// Whether run `run_id`'s latest delivery left work unfinished or its result held off the
    /// branch (`left_unfinished`). Unreadable, it does not.
    fn delivery_left_unfinished(&self, run_id: &str) -> bool {
        janus_base::config::logged(self.k.db.latest_event(run_id, EventKind::RunDelivered), "reading a run's delivery")
            .flatten()
            .and_then(|e| e.data)
            .is_some_and(|d| janus_model::run::unfinished::left_unfinished(&d))
    }

    /// What the action rule of its kind reads about the run or Solo `row` records, from the record.
    pub(crate) fn stored_facts(&self, row: &RecordRow) -> OpFacts {
        match row.kind {
            RecordKind::Goal => OpFacts::Goal(self.runs.stored_goal_facts(row)),
            RecordKind::Solo(kind) => OpFacts::Solo(SoloFacts { kind, status: row.status, live: false }),
        }
    }

    /// The live run or Solo a request to its MCP servers comes from, when the URL's token is the
    /// one Janus gave the session in `seat`. The token is bound to its seat, so a collaborator
    /// cannot make itself the lead or another subtask: only the session Janus started holds the
    /// token for it.
    pub(crate) fn session_holder(&self, owner: LogOwner, id: &str, token: &str, seat: &SessionKey) -> Result<Holding> {
        let holding = self.holding(id).filter(|h| h.owner() == owner).context("这个任务不在运行")?;
        let secret = on_holding!(&holding, h => h.hub.st.lock().unwrap().mcp_token.clone());
        if secret.is_empty() || token != session_token(&secret, seat) {
            bail!("token 不对");
        }
        Ok(holding)
    }

    /// Write `e` to the log of whichever holds the session.
    pub(crate) fn emit_in(&self, holding: &Holding, e: Ev) -> i64 {
        on_holding!(holding, h => self.sessions.emit(&**h, e))
    }

    /// The live run or Solo `id` names.
    pub(crate) fn holding(&self, id: &str) -> Option<Holding> {
        match self.runs.run(id) {
            Some(run) => Some(Holding::Run(run)),
            None => self.solo(id).map(Holding::Solo),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::solo::ops::SoloWhy;
    use janus_base::lang::Lang;
    use janus_model::record::ops::{Common, Reason, RecordOp};
    use janus_model::record::status::RecordStatus;
    use janus_model::run::ops::GoalWhy;

    /// Each refusal, of either kind's rule, says its own reason in both languages.
    #[test]
    fn each_refusal_says_why_in_its_own_words() {
        let common = [
            Common::Stopped,
            Common::NotGoing,
            Common::NotActive(RecordOp::Pause, RecordStatus::Failed),
            Common::NotActive(RecordOp::Resume, RecordStatus::Failed),
            Common::NotActive(RecordOp::Cancel, RecordStatus::Failed),
            Common::Live,
            Common::Replaying,
        ];
        let goal = [
            GoalWhy::Queued,
            GoalWhy::NeverStarted,
            GoalWhy::Starting,
            GoalWhy::ResultOnBranch,
            GoalWhy::Paused,
            GoalWhy::NotPaused,
            GoalWhy::NotDelivered(RecordStatus::Running),
            GoalWhy::LeadBusy,
            GoalWhy::Asking,
            GoalWhy::NotQueued,
            GoalWhy::NotResumable,
            GoalWhy::StillWorking,
        ];
        let solo = [
            SoloWhy::OnLoopPage,
            SoloWhy::OnlyGoals(RecordOp::Pause),
            SoloWhy::OnlyGoals(RecordOp::Start),
            SoloWhy::OnlyGoals(RecordOp::Accept),
            SoloWhy::OneTurn,
            SoloWhy::Cancelled,
        ];
        let all: Vec<&dyn Reason> = common
            .iter()
            .map(|r| r as &dyn Reason)
            .chain(goal.iter().map(|r| r as &dyn Reason))
            .chain(solo.iter().map(|r| r as &dyn Reason))
            .collect();
        for lang in [Lang::Zh, Lang::En] {
            let said: std::collections::HashSet<String> = all.iter().map(|w| w.text(lang)).collect();
            assert_eq!(said.len(), all.len(), "{said:?}");
        }
    }
}
