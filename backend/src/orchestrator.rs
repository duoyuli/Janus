//! The control plane. The lead agent decides *what* to do (the plan), the orchestrator decides
//! *when* and *by whom*, coding agents decide *how*. Only the orchestrator changes subtask state,
//! and every change is written to SQLite as an event before anything else happens.
//!
//! This file holds the `App` core (events, the changes the app follows, waiters, status);
//! `run_state` holds what it keeps of each run. Each other child module adds one part of `App`:
//! `queue` hands goal runs their slots, `lifecycle` drives and deletes runs, `lead` runs the main
//! session (a goal's lead, a chat, a Loop, a consolidation), `chat`, `loops` and `memory` are those
//! kinds of run, `board`, `board_tools` and `board_entries` serve the `janus` MCP server,
//! `mcp_server`, `mcp_router` and `mcp_client` the library's servers, `messages` routes messages,
//! `attempts` runs a subtask's attempts (in the session `attempt_session` opens, with `changes`
//! keeping what they changed), `turn` streams one prompt turn (`steer` is what the person does to
//! it, `agent_requests` what the agent asks, `edits` the files it changed), `session` opens ACP
//! sessions and `parking` closes idle ones, `prompts` writes what sessions are told and reads their
//! results, `merge` brings a worktree's result back, `actions` applies what the person does,
//! and `recovery` resumes runs and recovers them after a restart.

use crate::acp::{AcpConn, Incoming};
use crate::agents::{AgentKind, Employee, InstructionChannel, Team};
use crate::db::ConfigKind;
use crate::db::{AttemptUpdate, Db, Event, OutputRow, RunRow, VerificationRow};
use crate::events::{BoardPostKind, Delivery, EventKind, FailReason, OutputKind, PromptChannel, ReopenReason};
use crate::evidence::{Check, SubtaskAcceptance, Summary, Verdict, Verification};
use crate::run_ops::{self, OpFacts, RunOp};
use crate::seats::Asker;
use crate::status::{
    AttemptStatus, ChatDir, ChatPlace, ChatWith, CommandState, MemberStatus, RunKind, RunOrigin, RunStatus, StatusNote,
    SubtaskStatus,
};
use crate::subtasks::{MAX_ATTEMPTS, SubtaskDef};
use crate::text::{clip, short_sha, span};
use crate::traces::Overlap;
use crate::util::now_ms;
use crate::wire::wire_enum;
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::sync::{Notify, broadcast, mpsc, oneshot};

mod actions;
mod agent_requests;
mod artifacts;
mod attempt_session;
mod attempts;
mod board;
mod board_entries;
mod board_tools;
mod board_views;
mod calls;
mod changes;
mod chat;
mod conversation;
mod edits;
#[cfg(test)]
mod flow_tests;
mod hand_in;
mod lead;
mod lead_tools;
mod lifecycle;
mod live;
mod loops;
pub(crate) mod mcp_client;
mod mcp_router;
mod mcp_server;
mod memory;
mod merge;
mod records;
mod recovery;
mod report;
mod resume;
mod run_state;
use artifacts::ArtifactTool;
pub use artifacts::PageComment;
use chat::ChatTool;
use loops::LoopTool;
use memory::{MemoryAccess, MemoryTool};
use merge::DeliveryMerge;
mod messages;
mod parking;
mod prompts;
mod queue;
mod session;
mod stats;
mod steer;
#[cfg(test)]
mod testkit;
#[cfg(test)]
mod tests;
mod turn;
mod views;

use actions::Decision;
pub use actions::{ActionReply, ActionRequest, InputAction, Refused, RunAction, SessionTarget};
use agent_requests::*;
use attempt_session::*;
#[cfg(test)]
use board::Caller;
use board_entries::*;
use board_tools::*;
use changes::*;
use conversation::*;
use lead::*;
use lead_tools::WAIT_MAX_SECS;
pub use loops::{LoopDef, WakeReason, words as loop_words};
use mcp_server::*;
use messages::Batch;
use prompts::*;
pub(crate) use queue::Origin;
pub(crate) use report::delivery_text;
use report::*;
use resume::*;

