//! Deleting a record, a goal run or a Solo, by its kind (`Holds::delete`; what both share is
//! `janus_session::delete`), a Loop's session with its Loop; and deleting an agent no run or Solo
//! holds.

use super::Holding;
use janus_kernel::records::RecordsDb;
use janus_model::record::LogOwner;
use janus_model::who::One;
use janus_session::Deleted;
use janus_session::action::Refused;

impl Holding {
    /// Delete a record, a goal run or a Solo, and everything Janus kept for it: its rows in SQLite,
    /// its places in Janus home (`RecordDirs`: what it recorded, the folder it worked in, its logs),
    /// a goal's worktree, and the transcripts its sessions left in the agents' own configuration
    /// directories. A goal that is still working is refused, because its sessions and attempts
    /// would keep writing; stop it first. A chat has only its own session, which is stopped here. A
    /// Loop's session goes only with its Loop, so deleting it deletes the Loop. The project's own
    /// files are not touched. A goal that could not all go leaves word of where its changes are
    /// (`Library::say_kept_of_run`).
    pub async fn delete_record(&self, record_id: &str) -> Result<Deleted, Refused> {
        let Some(row) = self.k.db.record(record_id)? else { return Err(Refused::NotFound) };
        let owner = row.kind.owner();
        let done = self.of(owner).delete(record_id).await;
        if owner == LogOwner::Run {
            let told = match &done {
                Ok(_) => self.library.run_gone(record_id),
                Err(Refused::Invalid(_)) => {
                    self.library.say_kept_of_run(record_id, janus_session::row_title(&row, self.k.language()))
                }
                Err(_) => Ok(()),
            };
            janus_base::config::logged(told, "saying where changes are");
        }
        done
    }

    /// Delete an agent (`Agents::remove_agent`), unless a run or a Solo holds it, or it is given work
    /// itself somewhere (`Library::used_by`): a run holds it while it works or keeps a session open;
    /// one that was stopped and has none left does not, though it stays in memory until the
    /// service restarts.
    pub fn delete_agent(&self, id: &str) -> anyhow::Result<()> {
        if self.runs.holds_agent(id) || self.solos.holds_agent(id) {
            anyhow::bail!("有正在运行的子任务在使用这个 Agent，请等它结束或取消后再删除");
        }
        if let Some(why) = self.library.used_by(&One::Agent(id.to_string()))? {
            anyhow::bail!("这个 Agent 不能删除：{why}");
        }
        self.agents.remove_agent(id)
    }
}
