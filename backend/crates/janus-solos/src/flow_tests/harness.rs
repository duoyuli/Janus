//! The Solos' flow tests' harness: the Solos alone over a fresh home, no goal run behind them,
//! served on a local port as a real Janus serves them, with their own tools and the team memory's
//! as the `janus` server their agents call, over the scene and the waits every flow test shares
//! (`janus_session::testkit::flow`).

use super::*;
use crate::solo::Solo;
use crate::testkit::Setup;
use janus_model::tools::{MemoryAccess, Tools};
use janus_session::action::{ActionReply, ActionRequest, Refused};
use janus_session::mcp::{JanusTools, let_in, no_such_tool};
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

/// The tools of a Solo's session as the `janus` server serves them here: its kind's own and the
/// team memory's; the service adds the artifacts' beside them.
struct Served<'a> {
    solos: &'a Arc<Solos>,
    solo: &'a Arc<Solo>,
    seat: &'a SessionKey,
    tools: Tools,
}

impl JanusTools for Served<'_> {
    fn instructions(&self) -> String {
        let own = self.tools.own.map_or(&[][..], crate::tools::lines);
        let memory = self.tools.memory.map_or(&[][..], MemoryAccess::lines);
        let lang = self.solo.hub.lang;
        own.iter().chain(memory).map(|(zh, en)| format!("- {}", lang.pick(zh, en))).collect::<Vec<_>>().join("\n")
    }

    fn list(&self) -> Vec<Value> {
        let lang = self.solo.hub.lang;
        let own = self.tools.own.map(|set| crate::tools::definitions(set, lang)).unwrap_or_default();
        own.into_iter().chain(crate::memory::tools::definitions(self.tools, lang)).collect()
    }

    async fn call(&self, name: &str, args: &Value) -> std::result::Result<String, String> {
        if let Some(answer) = self.solos.memories.janus_tool(&**self.solo, self.seat, self.tools, name, args) {
            return answer;
        }
        let missing = || Err(no_such_tool(self.solo.hub.lang, name));
        let Some(set) = self.tools.own else { return missing() };
        self.solos.own_tool(self.solo, set, name, args).await.unwrap_or_else(missing)
    }
}

/// The Solos serve their own tools and the team memory's.
impl Serving for Solos {
    fn secret(&self, id: &str) -> String {
        self.solo(id).map(|s| s.hub.st.lock().unwrap().mcp_token.clone()).unwrap_or_default()
    }

    async fn janus(&self, id: &str, token: &str, seat: &SessionKey, req: Value) -> Result<Option<Value>> {
        let solo = self.solo(id).ok_or_else(|| anyhow::anyhow!("这个对话不在运行"))?;
        let_in(&*solo, token, seat)?;
        let solos = self.me.upgrade().unwrap();
        let served = Served { solos: &solos, solo: &solo, seat, tools: self.session_tools(&solo) };
        Ok(self.sessions.serve_janus(&*solo, seat, &served, req).await)
    }

    async fn routed(&self, id: &str, token: &str, seat: &SessionKey, req: Value) -> Result<Option<Value>> {
        let solo = self.solo(id).ok_or_else(|| anyhow::anyhow!("这个对话不在运行"))?;
        let_in(&*solo, token, seat)?;
        self.sessions.router_request(&solo, seat, req).await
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
/// killed. A restart in these tests stops the old Solos before making new ones.
pub(super) async fn stop(solos: &Solos) {
    for solo in janus_session::testkit::drain(&solos.registry) {
        stop_hub(&solo.hub).await;
    }
}