pub use agent_requests::cancelled_reply;
pub use run_state::*;
use session::*;
#[cfg(test)]
pub(crate) use testkit::{test_app, test_app_with};
use turn::*;

/// Everything `App` reads about where it lives and how it runs. Code reads these, never the
/// process's settings, so an `App` over another home (a test's) stays inside it.
pub struct Config {
    /// Where everything in Janus home (~/.janus) lives: every path comes from here.
    pub layout: crate::layout::Layout,
    /// Where this Janus listens, for the MCP URLs handed to agents.
    pub addr: String,
    /// The Node executable the ACP runtimes run on and are installed with.
    pub node: String,
    /// How long an attempt may show no sign of work before the watchdog tells the lead.
    pub stall_after: Duration,
    /// How long a lead's session stays quiet with its goal still active before Janus asks it (`goal_settle`).
    pub goal_settle: Duration,
    /// How long Janus waits for the agent to confirm a steered message (`STEER_TIMEOUT`).
    pub steer_timeout: Duration,
    /// How long a failed attempt waits before its subtask is tried again (`RETRY_AFTER`).
    pub retry_after: Duration,
    /// How long after start the runtimes are first checked for a newer version
    /// (`runtimes::FIRST_CHECK_AFTER`).
    pub runtime_check_after: Duration,
    /// How often the steward looks whether its brief or a look over what came in is due, and
    /// reads the notifications (`steward::work::TICK`).
    pub steward_tick: Duration,
    /// Maximum collaborator subtask attempts running concurrently in a run (`1..=32`).
    pub max_concurrent_attempts: usize,
    /// Goal runs working at the same time; more wait in the dispatch queue (`1..=32`).
    pub max_running_runs: usize,
    /// Agent processes open at the same time (`seats`); raised to `max_running_runs + 1` if lower.
    pub max_agent_sessions: usize,
    /// Chats whose sessions stay open at the same time; one more closes the one used longest ago.
    pub max_open_chats: usize,
    /// How long a session waits idle before its agent process is closed (`IDLE_AFTER`).
    pub idle_after: Duration,
    /// Default reference shown alongside reported token usage.
    pub run_token_reference: Option<i64>,
    /// The person's own home folder, mirrored into every sandbox's HOME but what is hidden (`host_env`).
    pub host_home: PathBuf,
    /// The one address phone access listens on; every interface without (`http::lan`).
    pub lan_host: Option<std::net::IpAddr>,
    /// Where binding the steward to WeChat starts: Tencent's iLink, a stand-in in tests
    /// (`steward::wechat`).
    pub wechat_url: String,
    /// Where the connector presets are reached; empty for their makers' own servers, a
    /// stand-in in tests (`steward::connectors`).
    pub connectors_url: String,
    /// Where the Gmail preset reads mail over IMAP; empty for Gmail's own (`imap.gmail.com`), a
    /// stand-in in tests (`steward::connectors::mail`).
    pub mail_url: String,
    /// The program that reads Calendar, Reminders and Notes; empty for the `janus-apple` beside
    /// the server, a stand-in in tests (`steward::connectors::apple`).
    pub apple_helper: String,
    /// Where the steward's plans move files to the Trash; empty for the system's, a folder in
    /// tests (`steward::tidy::trash`).
    pub trash_dir: String,
    /// Whether the wiki's repository may be a folder on this Mac; only in tests
    /// (`steward::wiki::remote`).
    pub wiki_local_remotes: bool,
}

impl Config {
    /// The waits a test's settings shorten take their place; the rest stay as built in.
    pub fn shorten(&mut self, timers: &crate::config::Timers) {
        for (wait, shorter) in [
            (&mut self.retry_after, timers.retry_after),
            (&mut self.runtime_check_after, timers.runtime_check_after),
            (&mut self.steward_tick, timers.steward_tick),
        ] {
            *wait = shorter.unwrap_or(*wait);
        }
    }
}

