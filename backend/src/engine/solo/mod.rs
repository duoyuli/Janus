//! Solos: one agent working on its own in one main session, with no board, no subtasks and no
//! delivery. A chat, a Loop's session and a consolidation are Solos (`SoloKind`); a goal is a run
//! (`janus_runs`). A Solo holds its session through the session layer, which also drives its
//! conversation (`session::converse`); `create` makes one, and what differs by kind is in `kind`. It is kept in the `solos` table and served under `/api/solos`.

pub(crate) mod actions;
pub(crate) mod conversation;
pub(crate) mod create;
pub(crate) mod kind;
pub(crate) mod ops;

use janus_model::record::SoloKind;

use crate::app::App;
use janus_base::lang::Lang;
use janus_base::layout::{Layout, RecordDirs};
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::record::{LogOwner, RecordKind};
use janus_model::seats::Asker;
use janus_model::session::SessionKey;
use janus_session::{Ctx, Holder, Hub, HubState, Log, Member, Own};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;

/// One agent working on its own: a chat, a Loop's session or a consolidation.
// @project-doc docs/architecture/20261213-module_files_records.md#files_solo_view
pub struct Solo {
    /// The app that holds it, which its session's hooks act through (`Holder`, `Conversant`): the
    /// session layer calls them with nothing of the app.
    app: std::sync::Weak<App>,
    /// Its one session's hub: its id and log, language, working directory and its one member.
    pub(crate) hub: Hub<SoloState>,
    pub(crate) kind: SoloKind,
}

/// What a Solo keeps beside its session, under its hub's lock.
#[derive(Default)]
pub struct SoloState {
    /// Where it stands, as `runs.status` stores it: starting until its session first opens,
    /// running while it is open, interrupted once it closed to free its seat, failed when it broke
    /// off, cancelled when the person stopped it.
    pub(crate) status: RecordStatus,
}

/// What a Solo is made of, from its creation or its record.
pub(crate) struct SoloRecord {
    pub(crate) id: String,
    pub(crate) kind: SoloKind,
    pub(crate) workdir: PathBuf,
    pub(crate) member: Member,
    pub(crate) lang: Lang,
    /// The last event already in its log (see `Log::last_seq`).
    pub(crate) last_seq: i64,
    pub(crate) status: RecordStatus,
    pub(crate) asker: Asker,
    /// The app that holds it (`App::me`).
    pub(crate) app: std::sync::Weak<App>,
}

impl Solo {
    pub(crate) fn new(r: SoloRecord) -> Solo {
        Solo {
            app: r.app,
            hub: Hub::new(
                r.id,
                r.lang,
                r.workdir,
                vec![r.member],
                r.asker,
                Log::new(LogOwner::Solo, r.last_seq),
                SoloState { status: r.status },
            ),
            kind: r.kind,
        }
    }

    /// The app that holds it; `None` once the service is going away.
    pub(crate) fn app(&self) -> Option<Arc<App>> {
        self.app.upgrade()
    }

    /// Whether it still needs its agent: it works, or keeps its session open.
    pub(crate) fn holds_agents(&self) -> bool {
        let st = self.hub.st.lock().unwrap();
        st.status.is_active() || !st.sessions.is_empty()
    }

    /// What the action rule reads about it live, from its state `st`, held by the caller.
    pub(crate) fn facts(&self, st: &HubState<SoloState>) -> ops::SoloFacts {
        ops::SoloFacts { kind: self.kind, status: st.status, live: true }
    }
}

impl App {
    /// The live Solo `id` names.
    pub(crate) fn solo(&self, id: &str) -> Option<Arc<Solo>> {
        self.solos.get(id)
    }
}

impl Holder for Solo {
    type Own = SoloState;

    fn hub(&self) -> &Hub<SoloState> {
        &self.hub
    }

    /// Nothing waits on a Solo's log besides its readers.
    fn written(&self, _e: &Event) {}

    fn dirs(&self, layout: &Layout) -> RecordDirs {
        RecordKind::Solo(self.kind).dirs(layout, &self.hub.id)
    }

    /// Stopping a Solo's turn only stops it: the session waits for the next message.
    fn takes_over(&self) -> bool {
        false
    }

    /// A Loop's session waiting long for a seat is told, as a goal run's is; a chat's the person
    /// is watching, and a consolidation runs in the background with nobody waiting on it.
    fn tells_waits(&self) -> bool {
        self.kind == SoloKind::Loop
    }

    /// The watchdog looks for calls going in circles, Janus's own tools aside.
    fn call_ended(&self, _ctx: &Ctx<'_>, entry: &Value, _edited: &[String], _seq: i64) {
        let Some(app) = self.app() else { return };
        if !janus_session::calls::janus_own(entry) {
            app.sessions.watch_call(self, &SessionKey::Lead, entry);
        }
    }

    fn seat_member(&self, seat: &SessionKey) -> Option<String> {
        match seat {
            SessionKey::Lead => Some("lead".to_string()),
            SessionKey::Subtask(_) => None,
        }
    }

    fn routed_call_ended(&self, _seat: &SessionKey, _tool: &str, _server: &str) {}

    /// A Solo takes no slot of the dispatch queue.
    fn status_changed(&self) {}

    /// A Solo has no board.
    fn waits_for_board(&self) -> bool {
        false
    }
}

impl Own for SoloState {
    fn stopped(&self) -> bool {
        self.status == RecordStatus::Cancelled
    }

    fn status(&self) -> RecordStatus {
        self.status
    }

    fn take_status(&mut self, status: RecordStatus) {
        self.status = status;
    }
}
