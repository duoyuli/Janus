//! The app: everything Janus holds while it runs (`App`): the kernel every part shares
//! (`janus_kernel::Kernel`) and the service object of each part, every one a package of its own.
//! `App::new` builds them from the bottom up with their waits and limits (`Configs`), hands each
//! part the ports to the parts beside it (`janus_ports`), and registers the listeners with the
//! kernel; `App` holds the `Arc`s and nothing else.

pub(crate) mod data_shape;
#[cfg(test)]
pub(crate) mod testkit;
#[cfg(test)]
pub(crate) use testkit::{test_app, test_app_with};

use janus_kernel::assets::{ArtifactFrame, Assets, HomeReadme, Sidecar};
use janus_kernel::told::Listener;
use janus_kernel::{Config, Kernel};
use janus_store::Db;
use std::sync::Arc;

/// The files built into this Janus (`janus-assets`), handed to the kernel: the parts read them
/// there, so only the service depends on the package that holds them.
pub(crate) static ASSETS: std::sync::LazyLock<Assets> = std::sync::LazyLock::new(|| Assets {
    employees: janus_model::employee::seeds::EmployeeSeed::all(janus_assets::EMPLOYEE_FILES),
    faces: janus_model::employee::faces::DefaultFace::all(janus_assets::FACES),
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
    issues_page: janus_assets::ISSUES_PAGE,
    home_readme: HomeReadme { zh: janus_assets::HOME_README_ZH, en: janus_assets::HOME_README_EN },
});

/// Everything `App` is built with: what every part reads (`Config`) and each part's own waits and
/// limits, which the composition root builds from the settings (`main`) or a test's (`testkit`).
pub struct Configs {
    pub shared: Config,
    pub sessions: janus_session::SessionsConfig,
    pub runs: janus_runs::RunsConfig,
    pub agents: janus_agents::AgentsConfig,
    pub steward: janus_steward::StewardConfig,
    pub other_devices: janus_access::other_devices::OtherDevicesConfig,
}

impl Configs {
    /// The waits a test's settings shorten take their place; the rest stay as built in.
    pub fn shorten(&mut self, timers: &janus_base::config::Timers) {
        for (wait, shorter) in [
            (&mut self.runs.retry_after, timers.retry_after),
            (&mut self.agents.runtime_check_after, timers.runtime_check_after),
            (&mut self.steward.tick, timers.steward_tick),
            (&mut self.steward.fold_after, timers.steward_fold_after),
            (&mut self.sessions.wait_notice_after, timers.wait_notice_after),
            (&mut self.sessions.stall_after, timers.stall_after),
        ] {
            *wait = shorter.unwrap_or(*wait);
        }
    }
}

/// What Janus holds while it runs: the service object of each part, which alone reaches inside
/// its state (its maps, its locks); `App` only puts them together.
pub struct App {
    /// What every part shares: the database, where Janus lives, the broadcasts, the listeners.
    pub k: Arc<Kernel>,

    // Runs.
    /// The session layer: agent sessions for whoever holds them (`janus_session`).
    pub sessions: Arc<janus_session::Sessions>,
    /// Goal runs (`janus_runs::Runs`).
    pub runs: Arc<janus_runs::Runs>,
    /// The Solos: chats, project Loops and their sessions, project memory and its consolidations
    /// (`janus_solos::Solos`).
    pub solos: Arc<janus_solos::Solos>,
    /// Where goal runs and Solos meet for the person: the lists, the inbox, actions, deleting
    /// (`janus_holding`).
    pub holding: Arc<janus_holding::Holding>,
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
    /// The person's own agent (`janus_steward`).
    pub steward: Arc<janus_steward::Steward>,

    // The library, the employees and the projects.
    /// The resources, the employees and the projects (`janus_library`); it shares `agents`.
    pub library: Arc<janus_library::Library>,

    // The rest of the app.
    /// Who may ask Janus: this Mac's own programs, by the local token (`janus_access`).
    pub access: Arc<janus_access::Access>,
    /// Whether other devices may open the Artifact pages, and the listener they reach them on.
    pub other_devices: Arc<janus_access::other_devices::OtherDevices>,
}

