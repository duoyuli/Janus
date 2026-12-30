//! Resuming a run and recovering after a restart.
//!
//! After a restart nothing is running: close orphaned attempts and mark their runs interrupted.
//! Bring an interrupted run back from its event log: finished subtasks stay finished, unfinished
//! ones start again (reopening their old session when possible), and the lead goes on in its own
//! session when its agent can load it, or in a new one told where the board stands.

use super::actions::never_started;
use super::*;
use crate::store::RunsDb;
use janus_base::lang::Lang;
use janus_kernel::records::RecordsDb;
use janus_model::pending::{LoggedPause, PauseCause};
use janus_model::record::RecordKind;
use janus_model::record::status::AfterRestart;
use janus_model::run::critique::Critiques;
use janus_model::run::event_data::{AfterAttempt, LeadNext};
use janus_model::session::delivery::PromptChannel;
use janus_model::session::status::MemberStatus;
use janus_session::history::held_when_stopped;
use janus_session::messages::HandedBy;

/// How long the worktree of a run whose result is all on a branch stays after the run last did
/// anything (`done_with_worktree`): dependencies and build outputs in it are at hand meanwhile.
const WORKTREE_KEPT_MS: i64 = 7 * 24 * 3600 * 1000;

/// How far back a turn a restart cut off is still told (`say_rounds_cut_off`): an earlier one, from before
/// Janus told them, is nothing anybody waits for any more.
const TOLD_WITHIN_MS: i64 = 7 * 24 * 3600 * 1000;

