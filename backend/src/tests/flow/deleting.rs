//! Deleting a record through where goal runs and Solos meet (`Holding::delete_record`): a run still
//! working is refused, a finished one goes with its row and its folders.

use crate::app::App;
use crate::app::testkit::test_app;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::record::{LogOwner, RecordKind};
use janus_session::action::Refused;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

fn finished_app(name: &str) -> (Arc<App>, PathBuf) {
    let dir = janus_base::testkit::scratch::dir(&format!("delete-{name}"));
    let app = test_app(&dir);
    app.k.db.insert_record("r1", RecordKind::Goal, "g", "/tmp", &json!({}), 1).unwrap();
    app.k.db.set_run_status("r1", RecordStatus::Cancelled).unwrap();
    let event = |seq, kind: &str| Event {
        owner: LogOwner::Run,
        record_id: "r1".into(),
        seq,
        ts: 1,
        kind: kind.into(),
        actor: "user".into(),
        to: None,
        subtask: None,
        attempt: None,
        text: kind.into(),
        data: None,
    };
    app.k.db.insert_event(&event(1, "run.created")).unwrap();
    app.k.db.insert_event(&event(2, "run.cancelled")).unwrap();
    let dirs = RecordKind::Goal.dirs(&app.k.cfg.layout, "r1");
    for path in [dirs.outputs("T1"), dirs.bundle("lead"), dirs.attachments(), dirs.logs.clone()] {
        std::fs::create_dir_all(path).unwrap();
    }
    (app, dir)
}

/// A run that can still write is refused; nothing is removed.
#[tokio::test]
async fn a_run_that_is_still_working_cannot_be_deleted() {
    let (app, dir) = finished_app("active");
    app.k.db.force_run_status("r1", RecordStatus::Running).unwrap();
    assert!(matches!(app.holding.delete_record("r1").await, Err(Refused::Conflict(_))));
    assert!(app.k.db.record("r1").unwrap().is_some());
    assert_eq!(app.k.db.events("r1", 0).unwrap().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A finished run takes its rows and every directory Janus kept for it; a second request
/// finds nothing to delete.
#[tokio::test]
async fn deleting_a_finished_run_removes_its_rows_and_directories() {
    let (app, dir) = finished_app("finished");
    app.holding.delete_record("r1").await.unwrap();
    assert!(app.k.db.record("r1").unwrap().is_none());
    assert!(app.k.db.events("r1", 0).unwrap().is_empty());
    let dirs = RecordKind::Goal.dirs(&app.k.cfg.layout, "r1");
    for path in [&dirs.data, &dirs.work, &dirs.logs] {
        assert!(!path.exists(), "{} should be gone", path.display());
    }
    assert!(matches!(app.holding.delete_record("r1").await, Err(Refused::NotFound)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The folder an agent named after where a deleted run worked goes with the run; one of another run,
/// of a session still on file, and of the person's own project stay. A start clears away the ones
/// left from before, and the sessions of configuration checks, by the same rule.
#[tokio::test]
async fn deleting_a_run_takes_the_empty_folders_agents_named_after_it() {
    let (app, dir) = finished_app("projects");
    let agent = janus_agents::testkit::test_agent("a", "claude", json!({}));
    app.k.db.put_config(janus_store::ConfigKind::Agent, "a", &agent, 1).unwrap();
    let projects = app.k.cfg.layout.agent_config("a").join("projects");
    let named = |path: &std::path::Path| {
        let name = path.to_string_lossy().replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        projects.join(name)
    };
    let work = |id: &str| RecordKind::Goal.dirs(&app.k.cfg.layout, id).work;
    let (own, busy, older) = (named(&work("r1")), named(&work("r1").join("sub")), named(&work("r2")));
    let theirs = named(std::path::Path::new("/Users/me/app"));
    let check = named(&app.k.cfg.layout.agent_check("a"));
    for d in [&own, &busy, &older, &theirs, &check] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::write(busy.join("s1.jsonl"), "{}").unwrap();
    std::fs::write(check.join("s2.jsonl"), "{}").unwrap();

    app.holding.delete_record("r1").await.unwrap();
    assert!(!own.exists());
    assert!(busy.exists() && older.exists() && theirs.exists() && check.exists());

    app.agents.clear_leftovers().unwrap();
    assert!(!older.exists() && !check.exists());
    assert!(busy.join("s1.jsonl").exists() && theirs.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A directory that cannot be removed keeps the run, so the same request removes the rest
/// once the file system lets it.
#[tokio::test]
async fn a_delete_that_could_not_remove_a_directory_can_be_repeated() {
    use std::os::unix::fs::PermissionsExt;
    let (app, dir) = finished_app("retry");
    let locked = RecordKind::Goal.dirs(&app.k.cfg.layout, "r1").log("locked");
    std::fs::create_dir_all(&locked).unwrap();
    std::fs::write(locked.join("lead.log"), "x").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();

    assert!(matches!(app.holding.delete_record("r1").await, Err(Refused::Invalid(_))));
    assert!(app.k.db.record("r1").unwrap().is_some(), "the run is still there to delete again");

    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    app.holding.delete_record("r1").await.unwrap();
    assert!(app.k.db.record("r1").unwrap().is_none());
    let dirs = RecordKind::Goal.dirs(&app.k.cfg.layout, "r1");
    for path in [&dirs.data, &dirs.work, &dirs.logs] {
        assert!(!path.exists(), "{} should be gone", path.display());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
