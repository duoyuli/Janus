//! Goal runs' flow tests' harness: goal runs alone over a fresh home, served on a local port as
//! a real Janus serves them, with the board as the `janus` server their agents call, over the
//! scene and the waits every flow test shares (`janus_session::testkit::flow`) and what goal
//! runs' flows add (`testkit::flow`).

use super::*;
use crate::board;
use crate::testkit::Setup;
pub(super) use crate::testkit::flow::*;
use janus_model::tools::Toolset;
use janus_session::action::{ActionReply, ActionRequest};
use janus_session::mcp::{JanusTools, let_in, no_such_tool};
pub(super) use janus_session::testkit::flow::*;

pub(super) struct Harness {
    pub(super) runs: Arc<Runs>,
    pub(super) dir: PathBuf,
    pub(super) repo: PathBuf,
}

impl Stage for Harness {
    type App = Arc<Runs>;

    fn app(&self) -> &Arc<Runs> {
        &self.runs
    }

    fn dir(&self) -> &Path {
        &self.dir
    }
}

/// The board of one session as the `janus` server serves it here: the service adds the team
/// memory's tools and the artifacts' beside it.
struct Board<'a> {
    runs: &'a Arc<Runs>,
    run: &'a Arc<Run>,
    seat: &'a SessionKey,
    set: Option<Toolset>,
}

impl JanusTools for Board<'_> {
    fn instructions(&self) -> String {
        let lines = self.set.map_or(&[][..], board::lines);
        lines.iter().map(|(zh, en)| format!("- {}", self.run.hub.lang.pick(zh, en))).collect::<Vec<_>>().join("\n")
    }

    fn list(&self) -> Vec<Value> {
        let (lang, attempts, wait) = (self.run.hub.lang, self.runs.cfg.attempt_slots(), self.run.board_wait());
        self.set.map(|set| board::definitions(set, lang, attempts, wait)).unwrap_or_default()
    }

    async fn call(&self, name: &str, args: &Value) -> std::result::Result<String, String> {
        let missing = || Err(no_such_tool(self.run.hub.lang, name));
        let Some(set) = self.set else { return missing() };
        self.runs.board_tool(self.run, self.seat, set, name, args).await.unwrap_or_else(missing)
    }
}

impl GoalServing for Runs {
    fn goal_runs(&self) -> Arc<Runs> {
        self.me.upgrade().unwrap()
    }
}

/// Goal runs serve their board alone.
impl Serving for Runs {
    fn secret(&self, id: &str) -> String {
        self.run(id).map(|r| r.hub.st.lock().unwrap().mcp_token.clone()).unwrap_or_default()
    }

    async fn janus(&self, id: &str, token: &str, seat: &SessionKey, req: Value) -> Result<Option<Value>> {
        let run = self.run(id).ok_or_else(|| anyhow::anyhow!("这个任务不在运行"))?;
        let_in(&*run, token, seat)?;
        let runs = self.goal_runs();
        let board = Board { runs: &runs, run: &run, seat, set: crate::tools(seat).own };
        Ok(self.sessions.serve_janus(&*run, seat, &board, req).await)
    }

    async fn routed(&self, id: &str, token: &str, seat: &SessionKey, req: Value) -> Result<Option<Value>> {
        let run = self.run(id).ok_or_else(|| anyhow::anyhow!("这个任务不在运行"))?;
        let_in(&*run, token, seat)?;
        self.sessions.router_request(&run, seat, req).await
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
    let runs = served_runs(&dir, set);
    cast(&runs, &dir, &repo, members);
    Harness { runs, dir, repo }
}

/// Goal runs over `dir`, their sessions' servers on a free local port, which the MCP URLs handed
/// to agents point at. `set` changes some of the settings. Restarts in the tests make new ones.
pub(super) fn served_runs(dir: &Path, set: impl FnOnce(&mut Setup)) -> Arc<Runs> {
    let (listener, addr) = local_port();
    let runs = crate::testkit::runs_with(dir, |s| {
        s.shared.addr = addr;
        set(s)
    });
    serve(listener, mcp_router(runs.clone()));
    runs
}

/// The person's action `a` on live run `run`.
pub(super) fn act(h: &Harness, run: &str, a: Value) {
    h.runs.action(&h.runs.run(run).unwrap(), &action_of(a)).unwrap()
}

/// A person's request on run `id`, as the HTTP API takes it.
pub(super) async fn request_action(
    runs: &Arc<Runs>,
    id: &str,
    req: &ActionRequest,
) -> std::result::Result<ActionReply, janus_session::action::Refused> {
    runs.sessions.request_action(id, req, |row| async move { runs.act_on_run(&row.id, &req.action).await }).await
}
