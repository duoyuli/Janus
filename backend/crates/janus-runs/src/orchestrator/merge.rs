//! Bringing a run's result back (`janus_model::worktrees::bring_back`): each time the run is
//! delivered, so what the run did is on the person's branch when they look at it, the way it would
//! be without a worktree; and when the person asks for a result a delivery did not bring
//! (`merge_asked`). Each records the commit it left (`data.result` of `run.merged`, with the
//! branch), where the next one to that branch starts from. Where it goes is the run's merge target:
//! the branch the person was on when the run started, or a new branch, by default the run's own
//! (`janus/<run>`). A run that changed the person's folder itself has its files committed there
//! instead (`commit_own`), and while one does, no other result goes into that folder: it waits and is
//! merged once that run is over (`merge_waiting`).

use super::*;

/// What one merge-back came to.
pub(super) struct MergedBack {
    /// Where it started: the run's start, or the result the one before left on this branch.
    pub(super) since: String,
    pub(super) branch: String,
    pub(super) back: janus_model::worktrees::BroughtBack,
}

/// What bringing the result back at a delivery came to.
pub enum DeliveryMerge {
    /// Nothing new since the last merge-back (or since the run started).
    Nothing,
    /// The result is on the branch now: what `run.merged` records. `set_aside` says where the
    /// person's uncommitted changes are when they could not go back after it.
    Merged { text: String, data: Value, set_aside: Option<SetAside> },
    /// The run changed the person's folder itself, and its files are a commit there now: what
    /// `run.merged` records, and what of it the person hears.
    Committed { text: String, data: Value, told: Told },
    /// The run changed the person's folder itself, `files` files, and nothing was committed.
    Uncommitted { why: NotCommitted, files: usize },
    /// This run, by its title, changes the person's folder itself: it is merged once that one is over.
    Waiting(String),
    /// Stopped on something that takes judgement (`janus_model::worktrees::Stop`): the lead deals with it
    /// in the worktree, asking the person where the choice is theirs; nothing changed on the
    /// person's side.
    HandBack(HandBack),
    /// Stopped on what nobody in the run can deal with (the worktree or the repository gone, git
    /// failing): the delivery says why.
    Failed(String),
    /// Not tried: the work since the last merge-back left something unfinished (what, in the
    /// person's words), so the result waits in the worktree until the person asks for it.
    Held(String),
}

/// What a commit in the person's folder took, and what it left there.
pub struct Told {
    /// How many files are in the commit.
    files: usize,
    /// Files somebody else changed meanwhile, not in it.
    others: Vec<String>,
    /// Submodules and repositories inside the run changed, no part of it.
    left_out: Vec<String>,
}

/// Why a result was not merged: run `0`, by its title, changes the folder of its branch itself.
#[derive(Debug)]
pub(super) struct WaitsFor(pub(super) String);

impl std::fmt::Display for WaitsFor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "任务「{}」正在直接改这个文件夹", self.0)
    }
}

impl std::error::Error for WaitsFor {}

impl DeliveryMerge {
    /// How the delivery reached the person's branch; `again` when the lead was already handed the
    /// same stop.
    pub(super) fn state(&self, again: bool) -> MergeState {
        match self {
            DeliveryMerge::Merged { .. } | DeliveryMerge::Committed { .. } => MergeState::Merged,
            DeliveryMerge::Waiting(_) => MergeState::Waiting,
            DeliveryMerge::Nothing => MergeState::Nothing,
            DeliveryMerge::HandBack(_) if again => MergeState::Conflict,
            DeliveryMerge::HandBack(_) => MergeState::Resolving,
            DeliveryMerge::Failed(_) | DeliveryMerge::Uncommitted { .. } => MergeState::Blocked,
            DeliveryMerge::Held(_) => MergeState::Held,
        }
    }
}

use super::lifecycle::round_subtasks;
use crate::store::RunsDb;
use crate::store::merge_backs::MergeBacksDb;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::run::status::MergeState;
use janus_model::run::unfinished::Unfinished;
use janus_model::worktrees::{
    BroughtBack, NotCommitted, SetAside, changed_between, check_new_branch, checked_out_at, commit_own, has_branch,
    moved_on, named, own_branch, rev,
};

/// A branch of the repository, as the person reads it in a message.
pub(super) fn on_branch(w: &WorktreeOf, branch: &str, l: Lang) -> String {
    tr!(l, "{} 的分支 {branch}", "branch {branch} of {}", w.repo.display())
}

/// Where a merge puts the result, as a delivery says it to the person: they know the folder.
pub(super) fn the_branch(branch: &str, l: Lang) -> String {
    tr!(l, "分支 {branch}", "branch {branch}")
}

/// What the run that works in `direct` has on its branch without Janus having put it there: its
/// files are among those the branch changed after `since`.
fn committed_there(direct: &Direct, since: String) -> Option<BroughtBack> {
    let result = rev(&direct.repo, &format!("refs/heads/{}", direct.branch))?;
    let any = changed_between(&direct.repo, &since, &result).iter().any(|f| direct.files().in_work(f));
    any.then_some(BroughtBack { result, onto: since, brought: false, set_aside: None })
}

