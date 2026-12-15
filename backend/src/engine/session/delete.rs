//! Deleting a record, the part every kind shares: stopping what its live holder still runs, then
//! removing what Janus kept for it. Each kind decides whether it may go and what else goes with it:
//! a goal run's place in the queue and its worktree (`App::delete_goal`), a Solo
//! (`App::delete_solo`); `App::delete_record` picks the kind.
// @project-doc docs/interfaces/20261206-http_api_runs.md#run_delete

use super::Holder;
use super::registry::Registry;
use crate::app::App;
use crate::app::told::Happened;
use crate::engine::acp::client::AcpConn;
use crate::store::db::RecordRow;
use anyhow::{Result, anyhow};
use std::collections::HashSet;
use std::sync::Arc;

impl App {
    /// Take holder `id` out of `held` and stop everything it still runs: its log takes nothing
    /// more, its sessions' agents stop, no library server starts for it any more, and a session or
    /// server making its log right now finishes first (`Hub::files`): one still opening stops
    /// itself on seeing the mark, so nothing is written into the folders removed after.
    pub(crate) async fn stop_for_delete<H: Holder>(&self, held: &Registry<H>, id: &str) {
        let Some(h) = held.remove(id) else { return };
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

    /// Remove what Janus kept for record `row`, once nothing runs for it: the transcripts its
    /// sessions left in the agents' own configuration directories, its places in Janus home
    /// (`RecordDirs`: what it recorded, the folder it worked in, its logs), then its rows. The files
    /// go before the rows: the row is what lets a second request find it, so a file that could not
    /// be removed is removed by trying again. Other clients drop it from their lists.
    pub(crate) fn remove_record(&self, row: &RecordRow) -> Result<()> {
        let snapshot = super::RecordSnapshot::of(&row.snapshot)?;
        let agents: HashSet<&str> = snapshot.members().iter().map(|m| m.agent.as_str()).collect();
        let sessions = self.db.record_sessions(&row.id)?;
        for agent in agents {
            self.forget_sessions(agent, &sessions)?;
        }
        let dirs = row.kind.dirs(&self.cfg.layout, &row.id);
        for path in [&dirs.data, &dirs.work, &dirs.logs] {
            if let Err(err) = std::fs::remove_dir_all(path)
                && err.kind() != std::io::ErrorKind::NotFound
            {
                return Err(anyhow!("删除 {} 失败：{err}", path.display()));
            }
        }
        self.db.delete_record(&row.id, row.kind.owner())?;
        self.tell(Happened::Gone(row));
        Ok(())
    }
}