/// Locks that each let one kind of change happen at a time, held by `App`. Each says what it
/// keeps apart.
#[derive(Default)]
pub struct Gates {
    /// Taken while a run that is not live is brought back, accepted from the archive or deleted,
    /// so two requests for it (two messages sent quickly, a message and a delete) take turns and
    /// the second finds what the first did.
    pub revival: tokio::sync::Mutex<()>,
    /// Taken around every write to worktrees and the repositories they belong to (adding,
    /// rebuilding, accepting, removing, repairing, a Loop's worktree moving to the latest commit):
    /// adding one reads every worktree the repository has, and one being added at the same moment
    /// is half written (two runs created together failed with `failed to read
    /// .git/worktrees/<run>/commondir`); two acceptances into one branch would race for its tip.
    pub worktree_writes: StdMutex<()>,
    /// Held while a sandbox mirrors the person's home folder (`host_env`), so a launch and a
    /// change of the hidden list do not move the same entries at once.
    pub host_mirror: StdMutex<()>,
    /// Held while the dispatch queue hands out slots or a queued run leaves it, so a run is started,
    /// cancelled or deleted once (`queue.rs`).
    pub queue: StdMutex<()>,
    /// Held while a team's consolidation is checked for and started (`memory.rs`).
    pub consolidation_starts: StdMutex<()>,
}

pub struct App {
    pub db: Db,
    pub cfg: Config,
    pub tx: broadcast::Sender<Event>,
    /// What the app's global stream tells it besides each new event (a run's status, a Loop, a
    /// team memory), so its lists follow without polling.
    pub changes: broadcast::Sender<Change>,
    /// Previews of what sessions are writing and running, before it is on record (`live`).
    pub live: broadcast::Sender<live::Live>,
    pub runs: StdMutex<HashMap<String, Arc<Run>>>,
    /// What each run's log comes to for the person, kept at the newest event read (`run_view`).
    pub views: crate::run_view::Views,
    /// The working directories' files the composer's `@` menu searched lately (`acp_view::FileIndex`).
    pub files: crate::acp_view::FileIndex,
    /// Held while a chat's proposal is acted on: checking it is still open, making its digital
    /// employees (each id found free) and recording what became of it go one at a time, so two
    /// clicks never settle it twice nor give two employees one id.
    pub settling: std::sync::Mutex<()>,
    /// Browsers and phones paired with Janus, and the network listener (`devices`).
    pub devices: crate::devices::DeviceState,
    /// One change of a kind at a time (`Gates`).
    pub gates: Gates,
    pub runtime_state: crate::runtimes::RuntimeState,
    /// Configuration checks running now, see `start_check`.
    pub checks: crate::agents::CheckState,
    pub prices: crate::prices::PriceBook,
    pub library: crate::library::LibraryState,
    /// The places for agent processes (`seats`): every ACP session holds one while it is open.
    pub seats: Arc<crate::seats::Seats>,
    /// Runs whose own create request has not yet had its turn at the slots; no other pump hands
    /// them out meanwhile, so that request can wait for its run to be set up.
    fresh: StdMutex<HashSet<String>>,
    /// Goal runs a restart broke off that go on by themselves once the service listens
    /// (`continue_after_restart`). Until each is working again it holds its slot, so the queue
    /// does not hand that slot to a newer run first.
    continuing: StdMutex<HashSet<String>>,
    /// The `Arc` this `App` lives in, for work a status change starts in the background (the next
    /// queued run, a Loop's wake).
    me: std::sync::Weak<App>,
    /// When each team Loop wakes next (`loops.rs`).
    loops: loops::LoopClock,
    /// What the steward is doing and how its sources last went (`steward`).
    pub steward: crate::steward::StewardState,
}

