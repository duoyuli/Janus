//! Creating and driving a run: the scheduler loop, the watchdog and the delivery.

use super::*;
use janus_base::sys::RealPath;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::record::RecordKind;
use janus_model::run::status::MergeState;
use janus_model::run::unfinished::NotDone;
use janus_session::Deleted;

impl Runs {
    pub fn launch(self: &Arc<Self>, run: Arc<Run>, phase: Phase) {
        run.hub.driving.set(true);
        let runs = self.clone();
        tokio::spawn(async move {
            let result = match phase {
                Phase::Start => runs.drive(&run).await,
                Phase::Execute => runs.execute(&run).await,
                Phase::Goal { resumed } => runs.goal(&run, resumed).await,
            };
            runs.driver_ended(&run, result);
        });
    }

    /// A driver of `run` returned `result`: the run is free for the next one.
    pub fn driver_ended(self: &Arc<Self>, run: &Arc<Run>, result: Result<()>) {
        run.hub.driving.set(false);
        // Work handed out while this driver was on its way out, or a report the lead wrote, found it
        // still alive and was left to this one, which had already decided it was done: start a
        // driver for it now. A driver that returns leaves nothing of either that it saw.
        let left = || {
            let st = run.hub.st.lock().unwrap();
            !st.cancelled() && (run.runnable(&st) || matches!(st.lead.phase(), LeadPhase::Ready(_)))
        };
        if result.is_ok() && left() && run.hub.driving.claim() {
            self.launch(run.clone(), Phase::Execute);
        }
        if let Err(err) = result
            && err.downcast_ref::<Cancelled>().is_none()
        {
            // Recorded and stored while the run is held, as a cancel is: a cancel comes wholly
            // before (and the run is not failed) or after. A failed run is rebuilt from its event
            // log when the person continues it; it leaves memory before its status tells the
            // clients, so they read it as no longer held and can resume it.
            let moved = {
                let mut st = run.hub.st.lock().unwrap();
                if st.cancelled() {
                    return;
                }
                self.sessions.emit(run, janus_model::record::status::RecordFailure::Failed.event(&format!("{err:#}")));
                self.sessions.move_status(run, &mut st, RecordStatus::Failed)
            };
            self.registry.remove(&run.hub.id);
            if let Some(moved) = janus_base::config::logged(moved, "failing a run") {
                self.sessions.status_moved(run, RecordStatus::Failed, moved);
            }
        }
    }

    /// Restart execution when a decision arrives after the driver has stopped, e.g. a retry
    /// after delivery. Only runs whose plan is frozen have anything to execute.
    pub fn ensure_driver(self: &Arc<Self>, run: &Arc<Run>) {
        let executable = {
            let st = run.hub.st.lock().unwrap();
            !st.cancelled() && !st.subtasks.is_empty()
        };
        if executable && run.hub.driving.claim() {
            self.launch(run.clone(), Phase::Execute);
        }
    }

    /// Where a run's worktree lives (see `janus_model::worktrees`): its `work` directory.
    pub fn worktree_dir(&self, run_id: &str) -> PathBuf {
        RecordKind::Goal.dirs(&self.k.cfg.layout, run_id).work
    }

    /// The top of a run's worktree as the agents' tools report it. The run's `workdir` is a folder in
    /// it when its project is a folder inside the repository; git works on the whole worktree.
    pub fn worktree_root(&self, run_id: &str) -> PathBuf {
        let dir = self.worktree_dir(run_id);
        dir.real_path().unwrap_or(dir)
    }

    /// The files of a run whose sessions start in `workdir`: its whole worktree, the whole repository
    /// it changes itself, or, where Janus commits nothing, that folder.
    pub fn tree_of(
        &self,
        run_id: &str,
        workdir: &Path,
        worktree: Option<&WorktreeOf>,
        direct: Option<&Direct>,
    ) -> Tree {
        let top = worktree.map(|_| self.worktree_root(run_id)).or_else(|| direct.map(|d| d.repo.clone()));
        Tree::of(workdir, top.as_deref())
    }

