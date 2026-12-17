//! What tests of any module share: a resolved scratch folder, writing a file with its folders,
//! running `git` in a test repository, a steward set up with the stand-in sidecar, and waiting
//! for a condition. Building an `App` is `orchestrator::testkit`'s.

use crate::app::App;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A fresh scratch folder for test `name` (`scratch::dir`), resolved (`/private/var/…` for
/// `/var/…`), as the paths Janus records are.
pub fn resolved_dir(name: &str) -> PathBuf {
    crate::base::scratch::dir(name).canonicalize().unwrap()
}

/// Write `text` to `path`, making its folders first.
pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Run `git` in `dir` as a test's own identity, which must succeed; what it printed, trimmed.
/// Only tests run git directly: the service goes through `crate::base::git`.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@t"];
    all.extend(args);
    git_as(dir, &all, &[])
}

/// Run `git` in `dir` with `args` as they are (no identity added) and `envs`, which must succeed:
/// what it printed, trimmed. A failure fails the test with what git said, or how it ended when
/// it said nothing. git's own upkeep stays off: started in the background after a commit, it
/// repacks while a test commits again and loses that commit (`fatal: could not parse HEAD`).
pub fn git_as(dir: &Path, args: &[&str], envs: &[(&str, &str)]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "commit.gpgsign=false", "-c", "maintenance.auto=false", "-c", "gc.auto=0"])
        .args(args)
        .envs(envs.iter().copied())
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", crate::base::git::complaint(&out));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The stand-in steward sidecar (`testdata/fake_pi.py`) in place of the pi SDK, for `app`.
pub fn stand_in_steward(app: &App) {
    crate::steward::sidecar::stand_in(
        &app.cfg.layout,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/fake_pi.py"),
    );
}

/// `app`'s steward set up as the app's setup sheet leaves it: a model and its key, and consent;
/// the settings in `more` are saved with them.
pub fn set_up_steward(app: &App, more: Value) {
    let mut settings =
        json!({ "api": "openai", "baseUrl": "https://example.test/v1", "model": "m-1", "key": "sk-secret-key-123" });
    for (k, v) in more.as_object().unwrap() {
        settings[k] = v.clone();
    }
    app.save_steward_settings(crate::steward::tests::typed(settings)).unwrap();
    app.steward_consent(crate::steward::tests::typed(json!({ "agree": true }))).unwrap();
}

/// Wait until `ok` holds, looking every 20 ms for a minute at most: as long as the flow tests
/// wait (`wait_until`), since under a heavy load (several test runs at once) starting the steward's
/// stand-in sidecar alone can take longer than ten seconds.
pub async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    for _ in 0..3000 {
        if ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("never happened: {what}");
}

/// A setting as the editor would send it, for tests.
pub(crate) fn input<T: serde::de::DeserializeOwned>(body: Value) -> T {
    serde_json::from_value(body).expect("a valid setting")
}

/// A record with its defaults and the fields of `extra` laid over, for tests.
pub(crate) fn laid_over<T: Default + serde::Serialize + serde::de::DeserializeOwned>(extra: Value) -> T {
    let mut v = json!(T::default());
    for (k, x) in extra.as_object().expect("fields") {
        v[k] = x.clone();
    }
    serde_json::from_value(v).expect("a valid record")
}
