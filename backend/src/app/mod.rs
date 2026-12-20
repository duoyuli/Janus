//! The app: everything Janus holds while it runs (`App`): the kernel every part shares
//! (`janus_kernel::Kernel`) and each part's state and waits (`Configs`), and the listeners it
//! registers with the kernel at start. Each part of Janus keeps its state in a type of its own and
//! adds its own `impl App` in its own module.

pub(crate) mod about_you;
pub(crate) mod data_shape;
#[cfg(test)]
pub(crate) mod testkit;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use testkit::{test_app, test_app_with};

use crate::team::run::orchestrator::Run;
use janus_kernel::assets::{ArtifactFrame, Assets, Sidecar};
use janus_kernel::told::Listener;
use janus_kernel::{Config, Kernel};
use janus_store::Db;
use std::sync::Arc;

/// The files built into this Janus (`janus-assets`), handed to the kernel: the parts read them
/// there, so only the service depends on the package that holds them.
pub(crate) static ASSETS: std::sync::LazyLock<Assets> = std::sync::LazyLock::new(|| Assets {
    employees: janus_model::employee::seeds::EmployeeSeed::all(janus_assets::EMPLOYEE_FILES),
    pi: janus_assets::PI_FILES,
    sidecar: Sidecar {
        script: janus_assets::sidecar::SCRIPT,
        context: janus_assets::sidecar::CONTEXT,
        package: janus_assets::sidecar::PACKAGE,
        lock: janus_assets::sidecar::LOCK,
    },
    artifact_frame: ArtifactFrame {
        shell_js: janus_assets::artifact_frame::SHELL_JS,
        shell_css: janus_assets::artifact_frame::SHELL_CSS,
        bridge_js: janus_assets::artifact_frame::BRIDGE_JS,
    },
});

/// Everything `App` is built with: what every part reads (`Config`) and each part's own waits and
/// limits, which the composition root builds from the settings (`main`) or a test's (`testkit`).
pub struct Configs {
    pub shared: Config,
    pub sessions: crate::engine::session::SessionsConfig,
    pub runs: crate::team::run::RunsConfig,
    pub agents: crate::agents::AgentsConfig,
    pub steward: crate::steward::StewardConfig,
    pub devices: crate::devices::DevicesConfig,
}

impl Configs {
    /// The waits a test's settings shorten take their place; the rest stay as built in.
    pub fn shorten(&mut self, timers: &janus_base::config::Timers) {
        for (wait, shorter) in [
            (&mut self.runs.retry_after, timers.retry_after),
            (&mut self.agents.runtime_check_after, timers.runtime_check_after),
            (&mut self.steward.tick, timers.steward_tick),
            (&mut self.sessions.wait_notice_after, timers.wait_notice_after),
            (&mut self.sessions.stall_after, timers.stall_after),
        ] {
            *wait = shorter.unwrap_or(*wait);
        }
    }
}

/// What Janus holds while it runs. Each part's state is a type of that part, which alone reaches
/// inside it (its maps, its locks); `App` only puts them together, and each part adds its own
/// `impl App` for what it does across the others.
pub struct App {
    /// What every part shares: the database, where Janus lives, the broadcasts, the listeners.
    pub k: Arc<Kernel>,
    /// Each part's own waits and limits (`Configs`).
    pub(crate) sessions_cfg: crate::engine::session::SessionsConfig,
    pub(crate) runs_cfg: crate::team::run::RunsConfig,
    pub(crate) agents_cfg: crate::agents::AgentsConfig,
    pub(crate) steward_cfg: crate::steward::StewardConfig,
    pub(crate) devices_cfg: crate::devices::DevicesConfig,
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

impl App {
    /// An `App` over an open database: no run in memory, nothing in progress.
    pub fn new(db: Db, cfg: Configs) -> Arc<App> {
        let Configs { shared, sessions, runs, agents, steward, devices } = cfg;
        let k = Kernel::new(db, shared, &ASSETS);
        // Working leads hold their seats while their collaborators need some: never all of them.
        let seats = janus_model::seats::Seats::new(sessions.max_agent_sessions.max(runs.max_running_runs + 1));
        let app = Arc::new_cyclic(|me| App {
            k: k.clone(),
            sessions_cfg: sessions,
            runs_cfg: runs,
            agents_cfg: agents,
            steward_cfg: steward,
            devices_cfg: devices,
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
        });
        k.listen(listeners(&app));
        app
    }

    pub fn run(&self, id: &str) -> Option<Arc<Run>> {
        self.runs.get(id)
    }
}

/// Every listener of what happened (`janus_kernel::told`), in the order each hears: the lists,
/// the inbox and the sessions first (`engine::holding`), then the employees, the Loops, team
/// memory and its consolidation, and the steward. Each acts through the `App` it was made for.
fn listeners(app: &Arc<App>) -> Vec<Arc<dyn Listener>> {
    let me = Arc::downgrade(app);
    vec![
        Arc::new(crate::engine::holding::HoldingListener(me.clone())),
        Arc::new(crate::employee::EmployeeListener(me.clone())),
        Arc::new(crate::team::loops::LoopListener(me.clone())),
        Arc::new(crate::team::memory::MemoryListener(me.clone())),
        Arc::new(crate::team::memory::consolidation::ConsolidationListener(me.clone())),
        Arc::new(crate::steward::StewardListener(me)),
    ]
}
