//! Where goal runs and Solos meet for the person (`Holding`): the lists (`lists`), the
//! sidebar (`sidebar`) with the first steps of a new Janus (`get_started`), the inbox,
//! who reads the comments on an artifact's page (`page_reader`), where an action on either goes (`dispatch`), deleting one or an agent (`delete`) or a project with all that was done in it (`projects`), and closing
//! the idlest session when someone waits for a seat. Each kind answers
//! for its own records through `janus_ports::Holds`, and serves its own sessions' MCP servers
//! (`janus_session::serve::SessionServers`).

pub mod api;
mod delete;
mod dispatch;
pub mod get_started;
pub mod inbox;
mod lists;
mod page_reader;
pub mod projects;
mod sidebar;

pub use page_reader::PageReader;

use janus_agents::Agents;
use janus_base::lang::Lang;
use janus_base::pill::Pill;
use janus_kernel::records::RecordRow;
use janus_kernel::records::RecordsDb;
use janus_kernel::told::{Happened, Listener};
use janus_kernel::{Change, Kernel};
use janus_library::Library;
use janus_model::record::events::EventKind;
use janus_model::record::facts::OpFacts;
use janus_model::record::status::{AfterRestart, CutOff, RecordStatus};
use janus_model::record::{LogOwner, RecordKind};
use janus_ports::{GoalRuns, Holds, KeptMemories, RecordViews, SoloStarts};
use janus_session::Sessions;
use std::sync::Arc;

/// Where goal runs and Solos meet for the person: the lists, the inbox, whether a record is in
/// memory and what can be done to it (a record's page asks through `Records`), an action on a
/// record, deleting one or an agent, closing the idlest session. It names neither kind: each
/// answers for its own records through `Holds`, picked by the record's owner (`LogOwner`).
pub struct Holding {
    pub(crate) k: Arc<Kernel>,
    pub(crate) agents: Arc<Agents>,
    pub(crate) library: Arc<Library>,
    pub(crate) sessions: Arc<Sessions>,
    /// Goal runs, as holding asks them.
    pub(crate) runs: Arc<dyn Holds>,
    /// The Solos, as holding asks them.
    pub(crate) solos: Arc<dyn Holds>,
    /// Goal runs, for whether one is paused.
    pub(crate) goals: Arc<dyn GoalRuns>,
    /// The Loops, for their sessions' titles and projects.
    pub(crate) loops: Arc<dyn SoloStarts>,
    /// The records' views, for what each asks of the person.
    pub(crate) views: Arc<dyn RecordViews>,
    /// The project memory, for what goes with a deleted project.
    pub(crate) memories: Arc<dyn KeptMemories>,
    /// Held while projects are deleted, one at a time.
    pub(crate) deleting: tokio::sync::Mutex<()>,
}

/// What `Holding` asks through, handed to it by the composition root.
pub struct HoldingPorts {
    pub runs: Arc<dyn Holds>,
    pub solos: Arc<dyn Holds>,
    pub goals: Arc<dyn GoalRuns>,
    pub loops: Arc<dyn SoloStarts>,
    pub views: Arc<dyn RecordViews>,
    pub memories: Arc<dyn KeptMemories>,
}

impl Holding {
    pub fn new(
        k: Arc<Kernel>,
        agents: Arc<Agents>,
        library: Arc<Library>,
        sessions: Arc<Sessions>,
        ports: HoldingPorts,
    ) -> Arc<Holding> {
        let HoldingPorts { runs, solos, goals, loops, views, memories } = ports;
        Arc::new(Holding {
            k,
            agents,
            library,
            sessions,
            runs,
            solos,
            goals,
            loops,
            views,
            memories,
            deleting: Default::default(),
        })
    }

    /// The part that holds records of `owner`.
    pub(crate) fn of(&self, owner: LogOwner) -> &dyn Holds {
        match owner {
            LogOwner::Run => &*self.runs,
            LogOwner::Solo => &*self.solos,
        }
    }

    /// Whether record `id` is in memory now, a goal run or a Solo.
    pub fn live(&self, id: &str) -> bool {
        self.runs.live(id) || self.solos.live(id)
    }

    /// Tell the global stream a record's status changed, with the Loop that dispatched it.
    fn record_changed(&self, record_id: &str, status: RecordStatus) {
        if let Some(row) = self.k.db.record(record_id).ok().flatten() {
            self.status_told(&row, status);
        }
    }

    /// Tell the global stream record `row` is now `status` (or gone, after its deletion).
    fn status_told(&self, row: &RecordRow, status: RecordStatus) {
        let (run, owner, loop_id) = (row.id.to_string(), row.kind.owner(), row.origin.loop_id().map(str::to_string));
        let _ = self.k.changes.send(Change::Run { run, owner, status, loop_id });
    }

