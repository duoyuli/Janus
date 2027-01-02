//! Solos: one agent working on its own in one main session, with no board, no subtasks and no
//! delivery. A chat, a Loop's session and a consolidation are Solos (`SoloKind`); a goal is a run
//! (`janus_runs`). A Solo holds its session through the session layer, which also drives its
//! conversation (`session::converse`); `create` makes one, and what differs by kind is in `kind`. It is kept in the `solos` table and served under `/api/solos`.

pub mod actions;
pub mod conversation;
pub mod copy;
pub mod create;
pub mod crew;
pub mod in_project;
pub mod kind;
mod quota;
mod turn_git;

use self::copy::ChatCopy;
use crate::Solos;
use crate::dispatch::Look;
use janus_model::record::SoloKind;

use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::layout::{Layout, RecordDirs};
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_kernel::told::Happened;
use janus_model::employee::fixed::Fixed;
use janus_model::record::log::Event;
use janus_model::record::ops::Why;
use janus_model::record::status::RecordStatus;
use janus_model::record::{LogOwner, RecordKind};
use janus_model::seats::Asker;
use janus_model::session::SessionKey;
use janus_model::session::first_asked::FirstAsked;
use janus_model::solo::ops::{SoloFacts, SoloWhy};
use janus_ports::HearsFirst;
use janus_session::action::Refused;
use janus_session::{Before, Ctx, Holder, Hub, HubState, Log, Member, Own};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// How long an idle session gets to close.
pub(crate) const CLOSING: Duration = Duration::from_secs(20);

/// One agent working on its own: a chat, a Loop's session or a consolidation.
// @project-doc docs/decisions/20261223-code_structure.md#runs_and_solos
pub struct Solo {
    /// The Solos that hold it, which its session's hooks act through (`Holder`, `Conversant`): the
    /// session layer calls them with nothing of the Solos.
    solos: std::sync::Weak<Solos>,
    /// Its one session's hub: its id and log, language, working directory and its one member.
    pub hub: Hub<SoloState>,
    pub kind: SoloKind,
    /// The project it works in; none for a temporary chat. Moving into one opens it anew.
    pub project: Option<String>,
    /// The copy of the person's repository a chat works in; `None` when it works in the folder itself.
    pub copy: Option<ChatCopy>,
    /// A chat whose digital employee hands work out (`RecordRow::dispatches`): it only looks at the
    /// folder it is in, so it keeps nobody out of it.
    pub dispatches: bool,
    /// The top of the repository whose folder it works in itself, once asked (`Solo::repository`).
    repository: OnceLock<Option<PathBuf>>,
}

/// What a Solo keeps beside its session, under its hub's lock.
#[derive(Default)]
pub struct SoloState {
    /// Where it stands, as `runs.status` stores it: starting until its session first opens,
    /// running while it is open, interrupted once it closed to free its seat, failed when it broke
    /// off, cancelled when the person stopped it.
    pub status: RecordStatus,
    /// What else works in that folder, as the person was last told.
    pub(crate) beside: Option<String>,
    /// What git shows of the turn it is in, for a chat of the steward's.
    turn: turn_git::TurnSeen,
}

/// What a Solo is made of, from its creation or its record.
pub struct SoloRecord {
    pub id: String,
    pub kind: SoloKind,
    pub project: Option<String>,
    pub copy: Option<ChatCopy>,
    pub dispatches: bool,
    pub workdir: PathBuf,
    pub member: Member,
    pub lang: Lang,
    /// The last event already in its log (see `Log::last_seq`).
    pub last_seq: i64,
    pub status: RecordStatus,
    pub asker: Asker,
    /// The Solos that hold it (`Solos::me`).
    pub solos: std::sync::Weak<Solos>,
}

impl Solo {
    /// Whether its agent is at work, which closing it would cut off: in a turn, with something in the
    /// background, or with a subagent still at it.
    pub(crate) fn at_work(&self) -> bool {
        let st = self.hub.st.lock().unwrap();
        st.main.in_turn() || st.background.any() || self.subagents_at_work()
    }

    pub fn new(r: SoloRecord) -> Solo {
        Solo {
            solos: r.solos,
            hub: Hub::new(
                r.id,
                r.lang,
                r.workdir,
                vec![r.member],
                r.asker,
                Log::new(LogOwner::Solo, r.last_seq),
                SoloState { status: r.status, ..SoloState::default() },
            ),
            kind: r.kind,
            project: r.project,
            copy: r.copy,
            dispatches: r.dispatches,
            repository: OnceLock::new(),
        }
    }

    /// The Solos that hold it; `None` once the service is going away.
    pub fn solos(&self) -> Option<Arc<Solos>> {
        self.solos.upgrade()
    }

    /// Whether it still needs its agent: it works, or keeps its session open.
    pub fn holds_agents(&self) -> bool {
        let st = self.hub.st.lock().unwrap();
        st.status.is_active() || !st.sessions.is_empty()
    }

