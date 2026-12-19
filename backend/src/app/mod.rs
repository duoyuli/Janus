//! The app: everything Janus holds while it runs (`App`), what it reads about where it lives and
//! how it runs (`Config`) and what the app's global stream tells clients besides each new event
//! (`Change`). Each part of Janus keeps its state in a type of its own and adds its own `impl App`
//! in its own module.

pub(crate) mod about_you;
pub(crate) mod data_shape;
#[cfg(test)]
pub(crate) mod testkit;
pub(crate) mod told;
#[cfg(test)]
pub(crate) use testkit::{test_app, test_app_with};

use crate::store::db::Db;
use crate::team::run::orchestrator::Run;
use janus_model::record::LogOwner;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;

/// Everything `App` reads about where it lives and how it runs. Code reads these, never the
/// process's settings, so an `App` over another home (a test's) stays inside it.
pub struct Config {
    /// Where everything in Janus home (~/.janus) lives: every path comes from here.
    pub layout: janus_base::layout::Layout,
    /// Where this Janus listens, for the MCP URLs handed to agents.
    pub addr: String,
    /// The Node executable the ACP runtimes run on and are installed with.
    pub node: String,
    /// How long an attempt may show no sign of work before the watchdog tells the lead.
    pub stall_after: Duration,
    /// How long a goal run waits on the queue, or one of its sessions for an agent seat, before
    /// the person is told (`WAIT_NOTICE_AFTER`).
    pub wait_notice_after: Duration,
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
    /// reads the notifications (`steward::agent::work::TICK`).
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
    /// How many subtasks a run works on at once: `max_concurrent_attempts`, at least one.
    pub fn attempt_slots(&self) -> usize {
        self.max_concurrent_attempts.max(1)
    }

    /// The waits a test's settings shorten take their place; the rest stay as built in.
    pub fn shorten(&mut self, timers: &janus_base::config::Timers) {
        for (wait, shorter) in [
            (&mut self.retry_after, timers.retry_after),
            (&mut self.runtime_check_after, timers.runtime_check_after),
            (&mut self.steward_tick, timers.steward_tick),
            (&mut self.wait_notice_after, timers.wait_notice_after),
            (&mut self.stall_after, timers.stall_after),
        ] {
            *wait = shorter.unwrap_or(*wait);
        }
    }
}

/// What Janus holds while it runs. Each part's state is a type of that part, which alone reaches
/// inside it (its maps, its locks); `App` only puts them together, and each part adds its own
/// `impl App` for what it does across the others.
pub struct App {
    pub db: Db,
    pub cfg: Config,
    pub tx: broadcast::Sender<Event>,
    /// What the app's global stream tells it besides each new event (a run's status, a Loop, a
    /// team memory), so its lists follow without polling.
    pub changes: broadcast::Sender<Change>,
    /// Previews of what sessions are writing and running, before it is on record (`live`).
    pub live: broadcast::Sender<janus_model::session::Live>,
    /// The `Arc` this `App` lives in, for work a status change starts in the background (the next
    /// queued run, a Loop's wake).
    pub(crate) me: std::sync::Weak<App>,

    // Runs.
    /// The goal runs in memory, and the turns of bringing one back (`registry`).
    pub(crate) runs: crate::engine::session::registry::Registry<Run>,
    /// The Solos in memory (chats, Loops' sessions, consolidations), the same way.
    pub(crate) solos: crate::engine::session::registry::Registry<crate::engine::solo::Solo>,
    /// What each kind of Solo does that only its own module knows (`KindHooks`).
    pub(crate) solo_kinds: crate::engine::solo::kind::SoloKinds,
    /// What each run's log comes to for the person, kept at the newest event read (`record_view`).
    pub views: crate::engine::view::Views,
    /// Goal runs' turns at the slots (`queue`).
    pub(crate) queue: crate::team::run::queue::DispatchQueue,
    /// One write to worktrees and their repositories at a time (`worktrees`).
    pub(crate) worktree_writes: janus_model::worktrees::WorktreeWrites,
    /// The places for agent processes (`seats`): every ACP session holds one while it is open.
    pub seats: Arc<janus_model::seats::Seats>,
    /// The working directories' files the composer's `@` menu searched lately (`acp_view::FileIndex`).
    pub files: crate::engine::acp::updates::FileIndex,

    // Agents.
    pub runtime_state: crate::agents::runtimes::RuntimeState,
    /// Configuration checks running now, see `start_check`.
    pub checks: crate::engine::checks::CheckState,
    /// One mirror of the person's home into a sandbox at a time (`host_env`).
    pub(crate) host_mirror: crate::agents::host_env::HostMirror,
    /// One agent saved at a time (`save_agent`).
    pub(crate) agent_saves: crate::agents::AgentSaves,

    // Chats, teams and the steward.
    /// One chat proposal acted on at a time (`propose`).
    pub(crate) settling: crate::chat::Settling,
    /// When each team Loop wakes next (`loops`).
    pub(crate) loops: crate::team::loops::LoopClock,
    /// One team consolidation started at a time (`consolidation`).
    pub(crate) consolidation_starts: crate::team::memory::consolidation::ConsolidationStarts,
    /// What the steward is doing and how its sources last went (`steward`).
    pub steward: crate::steward::StewardState,

    // The rest of the app.
    pub library: crate::library::LibraryState,
    pub prices: crate::usage::prices::PriceBook,
    /// Browsers and phones paired with Janus, and the network listener (`devices`).
    pub devices: crate::devices::DeviceState,
}

/// Something the app lists changed, as the global stream tells it (`GET /api/stream`) besides each
/// new event; the app then reads just that one.
#[derive(Clone, Debug)]
pub enum Change {
    /// A run or a Solo (`owner` says which) changed as the lists show it: made, deleted, or given
    /// another status (`status` is its status now) or title; `loop_id` names the Loop that
    /// dispatched a goal run, whose page counts and lists it.
    Run { run: String, owner: LogOwner, status: RecordStatus, loop_id: Option<String> },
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
    /// A team was saved or deleted, by any client: the app reads the teams again with the setup.
    Teams,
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
        let seats = janus_model::seats::Seats::new(cfg.max_agent_sessions.max(cfg.max_running_runs + 1));
        Arc::new_cyclic(|me| App {
            db,
            cfg,
            tx,
            changes,
            live,
            me: me.clone(),
            runs: Default::default(),
            solos: Default::default(),
            solo_kinds: crate::engine::solo::kind::SoloKinds {
                loops: &crate::team::loops::LoopHooks,
                consolidation: &crate::team::memory::consolidation::ConsolidationHooks,
            },
            views: Default::default(),
            queue: Default::default(),
            worktree_writes: Default::default(),
            seats,
            files: Default::default(),
            runtime_state: Default::default(),
            checks: Default::default(),
            host_mirror: Default::default(),
            agent_saves: Default::default(),
            settling: Default::default(),
            loops: Default::default(),
            consolidation_starts: Default::default(),
            steward: Default::default(),
            library: Default::default(),
            prices: Default::default(),
            devices: Default::default(),
        })
    }

    pub fn run(&self, id: &str) -> Option<Arc<Run>> {
        self.runs.get(id)
    }
}
