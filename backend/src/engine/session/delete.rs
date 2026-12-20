//! Deleting a record, the part every kind shares: stopping what its live holder still runs, then
//! removing what Janus kept for it. Each kind decides whether it may go and what else goes with it:
//! a goal run's place in the queue and its worktree (`App::delete_goal`), a Solo
//! (`App::delete_solo`); `App::delete_record` picks the kind.

use super::Holder;
use super::registry::Registry;
use crate::app::App;
use crate::engine::acp::client::AcpConn;
use anyhow::{Result, anyhow};
use janus_base::lang::Lang;
use janus_kernel::records::RecordRow;
use janus_kernel::records::RecordsDb;
use janus_kernel::told::Happened;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

/// What deleting a record kept for the person.
#[derive(Debug, Default)]
pub struct Deleted {
    /// Where a goal's worktree changes its branch does not have went, committed or not
    /// (`data/deleted-runs/<run>.patch`).
    pub patch: Option<PathBuf>,
}

impl Deleted {
    /// What the person is told once it is deleted: where the changes its branch does not have
    /// (committed in its worktree or not) are, if any were kept.
    pub fn note(&self, lang: Lang) -> Option<String> {
        let patch = self.patch.as_ref()?.display();
        Some(match lang {
            Lang::Zh => format!("还没合并回分支的改动存成了补丁：{patch}"),
            Lang::En => format!("Changes not merged back to the branch were saved as a patch: {patch}"),
        })
    }
}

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
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_delete
    pub(crate) fn remove_record(&self, row: &RecordRow) -> Result<()> {
        let snapshot = super::RecordSnapshot::of(&row.snapshot)?;
        let agents: HashSet<&str> = snapshot.members().iter().map(|m| m.agent.as_str()).collect();
        let sessions = self.k.db.record_sessions(&row.id)?;
        for agent in agents {
            self.agents.forget_sessions(agent, &sessions)?;
        }
        let dirs = row.kind.dirs(&self.k.cfg.layout, &row.id);
        for path in [&dirs.data, &dirs.work, &dirs.logs] {
            if let Err(err) = std::fs::remove_dir_all(path)
                && err.kind() != std::io::ErrorKind::NotFound
            {
                return Err(anyhow!("删除 {} 失败：{err}", path.display()));
            }
        }
        self.k.db.delete_record(&row.id, row.kind.owner())?;
        self.k.tell(Happened::Gone(row));
        Ok(())
    }
}