/// Something the app lists changed, as the global stream tells it (`GET /api/stream`) besides each
/// new event; the app then reads just that one.
#[derive(Clone, Debug)]
pub enum Change {
    /// A run's new status; `loop_id` names the Loop that dispatched a goal run, whose page counts
    /// and lists it.
    Run { run: String, status: RunStatus, loop_id: Option<String> },
    /// A Loop: its settings, its clock, what it dispatched.
    Loop(String),
    /// A team memory: one of its memories, its consolidation.
    Memory { team: String },
    /// The library changed without the app asking: an agent saved a script as a skill
    /// (`run_code`'s `save_as`), a server finished being prepared, a check of the Git sources
    /// came back.
    Library,
    /// An Agent's record: its check or login moved on.
    Agents(String),
    /// A digital employee was saved, renamed into a group, bound or deleted, by any client or the
    /// `janus` command.
    Employees,
    /// A runtime's install or update started or ended, or a newer version became known.
    Runtimes,
    /// The person put an inbox entry off, brought it back or ignored it, from some client.
    Inbox,
    /// A device was paired or unpaired, or the network switch turned (`devices`).
    Devices,
    /// The steward: its settings, sources, what it did or is doing (`steward`).
    Steward,
    /// The time zone Janus keeps time in was chosen (`zone`).
    TimeZone,
}

/// Builder for an event before the orchestrator stamps it with seq and time.
pub struct Ev {
    kind: EventKind,
    actor: String,
    text: String,
    to: Option<String>,
    subtask: Option<String>,
    attempt: Option<i64>,
    data: Option<Value>,
}

pub fn ev(kind: EventKind, actor: &str, text: impl Into<String>) -> Ev {
    Ev { kind, actor: actor.into(), text: text.into(), to: None, subtask: None, attempt: None, data: None }
}

/// A `member.status` event: `member` is in `status` because of `note` (`seats` fills `SeatsFull`'s
/// number); the event's text is the log's, each reader words the note in their own language.
fn status_ev(member: &str, status: MemberStatus, note: StatusNote, seats: u64) -> Ev {
    ev(EventKind::MemberStatus, member, note.text(crate::lang::Lang::Zh, seats))
        .data(json!({ "status": status, "note": note }))
}

/// A run failing for `reason` with `error`: the reason is kept apart, so each reader words it in
/// their own language (`RunFailure::text`); the event's text is the log's.
fn failed_event(reason: crate::status::RunFailure, error: &str) -> Ev {
    ev(EventKind::RunFailed, "janus", reason.text(crate::lang::Lang::Zh, error))
        .data(json!({ "error": error, "reason": reason }))
}

impl Ev {
    fn to(mut self, to: &str) -> Ev {
        self.to = Some(to.into());
        self
    }
    fn subtask(mut self, subtask: &str) -> Ev {
        self.subtask = (!subtask.is_empty()).then(|| subtask.into());
        self
    }
    fn attempt(mut self, n: i64) -> Ev {
        self.attempt = (n > 0).then_some(n);
        self
    }
    fn data(mut self, data: Value) -> Ev {
        self.data = Some(data);
        self
    }
    /// Add the fields of `more` (an object) to the event's data.
    fn also(mut self, more: Value) -> Ev {
        let data = self.data.get_or_insert_with(|| json!({}));
        if let (Some(data), Value::Object(more)) = (data.as_object_mut(), more) {
            data.extend(more);
        }
        self
    }
    /// The event for `run_id`'s log, stamped now; the database gives it its seq when it is stored.
    fn into_event(self, run_id: &str) -> Event {
        Event {
            run_id: run_id.into(),
            seq: 0,
            ts: now_ms(),
            kind: self.kind.as_str().into(),
            actor: self.actor,
            to: self.to,
            subtask: self.subtask,
            attempt: self.attempt,
            text: self.text,
            data: self.data,
        }
    }
    /// The event happens in the session `ctx` speaks in: its subtask and attempt, if it has them.
    fn scope(mut self, ctx: &Ctx<'_>) -> Ev {
        self.subtask = ctx.subtask.filter(|t| !t.is_empty()).map(str::to_owned);
        self.attempt = ctx.attempt.filter(|n| *n > 0);
        self
    }
}

