//! What holds sessions in memory: a goal run or a Solo. The session layer serves both through
//! `Holder`; the HTTP API and the MCP servers reach one by its id, which names either, and act on
//! it with a `match` over the two (`on_holding!` for what both do the same way). Where the two
//! meet is here too: where an action on either goes (`dispatch`) and the `janus` MCP server of
//! their sessions (`janus`).

pub(crate) mod delete;
pub(crate) mod dispatch;
pub(crate) mod janus;
pub(crate) mod parking;
pub(crate) mod views;

use crate::agent::record::LogOwner;
use crate::agent::record::log::Ev;
use crate::agent::record::ops::OpFacts;
use crate::agent::record::status::RecordStatus;
use crate::agent::run::model::status::RunOrigin;
use crate::agent::run::model::status::SubtaskStatus;
use crate::agent::run::orchestrator::Run;
use crate::agent::run::orchestrator::actions::never_started;
use crate::agent::session::mcp::session_token;
use crate::agent::session::{Holder, SessionKey};
use crate::agent::solo::Solo;
use crate::app::App;
use crate::app::Change;
use crate::store::db::RecordRow;
use anyhow::{Context, Result, bail};
use std::path::PathBuf;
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
            $crate::agent::holding::Holding::Run($h) => $body,
            $crate::agent::holding::Holding::Solo($h) => $body,
        }
    };
}
pub(crate) use on_holding;

impl Holding {
    pub(crate) fn id(&self) -> &str {
        on_holding!(self, h => &h.hub.id)
    }

    /// Whose log its events are in: a run's or a Solo's.
    pub(crate) fn owner(&self) -> LogOwner {
        match self {
            Holding::Run(_) => LogOwner::Run,
            Holding::Solo(_) => LogOwner::Solo,
        }
    }

    pub(crate) fn lang(&self) -> crate::base::lang::Lang {
        on_holding!(self, h => h.hub.lang)
    }

    pub(crate) fn workdir(&self) -> PathBuf {
        on_holding!(self, h => h.hub.workdir.clone())
    }

    /// What the person calls member `id`.
    pub(crate) fn member_name(&self, id: &str) -> String {
        on_holding!(self, h => h.hub.member_name(id).to_string())
    }

    /// The member whose session `seat` is (`Holder::seat_member`).
    pub(crate) fn seat_member(&self, seat: &SessionKey) -> Option<String> {
        on_holding!(self, h => h.seat_member(seat))
    }
}

impl App {
    /// Write an event to a run or Solo that is not live (queued, interrupted, delivered before a
    /// restart, a chat whose session closed).
    pub(crate) fn record(&self, record_id: &str, e: Ev) -> Result<i64> {
        let owner = self.db.record(record_id)?.with_context(|| format!("没有记录 {record_id}"))?.kind.owner();
        self.store(e.into_event(record_id, owner))
            .map(|e| e.seq)
            .with_context(|| format!("记录 {record_id} 的事件没有写入"))
    }

    /// Tell the global stream a record's status changed, with the Loop that dispatched it; a run
    /// the steward dispatched changes the steward's view too (its teams page lists how it stands).
    pub(crate) fn record_changed(&self, record_id: &str, status: RecordStatus) {
        if let Some(row) = self.db.record(record_id).ok().flatten() {
            self.status_told(&row, status);
        }
    }

    /// Tell the global stream record `row` is now `status` (or gone, after its deletion).
    pub(crate) fn status_told(&self, row: &RecordRow, status: RecordStatus) {
        let (run, owner, loop_id) = (row.id.to_string(), row.kind.owner(), row.loop_id.clone());
        let _ = self.changes.send(Change::Run { run, owner, status, loop_id });
        if row.origin == RunOrigin::Steward {
            self.steward_changed();
        }
    }

    /// The runs whose agents are at work now, which restarting the server (an app update) would
    /// cut off: a goal not delivered yet (starting, or running, paused too), a subtask running,
    /// or a session in a turn (the lead after delivery, a chat, a Loop, a consolidation). A
    /// session open but waiting for the person is not at work.
    // @project-doc docs/architecture/20261031-frontend.md#auto_update
    pub fn at_work(&self) -> Vec<String> {
        let runs = self.runs.all();
        let mut ids: Vec<String> = runs
            .iter()
            .filter(|r| {
                let st = r.hub.st.lock().unwrap();
                st.main.in_turn()
                    || st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running)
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

    /// Write an event to run or Solo `record_id`, live or not.
    pub(crate) fn note(&self, record_id: &str, e: Ev) -> Result<i64> {
        match self.holding(record_id) {
            Some(h) => on_holding!(h, h => self.emit_kept(&*h, e).context("事件没有写入")),
            None => self.record(record_id, e),
        }
    }

    /// What the run-action rule reads about the run or Solo `row` records: the service's memory of
    /// it when it is live, its record otherwise.
    pub(crate) fn facts(&self, row: &RecordRow) -> OpFacts {
        match self.holding(&row.id) {
            Some(Holding::Run(run)) => self.live_facts(&run),
            Some(Holding::Solo(solo)) => self.solo_facts(&solo, &solo.hub.st.lock().unwrap()),
            None => self.stored_facts(row),
        }
    }

    /// What the run-action rule reads about a run the service does not hold: its record.
    pub(crate) fn stored_facts(&self, row: &RecordRow) -> OpFacts {
        OpFacts {
            status: row.status,
            kind: row.kind,
            live: false,
            delivered: self.last_delivery_seq(&row.id) > 0,
            // A goal run that left the queue but never got its snapshot (`snapshot.members`).
            never_started: never_started(row),
            lead_busy: false,
            asking: false,
            // A pause lives in the service's memory; a run it does not hold is not at work.
            paused: false,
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

    pub(crate) fn solo(&self, id: &str) -> Option<Arc<Solo>> {
        self.solos.get(id)
    }

    /// Write `e` to the log of whichever holds the session.
    pub(crate) fn emit_in(&self, holding: &Holding, e: Ev) -> i64 {
        on_holding!(holding, h => self.emit(&**h, e))
    }

    /// The live run or Solo `id` names.
    pub(crate) fn holding(&self, id: &str) -> Option<Holding> {
        match self.run(id) {
            Some(run) => Some(Holding::Run(run)),
            None => self.solo(id).map(Holding::Solo),
        }
    }
}