    pub(super) async fn drive(self: &Arc<Self>, run: &Arc<Run>) -> Result<()> {
        let mut data = json!({
            "goal": run.goal, "workdir": run.hub.workdir, "git": run.git, "baseRef": run.base_ref, "images": run.goal_images,
            "outcome": self.files_print(run)
        });
        if let Some(w) = &run.worktree {
            data["worktree"] =
                json!({ "repo": w.repo, "included": w.included, "carried": w.carried, "branch": w.branch });
        }
        if let Some(d) = &run.direct {
            data["direct"] = json!({ "repo": d.repo, "branch": d.branch });
        }
        if let Some(placed) = &run.placed {
            data["place"] = json!(placed);
        }
        self.sessions.emit(run, ev(EventKind::RunCreated, Actor::User, format!("创建目标：{}", run.goal)).data(data));
        self.goal(run, false).await
    }

    /// The scheduling loop. It recomputes the run's status from the subtask graph on every pass and
    /// only returns once the run is delivered or cancelled, so every later decision still has a driver to act on it.
    pub async fn execute(self: &Arc<Self>, run: &Arc<Run>) -> Result<()> {
        enum Outcome {
            Deliver,
            /// A round after delivery is over without a report of its own (the lead's session
            /// ended mid-round): its subtasks are delivered when anything ran since the delivery.
            Settled,
            /// Goal mode: the lead's session broke off; the person continues the run to restart it.
            LeadFailed(String),
            Paused,
            Running,
        }
        loop {
            if run.hub.st.lock().unwrap().cancelled() {
                return Err(Cancelled.into());
            }
            self.critique_subtasks(run);
            self.call_off_moot_rework(run);
            let cap = self.cfg.attempt_slots();
            let now = std::time::Instant::now();
            let deciding = run.delivering.lock().unwrap();
            let (starts, blocked, unblocked, outcome, next_due) = {
                let mut st = run.hub.st.lock().unwrap();
                let ids = |which: &dyn Fn(&Subtask) -> bool| -> HashSet<String> {
                    st.subtasks.iter().filter(|t| which(t)).map(|t| t.def.id.clone()).collect()
                };
                // What depends on a subtask waits for its critique too, when the lead asked for one.
                let (ready, waits_on) = {
                    let critiques = run.critiques.lock().unwrap();
                    let waits_on: HashMap<String, Vec<String>> =
                        st.subtasks.iter().map(|t| (t.def.id.clone(), critiques.waits_on(&t.def))).collect();
                    (ids(&|t| t.ready_for_others(&critiques)), waits_on)
                };
                let failed = ids(&|t| t.status().failed_dependency());
                let failed_dep = |t: &Subtask| waits_on[&t.def.id].iter().find(|d| failed.contains(*d)).cloned();
                let mut blocked = vec![];
                let mut unblocked = vec![];
                for t in st.subtasks.iter_mut().filter(|t| t.status() == SubtaskStatus::Pending) {
                    if let Some(dep) = failed_dep(t) {
                        t.set_phase(SubtaskPhase::Blocked { by: dep.clone() });
                        blocked.push((t.def.id.clone(), dep));
                    }
                }
                // A blocked subtask waits again once none of its dependencies is failed any more (the
                // lead retried or accepted them); one still failed keeps it blocked, and is named.
                for t in st.subtasks.iter_mut().filter(|t| t.status() == SubtaskStatus::Blocked) {
                    match failed_dep(t) {
                        None => {
                            t.set_phase(SubtaskPhase::Pending);
                            unblocked.push(t.def.id.clone());
                        }
                        Some(dep) if t.blocked_by() != Some(dep.as_str()) => {
                            // Still blocked, now on another failed dependency.
                            t.restore(SubtaskPhase::Blocked { by: dep.clone() });
                            blocked.push((t.def.id.clone(), dep));
                        }
                        Some(_) => {}
                    }
                }
                let mut starts = vec![];
                // Members whose Agent is out of quota start nothing until that is settled; nobody
                // does while the lead is one of them.
                let stopped = run.out_of_quota(&st);
                if !st.paused() && !run.lead_out_of_quota(&st) {
                    let mut running_count = st.subtasks.iter().filter(|t| t.status() == SubtaskStatus::Running).count();
                    let mut busy: HashSet<String> = st
                        .subtasks
                        .iter()
                        .filter(|t| t.status() == SubtaskStatus::Running)
                        .map(|t| t.member.clone())
                        .collect();
                    // Critiques go first, so what waits for one starts sooner; each group keeps board
                    // order.
                    let mut order: Vec<usize> =
                        (0..st.subtasks.len()).filter(|&i| st.subtasks[i].status() == SubtaskStatus::Pending).collect();
                    order.sort_by_key(|&i| st.subtasks[i].def.critique.is_none());
                    for i in order {
                        if running_count >= cap {
                            break;
                        }
                        let t = &mut st.subtasks[i];
                        // An automatic retry waits for its moment; the member is free meanwhile.
                        if waits_on[&t.def.id].iter().all(|d| ready.contains(d))
                            && !busy.contains(&t.member)
                            && !stopped.contains(&t.member)
                            && t.due(now)
                            && !run.unassigned(t)
                        {
                            busy.insert(t.member.clone());
                            running_count += 1;
                            t.attempts += 1;
                            t.retry_at = None;
                            let attempt_id = format!("{}-{}-{}-{}", run.hub.id, t.def.id, t.attempts, now_ms());
                            t.set_phase(SubtaskPhase::Running { attempt: attempt_id.clone() });
                            starts.push((t.def.id.clone(), t.attempts, t.member.clone(), attempt_id));
                        }
                    }
                }
                let active = st.subtasks.iter().any(|t| t.status() == SubtaskStatus::Running);
                // A subtask that could start but for a pause or the concurrency cap is still work
                // to do: the run waits instead of delivering without it.
                let finished = !active && !run.runnable(&st);
                // The lead decides what a failure means (it reads it on the board), so nothing
                // waits for the person; the run ends once the lead is done and no subtask is running
                // or can still start.
                // A round after delivery is the lead's turn to end: it delivers it (`Ready`).
                // A lead answering what Janus told it of its round, or at work on something it heard
                // while its report waits, is let finish: the delivery waits for that turn, unless its
                // session is gone for good.
                let answering = run.lead_at_work(&st);
                let outcome = match (st.lead.phase(), finished) {
                    (LeadPhase::Failed(err), true) => Outcome::LeadFailed(err.clone()),
                    (LeadPhase::Ready(_), true) if !answering => Outcome::Deliver,
                    (LeadPhase::Delivered(_), true) if !answering => Outcome::Settled,
                    _ if !active && starts.is_empty() && st.paused() => Outcome::Paused,
                    _ => Outcome::Running,
                };
                // The soonest automatic retry still waiting: the loop wakes for it.
                let next_due = st
                    .subtasks
                    .iter()
                    .filter(|t| t.status() == SubtaskStatus::Pending)
                    .filter_map(|t| t.retry_at)
                    .filter(|at| *at > now)
                    .min();
                (starts, blocked, unblocked, outcome, next_due)
            };
            for id in unblocked {
                self.sessions.emit(
                    run,
                    ev(EventKind::SubtaskUnblocked, Actor::Janus, format!("{id} 的依赖不再失败，重新等待开始"))
                        .subtask(&id),
                );
            }
            for (id, dep) in blocked {
                self.sessions.emit(
                    run,
                    ev(EventKind::SubtaskBlocked, Actor::Janus, format!("{id} 被失败的硬依赖 {dep} 阻塞"))
                        .subtask(&id)
                        .data(json!({ "dependency": dep })),
                );
            }
            for (id, n, member, attempt_id) in starts {
                if n == 1 {
                    self.sessions.emit(
                        run,
                        ev(EventKind::SubtaskReady, Actor::Janus, format!("{id} 的依赖已满足，进入 ready"))
                            .subtask(&id)
                            .data(json!({ "subtasks": [id] })),
                    );
                    self.sessions.emit(
                        run,
                        ev(
                            EventKind::SubtaskAssigned,
                            Actor::Janus,
                            format!("{id} 分配给 {}", run.hub.member_name(&member)),
                        )
                        .subtask(&id)
                        .to(Actor::of(&member))
                        .data(json!({ "member": member })),
                    );
                }
                self.sessions.emit(
                    run,
                    ev(EventKind::AttemptLaunchRequested, Actor::Janus, format!("准备启动 {id} 第 {n} 次尝试"))
                        .subtask(&id)
                        .attempt(n)
                        .data(json!({ "attemptId": attempt_id })),
                );
                let (runs, run, id) = (self.clone(), run.clone(), id.clone());
                tokio::spawn(async move { runs.run_attempt(&run, &id, n, &attempt_id).await });
            }
            match outcome {
                Outcome::Deliver => {
                    if self.deliver_once_sound(run) {
                        return Ok(());
                    }
                }
                Outcome::Settled => {
                    let status = run.hub.st.lock().unwrap().status;
                    if status == RecordStatus::Delivered || self.deliver_once_sound(run) {
                        return Ok(());
                    }
                }
                Outcome::LeadFailed(err) => {
                    // Like any failed run: continuing it rebuilds the board and restarts the lead.
                    bail!("负责人的会话异常结束：{err}");
                }
                Outcome::Running | Outcome::Paused => {
                    let status = run.hub.st.lock().unwrap().status;
                    if status != RecordStatus::Running {
                        self.sessions.set_status(run, RecordStatus::Running)?;
                    }
                }
            }
            drop(deciding);
            self.sessions.watchdog(run);
            let nap = next_due.map_or(Duration::from_secs(2), |at| {
                at.saturating_duration_since(std::time::Instant::now()).min(Duration::from_secs(2))
            });
            let _ = tokio::time::timeout(nap, run.wake.notified()).await;
        }
    }

