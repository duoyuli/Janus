//! Bringing others into a chat of a project: from then on it is a goal run they work on together
//! (`GoalRuns::take_chat`), and no Solo any more.

use crate::Solos;
use janus_base::lang::Lang;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_model::record::ops::{RecordOp, Why};
use janus_model::record::quota::open;
use janus_model::session::status::Parked;
use janus_model::solo::ops::SoloWhy;
use janus_model::who::Team;
use janus_session::RecordSnapshot;
use janus_session::action::Refused;
use tokio::task::block_in_place;

impl Solos {
    /// Bring `team` into chat `row`, its lead included: the chat's session closes and the record
    /// goes on as theirs. A team that cannot start leaves the chat as it is, its session open.
    pub async fn bring_in(&self, row: &RecordRow, team: &Team) -> Result<(), Refused> {
        // Without a word said it has no title, and the team would have nothing to work on.
        if row.goal.trim().is_empty() {
            return Err(Why::from(SoloWhy::NothingSaid).into());
        }
        if !open(&self.k.db.events(&row.id, 0)?).is_empty() {
            return Err(Why::from(SoloWhy::OutOfQuota).into());
        }
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let team = self.library.checked_team(team, |one| snapshot.members().iter().any(|m| m.is(one)))?;
        self.sessions.startable_members(&team, Lang::of_snapshot(&row.snapshot))?;
        // Nothing opens it while it changes hands: a message sent meanwhile waits for this.
        let _handing_over = self.registry.revival(&row.id).await;
        self.close_between_turns(&row.id, RecordOp::Crew, Parked::Crew).await?;
        // Its copy goes with it: nothing looks at it meanwhile.
        block_in_place(|| {
            let _writing = self.worktree_writes.take();
            let mut told_at = self.copies.hold();
            self.runs.take_chat(row, &team)?;
            told_at.remove(&row.id);
            Ok(())
        })
    }
}
