//! The app: everything Janus holds while it runs (`App`): the kernel every part shares
//! (`janus_kernel::Kernel`), the service objects of the parts that are packages of their own
//! (`janus_agents::Agents`, `janus_library::Library`, `janus_session::Sessions`, `janus_view::Views`),
//! of goal runs (`janus_runs::Runs`) and of the Solos (`janus_solos::Solos`), each other
//! part's state and waits (`Configs`), the ports it hands each part (`janus_ports`), and the
//! listeners it registers with the kernel at start. A part still in this package keeps its state
//! in a type of its own and adds its own `impl App` in its own module.

pub(crate) mod data_shape;
#[cfg(test)]
pub(crate) mod testkit;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use testkit::{test_app, test_app_with};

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
    pub runs: janus_runs::RunsConfig,
    pub agents: janus_agents::AgentsConfig,
    pub steward: crate::steward::StewardConfig,
    pub devices: janus_devices::DevicesConfig,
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
    pub(crate) steward_cfg: crate::steward::StewardConfig,
    /// The `Arc` this `App` lives in, for work a status change starts in the background.
    pub(crate) me: std::sync::Weak<App>,

    // Runs.
    /// The session layer: agent sessions for whoever holds them (`janus_session`).
    pub sessions: Arc<janus_session::Sessions>,
    /// Goal runs (`janus_runs::Runs`).
    pub runs: Arc<janus_runs::Runs>,
    /// The Solos: chats, team Loops and their sessions, team memory and its consolidations
    /// (`janus_solos::Solos`).
    pub solos: Arc<janus_solos::Solos>,
    /// Where goal runs and Solos meet for the person: the lists, the inbox, actions, deleting
    /// (`engine::holding`).
    pub holding: Arc<crate::engine::holding::Holding>,
    /// A record's pages: its view at a position, the rows it draws, the composer's suggestions, a
    /// session's resources (`janus_view::Pages`).
    pub pages: Arc<janus_view::Pages>,
    /// What each record's log comes to for the person, kept at the newest event read
    /// (`janus_view`); goal runs, the Loops and the steward ask it through `ports.views`.
    pub views: Arc<janus_view::Views>,

    // Agents.
    /// The agents, their runtimes and what their sessions used (`janus_agents`).
    pub agents: Arc<janus_agents::Agents>,

    // The steward.
    /// What the steward is doing and how its sources last went (`steward`).
    pub steward: crate::steward::StewardState,

    // The library, the employees and the teams.
    /// The resources, the employees and the teams (`janus_library`); it shares `agents`.
    pub library: Arc<janus_library::Library>,

    // The rest of the app.
    /// Who may ask Janus: the local token, the browsers and phones paired with it, and the
    /// network listener (`janus_devices`).
    pub devices: Arc<janus_devices::Devices>,
    /// What a part asks of a part it does not name (`janus_ports`), wired here.
    pub(crate) ports: Ports,
}

/// The ports the parts in this package ask through, each answered by the part that knows
/// (docs/decisions/20261219-ports_between_packages.md).
pub(crate) struct Ports {
    /// Goal runs, for the steward.
    pub(crate) runs: Arc<dyn janus_ports::GoalRuns>,
    /// Chats and Loops, for the steward.
    pub(crate) solos: Arc<dyn janus_ports::SoloStarts>,
    /// What the records ask of the person, their states, the inbox and actions on them, for the
    /// steward.
    pub(crate) records: Arc<dyn janus_ports::Records>,
    /// What a record's view shows, for the steward.
    pub(crate) views: Arc<dyn janus_ports::RecordViews>,
    /// What a consolidation kept of the person's corrections, for the steward.
    pub(crate) memory: Arc<dyn janus_ports::TeamMemory>,
}

