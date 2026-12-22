//! Bringing a run's result back (`janus_model::worktrees::accept`): each time the run is delivered, so
//! what the run did is on the person's branch when they look at it, the way it would be without a
//! worktree; and when the person accepts a delivery that could not bring it. Each records the
//! commit it left (`data.result` of `run.merged` or `run.accepted`, with the branch), where the
//! next one to that branch starts from. Where it goes is the run's merge target: the branch the
//! person was on when the run started, or a new branch, by default the run's own (`janus/<run>`).
//! The person can also put a delivered result on a new branch at once (`put_on_branch`).

use super::*;

/// What one merge-back came to.
pub(super) struct MergedBack {
    /// Where it started: the run's start, or the result the one before left on this branch.
    pub(super) since: String,
    pub(super) branch: String,
    pub(super) accepted: janus_model::worktrees::Accepted,
}

/// What bringing the result back at a delivery came to.
pub enum DeliveryMerge {
    /// Nothing new since the last merge-back (or since the run started).
    Nothing,
    /// The result is on the branch now: what `run.merged` records. `set_aside` says where the
    /// person's uncommitted changes are when they could not go back after it.
    Merged { text: String, data: Value, set_aside: Option<SetAside> },
    /// Stopped on something that takes judgement (`janus_model::worktrees::Stop`): the lead deals with it
    /// in the worktree, asking the person where the choice is theirs; nothing changed on the
    /// person's side.
    HandBack(HandBack),
    /// Stopped on what nobody in the run can deal with (the worktree or the repository gone, git
    /// failing): the delivery says why.
    Failed(String),
    /// Not tried: the work since the last merge-back left something unfinished (what, in the
    /// person's words), so the result waits in the worktree until the person accepts it.
    Held(String),
}

impl DeliveryMerge {
    /// How the delivery reached the person's branch; `again` when the lead was already handed the
    /// same stop.
    pub(super) fn state(&self, again: bool) -> MergeState {
        match self {
            DeliveryMerge::Merged { .. } => MergeState::Merged,
            DeliveryMerge::Nothing => MergeState::Nothing,
            DeliveryMerge::HandBack(_) if again => MergeState::Conflict,
            DeliveryMerge::HandBack(_) => MergeState::Resolving,
            DeliveryMerge::Failed(_) => MergeState::Blocked,
            DeliveryMerge::Held(_) => MergeState::Held,
        }
    }
}

use super::lifecycle::round_subtasks;
use crate::store::merge_backs::MergeBacksDb;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::run::ops::GoalFacts;
use janus_model::run::status::MergeState;
use janus_model::run::unfinished::Unfinished;
use janus_model::worktrees::{SetAside, check_new_branch, checked_out_at, has_branch, look_at, own_branch};