    /// The lead's goal ended and nothing can still run: hand over its report, what the round
    /// changed, the issues still open, the subtasks of the round that have no result, what the
    /// person is to decide, and how the result was critiqued.
    /// A round is what happened since the last delivery: the person reviews only that.
    pub fn deliver(&self, run: &Run) {
        let since = self.last_delivery_seq(&run.hub.id);
        self.look(run, true);
        // As it was critiqued, before the merge below may bring in what others put on the branch.
        let files = self.files_print(run);
        self.note_reworked(run, &files);
        let (issues, critique) = self.critiqued(run, &files, since);
        // Listed before the merge below takes them onto the branch.
        let unmerged = run.commits().then(|| self.unbrought_files(run));
        // The run's result goes to its branch now, unless work since the last merge-back was left
        // unfinished; what takes judgement goes to the lead, unless its last turn left the same stop
        // as it was.
        let merge = self.bring_at_delivery(run).map(|merge| {
            let again = match &merge {
                DeliveryMerge::HandBack(h) => self.merge_stop(&run.hub.id).as_deref() == Some(h.key.as_str()),
                DeliveryMerge::Merged { .. }
                | DeliveryMerge::Committed { .. }
                | DeliveryMerge::Waiting(_)
                | DeliveryMerge::Nothing
                | DeliveryMerge::Failed(_)
                | DeliveryMerge::Uncommitted { .. }
                | DeliveryMerge::Held(_) => false,
            };
            let mut asked = None;
            if let DeliveryMerge::Merged { text, data, .. } | DeliveryMerge::Committed { text, data, .. } = &merge {
                self.sessions.emit(run, ev(EventKind::RunMerged, Actor::Janus, text.clone()).data(data.clone()));
                // What is still changed in the person's folder is none of the run's.
                self.look(run, true);
                asked = janus_model::run::merge::Asked::of(data);
            }
            let note = match (&run.worktree, &run.direct) {
                (Some(w), _) => self.delivery_note(&run.hub.id, w, &merge, again),
                (None, Some(direct)) => self.direct_note(run, direct, &merge),
                (None, None) => String::new(),
            };
            let state = merge.state(again);
            let hand_back = match merge {
                DeliveryMerge::HandBack(hand) if !again => Some(hand),
                _ => None,
            };
            let mut said = json!({ "state": state, "note": note });
            if let Some(asked) = asked {
                said["asked"] = json!(asked.text);
            }
            (said, hand_back)
        });
        // What the next round's changes are told from.
        let outcome = if merge.is_some() { self.files_print(run) } else { files };
        let result = {
            // Delivered whatever: without its events the note leaves out the round's subtasks.
            let events = janus_base::config::logged(self.k.db.events(&run.hub.id, 0), "reading the round to deliver")
                .unwrap_or_default();
            let round = round_subtasks(&events, since);
            let st = run.hub.st.lock().unwrap();
            // One that still waits when the run ends has nobody to do it, or waits for one that has not.
            let waits = |t: &Subtask| t.status() == SubtaskStatus::Pending;
            let subtasks: Vec<&Subtask> = st
                .subtasks
                .iter()
                .filter(|t| t.def.critique.is_none() && (round.contains(t.def.id.as_str()) || waits(t)))
                .collect();
            let why = |id: &str| {
                let of =
                    |e: &&Event| e.kind() == EventKind::SubtaskSkippedByDecision && e.subtask.as_deref() == Some(id);
                let reason = events.iter().rfind(of)?.data.as_ref()?["reason"].as_str()?;
                (!reason.is_empty()).then(|| reason.to_string())
            };
            let not_done: Vec<NotDone> = subtasks
                .iter()
                .filter(|t| t.status() != SubtaskStatus::Succeeded)
                .map(|t| NotDone {
                    subtask: t.def.id.clone(),
                    title: t.def.title.clone(),
                    status: t.status(),
                    nobody: run.unassigned(t),
                    reason: why(&t.def.id).filter(|_| t.status() == SubtaskStatus::SkippedByDecision),
                })
                .collect();
            // Everything the round changed comes first: with a lead that did the work itself, it
            // is the only diff there is.
            let mut deliverables: Vec<Value> = st.run_changes.iter().map(|(_, a)| json!(a)).collect();
            for t in &subtasks {
                deliverables.extend(t.outputs.iter().filter(|a| a.kind.is_diff()).map(|a| json!(a)));
            }
            // Files outside the working directory are no part of what is brought back.
            let outside: std::collections::BTreeSet<String> = subtasks
                .iter()
                .flat_map(|t| st.traces.outside_files(&t.def.id))
                .chain(st.traces.lead_outside_since(since))
                .collect();
            // Without Git, the files come from the edits the lead and the round's subtasks reported.
            let changed: Vec<String> = unmerged.unwrap_or_else(|| {
                let mut files: std::collections::BTreeSet<TreePath> =
                    st.traces.lead_edited_since(since).into_iter().collect();
                for t in &subtasks {
                    files.extend(st.traces.files(&t.def.id));
                }
                files.iter().map(|p| p.as_str().to_string()).collect()
            });
            // The lead reports how the goal went, in the last message of the turn that ended it.
            let report = match st.lead.phase() {
                LeadPhase::Ready(text) => LeadReport::of(text),
                _ => LeadReport::default(),
            };
            let mut merge = match &merge {
                Some((merge, _)) => merge.clone(),
                None => {
                    json!({ "state": MergeState::InPlace, "note": tr!(run.hub.lang, "改动直接在工作目录 {} 中，Janus 没有提交。", "The changes are in the working folder {} itself; Janus committed nothing.", run.hub.workdir.display()) })
                }
            };
            for note in janus_model::run::traces::notes(&outside, run.hub.lang) {
                let said = merge["note"].as_str().unwrap_or_default();
                merge["note"] = json!(tr!(run.hub.lang, "{said}{note}。", "{said} {note}."));
            }
            // The questions the lead handed the person and nobody answered yet: they stay open,
            // and the delivery lists them for the person to decide.
            let decisions: Vec<String> =
                janus_session::history::open_lead_questions(&events).into_iter().map(|(_, q)| q).collect();
            let mut result = json!({
                "headline": report.headline,
                "summary": report.summary,
                "decisions": decisions,
                "sharedContextSuggestions": shared_context_suggestions(&events, since),
                "deliverables": deliverables,
                "changed": changed,
                "issues": issues,
                "notDone": not_done,
                "outcome": outcome,
                "merge": merge,
            });
            if let Some(critique) = critique {
                result["critique"] = json!(critique);
            }
            result
        };
        self.publish_issues_page(run, &result);
        {
            let mut st = run.hub.st.lock().unwrap();
            st.lead.delivered();
            st.traces.new_round();
        }
        self.sessions
            .emit(run, ev(EventKind::RunDelivered, Actor::Janus, "负责人完成了目标，交付结果已准备好").data(result));
        janus_base::config::logged(self.sessions.set_status(run, RecordStatus::Delivered), "delivering a run");
        if let Some((_, Some(hand))) = merge
            && let Err(err) = self.hand_merge_to_lead(run, &hand, None)
        {
            janus_base::config::log(format!("run {}: could not hand the merge to the lead: {err:#}", run.hub.id));
        }
    }
}

