//! Resuming a run and recovering after a restart.
//!
//! After a restart nothing is running: close orphaned attempts and mark their runs interrupted.
//! Bring an interrupted run back from its event log: finished subtasks stay finished, unfinished
//! ones start again (reopening their old session when possible), and the lead goes on in its own
//! session when its agent can load it, or in a new one told where the board stands.

use super::actions::never_started;
use super::*;
use crate::team::run::store::RunsDb;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_kernel::records::solos::SolosDb;
use janus_model::pending::PauseCause;
use janus_model::record::RecordKind;
use janus_model::record::status::AfterRestart;
use janus_model::run::event_data::AfterAttempt;
use janus_session::action::store::CommandsDb;
use janus_session::history::{held_when_stopped, is_lead_question, open_lead_questions, restore_notes};

impl App {
    // @project-doc docs/domains/20261031-run_lifecycle.md#recovery
    /// Open run `run_id` again for the person (`resume_run_by`).
    pub async fn resume_run(self: &Arc<Self>, run_id: &str) -> Result<Arc<Run>> {
        self.resume_run_by(run_id, Asker::Person).await
    }

    /// Open run `run_id` again, its agents waiting for seats as `asker` (a Loop's timer as a
    /// schedule, the person's message first).
    pub async fn resume_run_by(self: &Arc<Self>, run_id: &str, asker: Asker) -> Result<Arc<Run>> {
        self.reopen_run(run_id, asker, |_| Ok(())).await
    }

    /// Open run `run_id` again for the person with `first` done before any of its agents starts,
    /// or done to it as it is when it is live already. A new goal is then left for the lead as it
    /// opens, which goes on with it instead of first holding a session the person had taken over.
    pub(crate) async fn resume_run_with(
        self: &Arc<Self>,
        run_id: &str,
        first: impl FnOnce(&Arc<Run>) -> Result<()>,
    ) -> Result<Arc<Run>> {
        self.reopen_run(run_id, Asker::Person, first).await
    }

