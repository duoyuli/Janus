//! What tests build an `App` from: a fresh home with the stand-in runtimes installed, and its
//! steward set up with the stand-in sidecar.

use super::{App, Config, Configs};
use crate::engine::session::STEER_TIMEOUT;
use crate::engine::session::SessionsConfig;
use crate::team::run::RunsConfig;
use crate::team::run::orchestrator::{IDLE_AFTER, STALL_AFTER};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Every kind's runtime, running the scripted agent (`testdata/fake_acp.py`, driven by the
/// `FAKE_DIR` its agent sets) instead of the real one. Janus starts an npm runtime as
/// `<node> <bin of the runtime package>` from `cache/runtimes/<id>/current`; tests run Python in
/// place of Node, so the bin is the script itself and the launch path is the real one. A runtime
/// that is the agent's own program (`program_in`) gets a program that runs the script.
// @project-doc docs/operations/20261031-testing.md#fake_acp
fn stand_in_runtimes(layout: &janus_base::layout::Layout) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/fake_acp.py");
    for (kind, a) in crate::agents::runtimes::defs() {
        // A fixed runtime (Pi) starts only from the version this Janus installs.
        let v = a.fixed().map_or("9.9.9", |f| f.version);
        let dir = layout.runtimes().join(kind.as_str());
        if let Some(program) = crate::agents::runtimes::program_in(a, &dir.join(v)) {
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

/// An `App` over the database in `dir` (a copy of the test template when there is none yet), for tests, with the stand-in runtimes installed.
pub(crate) fn test_app(dir: &Path) -> Arc<App> {
    test_app_with(dir, |_| {})
}

/// `test_app` with some of its settings changed by `set`.
pub(crate) fn test_app_with(dir: &Path, set: impl FnOnce(&mut Configs)) -> Arc<App> {
    std::fs::create_dir_all(dir).unwrap();
    let layout = janus_base::layout::Layout::new(dir);
    stand_in_runtimes(&layout);
    let mut cfg = Configs {
        shared: Config {
            layout,
            addr: "127.0.0.1:7878".into(),
            // The stand-in runtimes are Python scripts: see `stand_in_runtimes`.
            node: "python3".into(),
            host_home: dir.join("host-home"),
        },
        sessions: SessionsConfig {
            stall_after: STALL_AFTER,
            wait_notice_after: crate::engine::session::watch::WAIT_NOTICE_AFTER,
            goal_settle: janus_model::session::goal_settle::SETTLE,
            steer_timeout: STEER_TIMEOUT,
            idle_after: IDLE_AFTER,
            max_agent_sessions: janus_base::config::DEFAULT_MAX_AGENT_SESSIONS,
            max_open_chats: janus_base::config::DEFAULT_MAX_OPEN_CHATS,
        },
        runs: RunsConfig {
            // Tests retry at once; the one about the pause sets it.
            retry_after: Duration::ZERO,
            max_concurrent_attempts: janus_base::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
            max_running_runs: janus_base::config::DEFAULT_MAX_RUNNING_RUNS,
            run_token_reference: None,
        },
        agents: crate::agents::AgentsConfig { runtime_check_after: crate::agents::runtimes::FIRST_CHECK_AFTER },
        steward: crate::steward::StewardConfig {
            tick: crate::steward::agent::work::TICK,
            // Nothing listens there: a test that binds WeChat starts a stand-in and sets its address.
            wechat_url: "http://127.0.0.1:9".into(),
            connectors_url: String::new(),
            mail_url: String::new(),
            apple_helper: String::new(),
            // Never the person's Trash.
            trash_dir: dir.join("trash").to_string_lossy().into_owned(),
            wiki_local_remotes: true,
        },
        // Phone access on the loopback: a test binary listening on the network waits on the macOS
        // firewall's question, asked again for every build.
        devices: crate::devices::DevicesConfig { lan_host: Some(std::net::Ipv6Addr::LOCALHOST.into()) },
    };
    set(&mut cfg);
    App::new(db(&cfg.shared.layout), cfg)
}

/// The database of `layout` for a test (`janus_store::testkit::db`), checking every setup object
/// written against the shapes the service registers (`app::data_shape::check`).
pub(crate) fn db(layout: &janus_base::layout::Layout) -> janus_store::Db {
    janus_store::testkit::db(layout, crate::app::data_shape::check)
}

/// A test's database of its own in a fresh home named after `name`, and the home.
pub(crate) fn temp_db(name: &str) -> (janus_store::Db, std::path::PathBuf) {
    let home = janus_base::testkit::scratch::dir(&format!("db-{name}"));
    (db(&janus_base::layout::Layout::new(&home)), home)
}

/// The stand-in steward sidecar (`testdata/fake_pi.py`) in place of the pi SDK, for `app`.
pub(crate) fn stand_in_steward(app: &App) {
    crate::steward::sidecar::stand_in(
        &app.k.cfg.layout,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/fake_pi.py"),
    );
}

/// `app`'s steward set up as the app's setup sheet leaves it: a model and its key, and consent;
/// the settings in `more` are saved with them.
pub(crate) fn set_up_steward(app: &App, more: Value) {
    let mut settings =
        json!({ "api": "openai", "baseUrl": "https://example.test/v1", "model": "m-1", "key": "sk-secret-key-123" });
    for (k, v) in more.as_object().unwrap() {
        settings[k] = v.clone();
    }
    app.save_steward_settings(crate::steward::tests::typed(settings)).unwrap();
    app.steward_consent(crate::steward::tests::typed(json!({ "agree": true }))).unwrap();
}
