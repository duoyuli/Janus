//! The app: everything Janus holds while it runs (`App`): the kernel every part shares
//! (`janus_kernel::Kernel`), the service objects of the parts that are packages of their own
//! (`janus_agents::Agents`, `janus_library::Library`, `janus_session::Sessions`), each other
//! part's state and waits (`Configs`), the ports it hands each part (`janus_ports`), and the
//! listeners it registers with the kernel at start. A part still in this package keeps its state
//! in a type of its own and adds its own `impl App` in its own module.

pub(crate) mod data_shape;
mod ports;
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
    pub sessions: janus_session::SessionsConfig,
    pub runs: crate::team::run::RunsConfig,
    pub agents: janus_agents::AgentsConfig,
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
    pub(crate) runs_cfg: crate::team::run::RunsConfig,
    pub(crate) steward_cfg: crate::steward::StewardConfig,
    pub(crate) devices_cfg: crate::devices::DevicesConfig,
    /// The `Arc` this `App` lives in, for work a status change starts in the background (the next
    /// queued run, a Loop's wake).
    pub(crate) me: std::sync::Weak<App>,

    // Runs.
    /// The session layer: agent sessions for whoever holds them (`janus_session`).
    pub sessions: Arc<janus_session::Sessions>,
    /// The goal runs in memory, and the turns of bringing one back (`registry`).
    pub(crate) runs: janus_session::registry::Registry<Run>,
    /// The Solos in memory (chats, Loops' sessions, consolidations), the same way.
    pub(crate) solos: janus_session::registry::Registry<crate::engine::solo::Solo>,
    /// What each kind of Solo does that only its own module knows (`KindHooks`).
    pub(crate) solo_kinds: crate::engine::solo::kind::SoloKinds,
    /// What each record's log comes to for the person, kept at the newest event read
    /// (`engine::view`); goal runs, the Loops and the steward ask it through `ports.views`.
    pub views: Arc<crate::engine::view::Views>,
    /// Goal runs' turns at the slots (`queue`).
    pub(crate) queue: crate::team::run::queue::DispatchQueue,
    /// One write to worktrees and their repositories at a time (`worktrees`).
    pub(crate) worktree_writes: janus_model::worktrees::WorktreeWrites,

    // Agents.
    /// The agents, their runtimes and what their sessions used (`janus_agents`).
    pub agents: Arc<janus_agents::Agents>,

    // Chats, teams and the steward.
    /// One chat proposal acted on at a time (`propose`).
    pub(crate) settling: crate::chat::Settling,
    /// When each team Loop wakes next (`loops`).
    pub(crate) loops: crate::team::loops::LoopClock,
    /// One team consolidation started at a time (`consolidation`).
    pub(crate) consolidation_starts: crate::team::memory::consolidation::ConsolidationStarts,
    /// What the steward is doing and how its sources last went (`steward`).
    pub steward: crate::steward::StewardState,

    // The library, the employees and the teams.
    /// The resources, the employees and the teams (`janus_library`); it shares `agents`.
    pub library: Arc<janus_library::Library>,

    // The rest of the app.
    /// Browsers and phones paired with Janus, and the network listener (`devices`).
    pub devices: crate::devices::DeviceState,
    /// What a part asks of a part it does not name (`janus_ports`), wired here.
    pub(crate) ports: Ports,
}

/// The ports the parts in this package ask through, each answered by the part that knows
/// (docs/decisions/20261219-ports_between_packages.md).
pub(crate) struct Ports {
    /// Goal runs, for the Loops, the team memory's consolidation and the steward.
    pub(crate) runs: Arc<dyn janus_ports::GoalRuns>,
    /// Chats and Loops, for the steward.
    pub(crate) solos: Arc<dyn janus_ports::SoloStarts>,
    /// What the records ask of the person, their states, the inbox and actions on them, for the
    /// steward.
    pub(crate) records: Arc<dyn janus_ports::Records>,
    /// What a record's view shows, for the steward; who has a record paused and what a run used,
    /// for goal runs and the Loops.
    pub(crate) views: Arc<dyn janus_ports::RecordViews>,
}

impl App {
    /// An `App` over an open database: no run in memory, nothing in progress.
    pub fn new(db: Db, cfg: Configs) -> Arc<App> {
        let Configs { shared, mut sessions, runs, agents: agents_cfg, steward, devices } = cfg;
        let k = Kernel::new(db, shared, &ASSETS);
        let agents = janus_agents::Agents::new(k.clone(), agents_cfg);
        let library = janus_library::Library::new(k.clone(), agents.clone());
        let views = crate::engine::view::Views::new(k.clone());
        // Working leads hold their seats while their collaborators need some: never all of them.
        sessions.max_agent_sessions = sessions.max_agent_sessions.max(runs.max_running_runs + 1);
        let app = Arc::new_cyclic(|me: &std::sync::Weak<App>| App {
            k: k.clone(),
            sessions: janus_session::Sessions::new(
                k.clone(),
                agents.clone(),
                library.clone(),
                sessions,
                Arc::new(crate::steward::wiki::about_you::WikiAboutYou(me.clone())),
                views.clone(),
            ),
            runs_cfg: runs,
            steward_cfg: steward,
            devices_cfg: devices,
            me: me.clone(),
            runs: Default::default(),
            solos: Default::default(),
            solo_kinds: crate::engine::solo::kind::SoloKinds {
                loops: &crate::team::loops::LoopHooks,
                consolidation: &crate::team::memory::consolidation::ConsolidationHooks,
            },
            views: views.clone(),
            queue: Default::default(),
            worktree_writes: Default::default(),
            agents,
            settling: Default::default(),
            loops: Default::default(),
            consolidation_starts: Default::default(),
            steward: Default::default(),
            library,
            devices: Default::default(),
            ports: Ports {
                runs: Arc::new(crate::team::run::ports::GoalRunsOf(me.clone())),
                solos: Arc::new(ports::SoloStartsOf(me.clone())),
                records: Arc::new(crate::inbox::ports::RecordsOf(me.clone())),
                views,
            },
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
/// memory and its consolidation, the steward, and last the views, which forget a record that is
/// gone once nothing before them reads it. Each acts through the `App` it was made for,
/// or is a service object the kernel holds weakly (`told::weakly`).
fn listeners(app: &Arc<App>) -> Vec<Arc<dyn Listener>> {
    let me = Arc::downgrade(app);
    vec![
        Arc::new(crate::engine::holding::HoldingListener(me.clone())),
        janus_kernel::told::weakly(&app.library),
        Arc::new(crate::team::loops::LoopListener(me.clone())),
        Arc::new(crate::team::memory::MemoryListener(me.clone())),
        Arc::new(crate::team::memory::consolidation::ConsolidationListener(me.clone())),
        Arc::new(crate::steward::StewardListener(me)),
        janus_kernel::told::weakly(&app.views),
    ]
}
