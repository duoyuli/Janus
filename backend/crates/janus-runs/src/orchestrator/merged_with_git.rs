//! A result Janus did not bring to its branch, brought there with git: by the lead in a turn after a
//! delivery held it back, because the person asked for it, or by the person themselves. No tool says so,
//! so Janus reads it off the repository (`janus_model::worktrees::found_on`): as each such turn of the lead's
//! begins and ends, which tells who it was, and every minute (`Runs::merge_waiting`). What was left unresolved then
//! counts as let be. A run that changes the person's folder itself is in `committed_later`.

use super::merge::{accepted, came_data, the_branch};
use super::*;
use crate::store::RunsDb;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::dispatch::{Merged, MergedBy};
use janus_model::record::log::ev;
use janus_model::worktrees::{OnBranch, branches_with, found_on, go_on_from, just_made, rev};

/// How a result got to its branch.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Brought {
    /// Worked on in the person's folder, and committed there.
    Committed,
    /// From the run's copy, to the branch the run started on.
    Back,
    /// From the run's copy, to another branch the person asked for: theirs is as it was.
    Aside,
}

impl Runs {
    /// The commit on one of `branches` that has all that the run's copy has, with nothing recorded of it.
    pub(super) fn there_already(
        &self,
        run_id: &str,
        w: &WorktreeOf,
        base_ref: &str,
        branches: &[String],
    ) -> Result<Option<OnBranch>> {
        let copy = self.worktree_root(run_id);
        for branch in branches {
            let since = self.last_merged_to(run_id, branch)?.unwrap_or_else(|| base_ref.to_string());
            if let Some(there) = found_on(&w.repo, &copy, branch, &since)? {
                return Ok(Some(there));
            }
        }
        Ok(None)
    }

    /// Put on record that `by` brought the result of run `run_id` to its branch with git, when it is there: the
    /// branch it goes to, the one the person was on, or, when it was the lead, any other, since the person may have
    /// asked for one. The branch made for it, or the one the run started on when it went to another before, is where the
    /// next result goes too.
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_found
    fn find_merged(&self, run_id: &str, w: &WorktreeOf, base_ref: &str, by: Option<MergedBy>) -> Result<bool> {
        let copy = self.worktree_root(run_id);
        let _writing = self.worktree_writes.take();
        let (target, by_lead) = (self.merge_target(run_id, w)?, by == Some(MergedBy::Lead));
        let (moved, home) = (self.moved_on_since_merge(run_id, base_ref), w.branch.clone().filter(|b| *b != target));
        let branches = match home {
            _ if moved => branches_of(w, &target),
            // On its own branch already, and the person asked for it on theirs since.
            Some(home) if by_lead => vec![home],
            _ => return Ok(false),
        };
        let mut there = self.there_already(run_id, w, base_ref, &branches)?;
        if there.is_none() && by_lead && moved {
            there = self.there_already(run_id, w, base_ref, &branches_with(&copy, &target))?;
        }
        let Some(there) = there else { return Ok(false) };
        let goes_on = w.branch.as_ref() == Some(&there.branch) || just_made(&w.repo, &there.branch);
        if by_lead && there.branch != target && goes_on {
            self.record_merge_target(run_id, w, &there.branch, Actor::Lead)?;
        }
        let merged = Merged {
            branch: there.branch,
            result: there.result,
            onto: Some(there.onto),
            files: Some(there.files),
            commits: Some(there.commits),
            mixed: there.mixed,
            merge_commit: there.merge_commit,
            by,
            why: String::new(),
        };
        let how = if w.branch.as_ref() == Some(&merged.branch) { Brought::Back } else { Brought::Aside };
        self.record_merged(run_id, &w.repo, &merged, how)?;
        go_on_from(&copy, &merged.result)?;
        Ok(true)
    }