/// What `run.merged` says and records of `back`, in the person's folder itself.
fn committed_event(direct: &Direct, back: &BroughtBack) -> (String, Value) {
    let (branch, at) = (&direct.branch, short_sha(&back.result));
    let text = match back.brought {
        true => format!("交付时把改动提交到分支 {branch}（提交 {at}）"),
        false => format!("改动已经在分支 {branch} 上（提交 {at}）"),
    };
    (text, merged_data(&direct.repo, branch, back))
}

fn none_of(files: usize, l: Lang) -> String {
    match files {
        1 => l.pick("所以没有提交", "so it is not committed").into(),
        n => tr!(l, "所以这 {n} 个文件都没提交", "so none of the {n} files is committed"),
    }
}

fn there_already(branch: &str, result: &str, l: Lang) -> String {
    let at = short_sha(result);
    tr!(l, "改动已经提交在 {branch} 上（提交 {at}）。", "The changes are committed on {branch} already ({at}).")
}

impl Runs {
    /// Where the run's result goes: the branch the person chose for it (`run.merge_target`), else
    /// the one they were on when it started, else the run's own new branch.
    /// A choice that cannot be read is an error: going on without it would put the result on a
    /// branch the person moved it away from.
    pub(super) fn merge_target(&self, run_id: &str, w: &WorktreeOf) -> Result<String> {
        let chosen = self.k.db.latest_event(run_id, EventKind::RunMergeTarget)?.and_then(|e| {
            let d = e.data?;
            d["branch"].as_str().map(str::to_owned)
        });
        Ok(chosen.or_else(|| w.branch.clone()).unwrap_or_else(|| own_branch(run_id)))
    }

    /// The person chooses where the run's result goes from its next merge-back on: the branch it
    /// started on, its own new branch, or a new branch by another name (`run.merge_target`). Any
    /// time, live or not.
    pub(super) fn set_merge_target(&self, run_id: &str, branch: &str) -> Result<()> {
        let row = self.k.db.record(run_id)?.context("run not found")?;
        let w = self.worktree_with_target(&row)?;
        if self.merge_target(run_id, &w)? == branch {
            return Ok(());
        }
        if w.branch.as_deref() != Some(branch) {
            self.may_go_on(run_id, &w, branch)?;
        }
        self.record_merge_target(run_id, &w, branch, Actor::User)?;
        self.tell_lead_target(run_id, &w, branch);
        Ok(())
    }

    /// The worktree of the run `row` records; a run without one has no branch to choose.
    fn worktree_with_target(&self, row: &RecordRow) -> Result<WorktreeOf> {
        WorktreeOf::of_snapshot(&RecordSnapshot::of(&row.snapshot)?).with_context(|| {
            self.k.language().pick(
                "这个任务不在 Git 仓库的独立副本里，没有合并目标",
                "This run does not work in its own copy of a Git repository, so its result goes to no branch",
            )
        })
    }

    /// Whether the run's result may go on `branch`, not the one the run started on: a branch it
    /// put its result on before, or one still to be made. Never another branch the person has.
    pub(super) fn may_go_on(&self, run_id: &str, w: &WorktreeOf, branch: &str) -> Result<()> {
        if self.made_branch(run_id, w, branch)? {
            return Ok(());
        }
        check_new_branch(&w.repo, branch).map_err(|refused| anyhow!(refused.text(self.k.language())))
    }

    /// Whether `branch` is there because the run put its result on it. Its own branch is named
    /// after the run, so it is the run's even when making it was cut off before it was recorded.
    fn made_branch(&self, run_id: &str, w: &WorktreeOf, branch: &str) -> Result<bool> {
        Ok(has_branch(&w.repo, branch)
            && w.branch.as_deref() != Some(branch)
            && (branch == own_branch(run_id) || self.last_merged_to(run_id, branch)?.is_some()))
    }

    pub(super) fn record_merge_target(&self, run_id: &str, w: &WorktreeOf, branch: &str, by: Actor) -> Result<()> {
        let text = if w.branch.as_deref() == Some(branch) {
            format!("结果改合并回分支 {branch}")
        } else {
            format!("结果改放到新分支 {branch}")
        };
        self.sessions.note(
            &self.registry,
            run_id,
            ev(EventKind::RunMergeTarget, by, text).data(json!({ "branch": branch })),
        )?;
        Ok(())
    }

    /// The lead's collaboration text says where the result goes and where to push: an open session
    /// hears of the change, a new one has it in
    /// its collaboration text.
    fn tell_lead_target(&self, run_id: &str, w: &WorktreeOf, branch: &str) {
        let Some(run) = self.run(run_id) else { return };
        self.tell_lead(&run, &merge_target_note(w, branch, run.hub.lang));
    }

