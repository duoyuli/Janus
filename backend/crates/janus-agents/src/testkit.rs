//! What tests of the agents and of the parts above share: an agent as stored, an agent as the
//! setup screens read it, the stand-in runtimes, and an `Agents` over a fresh home with them
//! installed.

use crate::{Agent, AgentPhase, AgentView, Agents, AgentsConfig};
use janus_base::layout::Layout;
use janus_kernel::assets::Assets;
use janus_kernel::{Config, Kernel};
use janus_store::{Check, Db};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// An agent with every field a saved one has, plus `extra`, for tests that write one directly.
pub fn test_agent(id: &str, kind: &str, extra: Value) -> Value {
    let mut c = json!({
        "id": id, "kind": kind, "name": id, "auth": "apikey", "commandPath": "", "prompt": "", "env": {},
        "status": "ok", "createdAt": 1, "standIn": "", "outOfQuotaAt": null,
    });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        c[k] = v;
    }
    c
}

/// An Agent as the setup screens read it, for a test: stored as `test_agent` gives it (`extra`
/// laid over), at `phase`, its options as stored.
pub fn test_view(id: &str, kind: &str, phase: AgentPhase, extra: Value) -> AgentView {
    let mut agent: Agent = serde_json::from_value(test_agent(id, kind, extra)).unwrap();
    let options = agent.options.take().unwrap_or_default();
    AgentView {
        agent,
        secrets_set: vec![],
        home: PathBuf::new(),
        logged_in: None,
        login_link: None,
        phase,
        computer_use: None,
        quota: None,
        options,
    }
}

/// The scripted ACP agent every stand-in runtime runs (`testdata/fake_acp.py`).
pub fn fake_acp() -> PathBuf {
    janus_base::testkit::testdata("fake_acp.py")
}

/// Every kind's runtime, running the scripted agent (`testdata/fake_acp.py`, driven by the
/// `FAKE_DIR` its agent sets) instead of the real one. Janus starts an npm runtime as
/// `<node> <bin of the runtime package>` from `cache/runtimes/<id>/current`; tests run Python in
/// place of Node, so the bin is the script itself and the launch path is the real one. A runtime
/// that is the agent's own program (`program_in`) gets a program that runs the script.
// @project-doc docs/operations/20261031-testing.md#fake_acp
pub fn stand_in_runtimes(layout: &Layout) {
    let script = fake_acp();
    for (kind, a) in crate::runtimes::defs() {
        // A fixed runtime (Pi) starts only from the version this Janus installs.
        let v = a.fixed().map_or("9.9.9", |f| f.version);
        let dir = layout.runtimes().join(kind.as_str());
        if let Some(program) = crate::runtimes::program_in(a, &dir.join(v)) {
            use std::os::unix::fs::PermissionsExt;
            std::fs::create_dir_all(program.parent().unwrap()).unwrap();
            std::fs::write(&program, format!("#!/bin/sh\nexec python3 '{}' \"$@\"\n", script.display())).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        } else {
            let package = a.package().unwrap();
            let pkg = dir.join(v).join("node_modules").join(package);
            std::fs::create_dir_all(&pkg).unwrap();
            std::fs::write(pkg.join("package.json"), json!({ "name": package, "bin": "fake_acp.py" }).to_string())
                .unwrap();
            let _ = std::os::unix::fs::symlink(&script, pkg.join("fake_acp.py"));
        }
        std::fs::write(
            dir.join(v).join(".janus-runtime.json"),
            json!({ "id": kind, "version": v, "ref": v, "package": a.package(), "installedAt": 1 }).to_string(),
        )
        .unwrap();
        let _ = std::os::unix::fs::symlink(v, dir.join("current"));
    }
}

/// Agent `id` has a copy of the program that operates this Mac, and Codex's stand-in runtime the
/// command it needs (`computer_use`); neither can be run.
pub fn stand_in_computer_use(layout: &Layout, id: &str) {
    let client =
        layout.agent_config(id).join("computer-use").join(crate::computer_use::APP).join(crate::computer_use::CLIENT);
    std::fs::create_dir_all(client.parent().unwrap()).unwrap();
    std::fs::write(client, "").unwrap();
    let version = layout.runtimes().join("codex/current");
    let bin = crate::kinds::codex::codex_bin(&version);
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("codex"), "").unwrap();
}

/// What every part reads, for a test's home `dir`: the stand-in runtimes run on Python
/// (`stand_in_runtimes`), the person's home is `host-home` inside it.
pub fn config(dir: &Path) -> Config {
    Config {
        layout: Layout::new(dir),
        addr: "127.0.0.1:7878".into(),
        // The stand-in runtimes are Python scripts: see `stand_in_runtimes`.
        node: "python3".into(),
        host_home: dir.join("host-home"),
        local_remotes: true,
    }
}

/// The agents' waits as the service has them; the program that operates this Mac is not got.
pub fn agents_config() -> AgentsConfig {
    AgentsConfig {
        runtime_check_after: crate::runtimes::FIRST_CHECK_AFTER,
        computer_use: crate::computer_use::Source::at(String::new()),
        // Never the person's keychain.
        security: "false".into(),
    }
}

/// The database of `layout` for a test (`janus_store::testkit::db`), checking every setup object
/// written against the shapes this part knows (`shape::check`).
pub fn db(layout: &Layout) -> Db {
    janus_store::testkit::db(layout, crate::shape::check)
}

/// A kernel over the database in `dir` (a copy of the test template when there is none yet) that
/// checks every setup object written with `check`, with the stand-in runtimes installed, the files
/// built into Janus as `assets` gives them and what every part reads changed by `set`; no listener
/// yet.
pub fn kernel_with(dir: &Path, check: Check, assets: &'static Assets, set: impl FnOnce(&mut Config)) -> Arc<Kernel> {
    std::fs::create_dir_all(dir).unwrap();
    let mut cfg = config(dir);
    set(&mut cfg);
    stand_in_runtimes(&cfg.layout);
    Kernel::new(janus_store::testkit::db(&cfg.layout, check), cfg, assets)
}

/// An `Agents` over the database in `dir` (a copy of the test template when there is none yet),
/// with the stand-in runtimes installed.
pub fn agents(dir: &Path) -> Arc<Agents> {
    agents_with(dir, |_| {})
}

/// `agents` with what every part reads changed by `set`.
pub fn agents_with(dir: &Path, set: impl FnOnce(&mut Config)) -> Arc<Agents> {
    Agents::new(kernel_with(dir, crate::shape::check, Box::leak(Box::default()), set), agents_config())
}

/// Reads `backend/testdata/usage_cases.json` events the way the API writes them.
pub fn event_from_json(run: &str, v: &Value) -> janus_model::record::log::Event {
    janus_model::record::log::Event {
        record_id: run.into(),
        seq: v["seq"].as_i64().unwrap_or_default(),
        ts: v["ts"].as_i64().unwrap_or_default(),
        kind: v["type"].as_str().unwrap_or_default().into(),
        actor: v["actor"].as_str().unwrap_or_default().into(),
        to: v["to"].as_str().map(str::to_owned),
        subtask: v["subtask"].as_str().map(str::to_owned),
        attempt: v["attempt"].as_i64(),
        text: String::new(),
        data: v.get("data").cloned(),
        owner: janus_model::record::LogOwner::Run,
    }
}

/// Price `agents`'s models by `table`, as a sync of the prices would.
pub fn use_prices(agents: &Agents, table: crate::usage::prices::Table) {
    *agents.prices.0.write().unwrap() = Some(Arc::new(table));
}