    /// `run.merged` for a result that is on a branch now, and `how` it got there.
    pub(super) fn record_merged(&self, run_id: &str, repo: &Path, merged: &Merged, how: Brought) -> Result<()> {
        let (at, branch, l) = (short_sha(&merged.result), &merged.branch, self.k.run_lang(run_id));
        let text = match merged.by {
            Some(MergedBy::Lead) if how == Brought::Committed => {
                format!("负责人把结果提交到了分支 {branch}（提交 {at}）")
            }
            Some(MergedBy::Lead) => format!("负责人把结果合并到了分支 {branch}（提交 {at}）"),
            _ => format!("结果已经在分支 {branch} 上（提交 {at}）"),
        };
        // Whole and the lead's, the commits are the run's own: its memory reads them as it does Janus's.
        let own = merged.by == Some(MergedBy::Lead) && !merged.mixed;
        let mut data = came_data(repo, merged, own);
        data["acceptedIssues"] = json!(accepted(&self.k.db.events(run_id, 0)?));
        data["note"] = {
            let place = the_branch(branch, l);
            json!(match how {
                Brought::Committed => {
                    tr!(l, "结果已经提交在{place}（提交 {at}）。", "The result is committed on {place} ({at}).")
                }
                Brought::Back =>
                    tr!(l, "结果已合并到{place}（提交 {at}）。", "The result is merged into {place} ({at})."),
                Brought::Aside => {
                    let look = janus_model::worktrees::look_at(branch);
                    tr!(
                        l,
                        "结果放到了新分支 {branch}（提交 {at}），你原来的分支和目录都没有动。在你的文件夹里用 {look} 查看。",
                        "The result is on the new branch {branch} ({at}); your own branch and folder were left as they were. To see it, run {look} in your folder."
                    )
                }
            })
        };
        let who = if merged.by == Some(MergedBy::Lead) { Actor::Lead } else { Actor::Janus };
        self.sessions.note(&self.registry, run_id, ev(EventKind::RunMerged, who, text).data(data))?;
        Ok(())
    }

    /// Who else than the lead brought a result there: the person, unless whatever dispatched the run could have.
    fn somebody(&self, run_id: &str) -> Option<MergedBy> {
        self.first_asked(run_id).is_none().then_some(MergedBy::Person)
    }

    /// A turn of the lead's after a delivery is over, and what it brought to a branch or committed is on record from
    /// here on, so that the run is not delivered once more for it.
    pub(crate) fn merged_in_turn(&self, run: &Run) {
        if !run.delivered_and_idle() {
            return;
        }
        let found = match (&run.worktree, &run.direct) {
            (Some(w), _) => self.find_merged(&run.hub.id, w, &run.base_ref, Some(MergedBy::Lead)).map(drop),
            (None, Some(_)) => self.committed_in_turn(&run.hub.id),
            (None, None) => Ok(()),
        };
        janus_base::config::logged(found, "looking whether the lead merged the result");
    }

    /// A turn is about to begin in delivered run `run`: what is on the branch by now is not the lead's doing.
    pub(super) fn merged_before_turn(&self, run: &Run) {
        let Some(w) = run.worktree.as_ref().filter(|_| run.delivered_and_idle()) else { return };
        let found = self.find_merged(&run.hub.id, w, &run.base_ref, self.somebody(&run.hub.id));
        janus_base::config::logged(found, "looking whether the result was merged");
    }

    /// Every minute: which results held back in a copy are on their branch since. `tips` is where the branches of each
    /// were at the last look: nothing is compared until one moves.
    pub(super) fn find_merged_held(&self, tips: &mut HashMap<String, String>) {
        let held = janus_base::config::logged(self.k.db.held_in_copies(), "reading the results held back");
        let Some(held) = held else { return };
        tips.retain(|id, _| held.contains(id));
        for id in &held {
            janus_base::config::logged(self.held_since(id, tips), &format!("looking if run {id} was merged"));
        }
    }