    /// Put what the worktree has on `branch`, not the one the run started on, as a delivery would
    /// put it there: a branch made for it, or one the run made before. Nothing of the person's
    /// moves, their checkout included, and what stands in the way is an error with nothing done.
    pub(super) fn put_there(
        &self,
        run_id: &str,
        w: &WorktreeOf,
        base_ref: &str,
        goal: &str,
        branch: &str,
    ) -> Result<MergedBack> {
        let l = self.k.language();
        let _writing = self.worktree_writes.take();
        self.may_go_on(run_id, w, branch)?;
        if let Some(dir) = checked_out_at(&w.repo, branch) {
            let dir = dir.display();
            bail!(tr!(
                l,
                "分支 {branch} 现在检出在 {dir}，放上去会改那里的文件：换一个分支名",
                "Branch {branch} is checked out in {dir}, and putting the result there would change its files: choose another name"
            ));
        }
        if !self.moved_on_since_merge(run_id, base_ref) {
            bail!(match self.k.db.merge_backs_of(run_id)?.pop() {
                Some(last) => {
                    let at = last.branch;
                    tr!(
                        l,
                        "结果已经在分支 {at} 上，没有新的改动可放",
                        "The result is on branch {at} already; there is nothing new to put on another"
                    )
                }
                None => l
                    .pick(
                        "这个任务没有改动，没有结果可放",
                        "This run changed nothing; there is no result to put on a branch"
                    )
                    .into(),
            });
        }
        let since = self.last_merged_to(run_id, branch)?.unwrap_or_else(|| base_ref.to_string());
        let message = janus_model::run::merge::commit_message(goal, run_id);
        // What stops it here is said to the person as a refusal: no `Stop` for the lead to take up.
        let back = janus_model::worktrees::bring_back(&w.repo, &self.worktree_root(run_id), branch, &since, &message)
            .map_err(|err| anyhow!("{err:#}"))?;
        Ok(MergedBack { since, branch: branch.to_string(), back })
    }

    /// `merge_target` of a live run, the branch it commits to for one that changes the person's folder
    /// itself; empty where Janus commits nothing.
    pub fn run_merge_target(&self, run: &Run) -> Result<String> {
        Ok(match (&run.worktree, &run.direct) {
            (Some(w), _) => self.merge_target(&run.hub.id, w)?,
            (None, Some(direct)) => direct.branch.clone(),
            (None, None) => String::new(),
        })
    }

    /// Bring the result of the run in worktree `w` back to its merge target, committing what is
    /// not committed yet as `message`. A branch of the
    /// person's that is gone is not made again: the result goes to the run's own new branch from
    /// then on, on record (`run.merge_target`).
    pub(super) fn merge_back(&self, run_id: &str, w: &WorktreeOf, base_ref: &str, message: &str) -> Result<MergedBack> {
        self.merge_back_to(self.merge_target(run_id, w)?, run_id, w, base_ref, message)
    }

    /// `merge_back`, to `branch`: the run's merge target, or the one it becomes once this is done.
    pub(super) fn merge_back_to(
        &self,
        mut branch: String,
        run_id: &str,
        w: &WorktreeOf,
        base_ref: &str,
        message: &str,
    ) -> Result<MergedBack> {
        let _writing = self.worktree_writes.take();
        let own = own_branch(run_id);
        let there = has_branch(&w.repo, &branch);
        // One still to be made that somebody made meanwhile is not the run's to move.
        if there && w.branch.as_deref() != Some(branch.as_str()) && !self.made_branch(run_id, w, &branch)? {
            bail!(
                "没有合并：分支 {branch} 在你选定之后被建了出来，Janus 不改你已有的分支。换一个名字，或者合并回原来的分支。"
            );
        }
        let was_there = w.branch.as_deref() == Some(branch.as_str()) || self.last_merged_to(run_id, &branch)?.is_some();
        if branch != own && !there && was_there {
            let text = format!("分支 {branch} 已经不存在，结果改放到新分支 {own}");
            self.sessions.note(
                &self.registry,
                run_id,
                ev(EventKind::RunMergeTarget, Actor::Janus, text).data(json!({ "branch": own, "gone": branch })),
            )?;
            branch = own;
        }
        // The branch must still be where the run started, or where its last merge-back to it left
        // it, or have moved on from there.
        let since = self.last_merged_to(run_id, &branch)?.unwrap_or_else(|| base_ref.to_string());
        let root = self.worktree_root(run_id);
        // The files a run changes there itself would change under it. One that moves nothing goes on.
        if moved_on(&root, &since)
            && let Some(dir) = checked_out_at(&w.repo, &branch)
            && let Some(other) = self.direct_run_there(&dir, run_id)
        {
            return Err(WaitsFor(other).into());
        }
        let back = janus_model::worktrees::bring_back(&w.repo, &root, &branch, &since, message)?;
        Ok(MergedBack { since, branch, back })
    }