struct Ctx<'a> {
    member: &'a str,
    subtask: Option<&'a str>,
    attempt: Option<i64>,
    /// The lead's goal session: a prompt that returns while the agent's goal is still active
    /// does not end the turn; the session is followed until the goal settles.
    goal: bool,
}

impl Ctx<'_> {
    /// The session this context speaks in: its subtask's, or the lead's.
    fn session(&self) -> SessionKey {
        self.subtask.map_or(SessionKey::Lead, SessionKey::subtask)
    }

    /// Who the session's pending decisions belong to.
    fn owner(&self) -> Owner {
        Owner { session: self.session(), attempt: self.attempt.unwrap_or(0) }
    }
}

/// The open ACP session a prompt turn runs in: its connection, its incoming messages and its id.
struct PromptSession<'a> {
    conn: &'a Arc<AcpConn>,
    rx: &'a mut mpsc::UnboundedReceiver<Incoming>,
    sid: &'a str,
}

/// A file an attempt produced, saved under the run's outputs (`save_output`).
struct NewOutput<'a> {
    /// The subtask it belongs to; `None` for one of the whole run (`run_changes`).
    subtask: Option<&'a str>,
    attempt: i64,
    /// Who writes it: the member whose attempt it is, or `janus`.
    actor: &'a str,
    name: &'a str,
    kind: OutputKind,
    bytes: &'a [u8],
    desc: &'a str,
}

impl App {
    /// An `App` over an open database: no run in memory, nothing in progress.
    pub fn new(db: Db, cfg: Config) -> Arc<App> {
        let (tx, _) = broadcast::channel(4096);
        let (changes, _) = broadcast::channel(1024);
        let (live, _) = broadcast::channel(1024);
        // Working leads hold their seats while their collaborators need some: never all of them.
        let seats = crate::seats::Seats::new(cfg.max_agent_sessions.max(cfg.max_running_runs + 1));
        Arc::new_cyclic(|me| App {
            seats,
            db,
            cfg,
            tx,
            changes,
            live,
            runs: Default::default(),
            views: Default::default(),
            files: Default::default(),
            settling: Default::default(),
            devices: Default::default(),
            gates: Default::default(),
            runtime_state: Default::default(),
            checks: Default::default(),
            prices: Default::default(),
            library: Default::default(),
            fresh: Default::default(),
            continuing: Default::default(),
            me: me.clone(),
            loops: Default::default(),
            steward: Default::default(),
        })
    }

    pub fn run(&self, id: &str) -> Option<Arc<Run>> {
        self.runs.lock().unwrap().get(id).cloned()
    }