    /// Tell the global stream the lists show record `id` differently while its status stays
    /// (`Happened::Relisted`). The clients read the lists again on it instead of guessing from its
    /// events.
    fn relisted(&self, id: &str) {
        if let Some(row) = self.k.db.record(id).ok().flatten() {
            self.status_told(&row, row.status);
        }
    }

    /// Ask the idlest parkable main session, a run's or a Solo's, to close, to free a seat.
    fn park_idlest(&self) {
        let run = self.runs.idlest().map(|(since, id)| (since, LogOwner::Run, id));
        let solo = self.solos.idlest().map(|(since, id)| (since, LogOwner::Solo, id));
        if let Some((_, owner, id)) = run.into_iter().chain(solo).min_by_key(|(since, ..)| *since) {
            self.of(owner).park(&id);
        }
    }

    /// The runs whose agents are at work now, which restarting the server (an app update) would
    /// cut off: a goal at work, or a session in a turn (the lead after delivery, a chat, a Loop, a
    /// consolidation). A session open but waiting for the person is not at work.
    pub fn at_work(&self) -> Vec<String> {
        let mut ids = self.runs.at_work();
        ids.extend(self.solos.at_work());
        ids.sort();
        ids
    }

    /// What of `at_work` the person is asked about before quitting cuts it off: all but the
    /// consolidations Janus started on its own.
    pub fn quit_cuts_off(&self) -> Option<CutOff> {
        self.runs.quit_cuts_off().max(self.solos.quit_cuts_off())
    }

    /// What the action rule of its kind reads about the run or Solo `row` records: the memory of
    /// it when it is live, its record otherwise.
    pub fn facts(&self, row: &RecordRow) -> OpFacts {
        self.of(row.kind.owner()).facts(row)
    }

    /// Record `row`'s state as the lists show it (`row_label`), paused or not; a delivery that left
    /// work unfinished says so as its card does (`delivered_unfinished`).
    pub fn row_label(&self, row: &RecordRow, lang: Lang) -> Pill {
        match row.status == RecordStatus::Delivered && self.delivery_left_unfinished(&row.id) {
            true => janus_session::label::delivered_unfinished(lang),
            false => janus_session::label::row_label(row, self.paused(row), lang),
        }
    }

    /// Whether goal `row` is paused, also once a restart interrupted it in the person's pause.
    pub(crate) fn paused(&self, row: &RecordRow) -> bool {
        self.goals.paused(&row.id) || self.stopped_paused(row)
    }

    /// Whether a restart interrupted goal `row` while the person had it paused
    /// (`AfterRestart::keeps_pause`). Unreadable, it did not.
    fn stopped_paused(&self, row: &RecordRow) -> bool {
        row.kind == RecordKind::Goal
            && row.status == RecordStatus::Interrupted
            && janus_base::config::logged(
                self.k.db.last_event_of(&row.id, &[EventKind::RunInterrupted]),
                "reading how a run was interrupted",
            )
            .flatten()
            .and_then(|e| e.data)
            .is_some_and(|d| AfterRestart::keeps_pause(&d))
    }

    /// Whether run `run_id`'s latest delivery left work unfinished or its result held off the
    /// branch (`left_unfinished`). Unreadable, it does not.
    fn delivery_left_unfinished(&self, run_id: &str) -> bool {
        janus_base::config::logged(self.k.db.last_delivery(run_id), "reading a run's delivery")
            .flatten()
            .and_then(|e| e.data)
            .is_some_and(|d| janus_model::run::unfinished::left_unfinished(&d))
    }
}

/// What holding does on what happened (`Happened`): the global stream and the steward hear of a
/// record's status and of its deletion, and a session waiting for a seat gets one from the
/// idlest. Goal runs and the Solos stop a changed library item's servers themselves.
impl Listener for Holding {
    fn heard(&self, what: Happened<'_>) {
        match what {
            Happened::Status { id, status, .. } => self.record_changed(id, status),
            Happened::Gone(row) => self.status_told(row, row.status),
            Happened::Relisted(id) | Happened::BecameGoal(id) => self.relisted(id),
            Happened::SeatWanted => self.park_idlest(),
            Happened::ItemChanged(_)
            | Happened::ConsolidationUndone(_)
            | Happened::ProjectSaved(_)
            | Happened::ProjectGone(_)
            | Happened::AgentGone(_)
            | Happened::TimeZoneChanged
            | Happened::Opened
            | Happened::ChatReplied { .. }
            | Happened::ChatBrokeOff { .. }
            | Happened::ChatStopped(_) => {}
        }
    }
}