impl Runs {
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
    pub async fn resume_run_with(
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
        self.registry.parked_gone(run_id).await?;
        let _turn = self.registry.revival(run_id).await;
        if let Some(run) = self.run(run_id) {
            return first(&run).map(|()| run);
        }
        let row = self.k.db.record(run_id)?.context("run not found")?;
        if row.kind != RecordKind::Goal {
            bail!("对话、值班和整理不是目标任务");
        }
        let previous = row.status;
        // Delivered runs reopen as a conversation; interrupted and failed runs
        // rebuild the board and continue the goal.
        let conversation = previous == RecordStatus::Delivered;
        janus_model::run::ops::resumes_after(previous)?;
        let events = self.k.db.events(run_id, 0)?;
        let snapshot = RecordSnapshot::of(&row.snapshot)?;
        let members = snapshot.members.clone().context("这个任务还没有准备好")?;
        for m in members.iter().filter(|m| !m.left) {
            // A conversation only needs the lead. A collaborator's runtime may have changed or
            // been removed since the run; its subtask will report that if new work uses it.
            if conversation && !m.lead {
                continue;
            }
            self.sessions.spec_for(&m.agent)?;
        }
        let base_ref = snapshot.base_ref.clone();
        let workdir = PathBuf::from(row.workdir.as_str());
        // The worktree of a merged run left alone was removed (`recover`); working again brings it back where the last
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
        let direct = match snapshot.direct.clone() {
            Some(d) => {
                let committed = previous == RecordStatus::Delivered && self.left_nothing(run_id)?;
                Some(Direct::restored(d, self.k.db.folder_found(run_id)?, committed))
            }
            None => None,
        };
        let tree = self.tree_of(run_id, &workdir, worktree.as_ref(), direct.as_ref());
        let run = Arc::new(Run::new(RunRecord {
            id: run_id.to_string(),
            goal: row.goal.as_str().to_string(),
            workdir,
            worktree,
            direct,
            placed: None,
            tree,
            members,
            git: snapshot.git && !base_ref.is_empty(),
            base_ref,
            shared_context: snapshot.project.as_ref().map(|t| t.shared_context.trim().to_string()).unwrap_or_default(),
            goal_images: snapshot.goal_images.clone(),
            lang: snapshot.language,
            last_seq: self.k.db.max_seq(run_id)?,
            status: if conversation { previous } else { RecordStatus::Running },
            asker,
            runs: self.me.clone(),
        }));

        let subtasks = restored_board(&events)?;
        *run.critiques.lock().unwrap() = Critiques::of(&events);
        let done = subtasks.iter().filter(|t| t.status() == SubtaskStatus::Succeeded).count();
        let open = subtasks.len() - done;
        run.hub.st.lock().unwrap().subtasks = subtasks;
        // What the subtasks left in the working directory and what was already reported about it, so peers,
        // conflicts and the out-of-date marks carry on where they were.
        {
            let mut guard = run.hub.st.lock().unwrap();
            let st = &mut **guard;
            restore_traces(&run.tree, st, &events);
            // Said again from the traces: an earlier version took a file beside the project's folder
            // for one the delivery leaves out.
            let traces = &st.traces;
            for t in st.subtasks.iter_mut().filter(|t| !t.trace_notes.is_empty()) {
                t.trace_notes = janus_model::run::traces::notes(&traces.outside_files(&t.def.id), run.hub.lang);
            }
        }
        self.restore_waiting(&run, &events);
        // A delivered goal comes back delivered, before its session opens: until a message opens
        // a turn, nobody reads its board (`Run::lead_on_duty`).
        if conversation {
            run.hub.st.lock().unwrap().lead.restore_delivered(delivery_summary(&events));
        }
        self.registry.insert(run.clone());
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
        match self.views.pause(run_id)? {
            Some(LoggedPause::Janus(causes)) => return Ok((AfterRestart::JanusPaused, causes)),
            Some(LoggedPause::Person) => return Ok((AfterRestart::Paused, vec![])),
            None => {}
        }
        // Stopped for an Agent's quota, it did nothing since because it waits for the person.
        let kinds = [EventKind::QuotaRanOut, EventKind::QuotaSettled, EventKind::RunDelivered, EventKind::RunFailed];
        if !janus_model::record::quota::open(&self.k.db.events_of_kinds(run_id, &kinds)?).is_empty() {
            return Ok((AfterRestart::GoesOn, vec![]));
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
        let runs = self.clone();
        tokio::spawn(async move {
            for id in ids {
                let resumed = runs.resume_run_by(&id, Asker::Schedule).await;
                // Working again (it holds its slot as a running run now), or waiting for the person.
                runs.queue.continued(&id);
                if let Err(err) = resumed {
                    janus_base::config::logged(
                        runs.sessions.record(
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
                runs.pump();
            }
        });
    }

    /// After a restart: the goal runs left unfinished are put on record as interrupted, one at a
    /// time, with their open attempts. One that fails is logged and left as it was (the next start
    /// tries it again); the others are recovered all the same, and the service starts. Only the
    /// database failing to list them stops it. The Solos recover theirs (`Solos::recover`), and
    /// the session layer what every record shares (`Sessions::recover`).
    // @project-doc docs/domains/20261223-runs.md#recovery
    pub fn recover(&self) -> Result<()> {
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
        self.recover_cut_off_turns()?;
        self.say_rounds_cut_off()?;
        for row in self.k.db.worktree_runs()? {
            let id = row.id.as_str();
            let snapshot = janus_base::config::logged(RecordSnapshot::of(&row.snapshot), &format!("reading run {id}"));
            let Some(snapshot) = snapshot else { continue };
            let Some(repo) = snapshot.worktree.as_ref().map(|w| w.repo.as_path()) else { continue };
            // One git cannot read (Janus home moved and its repair failed then) is repaired.
            let _writing = self.worktree_writes.take();
            let worktree = self.worktree_root(id);
            janus_base::git::heal_worktree(repo, &worktree);
            if !self.done_with_worktree(&row, &worktree) {
                continue;
            }
            let kept = self.k.cfg.layout.deleted_runs();
            if let Err(err) = janus_model::worktrees::remove(repo, &worktree, &kept, id, "HEAD") {
                janus_base::config::log(format!("could not remove the worktree of merged run {id}: {err:#}"));
            }
        }
        Ok(())
    }

    /// The delivered runs a restart cut off in a turn of the lead's: that is on record as a turn that broke off
    /// (`conversation_broke_off`), so whoever asked for it hears of it. They stay delivered, and what is said
    /// to them next goes on.
    fn say_rounds_cut_off(&self) -> Result<()> {
        for run_id in self.k.db.delivered_told_since(now_ms() - TOLD_WITHIN_MS)? {
            let said = self.k.db.events_of_kinds(&run_id, &TURNS).and_then(|events| {
                if !left_in_a_turn(&events) {
                    return Ok(());
                }
                let data = json!({ "next": LeadNext::Person, "after": AfterRestart::Person });
                let text = AfterRestart::Person.text(Lang::Zh, "");
                self.sessions.record(&run_id, ev(EventKind::LeadFailed, Actor::Janus, text).data(data)).map(drop)
            });
            janus_base::config::logged(said, &format!("saying that a restart cut off run {run_id}'s turn"));
        }
        Ok(())
    }

    /// Whether run `row`'s worktree can go: it was delivered, everything it made is on a branch, and
    /// nothing happened in it for a while. Going on with the run makes it anew where its last
    /// merge-back left the result (`resume_run_with`).
    // @project-doc docs/domains/20261206-run_workdir.md#workdir_cleanup
    fn done_with_worktree(&self, row: &RecordRow, worktree: &Path) -> bool {
        if row.status != RecordStatus::Delivered || !worktree.exists() {
            return false;
        }
        let id = row.id.as_str();
        let last = janus_base::config::logged(self.k.db.last_logged(&[id]), "reading when a run last did something");
        let rested = last.and_then(|l| l.get(id).copied()).is_some_and(|at| now_ms() - at > WORKTREE_KEPT_MS);
        let merged = || janus_base::config::logged(self.last_merged(id), "reading a run's last merge").flatten();
        rested && merged().is_some_and(|result| !janus_model::worktrees::moved_on(worktree, &result))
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

/// The events `left_in_a_turn` reads.
const TURNS: [EventKind; 9] = [
    EventKind::UserMessage,
    EventKind::SessionPrompt,
    EventKind::SessionInterrupted,
    EventKind::MemberStatus,
    EventKind::RunDelivered,
    EventKind::RunRoundStopped,
    EventKind::RunCancelled,
    EventKind::LeadFailed,
    EventKind::QuotaRanOut,
];

/// Whether `events` (`TURNS`) end in a turn of the lead's, or with something said to it that has yet to begin
/// one. A note of Janus's own waits for the next turn and begins none.
fn left_in_a_turn(events: &[Event]) -> bool {
    events.iter().fold(false, |going, e| {
        let d = e.data.as_ref().unwrap_or(&Value::Null);
        match e.kind() {
            EventKind::RunDelivered
            | EventKind::RunRoundStopped
            | EventKind::RunCancelled
            | EventKind::LeadFailed
            | EventKind::QuotaRanOut => false,
            _ if !e.in_lead_session() => going,
            EventKind::UserMessage => going || e.actor() == Actor::User || HandedBy::of(d).is_some(),
            EventKind::SessionPrompt => going || PromptChannel::of(d).is_some_and(PromptChannel::opens_turn),
            // Stopped by the person, who has it now.
            EventKind::SessionInterrupted => false,
            EventKind::MemberStatus => going && d["status"] != MemberStatus::WaitingForInput.as_str(),
            _ => going,
        }
    })
}

/// The board as run `events` left it: the subtasks of every orchestration the lead got accepted, and
/// the critiques Janus put on it.
pub(super) fn restored_board(events: &[Event]) -> Result<Vec<Subtask>> {
    events
        .iter()
        .filter(|e| matches!(e.kind(), EventKind::OrchestrationAccepted | EventKind::CritiqueOpened))
        .filter_map(|e| e.data.as_ref()?["subtasks"].as_array())
        .flatten()
        .map(|item| {
            let (mut subtask, reload) = restored_subtask(events, item)?;
            if subtask.status() != SubtaskStatus::Succeeded {
                subtask.reload = reload;
            }
            Ok(subtask)
        })
        .collect()
}

/// Subtask `item` of the board as run `events` left it, and the session to reload for it: its last
/// one, when an attempt was still open when Janus stopped.
fn restored_subtask(events: &[Event], item: &Value) -> Result<(Subtask, Option<Reload>)> {
    let mut def: SubtaskDef = serde_json::from_value(item.clone())?;
    let id = def.id.clone();
    // The lead may have retried it with a new description or acceptance criteria, in a chosen
    // session, or given it to someone else.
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
        if let Some(m) = d["member"].as_str() {
            def.member = m.to_string();
            def.continues = None;
        }
        reopen = Reopen::of_event(&d);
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
    // What the current retry budget, which starts at the last reopening, has spent: the attempts
    // that failed since. One that does not count (`AfterAttempt::uncounted`) is left out, and so
    // is one Janus stopping cut off, which has no end on record: neither the subtask nor its
    // agent broke it off, and the next failure is still tried again.
    let failed = mine(EventKind::AttemptFailed);
    let spent = failed.iter().filter(|e| e.seq > last_reopen_seq).filter(|e| {
        let next = e.data.as_ref().and_then(|d| d["next"].as_str()).and_then(AfterAttempt::parse);
        !next.is_some_and(AfterAttempt::uncounted)
    });
    let retry_base = attempts - spent.count() as i64;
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
    // A finished subtask's conclusion carries its result; an unfinished one has the last it
    // submitted.
    let concluded = succeeded.and_then(|e| e.data.clone());
    let result = concluded
        .as_ref()
        .or_else(|| mine(EventKind::ResultSubmitted).last().and_then(|e| e.data.as_ref()))
        .and_then(|d| d["summary"].as_str().map(str::to_owned));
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
    let mut subtask = Subtask::new(def, member);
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
fn restore_traces(tree: &Tree, st: &mut RunState, events: &[Event]) {
    // What was reported is written as the agents write it, like what their tool calls name.
    let placed = |paths: &[String]| -> Vec<TreePath> {
        let inside = |p: &String| match tree.place(p)? {
            Place::Inside(p) => Some(p),
            Place::Outside(_) => None,
        };
        paths.iter().filter_map(inside).collect()
    };
    for e in events {
        let Some(d) = e.data.as_ref() else { continue };
        let paths: Vec<String> =
            d["paths"].as_array().into_iter().flatten().filter_map(|p| p.as_str().map(str::to_owned)).collect();
        match (e.kind(), e.subtask.as_deref()) {
            (EventKind::ToolCall, Some(subtask)) if !paths.is_empty() => {
                st.traces.record(tree, subtask, &paths, e.seq);
            }
            (EventKind::ToolCall, None) if e.actor() == Actor::Lead && !paths.is_empty() => {
                st.traces.record_lead(tree, &paths, e.seq);
            }
            (EventKind::LeadEdited, None) => {
                st.traces.record_lead_after_plan(&placed(&paths));
            }
            (EventKind::LeadRouted, None) => {
                st.traces.record_lead_tool_after_plan(d["tool"].as_str().unwrap_or_default());
            }
            (EventKind::RunDelivered, _) => st.traces.new_round(),
            (EventKind::SubtaskConflict, Some(subtask)) => {
                let kind = if d["owned"] == true { Overlap::Owned } else { Overlap::Same };
                if d["byLead"] == true {
                    for p in &placed(&paths) {
                        st.traces.first_actor_report(
                            kind,
                            janus_model::run::traces::Actor::Lead,
                            janus_model::run::traces::Actor::subtask(subtask),
                            p,
                        );
                    }
                } else {
                    let other = d["other"].as_str().unwrap_or_default();
                    for p in &placed(&paths) {
                        st.traces.first_report(kind, subtask, other, p);
                    }
                }
            }
            _ => {}
        }
    }
}
