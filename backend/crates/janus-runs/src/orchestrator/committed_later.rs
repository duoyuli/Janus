//! What a delivery left uncommitted in the person's folder, and somebody commits later: the person, or
//! the lead in a turn that delivered nothing. Nobody says so, so every minute the branches are looked at
//! (`Runs::merge_waiting`). A result the person threw away waits for ever, since a stash or another
//! branch may still bring it: each run's last look is remembered, and while nothing moved a minute costs
//! one question to git for each branch, however many runs left something there.

use super::merged_with_git::Brought;
use super::*;
use crate::store::{LeftThere, RunsDb};
use janus_kernel::records::RecordsDb;
use janus_model::dispatch::{Merged, MergedBy};
use janus_model::worktrees::{came, changed_between, rev};
use std::collections::{BTreeMap, BTreeSet};
use std::time::SystemTime;

/// What the last pass found of the results that are on no branch.
#[derive(Default)]
pub struct LastLook {
    /// Of those left uncommitted in the person's folder.
    pub in_folders: HashMap<String, Looked>,
    /// Where the branches of those held back in a copy were (`merged_with_git`).
    pub tips: HashMap<String, String>,
}

/// What was found of a run at the last look at its branch.
pub struct Looked {
    /// The run's last event then: one more, and it is all read again.
    upto: i64,
    /// Where its own changes start: its last commit, or its start.
    since: String,
    /// The files its delivery listed.
    files: BTreeSet<String>,
    /// The commit its branch was at.
    tip: String,
    /// The branch had changed some of its files since `since`.
    there: bool,
    /// Those still changed in the folder then, when some were on the branch; `None`: git could not tell.
    left: Option<BTreeMap<String, Stamp>>,
}

/// When a file was last written, and its size; `None` for one that is gone.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(repo: &Path, file: &str) -> Stamp {
    let meta = std::fs::symlink_metadata(repo.join(file)).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

impl Looked {
    /// Whether nothing moved since that could make it committed: its branch is still at `tip`, and the files that
    /// were still changed in `repo` are as they were.
    fn holds(&self, repo: &Path, tip: &str) -> bool {
        self.tip == tip && self.left.iter().flatten().all(|(file, was)| stamp(repo, file) == *was)
    }
}

/// What git said in one pass, asked once for all runs of a branch or a folder.
#[derive(Default)]
struct Asked {
    tips: HashMap<(PathBuf, String), Option<String>>,
    between: HashMap<(PathBuf, String, String), Vec<String>>,
    changed: HashMap<PathBuf, Option<BTreeSet<String>>>,
}

impl Asked {
    fn tip(&mut self, repo: &Path, branch: &str) -> Option<String> {
        let ask = || rev(repo, &format!("refs/heads/{branch}"));
        self.tips.entry((repo.to_path_buf(), branch.to_string())).or_insert_with(ask).clone()
    }

    fn between(&mut self, repo: &Path, from: &str, to: &str) -> &[String] {
        let key = (repo.to_path_buf(), from.to_string(), to.to_string());
        self.between.entry(key).or_insert_with(|| changed_between(repo, from, to))
    }

    fn changed(&mut self, repo: &Path) -> Option<&BTreeSet<String>> {
        let ask = || Some(janus_base::git::each_change(repo).ok()?.into_iter().collect());
        self.changed.entry(repo.to_path_buf()).or_insert_with(ask).as_ref()
    }
}

impl Runs {
    /// Put on record which results left uncommitted in the person's folder were committed since;
    /// `looked` is what the last pass found.
    pub(super) fn find_committed(&self, looked: &mut HashMap<String, Looked>) {
        let left = janus_base::config::logged(self.k.db.uncommitted_runs(), "reading the runs left uncommitted");
        let Some(left) = left else { return };
        let ids: HashSet<&str> = left.iter().map(|run| run.id.as_str()).collect();
        looked.retain(|id, _| ids.contains(id.as_str()));
        let mut asked = Asked::default();
        for run in &left {
            if self.run(&run.id).is_some_and(|r| r.in_hand()) {
                continue;
            }
            let doing = format!("looking if run {} was committed", run.id);
            janus_base::config::logged(self.committed_since(run, looked, &mut asked, None), &doing);
        }
    }

    /// `find_committed` for run `run_id` alone, as a turn of its lead's ends that may have committed it.
    pub(super) fn committed_in_turn(&self, run_id: &str) -> Result<()> {
        let Some(left) = self.k.db.uncommitted_runs()?.into_iter().find(|run| run.id == run_id) else {
            return Ok(());
        };
        self.committed_since(&left, &mut HashMap::new(), &mut Asked::default(), Some(MergedBy::Lead))
    }

    /// Told by the branch having moved on with the run's files, none of which is left changed; `by` is who did it, when
    /// that is known.
    fn committed_since(
        &self,
        run: &LeftThere,
        looked: &mut HashMap<String, Looked>,
        asked: &mut Asked,
        by: Option<MergedBy>,
    ) -> Result<()> {
        let (repo, branch) = (&run.direct.repo, &run.direct.branch);
        let Some(tip) = asked.tip(repo, branch) else { return Ok(()) };
        let mut look = match looked.remove(&run.id).filter(|l| l.upto == run.last) {
            Some(l) if l.holds(repo, &tip) => {
                looked.insert(run.id.clone(), l);
                return Ok(());
            }
            Some(l) => l,
            None => self.first_look(run)?,
        };
        if look.tip != tip {
            // What was not on the branch at the last look can only have come after it.
            let from = if look.there { &look.since } else { &look.tip };
            look.there = asked.between(repo, from, &tip).iter().any(|f| look.files.contains(f));
            look.tip = tip;
        }
        look.left = match look.there {
            true => asked
                .changed(repo)
                .map(|all| look.files.intersection(all).map(|f| (f.clone(), stamp(repo, f))).collect()),
            false => None,
        };
        if !look.there || look.left.as_ref().is_none_or(|left| !left.is_empty()) {
            looked.insert(run.id.clone(), look);
            return Ok(());
        }
        let (files, commits) = came(repo, &look.since, &look.tip);
        let merged = Merged {
            branch: branch.clone(),
            result: look.tip,
            onto: Some(look.since),
            files: Some(files),
            commits,
            // Others may have committed there too.
            mixed: commits != Some(1),
            by,
            ..Merged::default()
        };
        self.record_merged(&run.id, repo, &merged, Brought::Committed)?;
        let (live, stored) = (self.run(&run.id), Direct::new(run.direct.clone()));
        self.folder_is_theirs(&run.id, live.as_ref().and_then(|r| r.direct.as_ref()).unwrap_or(&stored));
        Ok(())
    }

    /// `run` as before any look: its files are those its last delivery listed, or a turn cut off after it left there.
    fn first_look(&self, run: &LeftThere) -> Result<Looked> {
        let since = match self.last_merged(&run.id)? {
            Some(result) => result,
            None => {
                let row = self.k.db.record(&run.id)?.context("run not found")?;
                RecordSnapshot::of(&row.snapshot)?.base_ref
            }
        };
        let kinds = [EventKind::RunDelivered, EventKind::RunMergeHandedBack];
        let listed = self.k.db.events_of_kinds(&run.id, &kinds)?.into_iter().rev();
        let listed = listed.filter_map(|e| e.data).find(|d| d["changed"].is_array()).unwrap_or_default();
        let files = listed["changed"].as_array().into_iter().flatten();
        let files = files.filter_map(|f| f.as_str().map(str::to_owned)).collect();
        Ok(Looked { upto: run.last, tip: since.clone(), since, files, there: false, left: None })
    }
}
