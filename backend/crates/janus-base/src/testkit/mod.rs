//! What tests of any package share: a scratch folder (`scratch`), writing a file with its folders,
//! the shared test data (`testdata`), running `git` in a test repository, what tests ask of the system (`system`), and waiting for a condition. Always compiled, so the tests
//! of the packages above use it; only tests do (`testkit_is_used_only_by_tests`). Building an
//! `App` is the service's `app::testkit`.

pub mod scratch;
pub mod system;

use crate::process::Start;
use crate::sys::RealPath;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A fresh scratch folder for test `name` (`scratch::dir`), resolved (`/private/var/…` for
/// `/var/…`), as the paths Janus records are.
pub fn resolved_dir(name: &str) -> PathBuf {
    scratch::dir(name).real_path().unwrap()
}

/// Write `text` to `path`, making its folders first.
pub fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// File `name` of the test data every package's tests share (`backend/testdata`): the scripted
/// agents and servers, the test database's schema, the usage cases.
pub fn testdata(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testdata").join(name)
}

/// Run `git` in `dir` as a test's own identity, which must succeed; what it printed, trimmed.
/// Only tests run git directly: the service goes through `crate::git`.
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
        .args(["-c", "commit.gpgsign=false"])
        .args(crate::git::NO_UPKEEP)
        .args(args)
        .envs(envs.iter().copied())
        .current_dir(dir)
        .start_output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", crate::git::complaint(&out));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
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
pub fn input<T: serde::de::DeserializeOwned>(body: Value) -> T {
    serde_json::from_value(body).expect("a valid setting")
}

/// A record with its defaults and the fields of `extra` laid over, for tests.
pub fn laid_over<T: Default + serde::Serialize + serde::de::DeserializeOwned>(extra: Value) -> T {
    let mut v = json!(T::default());
    for (k, x) in extra.as_object().expect("fields") {
        v[k] = x.clone();
    }
    serde_json::from_value(v).expect("a valid record")
}

/// The program `name` that `cargo test` builds (`target/debug/<name>`), for tests that run it. A test
/// binary sits somewhere below it, how deep depends on Cargo's build-directory layout
/// (`target/debug/deps/` before 1.9x, `target/debug/build/<package>/<hash>/` after), so each folder
/// above it is tried. A test run that did not build it (`cargo test -p` of one package) gets the place
/// beside the test binary, and what runs it fails saying the program is missing.
pub fn built(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test binary's path");
    let found = exe.ancestors().skip(1).map(|d| d.join(name)).find(|p| p.is_file());
    found.unwrap_or_else(|| exe.with_file_name(name))
}
