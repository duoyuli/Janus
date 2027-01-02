//! What git shows of a turn of a chat the steward started, kept with the event that ends the turn: nobody
//! but the person checks that chat, and what its agent says of its work is only its word.

use super::{Solo, SoloState};
use crate::Solos;
use anyhow::Result;
use janus_kernel::records::{RecordOrigin, RecordsDb};
use janus_model::record::SoloKind;
use janus_model::worktrees::{CopyThen, TurnGit, TurnStart};

/// The turn or turns since its last reply was told (`Solo::settled`).
#[derive(Default)]
pub(crate) struct TurnSeen {
    /// It began: one whose start could not be seen is not looked at from its middle on, which would tell
    /// less than was done.
    begun: bool,
    start: Option<Start>,
    /// What git showed as the last of them ended.
    git: Option<TurnGit>,
}

struct Start {
    found: TurnStart,
    /// Whether its copy had something the person's branch did not.
    left: bool,
}

impl SoloState {
    /// What git showed of the turn that is over; the next one is looked at anew.
    pub(super) fn take_turn_git(&mut self) -> Option<TurnGit> {
        std::mem::take(&mut self.turn).git
    }
}

impl Solo {
    /// Whether the turn it is in is looked at as it ends, its copy with it (`Solos::turn_left`).
    pub(super) fn turn_seen(&self) -> bool {
        self.hub.st.lock().unwrap().turn.start.is_some()
    }
}

impl Solos {
    /// The steward's chat `solo` is about to have a prompt: the repository as it is now. One sent while the
    /// last reply is still to be told goes with it.
    // @project-doc docs/domains/20261206-steward_projects.md#chats
    pub(super) fn turn_found(&self, solo: &Solo) -> Result<()> {
        let id = &solo.hub.id;
        if solo.kind != SoloKind::Chat || solo.hands_out() {
            return Ok(());
        }
        if std::mem::replace(&mut solo.hub.st.lock().unwrap().turn.begun, true) {
            return Ok(());
        }
        if !self.k.db.record(id)?.is_some_and(|r| matches!(r.origin, RecordOrigin::Steward { .. })) {
            return Ok(());
        }
        let dir = solo.copy.as_ref().map_or_else(|| solo.hub.workdir.clone(), |_| self.copy_root(id));
        let Some(found) = TurnStart::of(&dir)? else { return Ok(()) };
        let start = Start { found, left: self.left_of(id)?.is_some_and(|left| left.files > 0) };
        solo.hub.st.lock().unwrap().turn.start = Some(start);
        Ok(())
    }

    /// Its turn is over: what is different since `turn_found`. Nothing is said where git cannot tell.
    pub(super) fn turn_left(&self, solo: &Solo) -> Result<()> {
        // Out of the state while git works, which takes no lock; a turn is over before the next begins.
        let Some(start) = solo.hub.st.lock().unwrap().turn.start.take() else { return Ok(()) };
        let git = self.turn_git(solo, &start);
        let mut st = solo.hub.st.lock().unwrap();
        st.turn = TurnSeen { begun: true, start: Some(start), git: None };
        st.turn.git = Some(git?);
        Ok(())
    }

    fn turn_git(&self, solo: &Solo, start: &Start) -> Result<TurnGit> {
        let id = &solo.hub.id;
        let copy = solo.copy.as_ref().map(|copy| -> Result<CopyThen> {
            self.tell_left(id)?;
            let files = self.left_of(id)?.map_or(0, |left| left.files);
            Ok(CopyThen { files, branch: copy.snap.branch.clone(), before: start.left })
        });
        Ok(TurnGit { copy: copy.transpose()?, ..start.found.since()? })
    }
}
