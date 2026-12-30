//! A run that changes the person's folder itself, without a copy (`janus_model::worktrees::judge`): all
//! that is not committed there is part of its result, whoever wrote it, as in a copy; which of the
//! turns after a delivery changed any of it; and what else is at work in the folder.

use super::*;
use crate::store::RunsDb;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::run::status::MergeState;
use janus_model::worktrees::rev;
use janus_session::{Before, DirectSnap, row_title};
use serde::{Deserialize, Serialize};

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

/// A folder as a turn after a delivery found it (`runs.folder_found`), kept until that turn is over: a restart
/// tells from it whether anything changed in one it cut off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found {
    /// What its files are (`janus_base::files::print`).
    files: String,
    /// The commit checked out.
    head: String,
    /// The run's last event then.
    after: i64,
}

/// What cut a turn off.
enum CutOff {
    Restart,
    /// The person, or the chat that dispatched the run.
    Stopped,
}

/// The events that say where a run's result is.
const SAYS_WHERE: [EventKind; 4] =
    [EventKind::RunDelivered, EventKind::RunMerged, EventKind::RunMergeAsked, EventKind::RunMergeHandedBack];

impl Found {
    fn of(repo: &Path, after: i64) -> Found {
        let files = janus_base::files::print(repo, true, &Default::default());
        Found { files, head: rev(repo, "HEAD").unwrap_or_default(), after }
    }

    fn changed(&self, repo: &Path) -> bool {
        *self != Found::of(repo, self.after)
    }
}

impl Direct {
    pub(crate) fn new(snap: DirectSnap) -> Direct {
        Direct { repo: snap.repo, branch: snap.branch, round: StdMutex::new(Round::All) }
    }

    /// As its record left it: in a turn that found the folder so (`found`), or with what it did last on the
    /// branch (`committed`), or not.
    pub(super) fn restored(snap: DirectSnap, found: Option<Found>, committed: bool) -> Direct {
        let round = match found {
            Some(found) => Round::From(found),
            None if committed => Round::Over,
            None => Round::All,
        };
        Direct { round: StdMutex::new(round), ..Direct::new(snap) }
    }

    /// A turn begins, after event `after` of the run: the folder as it finds it, when it is the first since the
    /// folder was the person's.
    fn turn_begins(&self, after: i64) -> Option<Found> {
        if *self.round.lock().unwrap() != Round::Over {
            return None;
        }
        let found = Found::of(&self.repo, after);
        let mut round = self.round.lock().unwrap();
        (*round == Round::Over).then(|| {
            *round = Round::From(found.clone());
            found
        })
    }

