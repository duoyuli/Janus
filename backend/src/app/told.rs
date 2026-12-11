//! What a part tells the parts above it, without naming them. A goal run, a Solo and a session
//! say here what happened to them; `App`, which holds every part, passes it on to the parts that
//! act on it: the lists and the inbox, the Loop that dispatched a run, its team's memory, the
//! sessions that can close to free a seat, and the MCP servers of a library item that changed.
// @project-doc docs/architecture/20261116-modules.md#agent_parts

use crate::agent::record::status::RecordStatus;
use crate::app::App;

impl App {
    /// Goal run `run_id`'s status is now `status`, stored: the global stream and the steward hear
    /// of it, a Loop that dispatched it wakes when it ended, and enough delivered runs consolidate
    /// their team's memory.
    pub(crate) fn run_status_told(&self, run_id: &str, status: RecordStatus) {
        self.record_changed(run_id, status);
        self.dispatch_ended(run_id, status);
        self.run_delivered(run_id, status);
    }

    /// Solo `id`'s status is now `status`, stored: the global stream hears of it.
    pub(crate) fn solo_status_told(&self, id: &str, status: RecordStatus) {
        self.record_changed(id, status);
    }

    /// Record `row` was deleted: the global stream hears of it, so other clients drop it from
    /// their lists (and the runs queued behind it move up).
    pub(crate) fn record_gone(&self, row: &crate::store::db::RecordRow) {
        self.status_told(row, row.status);
    }

    /// Library item `id` changed or was deleted: the runs and Solos using its server stop it, so
    /// the next use starts it as it is now (or not at all).
    pub(crate) fn item_changed(&self, id: &str) {
        self.stop_item_servers(id);
    }

    /// Team `id` is being deleted: its Loops go with it. Told before its row goes and again
    /// after, so a Loop made meanwhile goes too (`App::delete_team`).
    pub(crate) async fn team_going(self: &std::sync::Arc<Self>, id: &str) -> anyhow::Result<()> {
        self.delete_loops_of(id).await
    }

    /// A session waits for a seat: the idlest main session a run or a Solo can close is asked to.
    pub(crate) fn seat_wanted(&self) {
        self.park_idlest();
    }
}
