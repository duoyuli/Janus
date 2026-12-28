//! The Solos' flow tests' harness: the Solos alone over a fresh home, no goal run behind them,
//! served on a local port as a real Janus serves them, with their own tools, the project memory's
//! and the artifacts' as the `janus` server their agents call, over the scene and the waits every
//! flow test shares (`janus_session::testkit::flow`).

use super::*;
use crate::testkit::Setup;
use janus_session::action::{ActionReply, ActionRequest, Refused};
pub(super) use janus_session::testkit::flow::*;

pub(super) struct Harness {
    pub(super) solos: Arc<Solos>,
    pub(super) dir: PathBuf,
    pub(super) repo: PathBuf,
}

impl Stage for Harness {
    type App = Arc<Solos>;

    fn app(&self) -> &Arc<Solos> {
        &self.solos
    }

    fn dir(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        show_if_failed(&self.dir);
    }
}

/// The Solos serve their sessions' servers themselves (`tools`).
impl Serving for Solos {
    fn secret(&self, id: &str) -> String {
        self.solo(id).map(|s| s.hub.st.lock().unwrap().mcp_token.clone()).unwrap_or_default()
    }
}

/// `members`: (employee id, writable). The first one leads.
pub(super) fn harness(name: &str, members: &[(&str, bool)], script: Value) -> Harness {
    harness_with(name, members, script, |_| {})
}

/// `harness` with some of the settings changed by `set`.
pub(super) fn harness_with(
    name: &str,
    members: &[(&str, bool)],
    script: Value,
    set: impl FnOnce(&mut Setup),
) -> Harness {
    let (dir, repo) = scene(name, script);
    let solos = served_solos(&dir, set);
    cast(&solos, &dir, &repo, members);
    Harness { solos, dir, repo }
}

/// The Solos over `dir`, their sessions' servers on a free local port, which the MCP URLs handed
/// to agents point at. `set` changes some of the settings. Restarts in the tests make new ones.
pub(super) fn served_solos(dir: &Path, set: impl FnOnce(&mut Setup)) -> Arc<Solos> {
    let (listener, addr) = local_port();
    let solos = crate::testkit::solos_with(dir, |s| {
        s.shared.addr = addr;
        set(s)
    });
    serve(listener, mcp_router(solos.clone()));
    solos
}

/// The person's action `a` on live Solo `id`.
pub(super) fn act(h: &Harness, id: &str, a: Value) {
    h.solos.solo_action(&h.solos.solo(id).unwrap(), &action_of(a)).unwrap()
}

/// The person's request `req` on Solo record `id`, as the service takes it for a Solo: the session
/// layer checks it, then the Solo does it.
pub(super) async fn request(h: &Harness, id: &str, req: &ActionRequest) -> Result<ActionReply, Refused> {
    request_to(&h.solos, id, req).await
}

/// `request` to `solos`, which may be a restart's.
pub(super) async fn request_to(solos: &Arc<Solos>, id: &str, req: &ActionRequest) -> Result<ActionReply, Refused> {
    solos.sessions.request_action(id, req, |row| async move { solos.act_on_solo(&row, &req.action).await }).await
}

/// The service behind `solos` exits, leaving what a process that ends leaves: its agents are
/// killed and it reads and writes the database no more. A restart in these tests stops the old Solos before making new ones.
pub(super) async fn stop(solos: &Solos) {
    janus_store::testkit::detach(&solos.k.db);
    for solo in janus_session::testkit::drain(&solos.registry) {
        stop_hub(&solo.hub).await;
    }
}
