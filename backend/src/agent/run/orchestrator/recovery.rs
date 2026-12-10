//! Resuming a run and recovering after a restart.
//!
//! After a restart nothing is running: close orphaned attempts and mark their runs interrupted.
//! Bring an interrupted run back from its event log: finished subtasks stay finished, unfinished
//! ones start again (reopening their old session when possible), and the lead goes on in its own
//! session when its agent can load it, or in a new one told where the board stands.

use super::actions::{never_started, reached_agent, taken_back};
use super::*;
use crate::agent::record::RecordKind;

/// What a restart left for the person to pick up says on record.
const INTERRUPTED_FOR_THE_PERSON: &str =
    "编排器重启，进行中的 Agent 会话已关闭。可以从中断处继续，或者直接给某个 Agent 发消息";

impl App {
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    /// Open run `run_id` again for the person (`resume_run_by`).
    pub async fn resume_run(self: &Arc<Self>, run_id: &str) -> Result<Arc<Run>> {
        self.resume_run_by(run_id, Asker::Person).await
    }

    /// Open run `run_id` again, its agents waiting for seats as `asker` (a Loop's timer as a
    /// schedule, the person's message first).
    pub async fn resume_run_by(self: &Arc<Self>, run_id: &str, asker: Asker) -> Result<Arc<Run>> {
        // A session closing to free its seat (`park`) is not reused: wait for its run to leave
        // memory, then open it anew, so nothing sent now goes to the closing session.
        for _ in 0..600 {
            match self.run(run_id) {
                Some(run) if run.hub.st.lock().unwrap().main.parking() => {
                    tokio::time::sleep(Duration::from_millis(50)).await
                }
                _ => break,
            }
        }
        let _turn = self.runs.revival().await;
        if let Some(run) = self.run(run_id) {
            return Ok(run);
        }
        let row = self.db.record(run_id)?.context("run not found")?;
        if row.kind != RecordKind::Goal {
            bail!("对话、值班和整理不是目标任务");
        }
        let previous = row.status;
        // Delivered and accepted runs reopen as a conversation; interrupted and failed runs
        // rebuild the board and continue the goal.
        let conversation = matches!(previous, RunStatus::Delivered | RunStatus::Accepted);
        if !RecordKind::Goal.resumable(previous).map_err(|why| anyhow!(why))? {
            bail!("只有中断、失败、已交付或已验收的子任务可以继续");
        }
        let events = self.db.events(run_id, 0)?;
        let config = &row.snapshot;
        let mut members: Vec<Member> =
            serde_json::from_value(config["members"].clone()).context("这个子任务的团队记录无法读取")?;
        for m in members.iter_mut() {
            // A conversation only needs the lead. A collaborator's runtime may have changed or
            // been removed since the run; its subtask will report that if new work uses it.
            if conversation && !m.lead {
                continue;
            }
            self.spec_for(&m.agent)?;
        }
        let base_ref = config["baseRef"].as_str().unwrap_or("").to_string();
        let workdir = PathBuf::from(row.workdir.as_str());
        // An accepted run's worktree was removed; working again brings it back where the last
        // merge-back left the result (or where the run started).
        let worktree = WorktreeOf::of_snapshot(config);
        if let Some(w) = &worktree {
            let merged = self.last_merged(run_id)?;
            let _writing = self.worktree_writes.take();
            crate::agent::run::model::worktrees::ensure(
                &w.repo,
                &self.worktree_root(run_id),
                merged.as_deref().unwrap_or(&base_ref),
                run_id,
            )?;
        }
        let run = Arc::new(Run::new(RunRecord {
            id: run_id.to_string(),
            goal: row.goal.as_str().to_string(),
            workdir,
            worktree,
            members,
            git: config["git"] == true && !base_ref.is_empty(),
            base_ref,
            shared_context: config["team"]["sharedContext"].as_str().unwrap_or("").trim().to_string(),
            goal_images: config["goalImages"].as_array().cloned().unwrap_or_default(),
            lang: crate::base::lang::Lang::of_snapshot(config),
            last_seq: self.db.max_seq(run_id)?,
            status: if conversation { previous } else { RunStatus::Running },
            asker,
        }));

        // The board's subtasks are every orchestration the lead got accepted.
        // Each with the last event before its orchestration: what the lead knew when it planned it.
        let board: Vec<_> = events
            .iter()
            .filter(|e| e.kind() == EventKind::OrchestrationAccepted)
            .filter_map(|e| {
                let d = e.data.as_ref()?;
                Some((e.seq, d["plannedSeq"].as_i64(), d["subtasks"].as_array()?))
            })
            .flat_map(|(seq, planned, subtasks)| subtasks.iter().map(move |t| (seq, planned, t)))
            .collect();
        let (mut done, mut open) = (0, 0);
        let mut subtasks = vec![];
        for (accepted_seq, planned, item) in board {
            let (mut subtask, reload) = restored_subtask(&events, accepted_seq, planned, item)?;
            if subtask.status() == SubtaskStatus::Succeeded {
                done += 1;
            } else {
                open += 1;
                subtask.reload = reload;
            }
            subtasks.push(subtask);
        }
        run.hub.st.lock().unwrap().subtasks = subtasks;
        // What the subtasks left in the working directory and what was already reported about it, so peers,
        // conflicts and the out-of-date marks carry on where they were.
        restore_traces(&mut run.hub.st.lock().unwrap(), &events);
        // Messages that were sent, queued or left for an agent but never reached it survive the
        // restart: every message not delivered, not joined into a turn (steer / prompt) and not
        // taken back. One sent after taking back a message the agent read says so again.
        restore_notes(&mut run.hub.st.lock().unwrap(), &events, run.hub.lang);
        // The lead's questions to the person outlive the session that asked: they wait again.
        for (key, _) in open_lead_questions(&events) {
            let _ = self.add_pending(&run, &key, Owner { session: SessionKey::Lead, attempt: 0 }, Ask::Question);
        }
        // A delivered goal comes back delivered, before its session opens: until a message opens
        // a turn, nobody reads its board (`RunSt::lead_on_duty`).
        if conversation {
            run.hub.st.lock().unwrap().lead.phase = LeadPhase::Delivered(delivery_summary(&events));
        }
        self.runs.insert(run.clone());
        if conversation {
            // No scheduler and no automatic goal: the lead session comes back for a regular
            // conversation, and the message that asked for it is queued as a note.
            self.spawn_conversation(run.clone());
            return Ok(run);
        }
        self.set_status(&run, RunStatus::Running);
        // What each subtask came back as, so the app rebuilds the same state.
        let restored: Vec<Value> = run
            .hub
            .st
            .lock()
            .unwrap()
            .subtasks
            .iter()
            .map(|t| json!({ "id": t.def.id, "status": t.status(), "blockedBy": t.blocked_by() }))
            .collect();
        // Only a restart continues a goal on a schedule's behalf; the person continues it by hand.
        let auto = asker == Asker::Schedule;
        let (actor, who) = if auto { ("janus", "服务重启后自动") } else { ("user", "") };
        self.emit(
            &run,
            ev(
                EventKind::RunRecovered,
                actor,
                format!("{who}从中断处继续：看板上 {done} 个子任务已完成，{open} 个子任务接着做，负责人接着推进目标"),
            )
            .data(json!({ "status": "running", "done": done, "open": open, "subtasks": restored, "auto": auto })),
        );
        self.launch(run.clone(), Phase::Goal { resumed: true });
        Ok(run)
    }