    /// The runs whose agents are at work now, which restarting the server (an app update) would
    /// cut off: a goal not delivered yet (starting, or running, paused too), a subtask running,
    /// or a session in a turn (the lead after delivery, a chat, a Loop, a consolidation). A
    /// session open but waiting for the person is not at work.
    // @project-doc docs/architecture/20261031-frontend.md#auto_update
    pub fn at_work(&self) -> Vec<String> {
        let runs: Vec<Arc<Run>> = self.runs.lock().unwrap().values().cloned().collect();
        let mut ids: Vec<String> = runs
            .iter()
            .filter(|r| {
                let st = r.st.lock().unwrap();
                st.lead.in_turn()
                    || st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running)
                    || (!r.kind.single_session() && matches!(st.status, RunStatus::Starting | RunStatus::Running))
            })
            .map(|r| r.id.clone())
            .collect();
        ids.sort();
        ids
    }

    // @project-doc docs/interfaces/20261031-events.md#event_shape
    fn emit(&self, run: &Run, e: Ev) -> i64 {
        self.emit_kept(run, e).unwrap_or(0)
    }

    /// `emit` for an event that what follows depends on: `None` when it could not be stored (nor
    /// broadcast), so the caller does not act as if it were on record.
    fn emit_kept(&self, run: &Run, e: Ev) -> Option<i64> {
        let deleted = run.emitting.lock().unwrap_or_else(|p| p.into_inner());
        if *deleted {
            return None;
        }
        let event = e.into_event(&run.id);
        let nudge = needs_lead(&event);
        let wakes_board = wakes_board_wait(&event);
        let seq = self.store(event)?;
        run.last_seq.store(seq, Ordering::SeqCst);
        drop(deleted);
        if wakes_board {
            run.board_wake.notify_waiters();
        }
        if nudge {
            run.lead_nudge.notify_one();
        }
        Some(seq)
    }

    /// Write an event as the next in its run's log, then broadcast it with the seq it was given.
    /// The log is the source of truth: an event that could not be written is not broadcast either,
    /// so the app never shows what a reload would not find.
    fn store(&self, event: Event) -> Option<i64> {
        match self.db.insert_event(&event) {
            Ok(seq) => {
                let _ = self.tx.send(Event { seq, ..event });
                Some(seq)
            }
            Err(err) => {
                crate::config::log(format!("failed to persist {} event of {}: {err:#}", event.kind, event.run_id));
                None
            }
        }
    }

    /// Write an event to run `run_id`, live or not.
    fn note(&self, run_id: &str, e: Ev) -> Result<i64> {
        match self.run(run_id) {
            Some(run) => self.emit_kept(&run, e).context("事件没有写入"),
            None => self.record(run_id, e),
        }
    }

    /// Write an event to a run that is not live (queued, interrupted, delivered before a restart).
    fn record(&self, run_id: &str, e: Ev) -> Result<i64> {
        self.store(e.into_event(run_id)).with_context(|| format!("任务 {run_id} 的事件没有写入"))
    }

    /// Tell the global stream a run's status changed, with the Loop that dispatched it; a run the
    /// steward dispatched changes the steward's view too (its teams page lists how it stands).
    fn run_changed(&self, run_id: &str, status: RunStatus) {
        let row = self.db.run(run_id).ok().flatten();
        let from_steward = row.as_ref().is_some_and(|r| r.origin == RunOrigin::Steward);
        let loop_id = row.and_then(|r| r.loop_id);
        let _ = self.changes.send(Change::Run { run: run_id.into(), status, loop_id });
        if from_steward {
            self.steward_changed();
        }
    }

    /// The status of a run that is not live changes: stored, and told to the global stream.
    fn set_stored_status(&self, run_id: &str, status: RunStatus) -> Result<()> {
        self.db.set_run_status(run_id, status)?;
        self.run_changed(run_id, status);
        self.dispatch_ended(run_id, status);
        self.run_delivered(run_id, status);
        self.pump();
        Ok(())
    }

    /// The only place a run's lifecycle state changes. `RunStatus` states the legal moves;
    /// cancelling also records the flag the schedulers check.
    fn set_status(&self, run: &Run, status: RunStatus) {
        let moved = self.move_status(run, &mut run.st.lock().unwrap(), status);
        self.status_moved(run, status, moved);
    }

    /// Change the status in `st`, the run's state its caller holds, and store it: whether it
    /// changed, or `None` when the move was dropped (the run was cancelled). `status_moved` does
    /// the rest once the state is let go.
    fn move_status(&self, run: &Run, st: &mut RunState, status: RunStatus) -> Option<bool> {
        {
            // Nothing leaves `Cancelled`. A driver decides its next status (running again, delivered,
            // failed) from the state it read before letting go of the lock; when the person cancelled
            // in between, the driver lost that race and its move is dropped, so the cancel stands.
            if st.cancelled() {
                return None;
            }
            let changed = st.status != status;
            if !st.status.can_transition_to(status) {
                crate::config::log(format!("run {}: illegal status {:?} -> {:?}", run.id, st.status, status));
            }
            debug_assert!(st.status.can_transition_to(status), "run {}: {:?} -> {:?}", run.id, st.status, status);
            st.status = status;
            st.paused &= status.holds_pause();
            // Stored while the state is held, so two changes reach the database in the order they
            // were made: a late write cannot undo a cancel (and leave its slot taken).
            crate::config::logged(self.db.set_run_status(&run.id, status), "storing a run's status");
            Some(changed)
        }
    }

    /// What follows a status change (`move_status`) once the run's state is let go.
    fn status_moved(&self, run: &Run, status: RunStatus, moved: Option<bool>) {
        let Some(changed) = moved else { return };
        // A stopped run's library servers stop with it, mid-call too: nothing it started keeps
        // acting after the person stopped it. A delivered run keeps them for the conversation.
        // @project-doc docs/domains/20261116-resource_library.md#mcp_router
        if matches!(status, RunStatus::Cancelled | RunStatus::Failed | RunStatus::Interrupted) {
            run.router.close();
        }
        if changed {
            self.run_changed(&run.id, status);
            // A run a Loop dispatched that ended wakes the Loop.
            self.dispatch_ended(&run.id, status);
            // Enough delivered runs consolidate their team memory.
            self.run_delivered(&run.id, status);
            // A run that stops working frees its slot for the next queued one.
            self.pump();
        }
    }

    /// Register the decision `key`, which `owner` asks for, and what waits for it. Called before
    /// the event that asks is written: whoever reads that event can answer at once.
    fn wait_for(
        &self,
        run: &Run,
        key: &str,
        owner: Owner,
        ask: Ask,
    ) -> Result<impl Future<Output = Result<Decision>> + use<>> {
        let rx = self.add_pending(run, key, owner, ask)?;
        Ok(async move { rx.await.map_err(|_| anyhow::Error::new(Cancelled)) })
    }

    /// Register a pending decision; its answer arrives on the returned receiver.
    fn add_pending(&self, run: &Run, key: &str, owner: Owner, ask: Ask) -> Result<oneshot::Receiver<Decision>> {
        let (tx, rx) = oneshot::channel();
        let mut st = run.st.lock().unwrap();
        // Cancelling clears the pending decisions; one added afterwards would never be resolved.
        if st.cancelled() {
            return Err(Cancelled.into());
        }
        st.pending.insert(key.into(), Pending { owner, ask, tx });
        Ok(rx)
    }

    /// Who is waiting on `key`. Checked before a decision is logged, so the audit trail never
    /// records an answer nobody was waiting for.
    fn pending_owner(&self, run: &Run, key: &str) -> Result<Owner> {
        match run.st.lock().unwrap().pending.get(key) {
            Some(p) => Ok(p.owner.clone()),
            None => bail!("没有等待中的决定：{key}"),
        }
    }

    fn resolve(&self, run: &Run, key: &str, decision: Decision) -> Result<()> {
        let pending = run.st.lock().unwrap().pending.remove(key).ok_or_else(|| anyhow!("没有等待中的决定：{key}"))?;
        let _ = pending.tx.send(decision);
        Ok(())
    }

    /// Withdraw every decision `owner` was waiting on: its session ended, so nobody can act on
    /// them any more, and the app removes their cards.
    fn withdraw_owned(&self, run: &Run, owner: &Owner, text: &str) {
        // The lead's questions to the person are not about its session (`Pending::outlives_session`).
        let keys: Vec<String> = {
            let mut st = run.st.lock().unwrap();
            let keys: Vec<String> = st
                .pending
                .iter()
                .filter(|(_, p)| &p.owner == owner && !p.outlives_session())
                .map(|(k, _)| k.clone())
                .collect();
            for k in &keys {
                st.pending.remove(k);
            }
            keys
        };
        let subtask = match &owner.session {
            SessionKey::Subtask(t) => t.as_str(),
            SessionKey::Lead => "",
        };
        for key in keys {
            self.emit(
                run,
                ev(EventKind::DecisionWithdrawn, "janus", text)
                    .subtask(subtask)
                    .attempt(owner.attempt)
                    .data(json!({ "key": key })),
            );
        }
    }
}