    /// The run is delivered: its result goes back to its branch now (see `DeliveryMerge`), unless
    /// the work since the last merge-back left something unfinished (`unfinished_to_bring`).
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_merge
    pub(super) fn bring_at_delivery(&self, run: &Run) -> Option<DeliveryMerge> {
        let held = || self.unfinished_to_bring(run).map(DeliveryMerge::Held);
        if let Some(w) = &run.worktree {
            return Some(held().unwrap_or_else(|| self.merge_at_delivery(&run.hub.id, w, &run.base_ref, &run.goal)));
        }
        let direct = run.direct.as_ref()?;
        Some(held().unwrap_or_else(|| self.commit_at_delivery(run, direct)))
    }

    /// Commit in the person's folder what `run` changed there itself, and nothing else
    /// (`commit_own`); nobody but the run's agents, done for now, is to have touched its files.
    // @project-doc docs/decisions/20261228-where_work_happens.md#own_files
    pub(super) fn commit_at_delivery(&self, run: &Run, direct: &Direct) -> DeliveryMerge {
        let _writing = self.worktree_writes.take();
        let done = match self.commit_now(run, direct) {
            // The files changed as they were being committed: whose that was is told by another look.
            Err(NotCommitted::Moved) => self.commit_now(run, direct),
            done => done,
        };
        done.unwrap_or_else(|why| DeliveryMerge::Uncommitted { why, files: direct.files().to_commit().0.len() })
    }

    fn commit_now(&self, run: &Run, direct: &Direct) -> Result<DeliveryMerge, NotCommitted> {
        let run_id = run.hub.id.as_str();
        self.look(run, true);
        if direct.lost() {
            return Err(NotCommitted::TooMany);
        }
        let failed = |err: anyhow::Error| NotCommitted::Git(format!("{err:#}"));
        let since = self.last_merged(run_id).map_err(failed)?.unwrap_or_else(|| run.base_ref.clone());
        let (files, shared) = direct.files().to_commit();
        if !shared.is_empty() {
            return Err(NotCommitted::Shared(shared));
        }
        let others = direct.files().others();
        let (back, left_out) = if files.is_empty() {
            // All of it was committed, by the lead or the person, or taken back.
            let Some(back) = committed_there(direct, since) else { return Ok(DeliveryMerge::Nothing) };
            (back, vec![])
        } else {
            let message = janus_model::run::merge::commit_message(&run.goal, run_id);
            let done = commit_own(&direct.repo, &direct.branch, &files, &message)?;
            (done.back, done.left_out)
        };
        let told = Told { files: files.len() - left_out.len(), others, left_out };
        let (text, mut data) = committed_event(direct, &back);
        if let Some(asked) = self.asked_unmerged(run_id) {
            data["asked"] = json!(asked);
        }
        Ok(DeliveryMerge::Committed { text, data, told })
    }

    /// The person, or the lead in a turn that delivered nothing, committed what delivered run `run_id`
    /// left uncommitted in their folder: it is on record as committed there. Told by the branch having
    /// moved on with the run's files, none of which is left changed.
    fn committed_since(&self, run_id: &str) -> Result<()> {
        let live = self.run(run_id);
        if live.as_ref().is_some_and(|r| r.in_hand()) {
            return Ok(());
        }
        let row = self.k.db.record(run_id)?.context("run not found")?;
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let Some(snap) = snapshot.direct else { return Ok(()) };
        let since = self.last_merged(run_id)?.unwrap_or(snapshot.base_ref);
        if rev(&snap.repo, &format!("refs/heads/{}", snap.branch)).is_none_or(|tip| tip == since) {
            return Ok(());
        }
        let restored;
        let direct = match live.as_ref().and_then(|r| r.direct.as_ref()) {
            Some(direct) => direct,
            None => {
                restored = Direct::restored(snap, &self.k.db.events(run_id, 0)?, false);
                &restored
            }
        };
        let left = janus_base::files::differing(&direct.repo).context("读取文件夹里的改动失败")?;
        if left.keys().any(|path| direct.files().in_work(path)) {
            return Ok(());
        }
        let Some(back) = committed_there(direct, since) else { return Ok(()) };
        let (text, mut data) = committed_event(direct, &back);
        data["note"] = json!(there_already(&direct.branch, &back.result, self.k.run_lang(run_id)));
        self.sessions.note(&self.registry, run_id, ev(EventKind::RunMerged, Actor::Janus, text).data(data))?;
        Ok(())
    }

