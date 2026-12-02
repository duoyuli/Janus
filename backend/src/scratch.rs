//! Folders for tests. Every test that needs files gets a fresh one from `dir`, under one folder of
//! its test process (`<tmp>/janus-tests-<pid>/`); the first call removes the folders of test
//! processes that have ended. A run leaves only its own files behind to look at, where each test
//! used to leave its own folder in the system's temporary folder for good.
// @project-doc docs/operations/20261031-testing.md#test_conventions

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

/// A fresh, empty folder for test `name`. A name is taken once per process: two tests sharing a
/// folder would read each other's files (or lock each other's database) only when run together.
pub fn dir(name: &str) -> PathBuf {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    static TAKEN: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    let root = ROOT.get_or_init(|| {
        let tmp = std::env::temp_dir();
        for entry in std::fs::read_dir(&tmp).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(pid) = name.strip_prefix("janus-tests-").and_then(|p| p.parse::<i32>().ok())
                && !alive(pid)
            {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
        tmp.join(format!("janus-tests-{}", std::process::id()))
    });
    let fresh = TAKEN.lock().unwrap().get_or_insert_with(HashSet::new).insert(name.to_string());
    assert!(fresh, "two tests use the scratch folder「{name}」: give each its own name");
    let dir = root.join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Whether process `pid` is still running (signal 0 reaches it).
fn alive(pid: i32) -> bool {
    rustix::process::Pid::from_raw(pid).is_some_and(|p| rustix::process::test_kill_process(p).is_ok())
}
