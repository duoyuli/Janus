//! What every part of Janus shares and none owns (`Kernel`): the database and the record log's
//! queries on it (`records`), what every part reads about where Janus lives and how it runs
//! (`Config`), the broadcasts of each new event, of what the app lists (`Change`) and of what
//! sessions are writing, the bus that tells the parts what happened (`told`), and the person's
//! app-wide choices (`prefs`, served by `api`), what Janus does on its own, a few at a time (`auto`)
//! and when each is due (`when`), the files built into Janus (`assets`), and what every part's HTTP
//! routes share (`http`). The service builds one at start, handing it the files, and registers the
//! listeners once (`Kernel::listen`); nothing here names a part above it.

pub mod api;
pub mod assets;
pub mod auto;
pub mod http;
pub mod prefs;
mod readme;
pub mod records;
pub mod running;
pub mod stream;
pub mod testkit;
pub mod told;
pub mod when;

use assets::Assets;
use janus_model::record::LogOwner;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::session::Live;
use janus_store::Db;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

/// What every part reads about where Janus lives and how it runs. Code reads these, never the
/// process's settings, so a service over another home (a test's) stays inside it. Each part's own
/// waits and limits are that part's.
pub struct Config {
    /// Where everything in Janus home (~/.janus) lives: every path comes from here.
    pub layout: janus_base::layout::Layout,
    /// Where this Janus listens, for the MCP URLs handed to agents.
    pub addr: String,
    /// The Node executable the ACP runtimes run on and are installed with.
    pub node: String,
    /// The person's own home folder, mirrored into every sandbox's HOME but what is hidden (`host_env`).
    pub host_home: PathBuf,
    /// Whether a repository the person names may be a folder on this Mac; only in tests
    /// (`janus_base::git::address`).
    pub local_remotes: bool,
    /// What this system has for the parts to use. A part asks here, so a test can take one away.
    pub features: janus_base::sys::Features,
}

/// What every part shares: the database, where Janus lives, the files built into it, the
/// broadcasts the app's streams follow, and the listeners of what happened.
pub struct Kernel {
    pub db: Db,
    pub cfg: Config,
    /// Each new event, as it is stored.
    pub events: broadcast::Sender<Event>,
    /// What the app's global stream tells it besides each new event (a run's status, a Loop, a
    /// project memory), so its lists follow without polling.
    pub changes: broadcast::Sender<Change>,
    /// Previews of what sessions are writing and running, before it is on record.
    pub live: broadcast::Sender<Live>,
    /// The calls still running, as last previewed.
    pub running: running::Running,
    /// The files built into Janus, handed in by the service.
    pub assets: &'static Assets,
    /// What Janus does on its own, a few at a time.
    pub auto: auto::Auto,
    /// When the person last opened Janus, which what is due goes by.
    pub opening: when::Opening,
    bus: told::Bus,
}

impl Kernel {
    /// A kernel over an open database with the files built into Janus, and no listener yet
    /// (`listen`).
    pub fn new(db: Db, cfg: Config, assets: &'static Assets) -> Arc<Kernel> {
        let (events, _) = broadcast::channel(4096);
        let (changes, _) = broadcast::channel(1024);
        let (live, _) = broadcast::channel(1024);
        Arc::new(Kernel {
            db,
            cfg,
            events,
            changes,
            live,
            running: Default::default(),
            assets,
            auto: Default::default(),
            opening: Default::default(),
            bus: Default::default(),
        })
    }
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
    /// A project memory: one of its memories, its consolidation.
    Memory { project: String },
    /// The library changed without the app asking: an agent saved a script as a skill
    /// (`run_code`'s `save_as`), a server finished being prepared, a check of the Git sources
    /// came back.
    Library,
    /// An Agent's record: its check or login moved on.
    Agents(String),
    /// A digital employee was saved, renamed into a group, bound or deleted, by any client or the
    /// `janus` command.
    Employees,
    /// A project was saved or deleted, by any client: the app reads the projects again with the setup.
    Projects,
    /// A runtime's install or update started or ended, or a newer version became known.
    Runtimes,
    /// The person put an inbox entry off, brought it back or ignored it, from some client.
    Inbox,
    /// The steward: its settings, sources, what it did or is doing (`steward`).
    Steward,
    /// The time zone Janus keeps time in was chosen (`prefs`).
    TimeZone,
}
