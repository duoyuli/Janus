//! Deleting a record, a goal run or a Solo: its rows, its folders, its sessions' transcripts and,
//! for a goal, its worktree (`App::remove_worktree_for_delete`).
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_delete

use super::{Holding, on_holding};
use crate::agent::acp::client::AcpConn;
use crate::agent::action::Refused;
use crate::agent::record::ops::{self, RecordOp};
use crate::agent::record::status::RecordStatus;
use crate::agent::session::Holder;
use crate::app::App;
use anyhow::anyhow;
use std::collections::HashSet;
use std::sync::Arc;

impl App {
    /// Delete a record, a goal run or a Solo, and everything Janus kept for it: its rows in SQLite, its places in Janus home
    /// (`RecordDirs`: what it recorded, the folder it worked in, its logs), a goal's worktree, and the
    /// transcripts its sessions left in the agents' own configuration directories. One that is
    /// still working is refused, because its sessions and attempts would keep writing; stop it
    /// first. A chat has only its own session, which is stopped here. The team's own
    /// files are not touched.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_delete
    pub async fn delete_record(self: &Arc<Self>, record_id: &str) -> Result<(), Refused> {
        let _runs = self.runs.revival().await;
        let _solos = self.solos.revival().await;
        let row = self.db.record(record_id)?;
        let Some(row) = row else { return Err(Refused::NotFound) };
        ops::allowed(&self.stored_facts(&row), RecordOp::Delete)?;
        // A queued run is taken off the queue first, so it cannot start while it is deleted.
        if row.status == RecordStatus::Queued && !self.leave_queue_for_delete(record_id)? {
            return Err(Refused::Conflict(anyhow::anyhow!("任务刚刚开始，先停止任务再删除")));
        }
        // A delivered run keeps its lead conversation open for more work, and a chat or a Loop
        // its session; take it out of the live map first, then stop those sessions before the
        // rows they could still write to are gone.
        let live = match self.runs.remove(record_id) {
            Some(run) => Some(Holding::Run(run)),
            None => self.solos.remove(record_id).map(Holding::Solo),
        };
        self.views.forget(record_id);
        if let Some(h) = live {
            on_holding!(h, h => self.close_for_delete(&*h).await);
        }
        self.remove_worktree_for_delete(&row)?;
        // The files go before the rows: the row is what lets a second request find the run, so a
        // file that could not be removed is removed by trying again.
        let agents: HashSet<&str> =
            row.snapshot["members"].as_array().into_iter().flatten().filter_map(|m| m["agent"].as_str()).collect();
        let sessions = self.db.record_sessions(record_id)?;
        for agent in agents {
            self.forget_sessions(agent, &sessions)?;
        }
        let dirs = self.cfg.layout.record(row.kind, record_id);
        for path in [&dirs.data, &dirs.work, &dirs.logs] {
            if let Err(err) = std::fs::remove_dir_all(path)
                && err.kind() != std::io::ErrorKind::NotFound
            {
                return Err(Refused::Invalid(anyhow!("删除 {} 失败：{err}", path.display())));
            }
        }
        self.db.delete_record(record_id, row.kind.owner())?;
        // Other clients drop it from their lists (and the runs queued behind it move up).
        self.status_told(&row, row.status);
        Ok(())
    }

    /// Stop everything a live holder being deleted still runs: its log takes nothing more, its
    /// sessions' agents stop, no library server starts for it any more, and a session or server
    /// making its log right now finishes first (`Hub::files`): one still opening stops itself on
    /// seeing the mark, so nothing is written into the folders removed after.
    async fn close_for_delete<H: Holder + ?Sized>(&self, h: &H) {
        let hub = h.hub();
        hub.log.close();
        let conns: Vec<Arc<AcpConn>> = {
            let mut st = hub.st.lock().unwrap();
            st.pending.clear();
            st.sessions.drain().map(|(_, s)| s.conn).collect()
        };
        for c in conns {
            c.kill().await;
        }
        hub.router.close();
        drop(hub.files.write().unwrap_or_else(|p| p.into_inner()));
    }
}

#[cfg(test)]
mod delete_tests {
    use super::*;
    use crate::agent::record::{LogOwner, RecordKind};
    use crate::app::testkit::test_app;
    use crate::store::db::Event;
    use serde_json::json;
    use std::path::PathBuf;

    fn finished_app(name: &str) -> (Arc<App>, PathBuf) {
        let dir = crate::base::scratch::dir(&format!("delete-{name}"));
        let app = test_app(&dir);
        app.db.insert_record("r1", RecordKind::Goal, "g", "/tmp", &json!({}), 1).unwrap();
        app.db.set_run_status("r1", RecordStatus::Cancelled).unwrap();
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
        app.db.insert_event(&event(1, "run.created")).unwrap();
        app.db.insert_event(&event(2, "run.cancelled")).unwrap();
        let dirs = app.cfg.layout.record(RecordKind::Goal, "r1");
        for path in [dirs.outputs("T1"), dirs.bundle("lead"), dirs.attachments(), dirs.logs.clone()] {
            std::fs::create_dir_all(path).unwrap();
        }
        (app, dir)
    }

    /// A run that can still write is refused; nothing is removed.
    #[tokio::test]
    async fn a_run_that_is_still_working_cannot_be_deleted() {
        let (app, dir) = finished_app("active");
        app.db.set_run_status("r1", RecordStatus::Running).unwrap();
        assert!(matches!(app.delete_record("r1").await, Err(Refused::Conflict(_))));
        assert!(app.db.record("r1").unwrap().is_some());
        assert_eq!(app.db.events("r1", 0).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A finished run takes its rows and every directory Janus kept for it; a second request
    /// finds nothing to delete.
    #[tokio::test]
    async fn deleting_a_finished_run_removes_its_rows_and_directories() {
        let (app, dir) = finished_app("finished");
        app.delete_record("r1").await.unwrap();
        assert!(app.db.record("r1").unwrap().is_none());
        assert!(app.db.events("r1", 0).unwrap().is_empty());
        let dirs = app.cfg.layout.record(RecordKind::Goal, "r1");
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
        let locked = app.cfg.layout.record(RecordKind::Goal, "r1").log("locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("lead.log"), "x").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();

        assert!(matches!(app.delete_record("r1").await, Err(Refused::Invalid(_))));
        assert!(app.db.record("r1").unwrap().is_some(), "the run is still there to delete again");

        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
        app.delete_record("r1").await.unwrap();
        assert!(app.db.record("r1").unwrap().is_none());
        let dirs = app.cfg.layout.record(RecordKind::Goal, "r1");
        for path in [&dirs.data, &dirs.work, &dirs.logs] {
            assert!(!path.exists(), "{} should be gone", path.display());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