    /// Whether there may be anything to commit: nothing a turn after a delivery left as it found it.
    pub(super) fn touched(&self) -> bool {
        let round = self.round.lock().unwrap().clone();
        match round {
            Round::All => true,
            Round::Over => false,
            Round::From(found) => found.changed(&self.repo),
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
    /// All that run `run_id` did in the folder is on its branch, or it did nothing: the folder is the person's.
    pub(crate) fn folder_is_theirs(&self, run_id: &str, direct: &Direct) {
        *direct.round.lock().unwrap() = Round::Over;
        janus_base::config::logged(self.k.db.set_folder_found(run_id, None), "keeping that a turn is over");
    }

    /// The delivered runs a restart cut off in a turn in the person's folder (`turn_cut_off`).
    pub(super) fn recover_cut_off_turns(&self) -> Result<()> {
        for (run_id, found) in self.k.db.folders_found()? {
            janus_base::config::logged(
                self.turn_cut_off(&run_id, &found, CutOff::Restart),
                &format!("looking what run {run_id} left"),
            );
        }
        Ok(())
    }

    /// The round of run `run_id` was stopped: what its turn left in the person's folder (`turn_cut_off`).
    pub(super) fn round_cut_off(&self, run_id: &str) -> Result<()> {
        match self.k.db.folder_found(run_id)? {
            Some(found) => self.turn_cut_off(run_id, &found, CutOff::Stopped),
            None => Ok(()),
        }
    }

    /// A turn of delivered run `run_id` that found the folder like `found` was cut off. When the folder is as it was
    /// the turn is over; else the result says that not all there is committed, and the next turn goes on from
    /// `found` and commits it, whoever wrote it.
    fn turn_cut_off(&self, run_id: &str, found: &Found, by: CutOff) -> Result<()> {
        let since = self.k.db.events_of_kinds(run_id, &SAYS_WHERE)?;
        if since.iter().any(|e| e.seq > found.after && e.data.as_ref().is_some_and(|d| d["merge"].is_object())) {
            return Ok(());
        }
        let row = self.k.db.record(run_id)?.context("run not found")?;
        let Some(direct) = RecordSnapshot::of(&row.snapshot)?.direct else { return Ok(()) };
        let tree = Tree::of(&direct.repo, Some(&direct.repo));
        let left = tree.all_said(&tree.changed("HEAD"));
        if left.is_empty() || !found.changed(&direct.repo) {
            return self.k.db.set_folder_found(run_id, None);
        }
        let (l, n) = (self.k.run_lang(run_id), left.len());
        let note = match by {
            CutOff::Restart => tr!(
                l,
                "上一轮做到一半时 Janus 重启了，文件夹里有 {n} 个文件还没提交。\n你再说一句，那一轮做完就一起提交。",
                "Janus restarted in the middle of the last turn. Files not committed in the folder: {n}.\nSay anything more, and they are all committed when that turn is over."
            ),
            CutOff::Stopped => tr!(
                l,
                "上一轮做到一半时停下了，文件夹里有 {n} 个文件还没提交。\n你再说一句，那一轮做完就一起提交。",
                "The last round was stopped midway. Files not committed in the folder: {n}.\nSay anything more, and they are all committed when that turn is over."
            ),
        };
        let data = json!({
            "merge": { "state": MergeState::Blocked, "note": note }, "cutOff": true, "changed": left,
        });
        let text = "那一轮没做完，文件夹里还有没提交的";
        self.sessions.record(run_id, ev(EventKind::RunMergeHandedBack, Actor::Janus, text).data(data))?;
        Ok(())
    }

    /// Whether the last thing said of run `run_id`'s result is that it is on its branch, or that there is none. So
    /// it was before a turn that was cut off (`turn_cut_off`): once that turn is over with nothing left to commit,
    /// thrown away by the person say, the folder is theirs.
    pub(super) fn left_nothing(&self, run_id: &str) -> Result<bool> {
        Ok(self.k.db.events_of_kinds(run_id, &SAYS_WHERE)?.pop().is_some_and(|e| {
            e.kind() == EventKind::RunMerged
                || e.data.is_some_and(|d| {
                    let state = MergeState::of_delivery(&d);
                    d["cutOff"] == true || matches!(state, Some(MergeState::Merged | MergeState::Nothing))
                })
        }))
    }

    /// `run` is about to give a session a prompt (`Direct::turn_begins`, `merged_before_turn`).
    pub(super) fn turn_begins(&self, run: &Run) -> Before {
        if !run.commits() {
            return Box::pin(std::future::ready(()));
        }
        let (Some(run), Some(runs)) = (self.run(&run.hub.id), self.me.upgrade()) else {
            return Box::pin(std::future::ready(()));
        };
        Box::pin(async move {
            let begins = tokio::task::spawn_blocking(move || {
                runs.merged_before_turn(&run);
                let Some(direct) = &run.direct else { return };
                let id = run.hub.id.as_str();
                let kept = runs.k.db.max_seq(id).and_then(|after| match direct.turn_begins(after) {
                    Some(found) => runs.k.db.set_folder_found(id, Some(&found)),
                    None => Ok(()),
                });
                janus_base::config::logged(kept, "keeping how a turn found the folder");
            });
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

    /// It is delivered, and no subtask of a round after that runs.
    pub(super) fn delivered_and_idle(&self) -> bool {
        let st = self.hub.st.lock().unwrap();
        st.status == RecordStatus::Delivered && !st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running)
    }

    /// Whether its result is commits Janus puts on a branch: made in a copy and merged, or in the
    /// person's folder itself.
    pub fn commits(&self) -> bool {
        self.worktree.is_some() || self.direct.is_some()
    }
}