    /// What the work not on the branch yet leaves unfinished, in the person's words: the subtasks
    /// worked on since the result was last brought back (or since the run started), as the board
    /// has them now, by the rule that colours a delivery (`Unfinished`). So a later turn that only
    /// answers a question does not bring back what an earlier delivery held, and work the lead
    /// redid, or cancelled saying why, no longer holds it; an open issue does, a known gap does not.
    /// `None` when nothing is left unfinished or there is nothing new to bring.
    fn unfinished_to_bring(&self, run: &Run) -> Option<String> {
        let run_id = run.hub.id.as_str();
        let new = match &run.worktree {
            Some(w) => {
                let last = janus_base::config::logged(
                    self.merge_target(run_id, w).and_then(|target| self.last_merged_to(run_id, &target)),
                    "reading the last merge-back to the run's branch",
                )
                .flatten();
                moved_on(&self.worktree_root(run_id), last.as_deref().unwrap_or(&run.base_ref))
            }
            None => run.direct.as_ref()?.files().worked(),
        };
        if !new {
            return None;
        }
        let since = self.last_brought_seq(run);
        // Unreadable, the work is brought back as before, and the log says why.
        let events =
            janus_base::config::logged(self.k.db.events(run_id, since), "reading the work since the last merge-back")?;
        let worked = round_subtasks(&events, since);
        let worked: Vec<SubtaskStatus> = {
            let st = run.hub.st.lock().unwrap();
            let work = |t: &&Subtask| t.def.critique.is_none() && worked.contains(t.def.id.as_str());
            st.subtasks.iter().filter(work).map(Subtask::status).collect()
        };
        let unfinished = Unfinished::from(worked, run.critiques.lock().unwrap().issues.open());
        unfinished.any().then(|| unfinished.words(run.hub.lang))
    }

    /// Whether the run's last delivery held its result off the branch and still stands as it was:
    /// the run's diff is the one it listed (`run_changes_name`) and the work since the last
    /// merge-back still leaves something unfinished (`unfinished_to_bring`), or whose the changes in the
    /// person's folder are still cannot be told. A turn after it that
    /// only talked has nothing new to deliver. Unknown, it does not stand.
    pub fn held_as_delivered(&self, run: &Run) -> bool {
        let Some(d) = janus_base::config::logged(
            self.k.db.latest_event(&run.hub.id, EventKind::RunDelivered),
            "reading the last delivery",
        )
        .flatten()
        .and_then(|e| e.data) else {
            return false;
        };
        let mixed = || run.direct.as_ref().is_some_and(|d| !d.files().to_commit().1.is_empty());
        let stands = match MergeState::of_delivery(&d) {
            Some(MergeState::Held) => self.unfinished_to_bring(run).is_some(),
            Some(MergeState::Blocked) => mixed(),
            _ => false,
        };
        if !stands {
            return false;
        }
        let listed = d["deliverables"].as_array().and_then(|all| {
            all.iter().find(|o| o["kind"] == OutputKind::RunChanges.as_str()).and_then(|o| o["name"].as_str())
        });
        let Some(listed) = listed else { return false };
        let (_, _, hash) = self.run_changes(run);
        listed == super::changes::run_changes_name(&hash)
    }

    /// The seq the work not on the run's branch yet starts after: its last merge-back to where its
    /// result goes now (`run.merged`), or the last time the person asked for it there
    /// (`run.merge_asked`): what was left unfinished by then holds nothing back,
    /// what comes after does. 0 before any. A result put on another branch is not on this one.
    pub(super) fn last_brought_seq(&self, run: &Run) -> i64 {
        let run_id = run.hub.id.as_str();
        let read = || -> Result<i64> {
            let target = self.run_merge_target(run)?;
            let kinds = [EventKind::RunMerged, EventKind::RunMergeAsked];
            let brought = self.k.db.events_of_kinds(run_id, &kinds)?.into_iter().rfind(|e| {
                e.kind() != EventKind::RunMerged || e.data.as_ref().is_some_and(|d| d["branch"] == target.as_str())
            });
            Ok(brought.map_or(0, |e| e.seq))
        };
        janus_base::config::logged(read(), "reading the last merge-back").unwrap_or(0)
    }

    /// Bring the result back at a delivery, committing what is not committed yet.
    pub(super) fn merge_at_delivery(&self, run_id: &str, w: &WorktreeOf, base_ref: &str, goal: &str) -> DeliveryMerge {
        match self.merge_back(run_id, w, base_ref, &janus_model::run::merge::commit_message(goal, run_id)) {
            Ok(m) if m.back.result == m.since => DeliveryMerge::Nothing,
            Ok(m) => {
                let (a, place) = (&m.back, on_branch(w, &m.branch, Lang::Zh));
                let set_aside = a.set_aside.clone();
                let text = if a.brought {
                    format!("交付时把结果合并到 {place}（提交 {}）{}", short_sha(&a.result), after(&set_aside))
                } else {
                    format!("{place} 已经包含这个任务的结果（提交 {}）", short_sha(&a.result))
                };
                let mut data = merged_data(&w.repo, &m.branch, a);
                // They asked for it since the last merge-back, and it goes with this delivery.
                if let Some(asked) = self.asked_unmerged(run_id) {
                    data["asked"] = json!(asked);
                }
                DeliveryMerge::Merged { text, data, set_aside }
            }
            Err(err) if err.is::<WaitsFor>() => {
                DeliveryMerge::Waiting(err.downcast::<WaitsFor>().map(|w| w.0).unwrap_or_default())
            }
            Err(err) => match merge_handback(&err, MergeAt::Delivery, self.k.run_lang(run_id)) {
                Some(hand) => DeliveryMerge::HandBack(hand),
                None => DeliveryMerge::Failed(format!("{err:#}")),
            },
        }
    }