/// A branch of the repository, as the person reads it in a message.
pub(super) fn on_branch(w: &WorktreeOf, branch: &str, l: Lang) -> String {
    tr!(l, "{} 的分支 {branch}", "branch {branch} of {}", w.repo.display())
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
        self.tell_lead_target(run_id, &w, branch, false);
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
    /// hears of the change (`put`: this delivery's result is there already), a new one has it in
    /// its collaboration text.
    fn tell_lead_target(&self, run_id: &str, w: &WorktreeOf, branch: &str, put: bool) {
        let Some(run) = self.run(run_id) else { return };
        self.tell_lead(&run, &merge_target_note(w, branch, put, run.hub.lang));
    }

    /// The person puts a delivered result that is on no branch (held for unfinished work, or
    /// stopped by a conflict) on a new branch now, instead of accepting it or sending it back:
    /// what the worktree has goes on `branch` as a delivery would put it there (`run.merged`, by
    /// the person), and later deliveries go there too. The delivery still waits for acceptance.
    /// Nothing of the person's moves, their checkout included, and what stands in the way is a
    /// refusal with nothing recorded.
    pub(super) async fn put_on_branch(&self, run_id: &str, branch: &str) -> Result<(), Refused> {
        // No message brings the run back halfway through.
        let _turn = self.registry.revival().await;
        let Some(row) = self.k.db.record(run_id)? else { return Err(Refused::NotFound) };
        let facts = match self.run(run_id) {
            Some(run) => self.live_facts(&run),
            None => self.stored_goal_facts(&row),
        };
        facts.gate()?;
        let w = self.worktree_with_target(&row)?;
        Ok(self.put_result(run_id, &row, &w, &facts, branch)?)
    }

    fn put_result(&self, run_id: &str, row: &RecordRow, w: &WorktreeOf, facts: &GoalFacts, branch: &str) -> Result<()> {
        let l = self.k.language();
        if facts.status != RecordStatus::Delivered {
            bail!(l.pick(
                "只有交付了、等你验收的任务能现在就放到新分支；还在做的先选好去向，交付时放过去",
                "Only a delivered run that waits for your acceptance can go on a new branch now; for one still at work choose where its result goes, and its delivery puts it there",
            ));
        }
        if facts.lead_busy {
            bail!(l.pick(
                "负责人这一轮还没结束，等它结束再放到新分支",
                "The lead is still in a turn; put the result on a new branch once it ends",
            ));
        }
        if w.branch.as_deref() == Some(branch) {
            bail!(tr!(
                l,
                "{branch} 是任务开始时的分支，不是新分支：要放回那里，验收这次交付",
                "{branch} is the branch the run started on, not a new one: accept the delivery to put the result there"
            ));
        }
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let m = self.put_there(run_id, w, &snapshot.base_ref, row.goal.as_str(), branch)?;
        let changed = self.merge_target(run_id, w)? != branch;
        if changed {
            self.record_merge_target(run_id, w, branch, Actor::User)?;
        }
        let at = short_sha(&m.accepted.result);
        let (place, repo, look) = (on_branch(w, branch, Lang::Zh), w.repo.display(), look_at(branch));
        let lang = self.k.run_lang(run_id);
        let mut data = merged_data(w, &m);
        data["note"] = json!(tr!(
            lang,
            "你把结果放到了新分支 {branch}（提交 {at}），你原来的分支和目录都没有动。在 {repo} 里用 {look} 查看。",
            "You put the result on the new branch {branch} ({at}); your own branch and folder were left as they were. To see it, run {look} in {repo}."
        ));
        let text = format!("用户把结果放到 {place}（提交 {at}）");
        self.sessions.note(&self.registry, run_id, ev(EventKind::RunMerged, Actor::User, text).data(data))?;
        if changed {
            self.tell_lead_target(run_id, w, branch, true);
        }
        Ok(())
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
        let accepted =
            janus_model::worktrees::accept(&w.repo, &self.worktree_root(run_id), branch, &since, &message, false)
                .map_err(|err| anyhow!("{err:#}"))?;
        Ok(MergedBack { since, branch: branch.to_string(), accepted })
    }

    /// `merge_target` of a live run; empty for one outside a worktree.
    pub fn run_merge_target(&self, run: &Run) -> Result<String> {
        Ok(match &run.worktree {
            Some(w) => self.merge_target(&run.hub.id, w)?,
            None => String::new(),
        })
    }

    /// Bring the result of the run in worktree `w` back to its merge target, committing what is
    /// not committed yet as `message`; with `remove` the worktree goes afterwards. A branch of the
    /// person's that is gone is not made again: the result goes to the run's own new branch from
    /// then on, on record (`run.merge_target`).
    pub(super) fn merge_back(
        &self,
        run_id: &str,
        w: &WorktreeOf,
        base_ref: &str,
        message: &str,
        remove: bool,
    ) -> Result<MergedBack> {
        let _writing = self.worktree_writes.take();
        let mut branch = self.merge_target(run_id, w)?;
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
        let accepted =
            janus_model::worktrees::accept(&w.repo, &self.worktree_root(run_id), &branch, &since, message, remove)?;
        Ok(MergedBack { since, branch, accepted })
    }

    /// The run is delivered: its result goes back to its branch now (see `DeliveryMerge`), unless
    /// the work since the last merge-back left something unfinished (`unfinished_to_bring`) and
    /// the person has not accepted it since (`accepted_unmerged`: their acceptance stopped on
    /// something the lead dealt with in this turn).
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_merge
    pub(super) fn bring_at_delivery(&self, run: &Run, w: &WorktreeOf) -> DeliveryMerge {
        let held = match self.accepted_unmerged(&run.hub.id) {
            true => None,
            false => self.unfinished_to_bring(run, w),
        };
        match held {
            Some(what) => DeliveryMerge::Held(what),
            None => self.merge_at_delivery(&run.hub.id, w, &run.base_ref, &run.goal),
        }
    }

    /// What the work not on the branch yet leaves unfinished, in the person's words: the subtasks
    /// worked on since the result was last brought back (or since the run started), as the board
    /// has them now, by the rule that colours a delivery (`Unfinished`). So a later turn that only
    /// answers a question does not bring back what an earlier delivery held, and work the lead
    /// redid, or cancelled saying why, no longer holds it; nor does it while an issue is open. `None` when nothing is left unfinished
    /// or there is nothing new to bring.
    fn unfinished_to_bring(&self, run: &Run, w: &WorktreeOf) -> Option<String> {
        let run_id = run.hub.id.as_str();
        let last = janus_base::config::logged(
            self.merge_target(run_id, w).and_then(|target| self.last_merged_to(run_id, &target)),
            "reading the last merge-back to the run's branch",
        )
        .flatten();
        let start = last.as_deref().unwrap_or(&run.base_ref);
        if !janus_model::worktrees::moved_on(&self.worktree_root(run_id), start) {
            return None;
        }
        let since = self.last_brought_seq(run_id, w);
        // Unreadable, the work is brought back as before, and the log says why.
        let events =
            janus_base::config::logged(self.k.db.events(run_id, since), "reading the work since the last merge-back")?;
        let worked = round_subtasks(&events, since);
        let worked: Vec<SubtaskStatus> = {
            let st = run.hub.st.lock().unwrap();
            let work = |t: &&Subtask| t.def.critique.is_none() && worked.contains(t.def.id.as_str());
            st.subtasks.iter().filter(work).map(Subtask::status).collect()
        };
        let unfinished = Unfinished::from(worked, run.critiques.lock().unwrap().issues.open().count());
        unfinished.any().then(|| unfinished.words(run.hub.lang))
    }

    /// Whether the run's last delivery held its result off the branch and still stands as it was:
    /// the run's diff is the one it listed (`run_changes_name`) and the work since the last
    /// merge-back still leaves something unfinished (`unfinished_to_bring`). A turn after it that
    /// only talked has nothing new to deliver. Unknown, it does not stand.
    // @project-doc docs/domains/20261031-run_lifecycle.md#delivery_conditions
    pub fn held_as_delivered(&self, run: &Run) -> bool {
        let Some(d) = janus_base::config::logged(
            self.k.db.latest_event(&run.hub.id, EventKind::RunDelivered),
            "reading the last delivery",
        )
        .flatten()
        .and_then(|e| e.data) else {
            return false;
        };
        if MergeState::of_delivery(&d) != Some(MergeState::Held) {
            return false;
        }
        let listed = d["deliverables"].as_array().and_then(|all| {
            all.iter().find(|o| o["kind"] == OutputKind::RunChanges.as_str()).and_then(|o| o["name"].as_str())
        });
        let Some(listed) = listed else { return false };
        let (_, _, hash) = self.run_changes(run);
        let Some(w) = &run.worktree else { return false };
        listed == super::changes::run_changes_name(&hash) && self.unfinished_to_bring(run, w).is_some()
    }

    /// The seq the work not on the run's branch yet starts after: its last merge-back to where its
    /// result goes now (`run.merged`), or the last time the person asked for it there
    /// (`run.merge_asked`) or accepted it: what was left unfinished by then holds nothing back,
    /// what comes after does. 0 before any. A result put on another branch is not on this one.
    pub(super) fn last_brought_seq(&self, run_id: &str, w: &WorktreeOf) -> i64 {
        let read = || -> Result<i64> {
            let target = self.merge_target(run_id, w)?;
            let kinds = [EventKind::RunMerged, EventKind::RunMergeAsked, EventKind::RunAccepted];
            let brought = self.k.db.events_of_kinds(run_id, &kinds)?.into_iter().rfind(|e| {
                e.kind() != EventKind::RunMerged || e.data.as_ref().is_some_and(|d| d["branch"] == target.as_str())
            });
            Ok(brought.map_or(0, |e| e.seq))
        };
        janus_base::config::logged(read(), "reading the last merge-back").unwrap_or(0)
    }

    /// Bring the result back at a delivery, committing what is not committed yet.
    pub(super) fn merge_at_delivery(&self, run_id: &str, w: &WorktreeOf, base_ref: &str, goal: &str) -> DeliveryMerge {
        match self.merge_back(run_id, w, base_ref, &janus_model::run::merge::commit_message(goal, run_id), false) {
            Ok(m) if m.accepted.result == m.since => DeliveryMerge::Nothing,
            Ok(m) => {
                let (a, place) = (&m.accepted, on_branch(w, &m.branch, Lang::Zh));
                let set_aside = a.set_aside.clone();
                let text = if a.brought {
                    format!("交付时把结果合并到 {place}（提交 {}）{}", short_sha(&a.result), after(&set_aside))
                } else {
                    format!("{place} 已经包含这个任务的结果（提交 {}）", short_sha(&a.result))
                };
                let mut data = merged_data(w, &m);
                // They asked for it since the last merge-back, and it goes with this delivery.
                if let Some(asked) = self.asked_unmerged(run_id) {
                    data["asked"] = json!(asked);
                }
                DeliveryMerge::Merged { text, data, set_aside }
            }
            Err(err) => match merge_handback(&err, MergeAt::Delivery, self.k.run_lang(run_id)) {
                Some(hand) => DeliveryMerge::HandBack(hand),
                None => DeliveryMerge::Failed(format!("{err:#}")),
            },
        }
    }

    /// What a delivery says about where its result is, after `merge_at_delivery`; `again` when the
    /// lead was already handed the same stop and its turn left it as it was.
    pub(super) fn delivery_note(&self, run_id: &str, w: &WorktreeOf, merge: &DeliveryMerge, again: bool) -> String {
        let target = janus_base::config::logged(self.merge_target(run_id, w), "reading where a delivery went");
        let l = self.k.run_lang(run_id);
        let place = on_branch(w, &target.or_else(|| w.branch.clone()).unwrap_or_else(|| own_branch(run_id)), l);
        match merge {
            DeliveryMerge::Merged { data, set_aside, .. } => {
                let at = short_sha(data["result"].as_str().unwrap_or_default());
                let merged = tr!(l, "结果已合并到 {place}（提交 {at}）。", "The result is merged into {place} ({at}).");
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
                        "结果已在 {place}（提交 {}），没有新的改动。",
                        "The result is already on {place} ({}); nothing new to merge.",
                        short_sha(&result)
                    ),
                    None => tr!(
                        l,
                        "这个任务没有改动，{place} 没有变化。",
                        "This run changed nothing; {place} is as it was."
                    ),
                }
            }
            DeliveryMerge::HandBack(h) if again => tr!(
                l,
                "{}负责人这一轮之后仍是这样，你的目录和分支都没有动：在对话里告诉负责人怎么处理，或者点验收让它再处理一次。",
                "{} It is still so after the lead's turn; your folder and branch were left as they were. Tell the lead in the conversation what to do, or accept to have it try again.",
                h.why
            ),
            DeliveryMerge::HandBack(h) => {
                tr!(
                    l,
                    "{}你的目录和分支都没有动：负责人正在处理，需要你决定时会在对话里问你，处理完再次交付并合并。",
                    "{} Your folder and branch were left as they were. The lead is on it; it asks you in the conversation when a decision is yours, then delivers and merges again.",
                    h.why
                )
            }
            DeliveryMerge::Failed(err) => err.clone(),
            DeliveryMerge::Held(what) => {
                tr!(
                    l,
                    "这次交付有没完成的（{what}），结果还在任务的副本里，没有放进 {place}：看过后验收就放进去；要负责人接着做，在对话里告诉它；不要这个结果，删除任务。负责人按你的要求推送过的，远端已经有了。",
                    "This delivery left work unfinished ({what}), so its result is still in the run's copy, not on {place}: accept it after a look to put it there; tell the lead in the conversation to go on with it; or delete the run if you do not want it. What the lead pushed when you asked is on the remote already."
                )
            }
        }
    }

    /// The person accepts a run: what a delivery could not bring back is committed and brought
    /// back now, and with `remove` (no session works there) the worktree goes (see
    /// `janus_model::worktrees::accept`). The acceptance's text and data.
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_accept
    pub(super) fn accept_worktree(
        &self,
        run_id: &str,
        worktree: Option<&WorktreeOf>,
        base_ref: &str,
        goal: &str,
        remove: bool,
    ) -> Result<(String, Value)> {
        let Some(w) = worktree else {
            return Ok(("核对证据后验收通过".into(), json!({})));
        };
        let m = self.merge_back(run_id, w, base_ref, &janus_model::run::merge::commit_message(goal, run_id), remove)?;
        let (a, place) = (&m.accepted, on_branch(w, &m.branch, Lang::Zh));
        let text = if a.brought {
            format!("核对证据后验收通过，结果已合并到 {place}（提交 {}）{}", short_sha(&a.result), after(&a.set_aside))
        } else if a.result == base_ref {
            "核对证据后验收通过，这个任务没有改动，没有提交".into()
        } else {
            format!("核对证据后验收通过，结果已在 {place}（提交 {}）", short_sha(&a.result))
        };
        Ok((text, merged_data(w, &m)))
    }

    /// Whether the worktree of run `run_id` has work its last merge-back (or, before any, the
    /// run's start `base_ref`) does not (`janus_model::worktrees::moved_on`): files changed, or commits
    /// made after it.
    pub fn moved_on_since_merge(&self, run_id: &str, base_ref: &str) -> bool {
        let last = janus_base::config::logged(self.last_merged(run_id), &format!("reading run {run_id}'s last merge"))
            .flatten();
        janus_model::worktrees::moved_on(&self.worktree_root(run_id), last.as_deref().unwrap_or(base_ref))
    }

    /// Whether a delivery or the person's acceptance put run `run_id`'s result on their branch or
    /// in their folder: in a worktree (`in_worktree`), a merge-back on record; outside one, any
    /// delivery, the run working in the folder itself. A delivery held off the branch, or one that
    /// could not merge, put nothing there. Unreadable, it counts as brought.
    pub fn result_brought(&self, run_id: &str, in_worktree: bool) -> bool {
        match in_worktree {
            true => janus_base::config::logged(self.k.db.merge_backs_of(run_id), "reading a run's merge-backs")
                .is_none_or(|m| !m.is_empty()),
            false => self.last_delivery_seq(run_id) > 0,
        }
    }

    /// The commit holding the run's result as last brought back, by a delivery (`run.merged`) or
    /// the person accepting (`run.accepted`): its `data.result`.
    pub(super) fn last_merged(&self, run_id: &str) -> Result<Option<String>> {
        Ok(self.k.db.merge_backs_of(run_id)?.pop().map(|m| m.result))
    }

    /// `last_merged`, to `branch` alone: where the next merge-back to it starts.
    pub(super) fn last_merged_to(&self, run_id: &str, branch: &str) -> Result<Option<String>> {
        Ok(self.k.db.merge_backs_of(run_id)?.into_iter().rfind(|m| m.branch == branch).map(|m| m.result))
    }

    /// Where the run's own changes in its worktree start, for the diff of the whole run: past the
    /// last merge-back, and past the commits of the branch the worktree took in
    /// (`janus_model::worktrees::fork_point`). Outside a worktree, the run's start.
    pub(super) fn run_changes_from(&self, run: &Run) -> String {
        match &run.worktree {
            Some(w) => self.changes_from(&run.hub.id, w, &run.base_ref),
            None => run.base_ref.clone(),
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

    /// The files the run in worktree `w` changed that are not back on its source yet, committed or
    /// not: what the next delivery brings, listed with it as this round's changes.
    pub(super) fn unmerged_files(&self, run_id: &str, w: &WorktreeOf, base_ref: &str) -> Vec<String> {
        let dir = self.worktree_root(run_id);
        let from = self.changes_from(run_id, w, base_ref);
        janus_model::run::traces::changed_files(
            &janus_base::git::output(&dir, &["diff-index", "--name-only", &from]),
            &janus_base::git::output(&dir, &["ls-files", "--others", "--exclude-standard"]),
        )
        .into_iter()
        .collect()
    }

    /// After a restart: the lead's conversation worked on files after the run was accepted and was
    /// cut off before its turn ended, which would have delivered it again. It is delivered now,
    /// with what it delivered last, and like any delivery brings the work back to its branch; what
    /// stops that waits in the worktree for the person to accept. Nothing is held here for work
    /// left unfinished (`unfinished_to_bring`): the acceptance is the last merge-back, and a run
    /// whose collaborators worked since then is no longer accepted (it runs, or was delivered
    /// again), so the turn cut off is the lead's own.
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    pub(super) fn redeliver_after_restart(&self, run_id: &str) -> Result<()> {
        let row = self.k.db.record(run_id)?.context("run not found")?;
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let w = WorktreeOf::of_snapshot(&snapshot).context("the run has no worktree")?;
        let base_ref = snapshot.base_ref.as_str();
        let changed = self.unmerged_files(run_id, &w, base_ref);
        let merge = self.merge_at_delivery(run_id, &w, base_ref, row.goal.as_str());
        if let DeliveryMerge::Merged { text, data, .. } = &merge {
            self.sessions.record(run_id, ev(EventKind::RunMerged, Actor::Janus, text.clone()).data(data.clone()))?;
        }
        let (state, note) = match &merge {
            // The lead is not there to resolve it now: accepting hands it over.
            DeliveryMerge::HandBack(h) => (
                MergeState::Conflict,
                format!("{}你的目录和分支都没有动：点验收让负责人处理，需要你决定时它会在对话里问你。", h.why),
            ),
            merge => (merge.state(false), self.delivery_note(run_id, &w, merge, false)),
        };
        // This round is the lead's unfinished turn alone: no subtasks, no report of its own.
        let headline = "验收之后负责人又做了改动，服务重启时这一轮还没结束。";
        let data = json!({
            "headline": headline,
            "summary": headline,
            "decisions": [],
            "sharedContextSuggestions": [],
            "deliverables": [],
            "changed": changed,
            "issues": [],
            "notDone": [],
            "merge": { "state": state, "note": note },
        });
        self.sessions.record(
            run_id,
            ev(EventKind::RunDelivered, Actor::Janus, "验收之后负责人又做了改动，重启后再次交付").data(data),
        )?;
        self.set_stored_status(run_id, RecordStatus::Delivered)
    }
}

/// A merge-back's text goes on with what the person hears when their uncommitted changes, set
/// aside for it, could not go back (`janus_model::worktrees::SetAside`).
pub(super) fn after(set_aside: &Option<SetAside>) -> String {
    set_aside.as_ref().map(|s| format!("。{}", s.words(Lang::Zh))).unwrap_or_default()
}

/// What a merge-back records: where it went, what it brought (`commit`, `null` when the source had
/// it already), the commit holding the result (`result`) and where the run's commits on the branch
/// start (`onto`, see `janus_model::worktrees::Accepted`).
pub(super) fn merged_data(w: &WorktreeOf, m: &MergedBack) -> Value {
    let a = &m.accepted;
    json!({ "repo": w.repo, "branch": m.branch, "commit": a.brought.then_some(&a.result), "result": a.result, "onto": a.onto })
}