impl Runs {
    /// Delete goal run `id` (`Holding::delete_record`). One still working is refused: its sessions
    /// and attempts would keep writing. A queued one leaves the queue first, so it cannot start
    /// while it is deleted. A delivered run keeps its lead conversation open for more work: it is
    /// taken out of memory and that session stopped before its worktree and files go.
    pub async fn delete_goal(self: &Arc<Self>, id: &str) -> Result<Deleted, Refused> {
        let _runs = self.registry.revival(id).await;
        let Some(row) = self.k.db.record(id)? else { return Err(Refused::NotFound) };
        self.stored_goal_facts(&row).allowed(RecordOp::Delete)?;
        if row.status == RecordStatus::Queued && !self.leave_queue_for_delete(id)? {
            return Err(Refused::Conflict(anyhow::anyhow!("任务刚刚开始，先停止任务再删除")));
        }
        self.sessions.stop_for_delete(&self.registry, id).await;
        let patch = self.remove_worktree_for_delete(&row)?;
        self.sessions.remove_record(&row)?;
        Ok(Deleted { patch })
    }

    /// Delete goal run `id` because its project is deleted: one at work is stopped first, and one
    /// being set up is waited for, then stopped.
    pub async fn discard_goal(self: &Arc<Self>, id: &str) -> Result<Deleted, Refused> {
        for _ in 0..DISCARD_TRIES {
            if let Some(run) = self.run(id) {
                self.end_for_project(&run).await?;
            }
            match self.delete_goal(id).await {
                Err(Refused::Conflict(_)) => tokio::time::sleep(Duration::from_millis(200)).await,
                done => return done,
            }
        }
        self.delete_goal(id).await
    }

