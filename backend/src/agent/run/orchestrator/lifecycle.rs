//! Creating and driving a run: the scheduler loop, the watchdog and the delivery.

use super::*;
use crate::agent::run::model::status::MergeState;
use crate::base::lang::tr;

impl App {
    /// What the person is reminded of before a run starts in `team`; they may go ahead
    /// anyway. A git repository's run starts in its own worktree from `HEAD`, and from the changes
    /// not committed yet only when the person chooses to bring them (`Preflight::uncommitted`); a
    /// directory outside git has no worktree, so another run still working there would edit the
    /// same files.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_preflight
    pub async fn preflight(&self, team: &str) -> Result<Preflight> {
        let team = self.team(team)?;
        let (cwd, _) = self.members_for(&team)?;
        if crate::base::git::query(&cwd, &["rev-parse", "--verify", "HEAD"]).await.is_ok() {
            let uncommitted = crate::agent::run::model::worktrees::uncommitted(&cwd);
            if uncommitted.is_empty() {
                return Ok(Preflight::default());
            }
            let l = self.language();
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
        let l = self.language();
        let warnings = self
            .at_work_in(&cwd, l)?
            .into_iter()
            .map(|(kind, title)| match kind {
                RunKind::Chat => tr!(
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

    /// The runs at work in folder `cwd` itself, each with what the lists call it: a goal of a
    /// team outside Git, a chat open in a project. (A goal in a Git repository works
    /// in its own copy, not in the folder.)
    pub(crate) fn at_work_in(&self, cwd: &Path, lang: crate::base::lang::Lang) -> Result<Vec<(RunKind, String)>> {
        let rows = self.db.active_runs_in(&cwd.to_string_lossy())?;
        Ok(rows.iter().map(|r| (r.kind, crate::agent::run::view::row_title(r, lang))).collect())
    }

    pub(crate) fn launch(self: &Arc<Self>, run: Arc<Run>, phase: Phase) {
        run.hub.driving.set(true);
        let app = self.clone();
        tokio::spawn(async move {
            let result = match phase {
                Phase::Start => app.drive(&run).await,
                Phase::Execute => app.execute(&run).await,
                Phase::Goal { resumed } => app.goal(&run, resumed).await,
            };
            app.driver_ended(&run, result);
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
            && !run.hub.st.lock().unwrap().cancelled()
        {
            self.emit(run, failed_event(crate::agent::run::model::status::RunFailure::Failed, &format!("{err:#}")));
            self.set_status(run, RunStatus::Failed);
            // A failed run is rebuilt from its event log when the person continues it.
            self.runs.remove(&run.hub.id);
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

    /// Where a run's worktree lives (see `crate::agent::run::model::worktrees`): its `work` directory.
    pub(crate) fn worktree_dir(&self, run_id: &str) -> PathBuf {
        self.cfg.layout.run(RunKind::Goal, run_id).work
    }

    /// The top of a run's worktree as the agents' tools report it. The run's `workdir` is a folder in
    /// it when its team is a folder inside the repository; git works on the whole worktree.
    pub(crate) fn worktree_root(&self, run_id: &str) -> PathBuf {
        let dir = self.worktree_dir(run_id);
        dir.canonicalize().unwrap_or(dir)
    }

    /// The places of a run or chat (`Layout::run`).
    pub(crate) fn dirs(&self, run: &Run) -> crate::base::layout::RunDirs {
        self.cfg.layout.run(run.kind, &run.hub.id)
    }

    /// Copy each member's skills into its bundle, so later edits to the library do not change
    /// the run and no agent reads the library itself.
    // @project-doc docs/domains/20261116-resource_library.md#delivery
    pub(crate) fn bundle_members(
        &self,
        dirs: &crate::base::layout::RunDirs,
        members: &[Member],
        lang: crate::base::lang::Lang,
    ) -> Result<()> {
        let uses = self.db.skill_uses()?.into_iter().map(|(id, (n, _))| (id, n)).collect();
        for m in members {
            crate::library::bundle(&self.store_dir(), m.kind, &m.resources, &uses, &dirs.bundle(&m.id), lang)?;
        }
        Ok(())
    }

    pub(super) async fn drive(self: &Arc<Self>, run: &Arc<Run>) -> Result<()> {
        let mut data = json!({
            "goal": run.goal, "workdir": run.hub.workdir, "git": run.git, "baseRef": run.base_ref, "images": run.goal_images
        });
        if let Some(w) = &run.worktree {
            data["worktree"] =
                json!({ "repo": w.repo, "included": w.included, "carried": w.carried, "branch": w.branch });
        }
        self.emit(run, ev(EventKind::RunCreated, "user", format!("创建目标：{}", run.goal)).data(data));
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
            let cap = self.cfg.max_concurrent_attempts.max(1);
            let (starts, blocked, unblocked, outcome) = {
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
                    for t in st.subtasks.iter_mut().filter(|t| t.status() == SubtaskStatus::Pending) {
                        if running_count >= cap {
                            break;
                        }
                        if t.def.deps.iter().all(|d| succeeded.contains(d)) && !busy.contains(&t.member) {
                            busy.insert(t.member.clone());
                            running_count += 1;
                            t.attempts += 1;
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
                let outcome = match (&st.lead.phase, finished) {
                    (LeadPhase::Failed(err), true) => Outcome::LeadFailed(err.clone()),
                    (LeadPhase::Ready(_), true) => Outcome::Deliver,
                    (LeadPhase::Delivered(_), true) if !st.main.in_turn() => Outcome::Settled,
                    _ if !active && starts.is_empty() && st.paused() => Outcome::Paused,
                    _ => Outcome::Running,
                };
                (starts, blocked, unblocked, outcome)
            };
            for id in unblocked {
                self.emit(
                    run,
                    ev(EventKind::SubtaskUnblocked, "janus", format!("{id} 的依赖不再失败，重新等待开始")).subtask(&id),
                );
            }
            for (id, dep, vd) in blocked {
                let mut data = json!({ "dependency": dep, "kind": "hard" });
                let text = match vd {
                    Some(vd) => {
                        data["verdict"] = json!(vd);
                        format!("{id} 被独立验证 {dep} 的判定「{}」阻塞", vd.label())
                    }
                    None => format!("{id} 被失败的硬依赖 {dep} 阻塞"),
                };
                self.emit(run, ev(EventKind::SubtaskBlocked, "janus", text).subtask(&id).data(data));
            }
            for (id, n, member, attempt_id) in starts {
                if n == 1 {
                    self.emit(
                        run,
                        ev(EventKind::SubtaskReady, "janus", format!("{id} 的依赖已满足，进入 ready"))
                            .subtask(&id)
                            .data(json!({ "subtasks": [id] })),
                    );
                    self.emit(
                        run,
                        ev(
                            EventKind::SubtaskAssigned,
                            "janus",
                            format!("{id} 分配给 {}", run.hub.member_name(&member)),
                        )
                        .subtask(&id)
                        .to(&member)
                        .data(json!({ "member": member })),
                    );
                }
                self.emit(
                    run,
                    ev(EventKind::AttemptLaunchRequested, "janus", format!("准备启动 {id} 第 {n} 次尝试"))
                        .subtask(&id)
                        .attempt(n)
                        .data(json!({ "attemptId": attempt_id })),
                );
                let (app, run, id) = (self.clone(), run.clone(), id.clone());
                tokio::spawn(async move { app.run_attempt(&run, &id, n, &attempt_id).await });
            }
            match outcome {
                Outcome::Deliver => {
                    self.deliver(run);
                    return Ok(());
                }
                Outcome::Settled => {
                    let status = run.hub.st.lock().unwrap().status;
                    if !matches!(status, RunStatus::Delivered | RunStatus::Accepted) {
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
                    if status != RunStatus::Running {
                        self.set_status(run, RunStatus::Running);
                    }
                }
            }
            self.watchdog(run);
            let _ = tokio::time::timeout(Duration::from_secs(2), run.wake.notified()).await;
        }
    }

    /// Tell the lead about running attempts that show no sign of work: nothing from the session
    /// for `stall_after`, while the agent is not waiting on a person (a question, an approval, a
    /// form, a takeover). Each quiet spell is reported once. The watchdog only reports; the lead
    /// decides whether to wait, redirect, retry or cancel. The lead's own session is watched the
    /// same way and reported to the person (`lead.stalled`): nobody above the lead would notice.
    // @project-doc docs/domains/20261031-run_lifecycle.md#watchdog
    pub(crate) fn watchdog(&self, run: &Run) {
        let now = now_ms();
        let limit = self.cfg.stall_after.as_millis() as i64;
        let due: Vec<(SessionKey, i64, i64)> = run
            .hub
            .watch
            .lock()
            .unwrap()
            .iter_mut()
            .filter_map(|(session, w)| {
                if w.human || w.waits > 0 {
                    // Waiting on a person is not the agent's silence; the clock starts once they are done.
                    w.last_ms = now;
                    return None;
                }
                if w.idle_noticed || now - w.last_ms < limit {
                    return None;
                }
                w.idle_noticed = true;
                Some((session.clone(), w.attempt, now - w.last_ms))
            })
            .collect();
        for (session, n, idle) in due {
            let SessionKey::Subtask(subtask) = session else {
                self.emit(
                    run,
                    ev(
                        EventKind::LeadStalled,
                        "janus",
                        format!("负责人已有 {} 没有任何动静", span(idle, crate::base::lang::Lang::Zh)),
                    )
                    .to("user")
                    .data(json!({ "reason": StallReason::Idle, "idleMs": idle })),
                );
                continue;
            };
            self.emit(
                run,
                ev(
                    EventKind::SubtaskStalled,
                    "janus",
                    format!("{subtask} 已有 {} 没有任何动静", span(idle, crate::base::lang::Lang::Zh)),
                )
                .subtask(&subtask)
                .attempt(n)
                .to("lead")
                .data(json!({ "reason": StallReason::Idle, "idleMs": idle })),
            );
        }
    }

    /// Record a finished tool call (its ACP record, see `call_fingerprint`) and detect period-1
    /// (`AAAAA`), period-2 (`ABABABAB`) and period-3 (`ABCABCABC`) loops, alerting the lead (or
    /// the person, for the lead itself).
    // @project-doc docs/domains/20261031-run_lifecycle.md#watchdog
    pub(super) fn watch_call(&self, run: &Run, session: &SessionKey, entry: &Value) {
        let call = call_fingerprint(entry);
        let title = entry["title"].as_str().unwrap_or("工具调用");
        let hit = {
            let mut watch = run.hub.watch.lock().unwrap();
            let Some(w) = watch.get_mut(session) else { return };
            w.calls.record(call, title).map(|(p, r, pat)| (w.attempt, p, r, pat))
        };
        let Some((n, period, repeats, pattern)) = hit else { return };
        let text_body = if period == 1 {
            format!("连续 {repeats} 次做同样的调用：{pattern}")
        } else {
            format!("连续 {repeats} 轮重复调用序列：{pattern}")
        };
        let SessionKey::Subtask(subtask) = session else {
            self.emit(
                run,
                ev(EventKind::LeadStalled, "janus", format!("负责人{text_body}")).to("user").data(
                    json!({ "reason": StallReason::Loop, "tool": pattern, "repeats": repeats, "period": period }),
                ),
            );
            return;
        };
        self.emit(
            run,
            ev(EventKind::SubtaskStalled, "janus", format!("{subtask} {text_body}"))
                .subtask(subtask)
                .attempt(n)
                .to("lead")
                .data(json!({ "reason": StallReason::Loop, "tool": pattern, "repeats": repeats, "period": period })),
        );
    }

    /// The lead's goal ended and nothing can still run: hand over its report, with this round's
    /// subtasks (their evidence, acceptance record, independent verification, trace gaps and risks),
    /// the files the round changed and the lead's own edits, and unfinished subtasks listed as risks.
    /// A round is what happened since the last delivery: the person reviews only that.
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_model
    // @project-doc docs/domains/20261031-goal_mode.md#delivery_in_goal_mode
    pub(crate) fn deliver(&self, run: &Run) {
        let since = self.last_delivery_seq(&run.hub.id);
        // Listed before the merge below takes them onto the branch.
        let unmerged = run.worktree.as_ref().map(|w| self.unmerged_files(&run.hub.id, w, &run.base_ref));
        // A run in a worktree brings its result to its branch now; what takes judgement goes to
        // the lead, unless its last turn left the same stop as it was.
        let merge = run.worktree.as_ref().map(|w| {
            let merge = self.merge_at_delivery(&run.hub.id, w, &run.base_ref, &run.goal);
            let again = match &merge {
                DeliveryMerge::HandBack(h) => self.merge_stop(&run.hub.id).as_deref() == Some(h.key.as_str()),
                DeliveryMerge::Merged { .. } | DeliveryMerge::Nothing | DeliveryMerge::Failed(_) => false,
            };
            if let DeliveryMerge::Merged { text, data } = &merge {
                self.emit(run, ev(EventKind::RunMerged, "janus", text.clone()).data(data.clone()));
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
            let events = crate::base::config::logged(self.db.events(&run.hub.id, 0), "reading the round to deliver")
                .unwrap_or_default();
            let trace_gaps = |id: &str| -> Vec<String> {
                events
                    .iter()
                    .rev()
                    .find(|e| e.kind() == EventKind::SubtaskSucceeded && e.subtask.as_deref() == Some(id))
                    .and_then(|e| e.data.as_ref()?["traceGaps"].as_array().cloned())
                    .into_iter()
                    .flatten()
                    .filter_map(|g| g.as_str().map(str::to_owned))
                    .collect()
            };
            // This round's subtasks: every one handed out, started or settled since the last
            // delivery. A note about an older subtask (a stall reminder, a message) leaves it out.
            let round: HashSet<&str> = events
                .iter()
                .filter(|e| e.seq > since && works_on_subtask(e.kind()))
                .filter_map(|e| e.subtask.as_deref())
                .collect();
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
                let gaps = if t.trace_gaps.is_empty() { trace_gaps(&t.def.id) } else { t.trace_gaps.clone() };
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
                    risks: r.risks,
                });
            }
            // What the lead changed itself this round: no subtask's acceptance or independent
            // verification covers it, so its report has to say how it checked it.
            let lead_edits = st.traces.lead_edited_since(since);
            let lead_tools = st.traces.lead_tools_after_plan();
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
            let report = match &st.lead.phase {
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
                super::recovery::open_lead_questions(&events).into_iter().map(|(_, q)| q).collect();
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
            if let LeadPhase::Ready(text) = &st.lead.phase {
                st.lead.phase = LeadPhase::Delivered(text.clone());
            }
            st.traces.new_round();
        }
        self.emit(run, ev(EventKind::RunDelivered, "janus", "负责人完成了目标，交付结果已准备好").data(result));
        self.set_status(run, RunStatus::Delivered);
        if let Some((_, Some(hand))) = merge
            && let Err(err) = self.hand_merge_to_lead(run, &hand)
        {
            crate::base::config::log(format!("run {}: could not hand the merge to the lead: {err:#}", run.hub.id));
        }
    }

    /// Delete a run and everything Janus kept for it: its rows in SQLite, its places in Janus home
    /// (`RunDirs`: what it recorded, the folder it worked in, its logs) and the transcripts its
    /// sessions left in the agents' own configuration directories. A run that is still working is refused, because its sessions and attempts would keep writing;
    /// stop it first. A chat has only its own session, which is stopped here. The team's own
    /// files are not touched.
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_delete
    pub async fn delete_run(self: &Arc<Self>, run_id: &str) -> Result<(), Refused> {
        let _turn = self.runs.revival().await;
        let row = self.db.run(run_id)?;
        let Some(row) = row else { return Err(Refused::NotFound) };
        run_ops::allowed(&self.stored_facts(&row), RunOp::Delete)?;
        // A queued run is taken off the queue first, so it cannot start while it is deleted.
        if row.status == RunStatus::Queued && !self.leave_queue_for_delete(run_id)? {
            return Err(Refused::Conflict(anyhow::anyhow!("任务刚刚开始，先停止任务再删除")));
        }
        // A delivered run keeps its lead conversation open for more work; take the run out of the
        // live map first, then stop those sessions before the rows they could still write to are gone.
        let live = self.runs.remove(run_id);
        self.views.forget(run_id);
        if let Some(run) = live {
            run.hub.log.close();
            let conns: Vec<Arc<AcpConn>> = {
                let mut st = run.hub.st.lock().unwrap();
                st.pending.clear();
                st.sessions.drain().map(|(_, s)| s.conn).collect()
            };
            for c in conns {
                c.kill().await;
            }
            // No library server starts for it any more, and a session or server making its log
            // right now finishes first (`Hub::files`): one still opening stops itself on seeing the
            // mark, so nothing is written into the folders removed below.
            run.hub.router.close();
            drop(run.hub.files.write().unwrap_or_else(|p| p.into_inner()));
        }
        // The run's worktree goes too; changes never committed are kept as a patch first.
        if let Some(repo) = row.snapshot["worktree"]["repo"].as_str() {
            let kept = self.cfg.layout.deleted_runs();
            let removed = {
                let _writing = self.worktree_writes.take();
                crate::agent::run::model::worktrees::remove(Path::new(repo), &self.worktree_root(run_id), &kept, run_id)
            };
            match removed {
                Ok(Some(patch)) => crate::base::config::log(format!(
                    "run {run_id} deleted; its uncommitted changes are kept in {}",
                    patch.display()
                )),
                Ok(None) => {}
                Err(err) => return Err(Refused::Invalid(err)),
            }
        }
        // The files go before the rows: the row is what lets a second request find the run, so a
        // file that could not be removed is removed by trying again.
        let agents: HashSet<&str> =
            row.snapshot["members"].as_array().into_iter().flatten().filter_map(|m| m["agent"].as_str()).collect();
        let sessions = self.db.run_sessions(run_id)?;
        for agent in agents {
            self.forget_sessions(agent, &sessions)?;
        }
        let dirs = self.cfg.layout.run(row.kind, run_id);
        for path in [&dirs.data, &dirs.work, &dirs.logs] {
            if let Err(err) = std::fs::remove_dir_all(path)
                && err.kind() != std::io::ErrorKind::NotFound
            {
                return Err(Refused::Invalid(anyhow!("删除 {} 失败：{err}", path.display())));
            }
        }
        self.db.delete_run(run_id)?;
        // Other clients drop it from their lists (and the runs queued behind it move up).
        self.run_changed(run_id, row.status);
        Ok(())
    }
}

/// What makes two finished tool calls the same call for loop detection: the tool, its whole
/// input and what came back (output, content such as an edit's diff, status). Editing one file
/// again with different text, or a test run whose output changed, is progress, not a repeat.
/// Durations and times of day in what came back do not count (`steady`): the same failing test
/// run again reports a new duration every time and is still the same call. Only the hash is kept.
// @project-doc docs/domains/20261031-run_lifecycle.md#watchdog
pub(super) fn call_fingerprint(entry: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    for key in ["kind", "title", "rawInput", "status"] {
        entry[key].to_string().hash(&mut h);
    }
    for out in [&entry["rawOutput"], &entry["content"], &entry["_meta"]["terminal_output"]] {
        steady(out).to_string().hash(&mut h);
    }
    h.finish()
}

/// A tool result with every string's durations and times of day taken out (`steady_text`).
fn steady(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(steady_text(s)),
        Value::Array(items) => Value::Array(items.iter().map(steady).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), steady(v))).collect()),
        other => other.clone(),
    }
}

/// Text with what changes on every run of the same command replaced: a number followed by a
/// time unit (`0.23s`, `120 ms`) becomes `#s` / `# ms`, a time of day (`12:34:56.789`) becomes
/// `#:#`. Other numbers, such as how many tests failed, stay.
fn steady_text(text: &str) -> String {
    const UNITS: [&str; 15] =
        ["ns", "us", "µs", "ms", "s", "sec", "secs", "second", "seconds", "m", "min", "mins", "minute", "minutes", "h"];
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let starts_number =
            chars[i].is_ascii_digit() && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_'));
        if !starts_number {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len()
            && (chars[i].is_ascii_digit()
                || (matches!(chars[i], '.' | ':') && chars.get(i + 1).is_some_and(char::is_ascii_digit)))
        {
            i += 1;
        }
        if chars[start..i].contains(&':') {
            // After a colon it is a position, `parser.rs:42:15`, not a time of day (AT-13).
            if start > 0 && chars[start - 1] == ':' {
                out.extend(&chars[start..i]);
            } else {
                out.push_str("#:#");
            }
            continue;
        }
        let gap = usize::from(chars.get(i) == Some(&' '));
        let unit_end = (i + gap..chars.len()).find(|&k| !chars[k].is_alphabetic()).unwrap_or(chars.len());
        let unit: String = chars[i + gap..unit_end].iter().collect();
        if UNITS.contains(&unit.as_str()) {
            out.push('#');
            out.extend(&chars[i..unit_end]);
            i = unit_end;
        } else {
            out.extend(&chars[start..i]);
        }
    }
    out
}

/// Recent finished tool calls of one session, for loop detection: a ring buffer of the last
/// `WINDOW` calls `(fingerprint, short_title)` for multi-step cycles, and the length of the
/// current run of identical calls, which keeps counting past the window.
#[derive(Default)]
pub(super) struct CallLoop {
    recent: VecDeque<(u64, String)>,
    /// Calls remaining before another multi-step loop report may fire.
    cooldown: u32,
    /// How many times in a row the latest call was made.
    streak: u32,
}

impl CallLoop {
    const WINDOW: usize = 12;

    /// Record a call and detect period-1 (`AAAAA`, reported at every 5th repeat), period-2
    /// (`ABABABAB`, 4 cycles = 8 calls) or period-3 (`ABCABCABC`, 3 cycles = 9 calls) loops.
    pub(super) fn record(&mut self, call: u64, title: &str) -> Option<(u32, u32, String)> {
        let recent = &mut self.recent;
        self.streak = if recent.back().is_some_and(|(h, _)| *h == call) { self.streak + 1 } else { 1 };
        recent.push_back((call, clip(title, 36)));
        if recent.len() > Self::WINDOW {
            recent.pop_front();
        }
        let same = self.streak;
        if same >= LOOP_REPEAT && same.is_multiple_of(LOOP_REPEAT) {
            self.cooldown = 0;
            return Some((1, same, clip(title, 60)));
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return None;
        }
        if recent.len() >= 8 {
            let s = recent.len() - 8;
            let (h0, t0) = &recent[s];
            let (h1, t1) = &recent[s + 1];
            if h0 != h1 && (0..8).all(|i| recent[s + i].0 == if i % 2 == 0 { *h0 } else { *h1 }) {
                self.cooldown = 7;
                return Some((2, 4, format!("{t0} → {t1}")));
            }
        }
        if recent.len() >= 9 {
            let s = recent.len() - 9;
            let (h0, t0) = &recent[s];
            let (h1, t1) = &recent[s + 1];
            let (h2, t2) = &recent[s + 2];
            if !(h0 == h1 && h1 == h2) && (0..9).all(|i| recent[s + i].0 == recent[s + (i % 3)].0) {
                self.cooldown = 8;
                return Some((3, 3, format!("{t0} → {t1} → {t2}")));
            }
        }
        None
    }
}

#[cfg(test)]
mod loop_tests {
    use super::*;

    #[test]
    fn loop_detector_catches_single_and_alternating_cycles() {
        let mut calls = CallLoop::default();
        for i in 1..=4 {
            assert!(calls.record(10, "cat x").is_none(), "step {i}");
        }
        assert_eq!(calls.record(10, "cat x"), Some((1, 5, "cat x".into())));

        let mut calls = CallLoop::default();
        for i in 0..7 {
            let (h, t) = if i % 2 == 0 { (1, "Edit foo.rs") } else { (2, "cargo test") };
            assert!(calls.record(h, t).is_none());
        }
        assert_eq!(calls.record(2, "cargo test"), Some((2, 4, "Edit foo.rs → cargo test".into())));
        // Cooldown prevents firing again on the very next step.
        assert!(calls.record(1, "Edit foo.rs").is_none());

        let mut calls = CallLoop::default();
        let steps = [(1, "read"), (2, "edit"), (3, "test")];
        for i in 0..8 {
            let (h, t) = steps[i % 3];
            assert!(calls.record(h, t).is_none());
        }
        assert_eq!(calls.record(3, "test"), Some((3, 3, "read → edit → test".into())));
    }

    fn edit(text: &str) -> Value {
        json!({
            "kind": "edit", "title": "Edit api.rs", "status": "completed",
            "rawInput": { "file_path": "api.rs", "old_string": "x", "new_string": text },
            "content": [{ "type": "diff", "path": "api.rs", "oldText": "x", "newText": text }]
        })
    }

    fn test_run(output: &str) -> Value {
        json!({
            "kind": "execute", "title": "cargo test", "status": "completed",
            "rawInput": { "command": ["cargo", "test"] }, "rawOutput": output
        })
    }

    fn reports(calls: &[Value]) -> Vec<(u32, u32, String)> {
        let mut seen = CallLoop::default();
        calls.iter().filter_map(|c| seen.record(call_fingerprint(c), c["title"].as_str().unwrap())).collect()
    }

    /// Editing one file over and over with different text is progress, not a loop.
    #[test]
    fn edits_of_one_file_with_different_text_are_not_a_loop() {
        let edits: Vec<Value> = (0..10).map(|i| edit(&format!("fn v{i}() {{}}"))).collect();
        assert!(reports(&edits).is_empty());
    }

    /// Edit and test in turn while the test output changes is progress, not an `ABAB` loop.
    #[test]
    fn edit_and_test_in_turn_with_changing_output_is_not_a_loop() {
        let calls: Vec<Value> = (0..12)
            .map(|i| if i % 2 == 0 { edit(&format!("v{i}")) } else { test_run(&format!("{i} failed")) })
            .collect();
        assert!(reports(&calls).is_empty());
    }

    /// The very same call with the very same result is still a loop, alone or in alternation.
    #[test]
    fn identical_calls_and_results_are_still_a_loop() {
        let same: Vec<Value> = (0..5).map(|_| edit("fn a() {}")).collect();
        assert_eq!(reports(&same), vec![(1, 5, "Edit api.rs".into())]);
        let calls: Vec<Value> = (0..8).map(|i| if i % 2 == 0 { edit("v") } else { test_run("1 failed") }).collect();
        assert_eq!(reports(&calls), vec![(2, 4, "Edit api.rs → cargo test".into())]);
    }

    /// The same failing test run again, with a new duration and timestamp each time, is a loop;
    /// a different number of failures is not.
    #[test]
    fn durations_and_times_in_the_output_do_not_make_a_new_call() {
        let runs: Vec<Value> = (0..5)
            .map(|i| {
                test_run(&format!("[10:0{i}:1{i}.5{i}] test a ... FAILED\n1 failed; finished in 0.{i}3s ({i}00 ms)"))
            })
            .collect();
        assert_eq!(reports(&runs), vec![(1, 5, "cargo test".into())]);
        assert_eq!(
            steady_text("2 failed in 1.25s, 300 ms, at 09:15:02, 3 runs, v12 at 5m"),
            "2 failed in #s, # ms, at #:#, 3 runs, v12 at #m"
        );
        let progress: Vec<Value> = (0..5).map(|i| test_run(&format!("{} failed; finished in 0.2s", 5 - i))).collect();
        assert!(reports(&progress).is_empty());
        // A compiler error moving through the file is progress, not a loop (AT-13).
        assert_eq!(steady_text("error at src/parser.rs:42:15"), "error at src/parser.rs:42:15");
        let fixing: Vec<Value> = (0..5)
            .map(|i| test_run(&format!("error[E0308]: mismatched types\n --> src/parser.rs:{}:15", 40 + i)))
            .collect();
        assert!(reports(&fixing).is_empty());
    }

    #[test]
    fn a_repeated_call_is_reported_every_fifth_time_past_the_window() {
        let mut calls = CallLoop::default();
        let reports: Vec<u32> = (0..50).filter_map(|_| calls.record(10, "cat x")).map(|(_, n, _)| n).collect();
        assert_eq!(reports, vec![5, 10, 15, 20, 25, 30, 35, 40, 45, 50]);
        // A different call ends the streak; the count starts over.
        assert!(calls.record(11, "ls").is_none());
        let again: Vec<u32> = (0..5).filter_map(|_| calls.record(10, "cat x")).map(|(_, n, _)| n).collect();
        assert_eq!(again, vec![5]);
    }
}

#[cfg(test)]
mod delete_tests {
    use super::*;

    fn finished_app(name: &str) -> (Arc<App>, PathBuf) {
        let dir = crate::base::scratch::dir(&format!("delete-{name}"));
        let app = test_app(&dir);
        app.db.insert_run("r1", RunKind::Goal, "g", "/tmp", &json!({}), 1).unwrap();
        app.db.set_run_status("r1", RunStatus::Cancelled).unwrap();
        let event = |seq, kind: &str| Event {
            run_id: "r1".into(),
            seq,
            ts: 1,
            kind: kind.into(),
            actor: "user".into(),
            to: None,
            subtask: None,
            attempt: None,
            text: kind.into(),
            data: None,
        };
        app.db.insert_event(&event(1, "run.created")).unwrap();
        app.db.insert_event(&event(2, "run.cancelled")).unwrap();
        let dirs = app.cfg.layout.run(RunKind::Goal, "r1");
        for path in [dirs.outputs("T1"), dirs.bundle("lead"), dirs.attachments(), dirs.logs.clone()] {
            std::fs::create_dir_all(path).unwrap();
        }
        (app, dir)
    }

    /// A run that can still write is refused; nothing is removed.
    #[tokio::test]
    async fn a_run_that_is_still_working_cannot_be_deleted() {
        let (app, dir) = finished_app("active");
        app.db.set_run_status("r1", RunStatus::Running).unwrap();
        assert!(matches!(app.delete_run("r1").await, Err(Refused::Conflict(_))));
        assert!(app.db.run("r1").unwrap().is_some());
        assert_eq!(app.db.events("r1", 0).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A finished run takes its rows and every directory Janus kept for it; a second request
    /// finds nothing to delete.
    #[tokio::test]
    async fn deleting_a_finished_run_removes_its_rows_and_directories() {
        let (app, dir) = finished_app("finished");
        app.delete_run("r1").await.unwrap();
        assert!(app.db.run("r1").unwrap().is_none());
        assert!(app.db.events("r1", 0).unwrap().is_empty());
        let dirs = app.cfg.layout.run(RunKind::Goal, "r1");
        for path in [&dirs.data, &dirs.work, &dirs.logs] {
            assert!(!path.exists(), "{} should be gone", path.display());
        }
        assert!(matches!(app.delete_run("r1").await, Err(Refused::NotFound)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A directory that cannot be removed keeps the run, so the same request removes the rest
    /// once the file system lets it.
    #[tokio::test]
    async fn a_delete_that_could_not_remove_a_directory_can_be_repeated() {
        use std::os::unix::fs::PermissionsExt;
        let (app, dir) = finished_app("retry");
        let locked = app.cfg.layout.run(RunKind::Goal, "r1").log("locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("lead.log"), "x").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o500)).unwrap();

        assert!(matches!(app.delete_run("r1").await, Err(Refused::Invalid(_))));
        assert!(app.db.run("r1").unwrap().is_some(), "the run is still there to delete again");

        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
        app.delete_run("r1").await.unwrap();
        assert!(app.db.run("r1").unwrap().is_none());
        let dirs = app.cfg.layout.run(RunKind::Goal, "r1");
        for path in [&dirs.data, &dirs.work, &dirs.logs] {
            assert!(!path.exists(), "{} should be gone", path.display());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Whether a subtask's event is the subtask being worked on: handed out, started, or moved to another
/// status. A delivery's round is the subtasks with one of these since the delivery before.
fn works_on_subtask(kind: EventKind) -> bool {
    matches!(kind, EventKind::SubtaskAssigned | EventKind::AttemptStarted) || SubtaskStatus::after(kind).is_some()
}
