//! What every session of one holder shares: whose log it writes, the language and working
//! directory it works in, its members, the library servers it reaches, and what is known of each
//! of its sessions. A goal run holds one for its lead and its collaborators; a Solo holds one for
//! its one agent.

use super::Member;
use super::watch::{Held, Watch, with_watch};
use super::{HubState, Log};
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_base::util::now_ms;
use janus_model::seats::Asker;
use janus_model::session::SessionKey;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

pub struct Hub<X> {
    /// The id of its holder, which names its log.
    pub id: String,
    /// What its sessions are told is in this language: the app's when the holder was created.
    pub lang: Lang,
    /// Where its sessions work: a goal run's worktree, a project or project folder, or its own.
    pub workdir: PathBuf,
    /// The members as its snapshot has them, the lead among them: as the holder was created with
    /// them, moved to another Agent (`Sessions::settle_quota`) or the team changed
    /// (`Sessions::recrew`) since. Those who left are among them.
    members: RwLock<Vec<Arc<Member>>>,
    /// Who this opening of the holder is for: its main session's agent waits for a seat in that
    /// order (`seats`).
    pub asker: Asker,
    pub log: Log,
    /// Held (shared) while a session or library server makes its log file, after checking the
    /// holder is not being deleted; deleting takes it alone before removing the holder's folders,
    /// so nothing new appears in them while they go.
    pub files: RwLock<()>,
    /// The library's command servers, run for its sessions (`mcp_router`).
    pub router: Arc<crate::router::McpRouter>,
    /// Whether something drives it now (a goal's scheduler), so it stays in memory meanwhile.
    pub driving: Driving,
    /// The watchdog's view of each open session. Its own lock: session updates touch it often,
    /// and nothing else is held while it is.
    pub watch: Mutex<HashMap<SessionKey, Watch>>,
    /// Where reading each native session's records stopped, kept between its turns (`records`).
    pub records: Mutex<HashMap<String, janus_agents::agent_records::Reader>>,
    /// Its sessions' state and the holder's own (`X`), under one lock.
    pub st: Mutex<HubState<X>>,
}

impl<X> Hub<X> {
    pub fn new(
        id: String,
        lang: Lang,
        workdir: PathBuf,
        members: Vec<Member>,
        asker: Asker,
        log: Log,
        holder: X,
    ) -> Hub<X> {
        Hub {
            id,
            lang,
            workdir,
            members: RwLock::new(members.into_iter().map(Arc::new).collect()),
            asker,
            log,
            files: RwLock::new(()),
            router: Default::default(),
            driving: Driving::default(),
            watch: Default::default(),
            records: Default::default(),
            st: Mutex::new(HubState::new(holder)),
        }
    }

    /// Who is in it now.
    pub fn members(&self) -> Vec<Arc<Member>> {
        self.members.read().unwrap().iter().filter(|m| !m.left).cloned().collect()
    }

    /// Everyone its snapshot has, those who left included.
    pub fn everyone(&self) -> Vec<Arc<Member>> {
        self.members.read().unwrap().clone()
    }

    /// Everyone in its snapshot is `members` from now on. Sessions open now go on as they are; the
    /// next ones open for the new members.
    pub fn set_members(&self, members: Vec<Arc<Member>>) {
        *self.members.write().unwrap() = members;
        // A session carried to another Agent has its record in another place.
        self.records.lock().unwrap().clear();
    }

    /// Member `id`, while it is in it.
    pub fn member(&self, id: &str) -> Option<Arc<Member>> {
        self.members.read().unwrap().iter().find(|m| m.id == id && !m.left).cloned()
    }

    /// The member in its main session; every holder has one.
    pub fn lead(&self) -> Result<Arc<Member>> {
        self.members.read().unwrap().iter().find(|m| m.lead).cloned().context("no lead")
    }

    /// What the person calls member `id`, also once it left: its name, or the id itself when no
    /// member has it.
    pub fn member_name(&self, id: &str) -> String {
        self.members.read().unwrap().iter().find(|m| m.id == id).map_or_else(|| id.to_string(), |m| m.name.clone())
    }

    /// Change what the watchdog knows about attempt `n` of a session, if that attempt is open.
    pub fn with_watch<T>(&self, session: &SessionKey, n: i64, f: impl FnOnce(&mut Watch) -> T) -> Option<T> {
        with_watch(&self.watch, session, n, f)
    }

    /// The session waits on a person until the returned guard is dropped.
    pub fn held(&self, session: &SessionKey, n: i64) -> Held<'_> {
        self.with_watch(session, n, |w| w.waits += 1);
        Held { watch: &self.watch, session: session.clone(), attempt: n }
    }

    /// The person took over (or interrupted) the session, or handed it back.
    pub(crate) fn set_human(&self, session: &SessionKey, n: i64, human: bool) {
        self.with_watch(session, n, |w| {
            w.human = human;
            w.last_ms = now_ms();
        });
    }
}

/// Whether a driver subtask (the goal or the scheduler) is alive for a run, and a way to wait until
/// none is.
pub struct Driving(pub tokio::sync::watch::Sender<bool>);

impl Default for Driving {
    fn default() -> Self {
        Driving(tokio::sync::watch::channel(false).0)
    }
}

impl Driving {
    /// Take the run for a new driver; false when one is already alive.
    pub fn claim(&self) -> bool {
        self.0.send_if_modified(|on| !std::mem::replace(on, true))
    }

    pub fn set(&self, on: bool) {
        self.0.send_replace(on);
    }

    pub fn active(&self) -> bool {
        *self.0.borrow()
    }

    /// Returns once no driver is alive.
    pub async fn idle(&self) {
        let _ = self.0.subscribe().wait_for(|on| !*on).await;
    }
}