    /// Whether goal run `row` has changes that are not on its branch yet: what deleting it would
    /// keep as a patch.
    pub fn left_unmerged(&self, row: &RecordRow) -> bool {
        let Ok(snapshot) = RecordSnapshot::of(&row.snapshot) else { return false };
        WorktreeOf::of_snapshot(&snapshot)
            .is_some_and(|w| !self.unmerged_files(&row.id, &w, &snapshot.base_ref).is_empty())
    }

    /// A goal run being deleted takes its worktree with it; what the branch does not have of it
    /// (`changes_from`: commits after its last merge-back, or since it started, and changes never
    /// committed) is kept as a patch first, whose path is returned. So do the versions kept of its
    /// result. Nothing for a run without one.
    pub fn remove_worktree_for_delete(&self, row: &RecordRow) -> Result<Option<PathBuf>, Refused> {
        let run_id = row.id.as_str();
        let snapshot = RecordSnapshot::of(&row.snapshot).map_err(Refused::Invalid)?;
        let Some(w) = WorktreeOf::of_snapshot(&snapshot) else { return Ok(None) };
        let kept = self.k.cfg.layout.deleted_runs();
        let from = self.changes_from(run_id, &w, &snapshot.base_ref);
        let _writing = self.worktree_writes.take();
        janus_model::worktrees::drop_versions(&w.repo, run_id).map_err(Refused::Invalid)?;
        janus_model::worktrees::remove(&w.repo, &self.worktree_root(run_id), &kept, run_id, &from)
            .map_err(Refused::Invalid)
    }

