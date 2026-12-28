//! Goal runs' flow tests' harness: goal runs alone over a fresh home, served on a local port as
//! a real Janus serves them, with the `janus` server their agents call, over the
//! scene and the waits every flow test shares (`janus_session::testkit::flow`) and what goal
//! runs' flows add (`testkit::flow`).

use super::*;
use crate::testkit::Setup;
pub(super) use crate::testkit::flow::*;
use janus_kernel::records::RecordsDb;
use janus_session::action::{ActionReply, ActionRequest};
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

/// A test that fails shows what happened: every goal run's events, and what the scripted agents logged.
impl Drop for Harness {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            return;
        }
        for run in self.runs.k.db.records(janus_model::record::RecordKind::Goal).unwrap_or_default() {
            println!("== {} ({:?})", run.id, run.status);
            for e in self.runs.k.db.events(&run.id, 0).unwrap_or_default() {
                let data = e.data.map(|d| d.to_string()).unwrap_or_default();
                println!("#{} {} {} {} {:?} {} {data:.300}", e.seq, e.ts, e.kind, e.actor, e.subtask, e.text);
            }
        }
        println!("== calls.log\n{}", self.calls());
    }
}

impl GoalServing for Runs {
    fn goal_runs(&self) -> Arc<Runs> {
        self.me.upgrade().unwrap()
    }
}

/// Goal runs serve their sessions' servers themselves (`serve`).
impl Serving for Runs {
    fn secret(&self, id: &str) -> String {
        self.run(id).map(|r| r.hub.st.lock().unwrap().mcp_token.clone()).unwrap_or_default()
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