    /// What happens to unfinished run `run_id` once the restarted service listens. A goal goes on
    /// by itself: nobody may be watching (a Loop dispatched it, the person is away), and work left
    /// interrupted would wait forever. A run the person paused waits for them. So does one that
    /// went on by itself after the last restart and was cut off again before any agent did
    /// anything: continuing it once more might only repeat whatever stopped the service.
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    fn goes_on_after_restart(&self, run_id: &str) -> Result<AfterRestart> {
        // Paused as the run's view replays it: the same rule as the service's memory
        // (`RunStatus::holds_pause`), so a pause the run moved on from (delivered, then a message)
        // or a continue ended does not hold.
        if self.views.current(run_id, |after| self.db.events(run_id, after), |f| f.state.run.paused)? {
            return Ok(AfterRestart::Paused);
        }
        let recovered = self.db.latest_event(run_id, EventKind::RunRecovered)?;
        let since = recovered.as_ref().map(|e| e.seq).unwrap_or(0);
        if recovered.is_some_and(|e| e.data.is_some_and(|d| d["auto"] == true)) {
            let worked = self.db.events(run_id, since)?.iter().any(|e| e.kind().is_agent_progress());
            if !worked {
                return Ok(AfterRestart::NoProgress);
            }
        }
        Ok(AfterRestart::GoesOn)
    }

