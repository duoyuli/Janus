//! The app: everything Janus holds while it runs (`App`), what it reads about where it lives and
//! how it runs (`Config`), the locks that keep changes apart (`Gates`) and what the app's global
//! stream tells clients besides each new event (`Change`). Each part of Janus adds its own
//! `impl App` in its own module.

mod kinds;
#[cfg(test)]
pub(crate) mod testkit;
#[cfg(test)]
pub(crate) use testkit::{test_app, test_app_with};

use crate::agent::run::model::status::RunStatus;
use crate::agent::run::orchestrator::Run;
use crate::store::db::{Db, Event};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::sync::broadcast;

/// Everything `App` reads about where it lives and how it runs. Code reads these, never the
/// process's settings, so an `App` over another home (a test's) stays inside it.
pub struct Config {
    /// Where everything in Janus home (~/.janus) lives: every path comes from here.
    pub layout: crate::base::layout::Layout,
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
    pub fn shorten(&mut self, timers: &crate::base::config::Timers) {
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
    pub live: broadcast::Sender<crate::agent::run::orchestrator::live::Live>,
    pub runs: StdMutex<HashMap<String, Arc<Run>>>,
    /// What each run's log comes to for the person, kept at the newest event read (`run_view`).
    pub views: crate::agent::run::view::Views,
    /// The working directories' files the composer's `@` menu searched lately (`acp_view::FileIndex`).
    pub files: crate::agent::acp::updates::FileIndex,
    /// Held while a chat's proposal is acted on: checking it is still open, making its digital
    /// employees (each id found free) and recording what became of it go one at a time, so two
    /// clicks never settle it twice nor give two employees one id.
    pub settling: std::sync::Mutex<()>,
    /// Browsers and phones paired with Janus, and the network listener (`devices`).
    pub devices: crate::devices::DeviceState,
    /// One change of a kind at a time (`Gates`).
    pub gates: Gates,
    pub runtime_state: crate::agent::runtimes::RuntimeState,
    /// Configuration checks running now, see `start_check`.
    pub checks: crate::agent::checks::CheckState,
    pub prices: crate::usage::prices::PriceBook,
    pub library: crate::library::LibraryState,
    /// The places for agent processes (`seats`): every ACP session holds one while it is open.
    pub seats: Arc<crate::agent::acp::seats::Seats>,
    /// Runs whose own create request has not yet had its turn at the slots; no other pump hands
    /// them out meanwhile, so that request can wait for its run to be set up.
    pub(crate) fresh: StdMutex<HashSet<String>>,
    /// Goal runs a restart broke off that go on by themselves once the service listens
    /// (`continue_after_restart`). Until each is working again it holds its slot, so the queue
    /// does not hand that slot to a newer run first.
    pub(crate) continuing: StdMutex<HashSet<String>>,
    /// The `Arc` this `App` lives in, for work a status change starts in the background (the next
    /// queued run, a Loop's wake).
    pub(crate) me: std::sync::Weak<App>,
    /// When each team Loop wakes next (`loops.rs`).
    pub(crate) loops: crate::team::loops::LoopClock,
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

impl App {
    /// An `App` over an open database: no run in memory, nothing in progress.
    pub fn new(db: Db, cfg: Config) -> Arc<App> {
        let (tx, _) = broadcast::channel(4096);
        let (changes, _) = broadcast::channel(1024);
        let (live, _) = broadcast::channel(1024);
        // Working leads hold their seats while their collaborators need some: never all of them.
        let seats = crate::agent::acp::seats::Seats::new(cfg.max_agent_sessions.max(cfg.max_running_runs + 1));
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
}