    /// What a delivery says about where its result is, after `merge_at_delivery`; `again` when the
    /// lead was already handed the same stop and its turn left it as it was. A result that is on no
    /// branch says so in the first line, and what happens next in the second (`Review::merge_note`).
    pub(super) fn delivery_note(&self, run_id: &str, w: &WorktreeOf, merge: &DeliveryMerge, again: bool) -> String {
        let target = janus_base::config::logged(self.merge_target(run_id, w), "reading where a delivery went");
        let l = self.k.run_lang(run_id);
        let place = the_branch(&target.or_else(|| w.branch.clone()).unwrap_or_else(|| own_branch(run_id)), l);
        match merge {
            DeliveryMerge::Merged { data, set_aside, .. } => {
                let at = short_sha(data["result"].as_str().unwrap_or_default());
                let merged = tr!(l, "结果已合并到{place}（提交 {at}）。", "The result is merged into {place} ({at}).");
                match set_aside {
                    Some(s) => format!("{merged}{}{}", l.pick("", " "), s.words(l)),
                    None => merged,
                }
            }
            DeliveryMerge::Nothing => {
                match janus_base::config::logged(
                    self.last_merged(run_id),
                    &format!("reading run {run_id}'s last merge"),
                )
                .flatten()
                {
                    Some(result) => tr!(
                        l,
                        "结果已在{place}（提交 {}），没有新的改动。",
                        "The result is already on {place} ({}); nothing new to merge.",
                        short_sha(&result)
                    ),
                    None => {
                        tr!(
                            l,
                            "这个任务没有改动，不用合并到{place}。",
                            "This run changed nothing; {place} is as it was."
                        )
                    }
                }
            }
            DeliveryMerge::HandBack(h) if again => tr!(
                l,
                "{}\n负责人这一轮之后仍是这样，你的目录和分支都没有动：在对话里告诉负责人怎么处理。",
                "{}\nIt is still so after the lead's turn; your folder and branch were left as they were. Tell the lead in the conversation what to do.",
                h.why
            ),
            DeliveryMerge::HandBack(h) => {
                tr!(
                    l,
                    "{}\n你的目录和分支都没有动：负责人正在处理，需要你决定时会在对话里问你，处理完再次交付并合并。",
                    "{}\nYour folder and branch were left as they were. The lead is on it; it asks you in the conversation when a decision is yours, then delivers and merges again.",
                    h.why
                )
            }
            DeliveryMerge::Waiting(other) => tr!(
                l,
                "结果还没合并进{place}：任务「{other}」正在直接改这个文件夹。\n等它结束，Janus 就自动合并。",
                "The result is not merged into {place} yet: “{other}” is changing this folder itself.\nJanus merges it once that run is over."
            ),
            DeliveryMerge::Failed(err) => err.clone(),
            // Made only of a run in the person's folder itself (`direct_note`).
            DeliveryMerge::Committed { text, .. } => text.clone(),
            DeliveryMerge::Uncommitted { why, .. } => why.words(l),
            DeliveryMerge::Held(what) => {
                tr!(
                    l,
                    "结果还没合并进{place}：{what}。\n看过后在对话里说一声就合并，要改也直接说。",
                    "The result is not merged into {place} yet: {what}.\nAfter a look, say so in the conversation to have it merged, or say what to change."
                )
            }
        }
    }

    /// What a delivery of a run that changes the person's folder itself says of its changes, a line
    /// each, as `delivery_note` does for one in a copy.
    pub(super) fn direct_note(&self, run: &Run, direct: &Direct, merge: &DeliveryMerge) -> String {
        let l = run.hub.lang;
        let b = &direct.branch;
        let left = l.pick("改动在文件夹里，还没提交", "The changes are in the folder, not committed yet");
        match merge {
            DeliveryMerge::Committed { data, told, .. } => {
                let result = data["result"].as_str().unwrap_or_default();
                if !data["commit"].is_string() {
                    return there_already(b, result, l);
                }
                let (at, n) = (short_sha(result), told.files);
                let mut lines = vec![tr!(
                    l,
                    "已提交到 {b}（提交 {at}），只含这个任务改的 {n} 个文件。",
                    "Committed to {b} ({at}), with only what this run changed: {n} files."
                )];
                if !told.others.is_empty() {
                    let others = named(&told.others, l);
                    lines.push(tr!(
                        l,
                        "你同时在改的 {others} 没有放进去，还是没提交的样子。",
                        "What you were changing yourself is not in it and still uncommitted: {others}."
                    ));
                }
                if !told.left_out.is_empty() {
                    let inside = named(&told.left_out, l);
                    lines.push(tr!(
                        l,
                        "子模块和里面的仓库没有提交，要在它们里面单独提交：{inside}。",
                        "Submodules and repositories inside were not committed; commit inside them: {inside}."
                    ));
                }
                lines.join("\n")
            }
            DeliveryMerge::Held(what) => tr!(
                l,
                "{left}\n{what}，所以先不提交。\n看过后在对话里说一声就提交，要改也直接说。",
                "{left}\nNot yet, because of what is unfinished: {what}.\nAfter a look, say so in the conversation to have them committed, or say what to change."
            ),
            DeliveryMerge::Uncommitted { why: NotCommitted::Shared(shared), files: n } => {
                let (shared, none) = (named(shared, l), none_of(*n, l));
                tr!(
                    l,
                    "{left}\n你可能也在改 {shared}，分不清哪些是你的，{none}。\n在对话里说「连我的一起提交」，或者你自己提交。",
                    "{left}\nYou may have changed {shared} too, and whose changes are whose cannot be told, {none}.\nSay “commit mine too” in the conversation, or commit them yourself."
                )
            }
            DeliveryMerge::Uncommitted { why, files: n } => {
                let (why, none) = (why.words(l), none_of(*n, l));
                tr!(
                    l,
                    "{left}\n{why}，{none}。\n处理好以后在对话里说一声就提交，或者你自己提交。",
                    "{left}\nNot committed: {why}.\nOnce that is settled, say so in the conversation to have them committed, or commit them yourself."
                )
            }
            // The rest are made only of a run in a copy.
            DeliveryMerge::Nothing
            | DeliveryMerge::Merged { .. }
            | DeliveryMerge::Waiting(_)
            | DeliveryMerge::Failed(_)
            | DeliveryMerge::HandBack(_) => {
                tr!(l, "没有新的改动要提交到 {b}。", "There is nothing new to commit to {b}.")
            }
        }
    }