    /// Continue the goal runs `recover` set aside (`continuing`), one after another, each as if a
    /// schedule started it: they take their slots back before the queue hands out new ones.
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    pub fn continue_after_restart(self: &Arc<Self>) {
        let ids = self.queue.continuing();
        let app = self.clone();
        tokio::spawn(async move {
            for id in ids {
                let resumed = app.resume_run_by(&id, Asker::Schedule).await;
                // Working again (it holds its slot as a running run now), or waiting for the person.
                app.queue.continued(&id);
                if let Err(err) = resumed {
                    crate::base::config::logged(
                        app.record(
                            &id,
                            ev(
                                EventKind::RunInterrupted,
                                "janus",
                                format!("服务重启后没能自动继续：{err:#}。可以从中断处继续"),
                            )
                            .data(json!({ "after": AfterRestart::Person, "error": format!("{err:#}") })),
                        ),
                        "recording that a run did not continue after the restart",
                    );
                    crate::base::config::log(format!("could not continue run {id} after the restart: {err:#}"));
                }
                app.pump();
            }
        });
    }

    /// Whoever waited on a decision waited in the process that just stopped, so a card still open
    /// in a run's log can no longer be acted on (a delivered run's included, which has no
    /// `run.interrupted` to clear it): it is withdrawn. The lead's questions to the person wait
    /// for their answer across restarts (`open_lead_questions`).
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    fn withdraw_stale_requests(&self) -> Result<()> {
        for asked in self.db.open_requests()? {
            if is_lead_question(&asked) {
                continue;
            }
            let Some(key) = asked.data.as_ref().and_then(|d| d["key"].as_str()) else { continue };
            let mut e = ev(EventKind::DecisionWithdrawn, "janus", "服务重启了，没有人再等这个回答，撤回这个请求")
                .data(json!({ "key": key }));
            if let Some(subtask) = asked.subtask.as_deref().filter(|t| !t.is_empty()) {
                e = e.subtask(subtask).attempt(asked.attempt.unwrap_or_default());
            }
            self.record(&asked.run_id, e)?;
        }
        Ok(())
    }

