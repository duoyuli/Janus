//! What every session of one holder shares: whose log it writes, the language and working
//! directory it works in, its members, the library servers it reaches, and what is known of each
//! of its sessions. A goal run holds one for its lead and its collaborators; a Solo holds one for
//! its one agent.

use super::SessionKey;
use super::{HubState, Log};
use crate::agent::acp::seats::Asker;
use crate::agent::run::orchestrator::{Held, Member, Watch};
use crate::base::lang::Lang;
use crate::base::util::now_ms;
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, RwLock};

pub(crate) struct Hub<X> {
    /// The id of its holder, which names its log.
    pub(crate) id: String,
    /// What its sessions are told is in this language: the app's when the holder was created.
    pub(crate) lang: Lang,
    /// Where its sessions work: a goal run's worktree, a team or project folder, or its own.
    pub(crate) workdir: PathBuf,
    /// The members as the holder was created with them (its snapshot), the lead among them.
    pub(crate) members: Vec<Member>,
    /// Who this opening of the holder is for: its main session's agent waits for a seat in that
    /// order (`seats`).
    pub(crate) asker: Asker,
    pub(crate) log: Log,
    /// Held (shared) while a session or library server makes its log file, after checking the
    /// holder is not being deleted; deleting takes it alone before removing the holder's folders,
    /// so nothing new appears in them while they go.
    pub(crate) files: RwLock<()>,
    /// The library's command servers, run for its sessions (`mcp_router`).
    pub(crate) router: crate::library::mcp::router::McpRouter,
    /// Whether something drives it now (a goal's scheduler), so it stays in memory meanwhile.
    pub(crate) driving: Driving,
    /// The watchdog's view of each open session. Its own lock: session updates touch it often,
    /// and nothing else is held while it is.
    pub(crate) watch: Mutex<HashMap<SessionKey, Watch>>,
    /// Where reading each native session's records stopped, kept between its turns (`records`).
    pub(crate) records: Mutex<HashMap<String, crate::agent::agent_records::Reader>>,
    /// Its sessions' state and the holder's own (`X`), under one lock.
    pub(crate) st: Mutex<HubState<X>>,
}

impl<X> Hub<X> {
    pub(crate) fn new(
        id: String,
        lang: Lang,
        workdir: PathBuf,
        members: Vec<Member>,
        asker: Asker,
        last_seq: i64,
        holder: X,
    ) -> Hub<X> {
        Hub {
            id,
            lang,
            workdir,
            members,
            asker,
            log: Log::new(last_seq),
            files: RwLock::new(()),
            router: Default::default(),
            driving: Driving::default(),
            watch: Default::default(),
            records: Default::default(),
            st: Mutex::new(HubState::new(holder)),
        }
    }

    pub(crate) fn member(&self, id: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.id == id)
    }

    /// The member in its main session; every holder has one.
    pub(crate) fn lead(&self) -> Result<&Member> {
        self.members.iter().find(|m| m.lead).context("no lead")
    }

    /// What the person calls member `id`: its name, or the id itself when no member has it.
    pub(crate) fn member_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.member(id).map_or(id, |m| m.name.as_str())
    }

    /// Change what the watchdog knows about attempt `n` of a session, if that attempt is open.
    pub(crate) fn with_watch<T>(&self, session: &SessionKey, n: i64, f: impl FnOnce(&mut Watch) -> T) -> Option<T> {
        with_watch(&self.watch, session, n, f)
    }

    /// The session waits on a person until the returned guard is dropped.
    pub(crate) fn held(&self, session: &SessionKey, n: i64) -> Held<'_> {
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

/// Change what the watchdog knows about attempt `n` of a session, if that attempt is open.
pub(crate) fn with_watch<T>(
    watch: &Mutex<HashMap<SessionKey, Watch>>,
    session: &SessionKey,
    n: i64,
    f: impl FnOnce(&mut Watch) -> T,
) -> Option<T> {
    watch.lock().unwrap().get_mut(session).filter(|w| w.attempt == n).map(f)
}

/// Whether a driver subtask (the goal or the scheduler) is alive for a run, and a way to wait until
/// none is.
pub(crate) struct Driving(pub(crate) tokio::sync::watch::Sender<bool>);

impl Default for Driving {
    fn default() -> Self {
        Driving(tokio::sync::watch::channel(false).0)
    }
}

impl Driving {
    /// Take the run for a new driver; false when one is already alive.
    pub(crate) fn claim(&self) -> bool {
        self.0.send_if_modified(|on| !std::mem::replace(on, true))
    }

    pub(crate) fn set(&self, on: bool) {
        self.0.send_replace(on);
    }

    pub(crate) fn active(&self) -> bool {
        *self.0.borrow()
    }

    /// Returns once no driver is alive.
    pub(crate) async fn idle(&self) {
        let _ = self.0.subscribe().wait_for(|on| !*on).await;
    }
}
