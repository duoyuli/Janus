//! What tests build an `App` from: a fresh home with the stand-in runtimes installed.

use super::{App, Configs};
use std::path::Path;
use std::sync::Arc;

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
        sessions: janus_session::testkit::config(),
        runs: janus_runs::testkit::config(),
        agents: janus_agents::testkit::agents_config(),
        steward: janus_steward::testkit::config(dir),
        // Off the network, and on a port of its own.
        other_devices: janus_access::other_devices::OtherDevicesConfig {
            port: 0,
            host: Some(std::net::Ipv6Addr::LOCALHOST.into()),
        },
    };
    set(&mut cfg);
    App::new(db(&cfg.shared.layout), cfg)
}

/// The database of `layout` for a test (`janus_store::testkit::db`), checking every setup object
/// written against the shapes the service registers (`app::data_shape::check`).
pub(crate) fn db(layout: &janus_base::layout::Layout) -> janus_store::Db {
    janus_store::testkit::db(layout, crate::app::data_shape::check)
}