    pub fn recover(&self) -> Result<()> {
        self.db.interrupt_commands()?;
        for (run_id, subtask, n) in self.db.orphaned_attempts()? {
            self.db.update_attempt(
                &run_id,
                &subtask,
                n,
                AttemptStatus::Interrupted,
                AttemptUpdate { error: Some("编排器重启"), ended: Some(now_ms()), ..Default::default() },
            )?;
        }
        for run_id in self.db.unfinished_runs()? {
            // Taken off the queue but not set up yet: it goes back in its place.
            if self.db.record(&run_id)?.is_some_and(|r| never_started(&r)) {
                self.requeue(&run_id, "服务重启时这个任务还在准备，重新排队")?;
                continue;
            }
            let goes_on = self.goes_on_after_restart(&run_id)?;
            let text = match goes_on {
                AfterRestart::GoesOn => "编排器重启，进行中的 Agent 会话已关闭。服务启动后自动从中断处继续",
                AfterRestart::Paused => "编排器重启，进行中的 Agent 会话已关闭。重启前已暂停，等你从中断处继续",
                AfterRestart::NoProgress => {
                    "编排器重启，进行中的 Agent 会话已关闭。上次重启后自动继续，还没有任何进展又中断了，等你决定是否继续"
                }
                AfterRestart::Person => INTERRUPTED_FOR_THE_PERSON,
            };
            self.record(&run_id, ev(EventKind::RunInterrupted, "janus", text).data(json!({ "after": goes_on })))?;
            self.db.set_run_status(&run_id, RunStatus::Interrupted)?;
            if goes_on == AfterRestart::GoesOn {
                self.queue.continue_later(run_id);
            }
        }
        // A chat, a Loop's session or a consolidation waits for the person, or its Loop's next wake.
        for id in self.db.unfinished_solos()? {
            self.record(
                &id,
                ev(EventKind::RunInterrupted, "janus", INTERRUPTED_FOR_THE_PERSON)
                    .data(json!({ "after": AfterRestart::Person })),
            )?;
            self.db.set_solo_status(&id, RunStatus::Interrupted)?;
        }
        self.withdraw_stale_requests()?;
        // An accepted run kept its worktree while its conversation was open; nothing works there
        // after a restart, and the result is back where the run started. One whose conversation
        // worked on files after the acceptance keeps that work and is delivered again, which
        // merges it. Any other worktree git cannot read (Janus home moved and its repair failed
        // then) is repaired.
        for row in self.db.worktree_runs()? {
            let Some(repo) = row.snapshot["worktree"]["repo"].as_str() else { continue };
            let id = row.id.as_str();
            let base_ref = row.snapshot["baseRef"].as_str().unwrap_or_default();
            if row.status == RunStatus::Accepted && self.moved_on_since_merge(id, base_ref) {
                if let Err(err) = self.redeliver_after_restart(id) {
                    crate::base::config::log(format!("could not deliver accepted run {id} again: {err:#}"));
                }
                continue;
            }
            let _writing = self.worktree_writes.take();
            if row.status != RunStatus::Accepted {
                crate::agent::run::model::worktrees::heal(Path::new(repo), &self.worktree_root(id));
                continue;
            }
            let kept = self.cfg.layout.deleted_runs();
            if let Err(err) =
                crate::agent::run::model::worktrees::remove(Path::new(repo), &self.worktree_root(id), &kept, id)
            {
                crate::base::config::log(format!("could not remove the worktree of accepted run {id}: {err:#}"));
            }
        }
        Ok(())
    }
}