    async fn reopen_run(
        self: &Arc<Self>,
        run_id: &str,
        asker: Asker,
        first: impl FnOnce(&Arc<Run>) -> Result<()>,
    ) -> Result<Arc<Run>> {
        self.runs.parked_gone(run_id).await?;
        let _turn = self.runs.revival().await;
        if let Some(run) = self.run(run_id) {
            return first(&run).map(|()| run);
        }
        let row = self.k.db.record(run_id)?.context("run not found")?;
        if row.kind != RecordKind::Goal {
            bail!("对话、值班和整理不是目标任务");
        }
        let previous = row.status;
        // Delivered and accepted runs reopen as a conversation; interrupted and failed runs
        // rebuild the board and continue the goal.
        let conversation = matches!(previous, RecordStatus::Delivered | RecordStatus::Accepted);
        janus_model::run::ops::resumes_after(previous)?;
        let events = self.k.db.events(run_id, 0)?;
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let mut members = snapshot.members.clone().context("这个任务还没有准备好团队")?;
        for m in members.iter_mut() {
            // A conversation only needs the lead. A collaborator's runtime may have changed or
            // been removed since the run; its subtask will report that if new work uses it.
            if conversation && !m.lead {
                continue;
            }
            self.sessions.spec_for(&m.agent)?;
        }
        let base_ref = snapshot.base_ref.clone();
        let workdir = PathBuf::from(row.workdir.as_str());
        // An accepted run's worktree was removed; working again brings it back where the last
        // merge-back left the result (or where the run started).
        let worktree = WorktreeOf::of_snapshot(&snapshot);
        if let Some(w) = &worktree {
            let merged = self.last_merged(run_id)?;
            let _writing = self.worktree_writes.take();
            janus_model::worktrees::ensure(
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
            git: snapshot.git && !base_ref.is_empty(),
            base_ref,
            shared_context: snapshot.team.as_ref().map(|t| t.shared_context.trim().to_string()).unwrap_or_default(),
            goal_images: snapshot.goal_images.clone(),
            lang: snapshot.language,
            last_seq: self.k.db.max_seq(run_id)?,
            status: if conversation { previous } else { RecordStatus::Running },
            asker,
            app: self.me.clone(),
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
            let _ =
                self.sessions.add_pending(&run, &key, Owner { session: SessionKey::Lead, attempt: 0 }, Ask::Question);
        }
        // A delivered goal comes back delivered, before its session opens: until a message opens
        // a turn, nobody reads its board (`RunSt::lead_on_duty`).
        if conversation {
            run.hub.st.lock().unwrap().lead.restore_delivered(delivery_summary(&events));
        }
        self.runs.insert(run.clone());
        if conversation {
            // No scheduler and no automatic goal: the lead session comes back for a regular
            // conversation, and the message that asked for it is queued as a note.
            let done = first(&run);
            self.spawn_conversation(run.clone());
            return done.map(|()| run);
        }
        self.sessions.set_status(&run, RecordStatus::Running)?;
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
        let (actor, who) = if auto { (Actor::Janus, "服务重启后自动") } else { (Actor::User, "") };
        self.sessions.emit(
            &run,
            ev(
                EventKind::RunRecovered,
                actor,
                format!("{who}从中断处继续：看板上 {done} 个子任务已完成，{open} 个子任务接着做，负责人接着推进目标"),
            )
            .data(json!({ "status": "running", "done": done, "open": open, "subtasks": restored, "auto": auto })),
        );
        let done = first(&run);
        self.launch(run.clone(), Phase::Goal { resumed: true });
        done.map(|()| run)
    }

    /// What happens to unfinished run `run_id` once the restarted service listens. A goal goes on
    /// by itself: nobody may be watching (a Loop dispatched it, the person is away), and work left
    /// interrupted would wait forever. A run the person paused waits for them. So does one that
    /// went on by itself after the last restart and was cut off again before any agent did
    /// anything: continuing it once more might only repeat whatever stopped the service.
    /// A run Janus paused itself says for which sessions (`causes`), so the person still sees why
    /// once it is interrupted (D8).
    fn goes_on_after_restart(&self, run_id: &str) -> Result<(AfterRestart, Vec<PauseCause>)> {
        // Paused as the run's view replays it: the same rule as the service's memory
        // (`RecordStatus::holds_pause`), so a pause the run moved on from (delivered, then a message)
        // or a continue ended does not hold.
        let (paused, janus) = self.views.current(
            run_id,
            |after| self.k.db.events(run_id, after),
            |f| (f.state.run.paused, f.janus_paused()),
        )?;
        if let Some(causes) = janus {
            return Ok((AfterRestart::JanusPaused, causes));
        }
        if paused {
            return Ok((AfterRestart::Paused, vec![]));
        }
        let recovered = self.k.db.latest_event(run_id, EventKind::RunRecovered)?;
        let since = recovered.as_ref().map(|e| e.seq).unwrap_or(0);
        if recovered.is_some_and(|e| e.data.is_some_and(|d| d["auto"] == true)) {
            let worked = self.k.db.events(run_id, since)?.iter().any(|e| e.kind().is_agent_progress());
            if !worked {
                return Ok((AfterRestart::NoProgress, vec![]));
            }
        }
        Ok((AfterRestart::GoesOn, vec![]))
    }

    /// Continue the goal runs `recover` set aside (`continuing`), one after another, each as if a
    /// schedule started it: they take their slots back before the queue hands out new ones.
    pub fn continue_after_restart(self: &Arc<Self>) {
        let ids = self.queue.continuing();
        let app = self.clone();
        tokio::spawn(async move {
            for id in ids {
                let resumed = app.resume_run_by(&id, Asker::Schedule).await;
                // Working again (it holds its slot as a running run now), or waiting for the person.
                app.queue.continued(&id);
                if let Err(err) = resumed {
                    janus_base::config::logged(
                        app.sessions.record(
                            &id,
                            ev(
                                EventKind::RunInterrupted,
                                Actor::Janus,
                                AfterRestart::Person.text(Lang::Zh, &format!("{err:#}")),
                            )
                            .data(json!({ "after": AfterRestart::Person, "error": format!("{err:#}") })),
                        ),
                        "recording that a run did not continue after the restart",
                    );
                    janus_base::config::log(format!("could not continue run {id} after the restart: {err:#}"));
                }
                app.pump();
            }
        });
    }

    /// Whoever waited on a decision waited in the process that just stopped, so a card still open
    /// in a run's log can no longer be acted on (a delivered run's included, which has no
    /// `run.interrupted` to clear it): it is withdrawn. The lead's questions to the person wait
    /// for their answer across restarts (`open_lead_questions`).
    fn withdraw_stale_requests(&self) -> Result<()> {
        for asked in self.k.db.open_requests()? {
            if is_lead_question(&asked) {
                continue;
            }
            let Some(key) = asked.data.as_ref().and_then(|d| d["key"].as_str()) else { continue };
            let mut e = ev(EventKind::DecisionWithdrawn, Actor::Janus, "服务重启了，没有人再等这个回答，撤回这个请求")
                .data(json!({ "key": key }));
            if let Some(subtask) = asked.subtask.as_deref().filter(|t| !t.is_empty()) {
                e = e.subtask(subtask).attempt(asked.attempt.unwrap_or_default());
            }
            janus_base::config::logged(
                self.sessions.record(&asked.record_id, e),
                &format!("withdrawing request {key} of {} after the restart", asked.record_id),
            );
        }
        Ok(())
    }

    /// After a restart: what was left unfinished is put on record as interrupted, one record at a
    /// time. One that fails is logged and left as it was (the next start tries it again); the
    /// others are recovered all the same, and the service starts. Only the database failing to
    /// list them stops it.
    pub fn recover(&self) -> Result<()> {
        self.k.db.interrupt_commands()?;
        for (run_id, subtask, n) in self.k.db.orphaned_attempts()? {
            janus_base::config::logged(
                self.k.db.update_attempt(
                    &run_id,
                    &subtask,
                    n,
                    AttemptStatus::Interrupted,
                    AttemptUpdate { error: Some("编排器重启"), ended: Some(now_ms()), ..Default::default() },
                ),
                &format!("run {run_id}: closing attempt {n} of {subtask} after the restart"),
            );
        }
        for run_id in self.k.db.unfinished_runs()? {
            janus_base::config::logged(self.recover_run(&run_id), &format!("recovering run {run_id}"));
        }
        // A chat, a Loop's session or a consolidation waits for the person, or its Loop's next wake.
        for id in self.k.db.unfinished_solos()? {
            let recovered = self
                .sessions
                .record(
                    &id,
                    ev(EventKind::RunInterrupted, Actor::Janus, AfterRestart::Person.text(Lang::Zh, ""))
                        .data(json!({ "after": AfterRestart::Person })),
                )
                .and_then(|_| self.k.db.set_solo_status(&id, RecordStatus::Interrupted));
            janus_base::config::logged(recovered, &format!("recovering {id}"));
        }
        self.withdraw_stale_requests()?;
        // An accepted run kept its worktree while its conversation was open; nothing works there
        // after a restart, and the result is back where the run started. One whose conversation
        // worked on files after the acceptance keeps that work and is delivered again, which
        // merges it. Any other worktree git cannot read (Janus home moved and its repair failed
        // then) is repaired.
        for row in self.k.db.worktree_runs()? {
            let id = row.id.as_str();
            let Some(snapshot) =
                janus_base::config::logged(RecordSnapshot::of(&row.snapshot), &format!("reading run {id}"))
            else {
                continue;
            };
            let Some(repo) = snapshot.worktree.as_ref().map(|w| w.repo.as_path()) else { continue };
            let base_ref = snapshot.base_ref.as_str();
            if row.status == RecordStatus::Accepted && self.moved_on_since_merge(id, base_ref) {
                if let Err(err) = self.redeliver_after_restart(id) {
                    janus_base::config::log(format!("could not deliver accepted run {id} again: {err:#}"));
                }
                continue;
            }
            let _writing = self.worktree_writes.take();
            if row.status != RecordStatus::Accepted {
                janus_base::git::heal_worktree(repo, &self.worktree_root(id));
                continue;
            }
            let kept = self.k.cfg.layout.deleted_runs();
            if let Err(err) = janus_model::worktrees::remove(repo, &self.worktree_root(id), &kept, id, "HEAD") {
                janus_base::config::log(format!("could not remove the worktree of accepted run {id}: {err:#}"));
            }
        }
        Ok(())
    }

    /// Unfinished goal run `run_id` after a restart: back in the queue when it was not set up yet,
    /// otherwise interrupted, and set aside to go on by itself when it may (`goes_on_after_restart`).
    fn recover_run(&self, run_id: &str) -> Result<()> {
        // Taken off the queue but not set up yet: it goes back in its place.
        if self.k.db.record(run_id)?.is_some_and(|r| never_started(&r)) {
            return self.requeue(run_id, "服务重启时这个任务还在准备，重新排队");
        }
        let (goes_on, causes) = self.goes_on_after_restart(run_id)?;
        let mut data = json!({ "after": goes_on });
        if !causes.is_empty() {
            data["causes"] = json!(causes);
        }
        let text = goes_on.text(Lang::Zh, &AfterRestart::causes(&data, Lang::Zh));
        self.sessions.record(run_id, ev(EventKind::RunInterrupted, Actor::Janus, text).data(data))?;
        self.k.db.set_run_status(run_id, RecordStatus::Interrupted)?;
        if goes_on == AfterRestart::GoesOn {
            self.queue.continue_later(run_id.to_string());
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
    // The current retry budget starts at the last user retry; an attempt that paused the run
    // (`next: paused`) since is not counted either.
    let reopened = events
        .iter()
        .rposition(|e| e.kind() == EventKind::SubtaskReopened && e.subtask.as_deref() == Some(id.as_str()));
    let launched_before = reopened
        .map(|j| {
            events[..j]
                .iter()
                .filter(|e| e.kind() == EventKind::AttemptLaunchRequested && e.subtask.as_deref() == Some(id.as_str()))
                .count() as i64
        })
        .unwrap_or(0);
    let paused_since = events[reopened.map_or(0, |j| j + 1)..]
        .iter()
        .filter(|e| e.kind() == EventKind::AttemptFailed && e.subtask.as_deref() == Some(id.as_str()))
        .filter(|e| {
            e.data.as_ref().and_then(|d| d["next"].as_str()).and_then(AfterAttempt::parse) == Some(AfterAttempt::Paused)
        })
        .count() as i64;
    let retry_base = launched_before + paused_since;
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
    let traces = |field: &str| -> Vec<String> {
        concluded
            .as_ref()
            .and_then(|d| d[field].as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
            .unwrap_or_default()
    };
    let (trace_gaps, trace_notes) = (traces("traceGaps"), traces("traceNotes"));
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
    // An attempt still open when Janus stopped, or one that failed and waits for its retry, goes
    // back into its session held by the person when they had taken it over (or stopped its turn
    // to) and not handed it back nor finished it.
    let held = events
        .iter()
        .rposition(|e| e.kind() == EventKind::AttemptStarted && e.subtask.as_deref() == Some(id.as_str()))
        .is_some_and(|j| held_when_stopped(&events[j + 1..], |e| e.subtask.as_deref() == Some(id.as_str())));
    // A failed attempt whose retry had not started when Janus stopped goes back into its session,
    // told why it broke off, as it would have without the restart.
    let retry_due = events
        .iter()
        .rfind(|e| {
            e.subtask.as_deref() == Some(id.as_str())
                && matches!(
                    e.kind(),
                    EventKind::AttemptStarted
                        | EventKind::AttemptFailed
                        | EventKind::SubtaskSucceeded
                        | EventKind::SubtaskReopened
                        | EventKind::AttemptLateResult
                )
        })
        .filter(|e| e.kind() == EventKind::AttemptFailed)
        .and_then(|e| e.data.as_ref())
        .filter(|d| d["next"].as_str().and_then(AfterAttempt::parse).is_some_and(AfterAttempt::tries_again))
        .map(|d| d["error"].as_str().unwrap_or_default().to_string());
    let broke = match retry_due {
        _ if interrupted_attempt => Some(BrokeOff::Restart),
        Some(error) => Some(BrokeOff::Failure(error)),
        None => None,
    };
    // A reopen no attempt started on decides the next session itself (`reopen_taken`).
    let reload = last_session
        .filter(|_| status == SubtaskStatus::Pending && reopen.is_none())
        .zip(broke)
        .map(|(session, broke)| Reload { session, broke, held });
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
    subtask.trace_notes = trace_notes;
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
            (EventKind::ToolCall, Some(subtask)) if !paths.is_empty() => {
                st.traces.record(subtask, &paths, e.seq);
            }
            (EventKind::ToolCall, None) if e.actor() == Actor::Lead && !paths.is_empty() => {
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
                            janus_model::run::traces::Actor::Lead,
                            janus_model::run::traces::Actor::subtask(subtask),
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
