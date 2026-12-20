//! Creating and driving a run: the scheduler loop, the watchdog and the delivery.

use super::*;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::run::status::MergeState;
use janus_session::Deleted;

impl Runs {
    /// What the person is reminded of before a run starts in `team`; they may go ahead
    /// anyway. A git repository's run starts in its own worktree from `HEAD`, and from the changes
    /// not committed yet only when the person chooses to bring them (`Preflight::uncommitted`); a
    /// directory outside git has no worktree, so another run still working there would edit the
    /// same files.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_preflight
    pub async fn preflight(&self, team: &str) -> Result<Preflight> {
        let team = self.library.team(team)?;
        let (cwd, _) = self.sessions.members_for(&team)?;
        if janus_base::git::query(&cwd, &["rev-parse", "--verify", "HEAD"]).await.is_ok() {
            let uncommitted = janus_model::worktrees::uncommitted(&cwd);
            if uncommitted.is_empty() {
                return Ok(Preflight::default());
            }
            let l = self.k.language();
            let n = uncommitted.len();
            let shown = uncommitted.iter().take(5).map(String::as_str).collect::<Vec<_>>().join(l.pick("、", ", "));
            let more = if n > 5 { tr!(l, " 等 {n} 个文件", " and more, {n} files in all") } else { String::new() };
            let warnings = vec![tr!(
                l,
                "工作目录里有还没提交的改动（{shown}{more}）。任务在单独的副本里进行，可以带上这些改动开始；不带时从最近一次提交开始。",
                "The working directory has changes not committed yet ({shown}{more}). The run works in its own copy: it can start with these changes, or from the last commit only."
            )];
            return Ok(Preflight { warnings, uncommitted });
        }
        let l = self.k.language();
        let warnings = self
            .sessions
            .at_work_in(&cwd, l)?
            .into_iter()
            .map(|(kind, title)| match kind {
                RecordKind::Solo(SoloKind::Chat) => tr!(
                    l,
                    "这个目录里开着对话「{title}」。这个目录不是 Git 仓库，任务会和对话直接改同一批文件。",
                    "A chat is open in this directory: “{title}”. It is not a Git repository, so the run and the chat would edit the same files."
                ),
                _ => tr!(
                    l,
                    "这个目录上有一个正在运行的任务「{title}」。这个目录不是 Git 仓库，两个任务会直接改同一批文件。",
                    "A run is still working in this directory: “{title}”. It is not a Git repository, so both runs would edit the same files."
                ),
            })
            .collect();
        Ok(Preflight { warnings, uncommitted: vec![] })
    }