/// Subtask `item` of the orchestration the lead got accepted at `accepted_seq` (planned at `planned`),
/// as run `events` left it, and the session to reload for it: its last one, when an attempt
/// was still open when Janus stopped.
fn restored_subtask(
    events: &[Event],
    accepted_seq: i64,
    planned: Option<i64>,
    item: &Value,
) -> Result<(Subtask, Option<Reload>)> {
    let mut def: SubtaskDef = serde_json::from_value(item.clone())?;
    let id = def.id.clone();
    // The lead may have retried it with a new description or acceptance criteria, and in a
    // chosen session; a verification of reworked work checks it again after it.
    let mut last_reopen_seq = 0i64;
    let mut reopen = None;
    for e in
        events.iter().filter(|e| e.kind() == EventKind::SubtaskReopened && e.subtask.as_deref() == Some(id.as_str()))
    {
        let d = e.data.clone().unwrap_or_default();
        if let Some(i) = d["description"].as_str() {
            def.description = i.to_string();
        }
        if let Some(a) = d["accept"].as_array() {
            def.accept = a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect();
        }
        reopen = Reopen::of_event(&d);
        if let Some(Reopen::Reverify { target }) = &reopen
            && !def.deps.contains(target)
        {
            def.deps.push(target.clone());
        }
        last_reopen_seq = e.seq;
    }
    let member = def.member.clone();
    let mine = |kind: EventKind| -> Vec<&Event> {
        events.iter().filter(|e| e.kind() == kind && e.subtask.as_deref() == Some(id.as_str())).collect()
    };
    // An attempt started since took it.
    if mine(EventKind::AttemptStarted).iter().any(|e| e.seq > last_reopen_seq) {
        reopen = None;
    }
    // Counted as the scheduler counts them, when it hands each one out: an attempt whose session
    // never opened has a number too, so the next one does not take it again.
    let attempts = mine(EventKind::AttemptLaunchRequested).len() as i64;
    // The current retry budget starts at the last user retry.
    let retry_base = events
        .iter()
        .rposition(|e| e.kind() == EventKind::SubtaskReopened && e.subtask.as_deref() == Some(id.as_str()))
        .map(|j| {
            events[..j]
                .iter()
                .filter(|e| e.kind() == EventKind::AttemptLaunchRequested && e.subtask.as_deref() == Some(id.as_str()))
                .count() as i64
        })
        .unwrap_or(0);
    // Only an attempt that was still open when the orchestrator stopped is reloaded;
    // a finished one (failed or succeeded) starts a fresh session.
    let interrupted_attempt = events
        .iter()
        .rposition(|e| e.kind() == EventKind::AttemptStarted && e.subtask.as_deref() == Some(id.as_str()))
        .is_some_and(|j| {
            !events[j + 1..].iter().any(|e| {
                e.subtask.as_deref() == Some(id.as_str())
                    && matches!(
                        e.kind(),
                        EventKind::AttemptFailed
                            | EventKind::SubtaskSucceeded
                            | EventKind::SubtaskReopened
                            | EventKind::AttemptLateResult
                    )
            })
        });
    let succeeded = events
        .iter()
        .rfind(|e| {
            e.subtask.as_deref() == Some(id.as_str())
                && matches!(e.kind(), EventKind::SubtaskSucceeded | EventKind::SubtaskReopened)
        })
        .filter(|e| e.kind() == EventKind::SubtaskSucceeded);
    // A finished subtask's conclusion carries its whole result; an unfinished one has the last
    // result it submitted.
    let concluded = succeeded.and_then(|e| e.data.clone());
    let result = concluded
        .as_ref()
        .or_else(|| mine(EventKind::ResultSubmitted).last().and_then(|e| e.data.as_ref()))
        .map(result_from_json);
    let trace_gaps: Vec<String> = concluded
        .as_ref()
        .and_then(|d| d["traceGaps"].as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    let outputs: Vec<Output> = mine(EventKind::OutputCreated).iter().filter_map(|e| Output::of_event(e)).collect();
    let last_session = mine(EventKind::AttemptStarted)
        .last()
        .and_then(|e| e.data.as_ref().and_then(|d| d["session"].as_str().map(str::to_owned)));
    // Everything unfinished restarts from `pending`: the sessions and open requests of a
    // restart are gone, so a subtask that was waiting on a person cannot stay waiting.
    let status = events
        .iter()
        .filter(|e| e.subtask.as_deref() == Some(id.as_str()))
        .rev()
        .find_map(|e| SubtaskStatus::after(e.kind()))
        .unwrap_or(SubtaskStatus::Pending);
    // What a blocked subtask waits on: its failed dependency.
    let blocked =
        events.iter().rfind(|e| e.subtask.as_deref() == Some(id.as_str()) && e.kind() == EventKind::SubtaskBlocked);
    let blocked_by = blocked.and_then(|e| e.data.as_ref()?["dependency"].as_str()).map(str::to_owned);
    // Only an attempt still open when Janus stopped goes back into its session, held by the person
    // when they had taken it over (or stopped its turn to) and not handed it back nor finished it.
    let held = events
        .iter()
        .rposition(|e| e.kind() == EventKind::AttemptStarted && e.subtask.as_deref() == Some(id.as_str()))
        .is_some_and(|j| held_when_stopped(&events[j + 1..], |e| e.subtask.as_deref() == Some(id.as_str())));
    let reload = last_session
        .filter(|_| status == SubtaskStatus::Pending && interrupted_attempt)
        .map(|session| Reload { session, broke: BrokeOff::Restart, held });
    // A recorded negative gate is evidence of ordering even in logs written before plannedSeq.
    let planned = planned.unwrap_or_else(|| {
        let mut before = accepted_seq - 1;
        if let (SubtaskStatus::Blocked, Some(block), Some(dep)) = (status, blocked, blocked_by.as_deref())
            && block.data.as_ref().is_some_and(|d| d["verdict"].is_string())
            && let Some(result) = events.iter().rfind(|e| {
                e.seq < block.seq && e.kind() == EventKind::SubtaskSucceeded && e.subtask.as_deref() == Some(dep)
            })
        {
            before = before.min(result.seq - 1);
        }
        before
    });
    let mut subtask = Subtask::new(def, member, planned);
    // Rebuilding the board, not a transition: the event log already decided this state.
    subtask.restore(match status {
        SubtaskStatus::Succeeded => SubtaskPhase::Succeeded { seq: succeeded.map(|e| e.seq) },
        SubtaskStatus::Failed => SubtaskPhase::Failed,
        SubtaskStatus::Blocked => SubtaskPhase::Blocked { by: blocked_by.unwrap_or_default() },
        SubtaskStatus::SkippedByDecision => SubtaskPhase::SkippedByDecision {
            because: mine(EventKind::SubtaskSkippedByDecision)
                .last()
                .and_then(|e| e.data.as_ref()?["dependency"].as_str().map(str::to_owned)),
        },
        // Everything unfinished restarts from pending (see above).
        _ => SubtaskPhase::Pending,
    });
    subtask.attempts = attempts;
    subtask.result = result;
    subtask.last_success_seq = succeeded.map(|e| e.seq);
    subtask.trace_gaps = trace_gaps;
    subtask.reopen = reopen;
    subtask.outputs = outputs;
    subtask.retry_base = retry_base;
    let since = events
        .iter()
        .rposition(|e| e.kind() == EventKind::SubtaskReopened && e.subtask.as_deref() == Some(id.as_str()))
        .map(|j| events[j].seq)
        .unwrap_or(0);
    subtask.amendments = mine(EventKind::ResultAmended)
        .iter()
        .filter(|e| e.seq > since)
        .filter_map(|e| e.data.as_ref().and_then(|d| d["text"].as_str().map(str::to_owned)))
        .collect();
    Ok((subtask, reload))
}

/// What the subtasks left in the working directory, and what was already reported about it, from run
/// `events`.
fn restore_traces(st: &mut RunState, events: &[Event]) {
    for e in events {
        let Some(d) = e.data.as_ref() else { continue };
        let paths: Vec<String> =
            d["paths"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
        match (e.kind(), e.subtask.as_deref()) {
            (EventKind::ToolCall, Some(subtask)) if !paths.is_empty() => st.traces.record(subtask, &paths, e.seq),
            (EventKind::ToolCall, None) if e.actor == "lead" && !paths.is_empty() => {
                st.traces.record_lead(&paths, e.seq);
            }
            (EventKind::LeadEdited, None) => {
                st.traces.record_lead_after_plan(&paths);
            }
            (EventKind::LeadRouted, None) => {
                st.traces.record_lead_tool_after_plan(d["tool"].as_str().unwrap_or_default());
            }
            (EventKind::RunDelivered, _) => st.traces.new_round(),
            (EventKind::SubtaskConflict, Some(subtask)) => {
                let kind = if d["owned"] == true { Overlap::Owned } else { Overlap::Same };
                if d["byLead"] == true {
                    for p in &paths {
                        st.traces.first_actor_report(
                            kind,
                            crate::team::goal::model::traces::Actor::Lead,
                            crate::team::goal::model::traces::Actor::subtask(subtask),
                            p,
                        );
                    }
                } else {
                    let other = d["other"].as_str().unwrap_or_default();
                    for p in &paths {
                        st.traces.first_report(kind, subtask, other, p);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The messages in run `events` that never reached their agent, queued for it again.
pub(crate) fn restore_notes<X>(st: &mut HubState<X>, events: &[Event], lang: crate::base::lang::Lang) {
    let taken = taken_back(events);
    let said = |id: &str| {
        events.iter().find_map(|e| {
            let d = e.data.as_ref()?;
            (e.kind() == EventKind::UserMessage && d["id"] == id).then(|| text_of(d))
        })
    };
    for (i, e) in events.iter().enumerate() {
        let Some(member) = e.to.as_deref() else {
            continue;
        };
        let d = e.data.clone().unwrap_or_default();
        if e.kind() != EventKind::UserMessage {
            continue;
        }
        let Some(id) = d["id"].as_str() else { continue };
        if !reached_agent(id, &events[i + 1..]) && !taken.contains(id) {
            let text = match d["replaces"].as_str().and_then(said) {
                Some(before) => {
                    format!("{}{}", crate::agent::session::messages::after_retract(&before, lang), text_of(&d))
                }
                None => text_of(&d),
            };
            let from = Sender::parse(e.actor.as_str()).unwrap_or(Sender::User);
            let msg = Msg { id: id.to_string(), text, from };
            st.notes.entry(member.to_string()).or_default().push(Note::new(msg, e.subtask.as_deref().unwrap_or("")));
        }
    }
}

wire_enum! {
    /// What a restart leaves an unfinished run to (`run.interrupted`'s `data.after`).
    pub enum AfterRestart {
        /// A goal: it continues by itself once the service listens.
        GoesOn = "goes_on",
        /// The person paused it before the restart: it waits for them.
        Paused = "paused",
        /// It continued by itself after the last restart and no agent did anything before this
        /// one: it waits for the person.
        NoProgress = "no_progress",
        /// A chat, a Loop's session, a consolidation, or a run that could not be continued: the
        /// next message or wake opens it, or the person continues it.
        Person = "person",
    }
}

fn text_of(d: &Value) -> String {
    d["text"].as_str().unwrap_or_default().to_string()
}

/// Whether the person held a session when Janus stopped: the last of its takeovers, stopped
/// turns and hand-backs among `events` (`whose` picks the session's) left it with them. A turn
/// stopped to finish with the result so far does not.
/// A question the lead handed the person (`ask_user`): the escalation says it is from the lead.
/// A collaborator's question that went to the person is escalated by Janus for its subtask.
fn is_lead_question(e: &Event) -> bool {
    e.kind() == EventKind::QuestionEscalated && e.data.as_ref().is_some_and(|d| d["from"] == "lead")
}

/// The questions the lead handed the person that nobody has answered or withdrawn, oldest first:
/// their keys and what they ask (`Pending::outlives_session`).
// @project-doc docs/domains/20261031-goal_mode.md#question_routing
pub(crate) fn open_lead_questions(events: &[Event]) -> Vec<(String, String)> {
    let key_of = |e: &Event| e.data.as_ref().and_then(|d| d["key"].as_str().map(str::to_owned));
    events
        .iter()
        .filter(|e| is_lead_question(e))
        .filter_map(|asked| {
            let key = key_of(asked)?;
            let settled = events.iter().any(|e| {
                e.seq > asked.seq && EventKind::SETTLES_REQUEST.contains(&e.kind()) && key_of(e).as_ref() == Some(&key)
            });
            let question = asked.data.as_ref().and_then(|d| d["question"].as_str()).unwrap_or_default().to_string();
            (!settled).then_some((key, question))
        })
        .collect()
}

pub(crate) fn held_when_stopped(events: &[Event], whose: impl Fn(&Event) -> bool) -> bool {
    events
        .iter()
        .rfind(|e| {
            matches!(
                e.kind(),
                EventKind::SessionTakenOver | EventKind::SessionHandedBack | EventKind::SessionInterrupted
            ) && whose(e)
        })
        .is_some_and(|e| match e.kind() {
            EventKind::SessionTakenOver => true,
            EventKind::SessionInterrupted => e.data.as_ref().is_none_or(|d| d["finish"] != true),
            _ => false,
        })
}
