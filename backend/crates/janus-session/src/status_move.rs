//! The one way the status of a live holder (a goal run or a Solo) changes: the move is checked
//! against `RecordStatus::can_transition_to`, stored, and only then taken on in memory, so what
//! the service acts on and what a restart reads never part.

use super::{Holder, HubState, Own};
use crate::Sessions;
use anyhow::{Context, Result};
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_kernel::told::Happened;
use janus_model::record::LogOwner;
use janus_model::record::status::RecordStatus;

/// What a status move came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    /// Not made: nothing leaves `Cancelled`, and a move `can_transition_to` does not allow is a
    /// bug in its caller.
    Dropped,
    /// It was in that status already.
    Same,
    Changed,
}

impl Sessions {
    /// Move `holder` to `status` (`move_status`, then `status_moved`). An error means it could not
    /// be stored, and the holder stays where it was.
    // @project-doc docs/domains/20261031-run_lifecycle.md#run_statuses
    pub fn set_status<H: Holder>(&self, holder: &H, status: RecordStatus) -> Result<()> {
        let moved = self.move_status(holder, &mut holder.hub().st.lock().unwrap(), status)?;
        self.status_moved(holder, status, moved);
        Ok(())
    }

    /// Change the status in `st`, the holder's state its caller holds. Stored first, while the
    /// state is held, so two changes reach the database in the order they were made (a late
    /// write cannot undo a cancel) and a write that fails changes nothing. `status_moved` does the
    /// rest once the state is let go.
    pub fn move_status<H: Holder>(&self, holder: &H, st: &mut HubState<H::Own>, status: RecordStatus) -> Result<Moved> {
        let hub = holder.hub();
        let from = st.status();
        // A driver decides its next status (running again, delivered, failed) from the state it
        // read before letting go of the lock; when the person cancelled in between, the driver
        // lost that race and its move is dropped, so the cancel stands.
        if from == RecordStatus::Cancelled {
            return Ok(Moved::Dropped);
        }
        if !from.can_transition_to(status) {
            janus_base::config::log(format!("{} {}: illegal status {from:?} -> {status:?}", hub.log.owner(), hub.id));
            debug_assert!(false, "{} {}: {from:?} -> {status:?}", hub.log.owner(), hub.id);
            return Ok(Moved::Dropped);
        }
        match hub.log.owner() {
            LogOwner::Run => self.k.db.set_run_status(&hub.id, status),
            LogOwner::Solo => self.k.db.set_solo_status(&hub.id, status),
        }
        .with_context(|| format!("storing the status of {}", hub.id))?;
        st.take_status(status);
        // A record handed over or stopped waits for no Agent's quota, as its log reads
        // (`janus_model::record::quota::follow`).
        if matches!(
            status,
            RecordStatus::Delivered | RecordStatus::Accepted | RecordStatus::Cancelled | RecordStatus::Failed
        ) {
            st.quota.clear();
        }
        Ok(if from == status { Moved::Same } else { Moved::Changed })
    }

    /// What follows a status move (`move_status`) once the holder's state is let go.
    pub fn status_moved<H: Holder>(&self, holder: &H, status: RecordStatus, moved: Moved) {
        let hub = holder.hub();
        if moved == Moved::Dropped {
            return;
        }
        // A stopped holder's library servers stop with it, mid-call too: nothing it started keeps
        // acting after the person stopped it. A delivered run keeps them for the conversation.
        // @project-doc docs/domains/20261116-resource_library.md#mcp_router_servers
        if matches!(status, RecordStatus::Cancelled | RecordStatus::Failed | RecordStatus::Interrupted) {
            hub.router.close();
        }
        if moved == Moved::Changed {
            self.k.tell(Happened::Status { id: &hub.id, owner: hub.log.owner(), status });
            holder.status_changed();
        }
    }
}