    /// A turn of a goal run's lead is watched for stalls until it ends (`lead_off_turn`). The
    /// scheduler checks while it runs; between subtasks after a delivery nothing else would, so
    /// the turn checks on its own then.
    pub fn watch_lead_turn(&self, run: &Run) {
        self.sessions.watch_session(run, &SessionKey::Lead, 0);
        let (Some(runs), Some(run)) = (self.me.upgrade(), self.run(&run.hub.id)) else { return };
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if !run.hub.st.lock().unwrap().main.in_turn()
                    || !run.hub.watch.lock().unwrap().contains_key(&SessionKey::Lead)
                {
                    return;
                }
                if !run.hub.driving.active() {
                    runs.sessions.watchdog(&run);
                }
            }
        });
    }
}

/// How often a run being set up is looked at before its deletion gives up, a fifth of a second apart.
const DISCARD_TRIES: usize = 150;

/// This round's subtasks: every one handed out, started or settled after `since` (the last
/// delivery). A note about an older subtask (a stall reminder, a message) leaves it out.
pub(super) fn round_subtasks(events: &[Event], since: i64) -> HashSet<&str> {
    events.iter().filter(|e| e.seq > since && works_on_subtask(e.kind())).filter_map(|e| e.subtask.as_deref()).collect()
}

/// Whether a subtask's event is the subtask being worked on: handed out, started, or moved to another
/// status. A delivery's round is the subtasks with one of these since the delivery before.
fn works_on_subtask(kind: EventKind) -> bool {
    matches!(kind, EventKind::SubtaskAssigned | EventKind::AttemptStarted) || SubtaskStatus::after(kind).is_some()
}