    fn held_since(&self, run_id: &str, tips: &mut HashMap<String, String>) -> Result<()> {
        if self.run(run_id).is_some_and(|r| r.in_hand()) {
            return Ok(());
        }
        let row = self.k.db.record(run_id)?.context("run not found")?;
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let Some(w) = WorktreeOf::of_snapshot(&snapshot) else { return Ok(()) };
        let tip = |b: &String| rev(&w.repo, &format!("refs/heads/{b}")).unwrap_or_default();
        let now = branches_of(&w, &self.merge_target(run_id, &w)?).iter().map(tip).collect::<Vec<_>>().join(" ");
        if tips.get(run_id) != Some(&now) {
            self.find_merged(run_id, &w, &snapshot.base_ref, self.somebody(run_id))?;
            tips.insert(run_id.to_string(), now);
        }
        Ok(())
    }
}

impl Runs {
    /// Where the run's result is, for the lead: the commit to look at before it is merged, whether that is up with the
    /// branch, and what else changes files in the person's folder. `None` where Janus commits nothing, or there is
    /// nothing yet.
    pub(crate) fn where_result_is(&self, run: &Run) -> Option<String> {
        let (l, id) = (run.hub.lang, run.hub.id.as_str());
        let target = janus_base::config::logged(self.run_merge_target(run), "reading where a run's result goes")?;
        let repo = run.worktree.as_ref().map(|w| &w.repo).or(run.direct.as_ref().map(|d| &d.repo))?;
        let last = janus_base::config::logged(self.last_merged(id), "reading a run's last merge").flatten();
        if !self.unbrought(run) {
            let at = last?;
            let at = short_sha(&at);
            return Some(tr!(l, "- 已经在分支 {target} 上（提交 {at}）", "- On branch {target} already ({at})"));
        }
        let copy = &run.hub.workdir;
        let left = janus_model::worktrees::uncommitted(run.worktree.as_ref().map_or(repo, |_| copy)).len();
        let left = match left {
            0 => String::new(),
            n => tr!(l, "，还有 {n} 个文件没提交", ", with {n} files not committed yet"),
        };
        let mut said = vec![];
        if run.worktree.is_some() {
            let head = janus_model::worktrees::head_of(copy).unwrap_or_default();
            let at = short_sha(&head);
            said.push(tr!(
                l,
                "- 还没合并，要合进分支 {target}。现在在工作目录的提交 {at}{left}",
                "- Not merged; it goes to branch {target}. It is at commit {at} of the working directory{left}"
            ));
            if let Some(tip) = rev(repo, &format!("refs/heads/{target}")) {
                let (n, tip) = (janus_model::worktrees::came(repo, &head, &tip).1.unwrap_or_default(), short_sha(&tip));
                said.push(match n {
                    0 => tr!(l, "- 已经跟上 {target} 的最新提交 {tip}", "- Up with {target}'s latest commit, {tip}"),
                    n => tr!(
                        l,
                        "- {target} 的最新提交是 {tip}，有 {n} 个提交这里还没有",
                        "- {target}'s latest commit is {tip}; {n} of its commits are not here yet"
                    ),
                });
            }
        } else {
            said.push(tr!(
                l,
                "- 还没提交到分支 {target}：改动在用户的文件夹里{left}",
                "- Not committed to branch {target}: the changes are in the user's folder{left}"
            ));
        }
        let folder = repo.display();
        said.push(match self.at_work_there(repo, id) {
            Some(other) => tr!(
                l,
                "- 「{other}」正在直接改用户的文件夹 {folder}：等它结束再合并或提交",
                "- “{other}” is changing the user's folder {folder} itself: wait until it is over before you merge or commit"
            ),
            None => tr!(
                l,
                "- 现在没有别的活在直接改用户的文件夹 {folder}",
                "- Nothing else changes the user's folder {folder} itself now"
            ),
        });
        Some(said.join("\n"))
    }
}

/// Where a result is looked for: the branch it goes to (`target`), and the one the person was on.
fn branches_of(w: &WorktreeOf, target: &str) -> Vec<String> {
    let mut branches = vec![target.to_string()];
    branches.extend(w.branch.clone().filter(|b| b != target));
    branches
}
