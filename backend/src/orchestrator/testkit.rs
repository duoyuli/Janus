//! What tests build an `App` from: a fresh home with the stand-in adapters installed.

use super::*;

/// Codex, Claude Code and Pi adapters that run the scripted agent (`testdata/fake_acp.py`, driven by
/// the `FAKE_DIR` its connection sets) instead of the real one. Janus starts a runtime as
/// `<node> <bin of the adapter package>` from `cache/adapters/<id>/current`; tests run Python in
/// place of Node, so the bin is the script itself and the launch path is the real one.
// @project-doc docs/operations/20261031-testing.md#fake_agent
fn stand_in_adapters(layout: &crate::layout::Layout) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/fake_acp.py");
    for a in crate::adapters::ADAPTERS {
        // A fixed adapter (Pi) starts only from the version this Janus installs.
        let v = a.fixed.as_ref().map_or("9.9.9", |f| f.version);
        let dir = layout.adapters().join(a.id);
        let pkg = dir.join(v).join("node_modules").join(a.package);
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("package.json"), json!({ "name": a.package, "bin": "fake_acp.py" }).to_string())
            .unwrap();
        std::fs::write(
            dir.join(v).join(".janus-adapter.json"),
            json!({ "id": a.id, "version": v, "ref": v, "package": a.package, "installedAt": 1 }).to_string(),
        )
        .unwrap();
        let _ = std::os::unix::fs::symlink(&script, pkg.join("fake_acp.py"));
        let _ = std::os::unix::fs::symlink(v, dir.join("current"));
    }
}

/// An `App` over a fresh database in `dir`, for tests, with the stand-in adapters installed.
pub(crate) fn test_app(dir: &Path) -> Arc<App> {
    test_app_with(dir, |_| {})
}

/// `test_app` with some of its settings changed by `set`.
pub(crate) fn test_app_with(dir: &Path, set: impl FnOnce(&mut Config)) -> Arc<App> {
    std::fs::create_dir_all(dir).unwrap();
    let layout = crate::layout::Layout::new(dir);
    stand_in_adapters(&layout);
    let mut cfg = Config {
        layout,
        addr: "127.0.0.1:7878".into(),
        // The stand-in adapters are Python scripts: see `stand_in_adapters`.
        node: "python3".into(),
        stall_after: STALL_AFTER,
        goal_settle: crate::goal_settle::SETTLE,
        // Tests retry at once; the one about the pause sets it.
        retry_after: Duration::ZERO,
        adapter_check_after: crate::adapters::FIRST_CHECK_AFTER,
        steward_tick: crate::steward::work::TICK,
        steward_quiet: crate::steward::QUIET_TALK,
        steward_first_wait: crate::db::FIRST_WAIT,
        max_concurrent_attempts: crate::config::DEFAULT_MAX_CONCURRENT_ATTEMPTS,
        max_running_runs: crate::config::DEFAULT_MAX_RUNNING_RUNS,
        max_agent_sessions: crate::config::DEFAULT_MAX_AGENT_SESSIONS,
        max_open_chats: crate::config::DEFAULT_MAX_OPEN_CHATS,
        idle_after: IDLE_AFTER,
        run_token_budget: None,
        host_home: dir.join("host-home"),
        // Phone access on the loopback: a test binary listening on the network waits on the macOS
        // firewall's question, asked again for every build.
        lan_host: Some(std::net::Ipv6Addr::LOCALHOST.into()),
        // Nothing listens there: a test that binds WeChat starts a stand-in and sets its address.
        weixin_url: "http://127.0.0.1:9".into(),
        connectors_url: String::new(),
        mail_url: String::new(),
        apple_helper: String::new(),
        // Never the person's Trash.
        trash_dir: dir.join("trash").to_string_lossy().into_owned(),
        wiki_local_remotes: true,
    };
    set(&mut cfg);
    App::new(Db::open(&cfg.layout).unwrap().0, cfg)
}