impl App {
    /// An `App` over an open database: no run in memory, nothing in progress.
    pub fn new(db: Db, cfg: Configs) -> Arc<App> {
        let Configs { shared, mut sessions, runs, agents: agents_cfg, steward, devices } = cfg;
        let k = Kernel::new(db, shared, &ASSETS);
        let agents = janus_agents::Agents::new(k.clone(), agents_cfg);
        let library = janus_library::Library::new(k.clone(), agents.clone());
        let views = janus_view::Views::new(k.clone());
        // Working leads hold their seats while their collaborators need some: never all of them.
        sessions.max_agent_sessions = sessions.max_agent_sessions.max(runs.max_running_runs + 1);
        let worktree_writes = Arc::new(janus_model::worktrees::WorktreeWrites::default());
        let app = Arc::new_cyclic(|me: &std::sync::Weak<App>| {
            let sessions = janus_session::Sessions::new(
                k.clone(),
                agents.clone(),
                library.clone(),
                sessions,
                Arc::new(crate::steward::wiki::about_you::WikiAboutYou(me.clone())),
                views.clone(),
            );
            let memories = janus_solos::memory::Memories::new(sessions.clone(), library.clone());
            let runs = janus_runs::Runs::new(
                sessions.clone(),
                library.clone(),
                runs,
                views.clone(),
                memories.clone(),
                worktree_writes.clone(),
            );
            let solos =
                janus_solos::Solos::new(memories.clone(), agents.clone(), runs.clone(), views.clone(), worktree_writes);
            let holding = crate::engine::holding::Holding::new(
                k.clone(),
                agents.clone(),
                library.clone(),
                sessions.clone(),
                crate::engine::holding::HoldingPorts {
                    runs: runs.clone(),
                    solos: solos.clone(),
                    goals: runs.clone(),
                    loops: solos.clone(),
                    views: views.clone(),
                },
            );
            let pages = janus_view::Pages::new(
                views.clone(),
                library.clone(),
                sessions.clone(),
                holding.clone(),
                solos.clone(),
            );
            App {
                k: k.clone(),
                sessions,
                steward_cfg: steward,
                me: me.clone(),
                runs: runs.clone(),
                solos: solos.clone(),
                holding: holding.clone(),
                pages,
                views: views.clone(),
                agents,
                steward: Default::default(),
                library,
                devices: {
                    let me = me.clone();
                    janus_devices::Devices::new(
                        k.clone(),
                        devices,
                        Box::new(move || {
                            me.upgrade().map(|app| crate::api::router(app, janus_devices::guard::Via::Lan))
                        }),
                    )
                },
                ports: Ports { runs, solos, records: holding.clone(), views, memory: memories },
            }
        });
        k.listen(listeners(&app));
        app
    }
}

impl App {
    /// After a restart, what the previous process left unfinished, in the order each relies on:
    /// goal runs and the Solos put their records on record as interrupted, then the session layer
    /// interrupts the commands that were running and withdraws the requests nobody waits on any
    /// more (docs/architecture/20261116-modules.md#startup).
    pub fn recover(&self) -> anyhow::Result<()> {
        self.runs.recover()?;
        self.solos.recover()?;
        self.sessions.recover()
    }
}

/// Every listener of what happened (`janus_kernel::told`), in the order each hears: the lists,
/// the inbox and the sessions first (`engine::holding`), then goal runs, the employees, the Solos (the
/// Loops, team memory and its consolidation), the steward, and last the views, which forget a record that is
/// gone once nothing before them reads it. Each acts through the `App` it was made for,
/// or is a service object the kernel holds weakly (`told::weakly`).
fn listeners(app: &Arc<App>) -> Vec<Arc<dyn Listener>> {
    let me = Arc::downgrade(app);
    vec![
        janus_kernel::told::weakly(&app.holding),
        janus_kernel::told::weakly(&app.runs),
        janus_kernel::told::weakly(&app.library),
        janus_kernel::told::weakly(&app.solos),
        Arc::new(crate::steward::StewardListener(me)),
        janus_kernel::told::weakly(&app.views),
    ]
}
