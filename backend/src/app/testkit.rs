//! What tests build an `App` from: a fresh home with the stand-in runtimes installed, and its
//! steward set up with the stand-in sidecar.

use super::{App, Configs};
use crate::engine::session::STEER_TIMEOUT;
use crate::engine::session::SessionsConfig;
use crate::team::run::RunsConfig;
use crate::team::run::orchestrator::{IDLE_AFTER, STALL_AFTER};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// An `App` over the database in `dir` (a copy of the test template when there is none yet), for tests, with the stand-in runtimes installed.
pub(crate) fn test_app(dir: &Path) -> Arc<App> {
    test_app_with(dir, |_| {})
}

/// `test_app` with some of its settings changed by `set`.
pub(crate) fn test_app_with(dir: &Path, set: impl FnOnce(&mut Configs)) -> Arc<App> {
    std::fs::create_dir_all(dir).unwrap();
    let layout = janus_base::layout::Layout::new(dir);
    janus_agents::testkit::stand_in_runtimes(&layout);
    let mut cfg = Configs {
        shared: janus_agents::testkit::config(dir),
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
        agents: janus_agents::testkit::agents_config(),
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
    crate::steward::sidecar::stand_in(app, &Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/fake_pi.py"));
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