impl App {
    /// An `App` over an open database: no run in memory, nothing in progress.
    pub fn new(db: Db, cfg: Configs) -> Arc<App> {
        let Configs { shared, mut sessions, runs, agents: agents_cfg, steward, other_devices } = cfg;
        let k = Kernel::new(db, shared, &ASSETS);
        let agents = janus_agents::Agents::new(k.clone(), agents_cfg);
        let library = janus_library::Library::new(k.clone(), agents.clone());
        let views = janus_view::Views::new(k.clone());
        // Working leads hold their seats while their collaborators need some: never all of them.
        sessions.max_agent_sessions = sessions.max_agent_sessions.max(runs.max_running_runs + 1);
        let worktree_writes = Arc::new(janus_model::worktrees::WorktreeWrites::default());
        let sessions = janus_session::Sessions::new(
            k.clone(),
            agents.clone(),
            library.clone(),
            sessions,
            janus_steward::wiki::about_you::WikiAboutYou::new(k.clone()),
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
        let solos = janus_solos::Solos::new(
            memories.clone(),
            agents.clone(),
            runs.clone(),
            views.clone(),
            Arc::new(janus_steward::Said(k.clone())),
            worktree_writes,
        );
        let chats: std::sync::Weak<dyn janus_ports::FolderWork> = solos.me.clone();
        runs.meet_chats(chats);
        let asking: std::sync::Weak<dyn janus_ports::HearsFirst> = solos.me.clone();
        runs.meet_askers(asking);
        let holding = janus_holding::Holding::new(
            k.clone(),
            agents.clone(),
            library.clone(),
            sessions.clone(),
            janus_holding::HoldingPorts {
                runs: runs.clone(),
                solos: solos.clone(),
                goals: runs.clone(),
                loops: solos.clone(),
                views: views.clone(),
                memories: memories.clone(),
            },
        );
        let pages =
            janus_view::Pages::new(views.clone(), library.clone(), sessions.clone(), holding.clone(), solos.clone());
        let steward = janus_steward::Steward::new(
            sessions.clone(),
            agents.clone(),
            library.clone(),
            steward,
            janus_steward::StewardPorts {
                runs: runs.clone(),
                solos: solos.clone(),
                records: holding.clone(),
                views: views.clone(),
                memory: memories,
                shown: pages.clone(),
            },
        );
        let access = janus_access::Access::new(k.clone());
        let other_devices = janus_access::other_devices::OtherDevices::new(k.clone(), other_devices);
        let app = Arc::new(App {
            k: k.clone(),
            sessions,
            runs,
            solos,
            holding,
            pages,
            views,
            agents,
            steward,
            library,
            access,
            other_devices,
        });
        k.listen(listeners(&app));
        app
    }
}

impl App {
    /// After a restart, what the previous process left unfinished, in the order each relies on:
    /// goal runs and the Solos put their records on record as interrupted, then the session layer
    /// interrupts the commands that were running and withdraws the requests nobody waits on any
    /// more; the questions still open that a chat had first then wait for the person.
    pub fn recover(&self) -> anyhow::Result<()> {
        self.runs.recover()?;
        self.solos.recover()?;
        self.sessions.recover()?;
        self.solos.return_questions()
    }
}

/// Every listener of what happened (`janus_kernel::told`), in the order each hears: the lists,
/// the inbox and the sessions first (`janus_holding`), then goal runs, the employees, the Solos (the
/// Loops, project memory and its consolidation), the steward, and last the views, which forget a
/// record that is gone once nothing before them reads it. The kernel holds each weakly
/// (`told::weakly`).
fn listeners(app: &App) -> Vec<Arc<dyn Listener>> {
    vec![
        janus_kernel::told::weakly(&app.holding),
        janus_kernel::told::weakly(&app.runs),
        janus_kernel::told::weakly(&app.library),
        janus_kernel::told::weakly(&app.solos),
        janus_kernel::told::weakly(&app.steward),
        janus_kernel::told::weakly(&app.views),
    ]
}