    /// Bring the results that wait for a run to leave the person's folder (`MergeState::Waiting`),
    /// in the background: called when one may have left it.
    pub(super) fn merge_waiting_soon(&self) {
        let Some(runs) = self.me.upgrade() else { return };
        tokio::spawn(async move { runs.merge_waiting().await });
    }

    /// Bring each result that waits for a run to leave the person's folder, the one waiting longest
    /// first; one that still has to goes on waiting. And see which results left uncommitted in the
    /// person's folder were committed since (`committed_since`). Also called every minute: a run stopped after a
    /// restart, or a turn that ended with nothing to deliver, tells nobody.
    // @project-doc docs/decisions/20261228-where_work_happens.md#other_branch
    pub async fn merge_waiting(self: &Arc<Self>) {
        let _one = self.merging.lock().await;
        let waiting = janus_base::config::logged(self.k.db.merges_waiting(), "reading the results that wait");
        for id in waiting.unwrap_or_default() {
            janus_base::config::logged(self.merge_waited(&id).await, &format!("merging run {id}, which waited"));
        }
        let runs = self.clone();
        let looked = tokio::task::spawn_blocking(move || {
            let left = janus_base::config::logged(runs.k.db.uncommitted_runs(), "reading the runs left uncommitted");
            for id in left.unwrap_or_default() {
                janus_base::config::logged(runs.committed_since(&id), &format!("looking if run {id} was committed"));
            }
        });
        janus_base::config::logged(looked.await.map_err(Into::into), "looking at the runs left uncommitted");
    }

    async fn merge_waited(self: &Arc<Self>, run_id: &str) -> Result<()> {
        // At work again, it is delivered again.
        if self.run(run_id).is_some_and(|r| r.in_hand()) {
            return Ok(());
        }
        let row = self.k.db.record(run_id)?.context("run not found")?;
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let Some(w) = WorktreeOf::of_snapshot(&snapshot) else { return Ok(()) };
        let (runs, id, of) = (self.clone(), run_id.to_string(), w.clone());
        let merge =
            tokio::task::spawn_blocking(move || runs.merge_at_delivery(&id, &of, &snapshot.base_ref, &row.goal))
                .await?;
        let note = self.delivery_note(run_id, &w, &merge, false);
        let state = merge.state(false);
        match merge {
            DeliveryMerge::Waiting(_) => {}
            DeliveryMerge::Merged { text, mut data, .. } => {
                data["note"] = json!(note);
                self.sessions.note(&self.registry, run_id, ev(EventKind::RunMerged, Actor::Janus, text).data(data))?;
            }
            DeliveryMerge::HandBack(hand) => {
                let run = self.resume_run(run_id).await?;
                self.hand_merge_to_lead(&run, &hand, Some(json!({ "state": state, "note": note })))?;
            }
            DeliveryMerge::Nothing
            | DeliveryMerge::Failed(_)
            | DeliveryMerge::Held(_)
            | DeliveryMerge::Uncommitted { .. }
            | DeliveryMerge::Committed { .. } => {
                let e = ev(EventKind::RunMergeHandedBack, Actor::Janus, note.clone());
                let data = json!({ "merge": { "state": state, "note": note } });
                self.sessions.note(&self.registry, run_id, e.data(data))?;
            }
        }
        Ok(())
    }

    /// Whether `run` has work that is on no branch yet: in its worktree (`moved_on_since_merge`), or in
    /// the person's folder it changes itself.
    pub fn unbrought(&self, run: &Run) -> bool {
        match (&run.worktree, &run.direct) {
            (Some(_), _) => self.moved_on_since_merge(&run.hub.id, &run.base_ref),
            (None, Some(direct)) => {
                self.look(run, false);
                direct.files().worked()
            }
            (None, None) => false,
        }
    }

