//! Deleting a record, a goal run or a Solo, by its kind (`Runs::delete_goal`, `Solos::delete_solo`;
//! what both share is `janus_session::delete`), or a Loop's session with its Loop; and deleting
//! an agent no run or Solo holds.

use crate::app::App;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;
use janus_session::action::Refused;
use janus_session::{Deleted, Member};
use std::sync::Arc;

impl App {
    /// Delete a record, a goal run or a Solo, and everything Janus kept for it: its rows in SQLite,
    /// its places in Janus home (`RecordDirs`: what it recorded, the folder it worked in, its logs),
    /// a goal's worktree, and the transcripts its sessions left in the agents' own configuration
    /// directories. A goal that is still working is refused, because its sessions and attempts
    /// would keep writing; stop it first. A chat has only its own session, which is stopped here.
    /// The team's own files are not touched.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_delete
    pub async fn delete_record(self: &Arc<Self>, record_id: &str) -> Result<Deleted, Refused> {
        let Some(row) = self.k.db.record(record_id)? else { return Err(Refused::NotFound) };
        match row.kind {
            RecordKind::Goal => self.runs.delete_goal(record_id).await,
            RecordKind::Solo(_) => self.solos.delete_solo(record_id).await.map(|()| Deleted::default()),
        }
    }

    /// Delete a run the person asked to delete. A Loop's session goes only with its Loop, so
    /// deleting it deletes the Loop.
    pub async fn delete_run_or_loop(self: &Arc<Self>, run_id: &str) -> Result<Deleted, Refused> {
        match self.solos.loop_of(run_id) {
            Some(def) => Ok(self.solos.delete_loop(&def.id).await.map(|()| Deleted::default())?),
            None => self.delete_record(run_id).await,
        }
    }

    /// Delete an agent (`App::remove_agent`), unless a run or a Solo holds it: one holds it while
    /// it works or keeps a session open; one that was stopped and has none left does not, though
    /// it stays in memory until the service restarts.
    pub fn delete_agent(&self, id: &str) -> anyhow::Result<()> {
        let uses = |members: &[Member]| members.iter().any(|m| m.agent == id);
        let busy = self.runs.all().iter().any(|r| uses(&r.hub.members) && r.holds_agents())
            || self.solos.all().iter().any(|s| uses(&s.hub.members) && s.holds_agents());
        if busy {
            anyhow::bail!("有正在运行的子任务在使用这个 Agent，请等它结束或取消后再删除");
        }
        self.agents.remove_agent(id)
    }
}

#[cfg(test)]
mod delete_tests {
    use super::*;
    use crate::app::testkit::test_app;
    use janus_kernel::testkit::TestRecords;
    use janus_model::record::log::Event;
    use janus_model::record::status::RecordStatus;
    use janus_model::record::{LogOwner, RecordKind};
    use serde_json::json;
    use std::path::PathBuf;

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
        assert!(matches!(app.delete_record("r1").await, Err(Refused::Conflict(_))));
        assert!(app.k.db.record("r1").unwrap().is_some());
        assert_eq!(app.k.db.events("r1", 0).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A finished run takes its rows and every directory Janus kept for it; a second request
    /// finds nothing to delete.
    #[tokio::test]
    async fn deleting_a_finished_run_removes_its_rows_and_directories() {
        let (app, dir) = finished_app("finished");
        app.delete_record("r1").await.unwrap();
        assert!(app.k.db.record("r1").unwrap().is_none());
        assert!(app.k.db.events("r1", 0).unwrap().is_empty());
        let dirs = RecordKind::Goal.dirs(&app.k.cfg.layout, "r1");
        for path in [&dirs.data, &dirs.work, &dirs.logs] {
            assert!(!path.exists(), "{} should be gone", path.display());
        }
        assert!(matches!(app.delete_record("r1").await, Err(Refused::NotFound)));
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

        assert!(matches!(app.delete_record("r1").await, Err(Refused::Invalid(_))));
        assert!(app.k.db.record("r1").unwrap().is_some(), "the run is still there to delete again");

        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
        app.delete_record("r1").await.unwrap();
        assert!(app.k.db.record("r1").unwrap().is_none());
        let dirs = RecordKind::Goal.dirs(&app.k.cfg.layout, "r1");
        for path in [&dirs.data, &dirs.work, &dirs.logs] {
            assert!(!path.exists(), "{} should be gone", path.display());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