    pub(crate) fn launch(self: &Arc<Self>, run: Arc<Run>, phase: Phase) {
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
    pub(super) fn driver_ended(self: &Arc<Self>, run: &Arc<Run>, result: Result<()>) {
        run.hub.driving.set(false);
        // Work handed out while this driver was on its way out found it still alive, so
        // `ensure_driver` left it to this one, which had already decided it was done: start a
        // driver for it now. A driver that returns leaves nothing runnable that it saw.
        if result.is_ok() && run.hub.st.lock().unwrap().runnable() {
            self.ensure_driver(run);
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
    pub(crate) fn ensure_driver(self: &Arc<Self>, run: &Arc<Run>) {
        let executable = {
            let st = run.hub.st.lock().unwrap();
            !st.cancelled() && !st.subtasks.is_empty()
        };
        if executable && run.hub.driving.claim() {
            self.launch(run.clone(), Phase::Execute);
        }
    }

    /// Where a run's worktree lives (see `janus_model::worktrees`): its `work` directory.
    pub(crate) fn worktree_dir(&self, run_id: &str) -> PathBuf {
        RecordKind::Goal.dirs(&self.k.cfg.layout, run_id).work
    }

    /// The top of a run's worktree as the agents' tools report it. The run's `workdir` is a folder in
    /// it when its team is a folder inside the repository; git works on the whole worktree.
    pub(crate) fn worktree_root(&self, run_id: &str) -> PathBuf {
        let dir = self.worktree_dir(run_id);
        dir.canonicalize().unwrap_or(dir)
    }

    pub(super) async fn drive(self: &Arc<Self>, run: &Arc<Run>) -> Result<()> {
        let mut data = json!({
            "goal": run.goal, "workdir": run.hub.workdir, "git": run.git, "baseRef": run.base_ref, "images": run.goal_images
        });
        if let Some(w) = &run.worktree {
            data["worktree"] =
                json!({ "repo": w.repo, "included": w.included, "carried": w.carried, "branch": w.branch });
        }
        self.sessions.emit(run, ev(EventKind::RunCreated, Actor::User, format!("创建目标：{}", run.goal)).data(data));
        self.goal(run, false).await
    }

    /// The scheduling loop. It recomputes the run's status from the subtask graph on every pass and
    /// only returns once the run is delivered or cancelled, so every later decision still has a driver to act on it.
    // @project-doc docs/domains/20261031-run_lifecycle.md#scheduling
    // @project-doc docs/domains/20261031-run_lifecycle.md#delivery_conditions
    pub(crate) async fn execute(self: &Arc<Self>, run: &Arc<Run>) -> Result<()> {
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
            let cap = self.cfg.attempt_slots();
            let now = std::time::Instant::now();
            let (starts, blocked, unblocked, outcome, next_due) = {
                let mut st = run.hub.st.lock().unwrap();
                let gate = DepGate::of(&st.subtasks);
                let succeeded: HashSet<String> = st
                    .subtasks
                    .iter()
                    .filter(|t| t.status() == SubtaskStatus::Succeeded)
                    .map(|t| t.def.id.clone())
                    .collect();
                let mut blocked = vec![];
                let mut unblocked = vec![];
                for t in st.subtasks.iter_mut().filter(|t| t.status() == SubtaskStatus::Pending) {
                    if let Some((dep, vd)) = gate.holds(t) {
                        t.set_phase(SubtaskPhase::Blocked { by: dep.clone() });
                        blocked.push((t.def.id.clone(), dep, vd));
                    }
                }
                // A blocked subtask waits again once none of its dependencies is failed any more (the
                // lead retried or accepted them); one still failed keeps it blocked, and is named.
                for t in st.subtasks.iter_mut().filter(|t| t.status() == SubtaskStatus::Blocked) {
                    match gate.holds(t) {
                        None => {
                            t.set_phase(SubtaskPhase::Pending);
                            unblocked.push(t.def.id.clone());
                        }
                        Some((dep, vd)) if t.blocked_by() != Some(dep.as_str()) => {
                            // Still blocked, now on another failed dependency.
                            t.restore(SubtaskPhase::Blocked { by: dep.clone() });
                            blocked.push((t.def.id.clone(), dep, vd));
                        }
                        Some(_) => {}
                    }
                }
                let mut starts = vec![];
                if !st.paused() {
                    let mut running_count = st.subtasks.iter().filter(|t| t.status() == SubtaskStatus::Running).count();
                    let mut busy: HashSet<String> = st
                        .subtasks
                        .iter()
                        .filter(|t| t.status() == SubtaskStatus::Running)
                        .map(|t| t.member.clone())
                        .collect();
                    // Independent verifications go first, so a ready one takes the next free slot
                    // instead of waiting behind subtasks put on the board after it; each group keeps
                    // board order.
                    let mut order: Vec<usize> =
                        (0..st.subtasks.len()).filter(|&i| st.subtasks[i].status() == SubtaskStatus::Pending).collect();
                    order.sort_by_key(|&i| st.subtasks[i].def.verifies.is_none());
                    for i in order {
                        if running_count >= cap {
                            break;
                        }
                        let t = &mut st.subtasks[i];
                        // An automatic retry waits for its moment; the member is free meanwhile.
                        if t.def.deps.iter().all(|d| succeeded.contains(d)) && !busy.contains(&t.member) && t.due(now) {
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
                let finished = !active && !st.runnable();
                // The lead decides what a failure means (it reads it on the board), so nothing
                // waits for the person; the run ends once the lead is done and no subtask is running
                // or can still start.
                // A round after delivery is the lead's turn to end: it delivers it (`Ready`).
                // A lead told what its round leaves unresolved is answering: its report waits for
                // that turn, unless its session is gone.
                let answering = st.lead.answering() && st.main.sid().is_some();
                let outcome = match (st.lead.phase(), finished) {
                    (LeadPhase::Failed(err), true) => Outcome::LeadFailed(err.clone()),
                    (LeadPhase::Ready(_), true) if !answering => Outcome::Deliver,
                    (LeadPhase::Delivered(_), true) if !st.main.in_turn() => Outcome::Settled,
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
            for (id, dep, vd) in blocked {
                let mut data = json!({ "dependency": dep });
                let text = match vd {
                    Some(vd) => {
                        data["verdict"] = json!(vd);
                        format!("{id} 被独立验证 {dep} 的判定「{}」阻塞", vd.label())
                    }
                    None => format!("{id} 被失败的硬依赖 {dep} 阻塞"),
                };
                self.sessions.emit(run, ev(EventKind::SubtaskBlocked, Actor::Janus, text).subtask(&id).data(data));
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
                    if self.deliver_unless_unresolved(run) {
                        return Ok(());
                    }
                }
                Outcome::Settled => {
                    let status = run.hub.st.lock().unwrap().status;
                    if !matches!(status, RecordStatus::Delivered | RecordStatus::Accepted) {
                        self.deliver(run);
                    }
                    return Ok(());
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
            self.sessions.watchdog(run);
            let nap = next_due.map_or(Duration::from_secs(2), |at| {
                at.saturating_duration_since(std::time::Instant::now()).min(Duration::from_secs(2))
            });
            let _ = tokio::time::timeout(nap, run.wake.notified()).await;
        }
    }

    /// The lead's goal ended and nothing can still run: hand over its report, with this round's
    /// subtasks (their evidence, acceptance record, independent verification, trace gaps and risks),
    /// the files the round changed and the lead's own edits, and unfinished subtasks listed as risks.
    /// A round is what happened since the last delivery: the person reviews only that.
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_merge
    // @project-doc docs/domains/20261031-goal_mode.md#delivery_in_goal_mode
    pub(crate) fn deliver(&self, run: &Run) {
        let since = self.last_delivery_seq(&run.hub.id);
        // Listed before the merge below takes them onto the branch.
        let unmerged = run.worktree.as_ref().map(|w| self.unmerged_files(&run.hub.id, w, &run.base_ref));
        // A run in a worktree brings its result to its branch now, unless work since the last
        // merge-back was left unfinished; what takes judgement goes to the lead, unless its last
        // turn left the same stop as it was.
        let merge = run.worktree.as_ref().map(|w| {
            let merge = self.bring_at_delivery(run, w);
            let again = match &merge {
                DeliveryMerge::HandBack(h) => self.merge_stop(&run.hub.id).as_deref() == Some(h.key.as_str()),
                DeliveryMerge::Merged { .. }
                | DeliveryMerge::Nothing
                | DeliveryMerge::Failed(_)
                | DeliveryMerge::Held(_) => false,
            };
            if let DeliveryMerge::Merged { text, data, .. } = &merge {
                self.sessions.emit(run, ev(EventKind::RunMerged, Actor::Janus, text.clone()).data(data.clone()));
            }
            let note = self.delivery_note(&run.hub.id, w, &merge, again);
            let state = merge.state(again);
            let hand_back = match merge {
                DeliveryMerge::HandBack(hand) if !again => Some(hand),
                _ => None,
            };
            (json!({ "state": state, "note": note }), hand_back)
        });
        let result = {
            // Where a finished subtask's result disagreed with the working directory, from its own event.
            // Delivered whatever: without its events the note leaves out the round's subtasks.
            let events = janus_base::config::logged(self.k.db.events(&run.hub.id, 0), "reading the round to deliver")
                .unwrap_or_default();
            let traces = |id: &str, field: &str| -> Vec<String> {
                events
                    .iter()
                    .rev()
                    .find(|e| e.kind() == EventKind::SubtaskSucceeded && e.subtask.as_deref() == Some(id))
                    .and_then(|e| e.data.as_ref()?[field].as_array().cloned())
                    .into_iter()
                    .flatten()
                    .filter_map(|g| g.as_str().map(str::to_owned))
                    .collect()
            };
            let round = round_subtasks(&events, since);
            let st = run.hub.st.lock().unwrap();
            let subtasks: Vec<&Subtask> = st.subtasks.iter().filter(|t| round.contains(t.def.id.as_str())).collect();
            // Everything the round changed comes first: with a lead that did the work itself, it
            // is the only diff there is.
            let mut deliverables: Vec<Value> = st.run_changes.iter().map(|(_, a)| json!(a)).collect();
            let mut evidence = vec![];
            let mut risks: Vec<Value> = vec![];
            let mut acceptance = vec![];
            for t in &subtasks {
                let unfinished = match t.status() {
                    SubtaskStatus::Pending | SubtaskStatus::Running => Some("没有执行"),
                    SubtaskStatus::Blocked => Some("依赖失败，没有执行"),
                    SubtaskStatus::Failed => Some("失败"),
                    SubtaskStatus::Cancelled => Some("已取消"),
                    SubtaskStatus::SkippedByDecision => Some("被负责人取消"),
                    _ => None,
                };
                if let Some(state) = unfinished {
                    risks.push(json!({ "subtask": t.def.id, "text": format!("{}：{state}，没有交付结果", t.def.id) }));
                }
                let r = t.result.clone().unwrap_or_default();
                for a in t.outputs.iter().filter(|a| a.kind == OutputKind::SubtaskChanges) {
                    deliverables.push(json!(a));
                }
                // Every piece of evidence the subtask reported, not only the first.
                for e in &r.evidence {
                    evidence.push(json!({ "subtask": t.def.id, "text": e, "seq": t.last_success_seq }));
                }
                // Who checked this subtask independently, and how that went. Completing a review
                // (`Succeeded`) and confirming the work (`Verdict::Approved`) are distinct: a
                // verifier that rejects the work has `passed == false`. Every verifier that did not
                // confirm the subtask leaves a risk on the delivery: independent verifiers check
                // different things, so one's approval does not cancel another's rejection.
                let verifications: Vec<Verification> = st
                    .subtasks
                    .iter()
                    .filter(|v| v.def.verifies.as_deref() == Some(t.def.id.as_str()))
                    .map(|v| {
                        let vr = v.result.clone().unwrap_or_default();
                        let verdict = v.verdict();
                        Verification {
                            subtask: v.def.id.clone(),
                            status: v.status(),
                            label: v.status().label(),
                            verdict,
                            passed: verdict == Some(Verdict::Approved),
                            summary: vr.summary,
                            checks: vr.checks,
                            evidence: vr.evidence,
                            risks: vr.risks,
                        }
                    })
                    .collect();
                for v in verifications.iter().filter(|v| !v.passed) {
                    let why = match v.verdict {
                        Some(vd) => format!("判定为「{}」", vd.label()),
                        None => format!("状态是 {}", v.label),
                    };
                    risks.push(json!({
                        "subtask": t.def.id,
                        "text": format!("{}：独立验证 {} {why}，结论没有得到确认", t.def.id, v.subtask),
                    }));
                }
                let gaps = if t.trace_gaps.is_empty() { traces(&t.def.id, "traceGaps") } else { t.trace_gaps.clone() };
                let notes =
                    if t.trace_notes.is_empty() { traces(&t.def.id, "traceNotes") } else { t.trace_notes.clone() };
                // A finished subtask that changed files and that no verification checks: the lead may
                // have checked it itself, which its summary has to say.
                let changed = !st.traces.files(&t.def.id).is_empty()
                    || t.outputs.iter().any(|a| a.kind == OutputKind::SubtaskChanges);
                let unverified = t.def.verifies.is_none()
                    && t.status() == SubtaskStatus::Succeeded
                    && changed
                    && verifications.is_empty();
                // The subtask's own risks stay with its record: the delivery's `risks` are what Janus
                // found, so the two are never the same list twice.
                acceptance.push(SubtaskAcceptance {
                    subtask: t.def.id.clone(),
                    title: t.def.title.clone(),
                    status: t.status(),
                    label: t.status().label(),
                    summary: Summary::of(&t.def.accept, &r.checks),
                    checks: r.checks.clone(),
                    verifications,
                    unverified,
                    trace_gaps: gaps,
                    trace_notes: notes,
                    risks: r.risks,
                });
            }
            // What the lead changed itself this round: no subtask's acceptance or independent
            // verification covers it, so its report has to say how it checked it.
            let lead_edits = st.traces.lead_edited_since(since);
            let lead_tools = st.traces.lead_tools_after_plan();
            let lead_outside = st.traces.lead_outside_since(since);
            if !lead_outside.is_empty() {
                risks.push(json!({ "text": format!(
                    "负责人改了工作目录之外的文件：{}（不会随交付合并）",
                    lead_outside.join("、")
                ) }));
            }
            if !lead_tools.is_empty() {
                risks.push(json!({ "text": format!(
                    "负责人在派出子任务后自己调用了资源库工具：{}。它们做的事没有经过子任务的验收和独立验证",
                    lead_tools.iter().cloned().collect::<Vec<_>>().join("、")
                ) }));
            }
            // The newest final reply of the round: a last subtask the lead cancelled, or one that
            // never answered, leaves none of its own, and the delivery must not come out empty.
            if let Some(report) =
                subtasks.iter().rev().find_map(|t| t.outputs.iter().rev().find(|a| a.kind == OutputKind::Report))
            {
                deliverables.push(json!(report));
            }
            // Without Git, the files come from the edits the lead and the round's subtasks reported.
            let changed: Vec<String> = unmerged.unwrap_or_else(|| {
                let mut files: std::collections::BTreeSet<String> = lead_edits.iter().cloned().collect();
                for t in &subtasks {
                    files.extend(st.traces.files(&t.def.id));
                }
                files.into_iter().collect()
            });
            // The lead reports how the goal went, in the last message of the turn that ended it.
            let report = match st.lead.phase() {
                LeadPhase::Ready(text) => LeadReport::of(text),
                _ => LeadReport::default(),
            };
            let merge = match &merge {
                Some((merge, _)) => merge.clone(),
                None => {
                    json!({ "state": MergeState::InPlace, "note": format!("改动直接在工作目录 {} 中，Janus 没有提交。", run.hub.workdir.display()) })
                }
            };
            // The questions the lead handed the person and nobody answered yet: they stay open,
            // and the delivery lists them for the person to decide.
            let decisions: Vec<String> =
                janus_session::history::open_lead_questions(&events).into_iter().map(|(_, q)| q).collect();
            json!({
                "headline": report.headline,
                "summary": report.summary,
                "decisions": decisions,
                "sharedContextSuggestions": shared_context_suggestions(&events, since),
                "deliverables": deliverables,
                "evidence": evidence,
                "acceptance": acceptance,
                "risks": risks,
                "changed": changed,
                "leadEdits": lead_edits,
                "merge": merge,
            })
        };
        {
            let mut st = run.hub.st.lock().unwrap();
            st.lead.delivered();
            st.traces.new_round();
        }
        self.sessions
            .emit(run, ev(EventKind::RunDelivered, Actor::Janus, "负责人完成了目标，交付结果已准备好").data(result));
        janus_base::config::logged(self.sessions.set_status(run, RecordStatus::Delivered), "delivering a run");
        if let Some((_, Some(hand))) = merge
            && let Err(err) = self.hand_merge_to_lead(run, &hand)
        {
            janus_base::config::log(format!("run {}: could not hand the merge to the lead: {err:#}", run.hub.id));
        }
    }
}

impl Runs {
    /// Delete goal run `id` (`App::delete_record`). One still working is refused: its sessions
    /// and attempts would keep writing. A queued one leaves the queue first, so it cannot start
    /// while it is deleted. A delivered run keeps its lead conversation open for more work: it is
    /// taken out of memory and that session stopped before its worktree and files go.
    pub(crate) async fn delete_goal(self: &Arc<Self>, id: &str) -> Result<Deleted, Refused> {
        let _runs = self.registry.revival().await;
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

    /// A goal run being deleted takes its worktree with it; what the branch does not have of it
    /// (`changes_from`: commits after its last merge-back, or since it started, and changes never
    /// committed) is kept as a patch first, whose path is returned. Nothing for a run without one.
    pub(crate) fn remove_worktree_for_delete(&self, row: &RecordRow) -> Result<Option<PathBuf>, Refused> {
        let run_id = row.id.as_str();
        let snapshot = RecordSnapshot::of(&row.snapshot).map_err(Refused::Invalid)?;
        let Some(w) = WorktreeOf::of_snapshot(&snapshot) else { return Ok(None) };
        let kept = self.k.cfg.layout.deleted_runs();
        let from = self.changes_from(run_id, &w, &snapshot.base_ref);
        let _writing = self.worktree_writes.take();
        janus_model::worktrees::remove(&w.repo, &self.worktree_root(run_id), &kept, run_id, &from)
            .map_err(Refused::Invalid)
    }

    /// A turn of a goal run's lead is watched for stalls until it ends (`lead_off_turn`). The
    /// scheduler checks while it runs; between subtasks after a delivery nothing else would, so
    /// the turn checks on its own then.
    // @project-doc docs/domains/20261031-run_lifecycle.md#watchdog
    pub(crate) fn watch_lead_turn(&self, run: &Run) {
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