    /// Whether the worktree of run `run_id` has work its last merge-back (or, before any, the
    /// run's start `base_ref`) does not (`janus_model::worktrees::moved_on`): files changed, or commits
    /// made after it.
    pub fn moved_on_since_merge(&self, run_id: &str, base_ref: &str) -> bool {
        let last = janus_base::config::logged(self.last_merged(run_id), &format!("reading run {run_id}'s last merge"))
            .flatten();
        moved_on(&self.worktree_root(run_id), last.as_deref().unwrap_or(base_ref))
    }

    /// Whether a delivery, or a merge the person asked for, put run `run_id`'s result on their branch or
    /// in their folder: where Janus commits it (`commits`, see `Run::commits`), a merge-back on record;
    /// elsewhere, any delivery, the run working in the folder itself. A delivery held off the branch, or one that
    /// could not merge, put nothing there. Unreadable, it counts as brought.
    pub fn result_brought(&self, run_id: &str, commits: bool) -> bool {
        match commits {
            true => janus_base::config::logged(self.k.db.merge_backs_of(run_id), "reading a run's merge-backs")
                .is_none_or(|m| !m.is_empty()),
            false => self.last_delivery_seq(run_id) > 0,
        }
    }

    /// The commit holding the run's result as last brought back, its `data.result` (`run.merged`).
    pub(super) fn last_merged(&self, run_id: &str) -> Result<Option<String>> {
        Ok(self.k.db.merge_backs_of(run_id)?.pop().map(|m| m.result))
    }

    /// `last_merged`, to `branch` alone: where the next merge-back to it starts.
    pub(super) fn last_merged_to(&self, run_id: &str, branch: &str) -> Result<Option<String>> {
        Ok(self.k.db.merge_backs_of(run_id)?.into_iter().rfind(|m| m.branch == branch).map(|m| m.result))
    }

    /// Where the run's own changes in its worktree start, for the diff of the whole run: past the
    /// last merge-back, and past the commits of the branch the worktree took in
    /// (`janus_model::worktrees::fork_point`). In the person's folder, its last commit there or its start.
    pub(super) fn run_changes_from(&self, run: &Run) -> String {
        match &run.worktree {
            Some(w) => self.changes_from(&run.hub.id, w, &run.base_ref),
            None => janus_base::config::logged(self.last_merged(&run.hub.id), "reading a run's last commit")
                .flatten()
                .unwrap_or_else(|| run.base_ref.clone()),
        }
    }

    pub(super) fn changes_from(&self, run_id: &str, w: &WorktreeOf, base_ref: &str) -> String {
        // Unreadable, the changes are counted from the run's start, and the log says why.
        let since = janus_base::config::logged(self.last_merged(run_id), &format!("reading run {run_id}'s last merge"))
            .flatten()
            .unwrap_or_else(|| base_ref.to_string());
        // Without the target the round's changes are counted from where the run started.
        let Some(target) = janus_base::config::logged(self.merge_target(run_id, w), "reading where a run's changes go")
        else {
            return since;
        };
        janus_model::worktrees::fork_point(&self.worktree_root(run_id), &target, &since)
    }

    /// The files `run` changed that are on no branch yet (`unmerged_files`), its own only where others
    /// change files too.
    pub(super) fn unbrought_files(&self, run: &Run) -> Vec<String> {
        match &run.worktree {
            Some(w) => self.unmerged_files(&run.hub.id, w, &run.base_ref),
            None => {
                let changed = run.own(run.tree.changed(&self.run_changes_from(run)));
                changed.iter().map(|p| p.as_str().to_string()).collect()
            }
        }
    }

    /// The files the run in worktree `w` changed that are not back on its source yet, committed or
    /// not: what the next delivery brings, listed with it as this round's changes.
    pub(super) fn unmerged_files(&self, run_id: &str, w: &WorktreeOf, base_ref: &str) -> Vec<String> {
        let root = self.worktree_root(run_id);
        let from = self.changes_from(run_id, w, base_ref);
        Tree::of(&root, Some(&root)).changed(&from).iter().map(|p| p.as_str().to_string()).collect()
    }
}

/// A merge-back's text goes on with what the person hears when their uncommitted changes, set
/// aside for it, could not go back (`janus_model::worktrees::SetAside`).
pub(super) fn after(set_aside: &Option<SetAside>) -> String {
    set_aside.as_ref().map(|s| format!("。{}", s.words(Lang::Zh))).unwrap_or_default()
}

/// What a merge-back records: where it went, what it brought (`commit`, `null` when the source had
/// it already), the commit holding the result (`result`) and where the run's commits on the branch
/// start (`onto`, see `janus_model::worktrees::BroughtBack`).
pub(super) fn merged_data(repo: &Path, branch: &str, a: &BroughtBack) -> Value {
    json!({ "repo": repo, "branch": branch, "commit": a.brought.then_some(&a.result), "result": a.result, "onto": a.onto })
}