    /// Look at where this chat works, off the async workers; `what` says what for where that fails.
    fn looked_at(&self, what: &'static str, look: fn(&Solos, &Solo) -> Result<()>) -> Before {
        let solos = self.solos().filter(|_| self.kind == SoloKind::Chat);
        let Some((solos, me)) = solos.and_then(|s| Some((s.clone(), s.solo(&self.hub.id)?))) else {
            return Box::pin(std::future::ready(()));
        };
        Box::pin(async move {
            let looked = tokio::task::spawn_blocking(move || look(&solos, &me)).await;
            janus_base::config::logged(looked.map_err(Into::into).and_then(|r| r), what);
        })
    }

    /// Whether an agent its own handed work to is still at it: it may be after the turn.
    pub(crate) fn subagents_at_work(&self) -> bool {
        self.solos().is_some_and(|s| s.sessions.subagents.any_at_work(&self.hub.id))
    }

    /// What the action rule reads about it live, from its state `st`, held by the caller.
    pub fn facts(&self, st: &HubState<SoloState>) -> SoloFacts {
        SoloFacts {
            kind: self.kind,
            status: st.status,
            live: true,
            in_project: self.project.is_some(),
            project_hub: self.hub.members().iter().any(|m| m.fixed.is_some_and(Fixed::dispatches)),
            busy: st.main.idle_since().is_none() && !st.main.parking(),
        }
    }
}

impl Solos {
    /// The live Solo `id` names.
    pub fn solo(&self, id: &str) -> Option<Arc<Solo>> {
        self.registry.get(id)
    }

    /// The record of Solo `id`, read again after a wait: refused when others were brought into the
    /// chat meanwhile, since it is a goal run then.
    pub(super) fn solo_row(&self, id: &str) -> Result<RecordRow, Refused> {
        let row = self.k.db.record(id)?.ok_or(Refused::NotFound)?;
        match row.kind {
            RecordKind::Solo(_) => Ok(row),
            RecordKind::Goal => Err(Why::from(SoloWhy::BecameRun).into()),
        }
    }

    /// What the action rule reads about Solo `row` when it is not live.
    pub fn stored_facts(&self, row: &RecordRow) -> SoloFacts {
        let kind = row.kind.solo().expect("asked of the Solos' own records");
        let in_project = janus_session::project_of(row).is_some();
        let project_hub = Fixed::among(&row.snapshot["members"]).any(Fixed::dispatches);
        SoloFacts { kind, status: row.status, live: false, in_project, project_hub, busy: false }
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

    /// What was handed out asks whoever did before it asks the person.
    fn approval_goes_to(&self, _ctx: &Ctx<'_>) -> Option<FirstAsked> {
        self.solos()?.first_asked(&self.hub.id)
    }

    fn approval_put(&self, key: &str, _first: &FirstAsked) {
        if let Some(solos) = self.solos() {
            solos.ask(&self.hub.id, key);
        }
    }

    /// The person of a chat that works in their folder itself is told what else does. For one that hands work
    /// out, what of it is on its branch already is told now: that was not this turn's doing.
    fn before_prompt(&self, _ctx: &Ctx<'_>) -> Before {
        if let Some(solos) = self.solos().filter(|_| self.hands_out()) {
            let place = self.hub.id.clone();
            return Box::pin(async move {
                let look = move || solos.look_at_work_of(&place, Look::BeforeTurn);
                let looked = tokio::task::spawn_blocking(look).await;
                janus_base::config::logged(looked.map_err(Into::into), "looking whether dispatched work was merged");
            });
        }
        self.looked_at("looking at a chat's folder as its turn begins", |solos, me| {
            solos.begins_in_folder(me);
            solos.turn_found(me)
        })
    }

    /// The watchdog looks for calls going in circles, Janus's own tools aside.
    fn call_ended(&self, _ctx: &Ctx<'_>, entry: &Value, _edited: &[String], _seq: i64) {
        let Some(solos) = self.solos() else { return };
        let own_server = self.hub.lead().map_or_else(|_| String::new(), |m| m.kind.own_server(&self.hub.id));
        if !janus_session::calls::only_janus(entry, &own_server) {
            solos.sessions.watch_call(self, &SessionKey::Lead, entry);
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

    /// Its lists show it goes on.
    fn quota_settled(&self) {
        if let Some(solos) = self.solos() {
            solos.k.tell(Happened::Relisted(&self.hub.id));
        }
    }

    /// A Solo has no board.
    fn waits_for_board(&self) -> bool {
        false
    }

    fn work_open(&self) -> bool {
        false
    }

    /// Whoever the chat was opened by, the person can talk with it.
    fn plans(&self) -> bool {
        self.kind == SoloKind::Chat
    }

    /// The person reads what a chat and a Loop do; a consolidation only reads and writes memory.
    fn operates_computer(&self) -> bool {
        self.kind != SoloKind::Consolidation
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
