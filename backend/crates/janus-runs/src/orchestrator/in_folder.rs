//! A run that changes the person's folder itself, without a copy (`janus_model::worktrees::judge`): all
//! that is not committed there is part of its result, whoever wrote it, as in a copy; which of the
//! turns after a delivery changed any of it; and what else is at work in the folder.

use super::*;
use crate::store::RunsDb;
use janus_kernel::records::RecordsDb;
use janus_model::run::status::MergeState;
use janus_model::worktrees::rev;
use janus_session::{Before, DirectSnap, row_title};

/// The repository a run changes in the person's folder itself.
pub struct Direct {
    /// The repository's top folder.
    pub repo: PathBuf,
    /// The branch it started on, where a delivery commits.
    pub branch: String,
    round: StdMutex<Round>,
}

/// What of the folder a run's next commit there answers for. A run gets a clean folder and has it to itself, so all
/// that is there is its result. Once that is committed the folder is the person's again, and what they have begun
/// there since is not to be committed because they asked the lead a question.
#[derive(Clone, PartialEq)]
enum Round {
    /// All since its last commit there, or its start.
    All,
    /// Nothing: its result is committed, and no turn began since.
    Over,
    /// A turn began after that, with the folder like this: all of it, once anything changed.
    From(Found),
}

/// A folder as a turn found it.
#[derive(Clone, PartialEq)]
struct Found {
    /// What its files are (`janus_base::files::print`).
    files: String,
    /// The commit checked out.
    head: String,
}

impl Direct {
    pub(crate) fn new(snap: DirectSnap) -> Direct {
        Direct { repo: snap.repo, branch: snap.branch, round: StdMutex::new(Round::All) }
    }

    /// As its record left it: with what it did last on the branch (`committed`), or not.
    pub(super) fn restored(snap: DirectSnap, committed: bool) -> Direct {
        let direct = Direct::new(snap);
        if committed {
            direct.is_committed();
        }
        direct
    }

    /// All the run did is on its branch, or it did nothing.
    pub(crate) fn is_committed(&self) {
        *self.round.lock().unwrap() = Round::Over;
    }

    fn found(&self) -> Found {
        let files = janus_base::files::print(&self.repo, true, &Default::default());
        Found { files, head: rev(&self.repo, "HEAD").unwrap_or_default() }
    }

    /// A turn begins.
    fn turn_begins(&self) {
        if *self.round.lock().unwrap() != Round::Over {
            return;
        }
        let found = self.found();
        let mut round = self.round.lock().unwrap();
        if *round == Round::Over {
            *round = Round::From(found);
        }
    }

    /// Whether there may be anything to commit: nothing a turn after a delivery left as it found it.
    pub(super) fn touched(&self) -> bool {
        let round = self.round.lock().unwrap().clone();
        match round {
            Round::All => true,
            Round::Over => false,
            Round::From(found) => found != self.found(),
        }
    }

    /// The commit the changes start from, when a turn after a delivery found one other than that delivery left.
    pub(super) fn from(&self) -> Option<String> {
        match &*self.round.lock().unwrap() {
            Round::From(found) => Some(found.head.clone()),
            Round::All | Round::Over => None,
        }
    }
}

impl Runs {
    /// Whether the last thing said of run `run_id`'s result is that it is on its branch, or that there is none.
    pub(super) fn left_nothing(&self, run_id: &str) -> Result<bool> {
        let kinds =
            [EventKind::RunDelivered, EventKind::RunMerged, EventKind::RunMergeAsked, EventKind::RunMergeHandedBack];
        Ok(self.k.db.events_of_kinds(run_id, &kinds)?.pop().is_some_and(|e| {
            e.kind() == EventKind::RunMerged
                || e.data
                    .and_then(|d| MergeState::of_delivery(&d))
                    .is_some_and(|s| matches!(s, MergeState::Merged | MergeState::Nothing))
        }))
    }

    /// `run` is about to give a session a prompt (`Direct::turn_begins`).
    pub(super) fn turn_begins(&self, run: &Run) -> Before {
        let (Some(_), Some(run)) = (&run.direct, self.run(&run.hub.id)) else {
            return Box::pin(std::future::ready(()));
        };
        Box::pin(async move {
            let begins = tokio::task::spawn_blocking(move || run.direct.as_ref().map(Direct::turn_begins));
            janus_base::config::logged(begins.await.map_err(Into::into), "looking at the folder before a turn");
        })
    }

    /// What works in the repository's folder `top` itself, `but` run aside, by its title: a run that
    /// has no copy (`direct_run_there`), or a chat in the middle of a turn or about to begin one.
    pub fn at_work_there(&self, top: &Path, but: &str) -> Option<String> {
        self.direct_run_there(top, but).or_else(|| self.chats.get()?.upgrade()?.chat_at_work(top))
    }

    /// The run that changes the folder `top` itself, `but` aside, by its title: from its start until it
    /// is delivered or stopped, paused and cut off by a restart included, and while it works again on
    /// what it delivered. Read from the runs' statuses: nothing is kept that a crash could leave.
    // @project-doc docs/decisions/20261228-where_work_happens.md#occupied
    pub(crate) fn direct_run_there(&self, top: &Path, but: &str) -> Option<String> {
        let l = self.k.language();
        let there = |row: &RecordRow| {
            row.id != but && RecordSnapshot::of(&row.snapshot).is_ok_and(|s| s.direct.is_some_and(|d| d.repo == top))
        };
        let rows = janus_base::config::logged(self.k.db.direct_runs(), "reading who works in a folder");
        if let Some(row) = rows.into_iter().flatten().find(there) {
            return Some(row_title(&row, l));
        }
        let again = self
            .all()
            .into_iter()
            .find(|r| r.hub.id != but && r.direct.as_ref().is_some_and(|d| d.repo == top) && r.in_hand())?;
        let row = janus_base::config::logged(self.k.db.record(&again.hub.id), "reading a run's title").flatten()?;
        Some(row_title(&row, l))
    }
}

impl Run {
    /// Its lead is in a turn, or a subtask runs; a delivered run is at work again then.
    pub(super) fn in_hand(&self) -> bool {
        let st = self.hub.st.lock().unwrap();
        st.main.in_turn() || st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running)
    }

    /// Whether its result is commits Janus puts on a branch: made in a copy and merged, or in the
    /// person's folder itself.
    pub fn commits(&self) -> bool {
        self.worktree.is_some() || self.direct.is_some()
    }
}
