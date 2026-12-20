//! A run's state as the orchestrator holds it: its members and subtasks, what each subtask stands at,
//! the lead's and sessions' state, what waits for the person, and the timing constants they go by.
//! `Runs` and its core stay in `orchestrator`; this is what it holds per run.

use super::*;
use crate::team::run::board::member;
use janus_agents::kinds::BoardWait;
use janus_model::record::RecordKind;

/// A failed attempt is tried again after this long, not at once: what made it fail (a runtime
/// that did not start, a dropped connection) often lasts a moment (AT-10).
pub const RETRY_AFTER: Duration = Duration::from_secs(30);

/// The session a subtask's next attempt loads, and what broke it off.
#[derive(Clone, Debug)]
pub(crate) struct Reload {
    pub session: String,
    pub broke: BrokeOff,
    /// The person had taken the session over when a restart broke it off: it goes on waiting
    /// for them instead of the agent carrying on alone.
    pub held: bool,
}

/// An output saved in the run, as the board, the delivery and the next attempts name it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Output {
    pub name: String,
    pub kind: OutputKind,
    pub desc: String,
    pub path: String,
    /// Its `output.created` event.
    pub seq: i64,
}

impl Output {
    /// The output an `output.created` event announced.
    pub(super) fn of_event(e: &Event) -> Option<Output> {
        let d = e.data.as_ref()?;
        Some(Output {
            name: d["name"].as_str()?.to_string(),
            kind: OutputKind::parse(d["kind"].as_str()?)?,
            desc: d["desc"].as_str().unwrap_or_default().to_string(),
            path: d["path"].as_str()?.to_string(),
            seq: e.seq,
        })
    }
}

/// What ended a session its subtask goes back into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BrokeOff {
    /// The orchestrator restarted while the attempt was working.
    Restart,
    /// The attempt failed (its agent exited, the provider returned an error …), with the reason.
    Failure(String),
}

impl BrokeOff {
    /// How `attempt.started` records it (`data.brokeOff`).
    pub(crate) fn record(&self) -> janus_model::run::event_data::BrokeOffKind {
        match self {
            BrokeOff::Restart => janus_model::run::event_data::BrokeOffKind::Restart,
            BrokeOff::Failure(_) => janus_model::run::event_data::BrokeOffKind::Failure,
        }
    }
}

/// Board events that need the lead are gathered this long before they go into its session, so
/// a burst arrives as one message.
pub(crate) const PUSH_SETTLE: Duration = Duration::from_secs(2);
/// How much of a result the board inlines; the rest is one `janus.board` call away.
pub(crate) const INLINE_SUMMARY: usize = 300;
pub(crate) const INLINE_ITEM: usize = 160;
pub(crate) const INLINE_ITEMS: usize = 3;

/// Where a run's driver starts: from scratch, back into the lead's goal (`resumed` when
/// continuing an interrupted run), or executing the board's subtasks after the lead is done.
pub(crate) enum Phase {
    Start,
    Execute,
    Goal { resumed: bool },
}

/// A goal for a team (`POST /api/runs`). A field this build does not know is refused, so a
/// client that asks for something no longer done (a cost ceiling) hears so.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct NewRun {
    pub goal: String,
    pub team: String,
    /// Images pasted with the goal: `[{data (base64), name}]`, see `attachments`.
    #[serde(default)]
    pub images: Vec<Value>,
    /// Optional display-only token reference overriding `Config.run_token_reference`.
    #[serde(default, rename = "tokenReference")]
    pub token_reference: Option<i64>,
    /// Start from the person's uncommitted changes too, not only from their last commit
    /// (`janus_model::worktrees::carry`); the preflight offers it when there are any.
    #[serde(default)]
    pub carry: bool,
}

/// What the person should know before a run starts in a team (`Runs::preflight`).
#[derive(Serialize, Default)]
pub struct Preflight {
    /// Reminders, each a sentence.
    pub warnings: Vec<String>,
    /// The files with changes not committed yet in a Git repository, which the run can start
    /// from too (`NewRun::carry`); empty outside one.
    pub uncommitted: Vec<String>,
}

pub(crate) fn release_prompt(lang: janus_base::lang::Lang) -> &'static str {
    lang.pick(
        "人工介入结束。请结合上面的对话，自主完成原来的子任务。",
        "The person has handed the session back. Taking the conversation above into account, finish the original subtask on your own.",
    )
}

/// The agent finished but its result did not pass its acceptance check: it reported criteria
/// unmet (after being told once it may fix them), each listed. Another attempt would report the
/// same, so the lead decides.
#[derive(Debug)]
pub(crate) struct VerificationFailed(pub(crate) Vec<String>);

impl std::fmt::Display for VerificationFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "验收没通过：{}", self.0.join("；"))
    }
}

impl std::error::Error for VerificationFailed {}

/// An attempt whose agent ended without handing in a result after being reminded, or kept asking
/// instead. Its session works; another attempt in it is told to carry on and goes the same way, so
/// the lead decides (TA-23).
#[derive(Debug)]
pub(crate) struct NoResult(pub(crate) String);

impl std::fmt::Display for NoResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoResult {}

#[derive(Clone, Debug, Default)]
pub(crate) struct SubtaskResult {
    pub(crate) summary: String,
    /// Downstream handoff notes (interfaces, contracts, gotchas), separate from the one-line summary.
    pub(crate) handoff: Option<String>,
    pub(crate) evidence: Vec<String>,
    pub(crate) risks: Vec<String>,
    /// The agent's own check of each acceptance criterion, in order; `evidence::Check` carries the
    /// method behind each one.
    pub(crate) checks: Vec<Check>,
    /// For a `verifies` subtask: its explicit judgment on the verified target (`approved`,
    /// `rejected`, `inconclusive`), or what it wrote instead, which `verify_result` reports.
    pub(crate) verdict: Option<SaidVerdict>,
    /// The files as they were when the result was handed in (Git working trees only).
    pub(crate) files: Option<janus_base::git::FilesState>,
}

/// Where a subtask is, with what only that state has: the attempt a running subtask is on, the failed
/// dependency a blocked one waits on, the subtask whose cancellation dropped a skipped one. Leaving a
/// state drops its data with it, so none of it outlives the state it belongs to.
// @project-doc docs/domains/20261031-run_lifecycle.md#task_states
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum SubtaskPhase {
    #[default]
    Pending,
    Running {
        attempt: String,
    },
    Blocked {
        by: String,
    },
    /// Done; `seq` is where its `subtask.succeeded` was stored, none in the moment between settling
    /// it and storing that event. What a verification's verdict holds back is judged against it,
    /// so an earlier success's seq never stands in for it.
    Succeeded {
        seq: Option<i64>,
    },
    Failed,
    Cancelled,
    /// The lead dropped it with `cancel`; `because` is the upstream subtask whose cancellation took
    /// it along (retrying that subtask brings it back), none when the lead named it.
    SkippedByDecision {
        because: Option<String>,
    },
}

impl SubtaskPhase {
    pub(super) fn status(&self) -> SubtaskStatus {
        match self {
            SubtaskPhase::Pending => SubtaskStatus::Pending,
            SubtaskPhase::Running { .. } => SubtaskStatus::Running,
            SubtaskPhase::Blocked { .. } => SubtaskStatus::Blocked,
            SubtaskPhase::Succeeded { .. } => SubtaskStatus::Succeeded,
            SubtaskPhase::Failed => SubtaskStatus::Failed,
            SubtaskPhase::Cancelled => SubtaskStatus::Cancelled,
            SubtaskPhase::SkippedByDecision { .. } => SubtaskStatus::SkippedByDecision,
        }
    }
}

pub(crate) struct Subtask {
    pub(crate) def: SubtaskDef,
    pub(crate) member: String,
    /// The run's last event when the lead wrote this subtask to the board: what the lead knew when
    /// it planned the subtask (see `DepGate::holds`).
    pub(crate) planned_seq: i64,
    /// Changed only through `set_phase` (or `restore` when the board is rebuilt from events).
    pub(crate) phase: SubtaskPhase,
    pub(crate) attempts: i64,
    pub(crate) result: Option<SubtaskResult>,
    /// The seq of its latest `subtask.succeeded`: kept after it is reopened, since what others took
    /// from that result is judged against it. Whether it is succeeded now, and where, is
    /// `success_seq()`.
    pub(crate) last_success_seq: Option<i64>,
    pub(crate) outputs: Vec<Output>,
    /// Attempts made before the current retry budget started (a user retry).
    pub(crate) retry_base: i64,
    /// The lead's corrections to this subtask's conclusion, handed on with it (`result.amended`).
    pub(crate) amendments: Vec<String>,
    /// Where the finished subtask's result disagreed with the working directory (`traces::gaps`).
    pub(crate) trace_gaps: Vec<String>,
    /// What else its traces showed, no mismatch (`traces::notes`): files it edited outside the
    /// working directory.
    pub(crate) trace_notes: Vec<String>,
    /// Why the next attempt starts after the subtask had ended, and in which session; taken once
    /// that attempt's session is open (`reopen_taken`), so an attempt that fails before then
    /// leaves it to the next one (see `Reopen`).
    pub(crate) reopen: Option<Reopen>,
    /// The session a restart or a failure broke off, which the next attempt loads instead of
    /// starting over. It belongs to the attempt that broke off: the subtask ending, or the lead
    /// reopening it with its own choice of session, drops it.
    pub(crate) reload: Option<Reload>,
    /// An automatic retry waits for this moment before the scheduler starts it (`retry_after`
    /// after the attempt that broke off); none for any other start. Only in memory: a restart
    /// meanwhile is pause enough.
    pub(crate) retry_at: Option<std::time::Instant>,
}

impl Subtask {
    /// The subtask ended and starts again as `reopen` says: pending, its attempts counted afresh,
    /// and nothing kept that was about the old result (trace gaps, the lead's corrections).
    pub(crate) fn reopen(&mut self, reopen: Reopen) {
        self.set_phase(SubtaskPhase::Pending);
        self.retry_base = self.attempts;
        self.reopen = Some(reopen);
        self.reload = None;
        self.retry_at = None;
        self.trace_gaps.clear();
        self.trace_notes.clear();
        self.amendments.clear();
    }

    /// A verification checks `target` again: reopened, and after `target` from now on.
    pub(crate) fn reverify(&mut self, target: &str) {
        self.reopen(Reopen::Reverify { target: target.to_string() });
        if !self.def.deps.iter().any(|d| d == target) {
            self.def.deps.push(target.to_string());
        }
    }

    pub(crate) fn new(def: SubtaskDef, member: String, planned_seq: i64) -> Subtask {
        Subtask {
            def,
            member,
            planned_seq,
            phase: SubtaskPhase::Pending,
            attempts: 0,
            result: None,
            last_success_seq: None,
            outputs: vec![],
            retry_base: 0,
            amendments: vec![],
            trace_gaps: vec![],
            trace_notes: vec![],
            reopen: None,
            reload: None,
            retry_at: None,
        }
    }

    pub(crate) fn status(&self) -> SubtaskStatus {
        self.phase.status()
    }

    /// Move to `to`; an illegal step is a scheduler bug, so tests stop on it and a release
    /// build records it instead of silently accepting it.
    pub(crate) fn set_phase(&mut self, to: SubtaskPhase) {
        let (from, next) = (self.status(), to.status());
        if !from.can_transition_to(next) {
            janus_base::config::log(format!("subtask {}: illegal status {from:?} -> {next:?}", self.def.id));
        }
        debug_assert!(from.can_transition_to(next), "subtask {}: {from:?} -> {next:?}", self.def.id);
        if next.terminal() {
            self.reload = None;
            self.retry_at = None;
        }
        self.phase = to;
    }

    /// The board rebuilt from the event log: not a transition, the log already decided it.
    pub(super) fn restore(&mut self, phase: SubtaskPhase) {
        self.phase = phase;
    }

    /// Whether the scheduler may start it at `now`: an automatic retry waits for its moment.
    pub(crate) fn due(&self, now: std::time::Instant) -> bool {
        self.retry_at.is_none_or(|at| at <= now)
    }

    /// The attempt a running subtask is on.
    pub(crate) fn attempt(&self) -> Option<&str> {
        match &self.phase {
            SubtaskPhase::Running { attempt } => Some(attempt),
            _ => None,
        }
    }

    /// Whether `attempt` still owns this subtask: running, on that attempt. A cancel or retry by the
    /// lead in between ends that.
    pub(crate) fn on_attempt(&self, attempt: &str) -> bool {
        self.attempt() == Some(attempt)
    }

    /// The failed dependency a blocked subtask waits on.
    pub(crate) fn blocked_by(&self) -> Option<&str> {
        match &self.phase {
            SubtaskPhase::Blocked { by } => Some(by),
            _ => None,
        }
    }

    /// The upstream subtask whose cancellation dropped this one.
    pub(crate) fn skipped_because(&self) -> Option<&str> {
        match &self.phase {
            SubtaskPhase::SkippedByDecision { because } => because.as_deref(),
            _ => None,
        }
    }

    /// Where its current success was recorded; none unless it is succeeded now.
    pub(crate) fn success_seq(&self) -> Option<i64> {
        match self.phase {
            SubtaskPhase::Succeeded { seq } => seq,
            _ => None,
        }
    }

    /// Its `subtask.succeeded` was stored at `seq`: the current success, and where it last succeeded.
    pub(crate) fn success_recorded(&mut self, seq: i64) {
        if let SubtaskPhase::Succeeded { seq: at @ None } = &mut self.phase {
            *at = Some(seq);
        }
        self.last_success_seq = Some(seq);
    }

    /// A finished independent verification's judgment of the subtask it verifies; `None` for any
    /// other subtask and for a verification that has not succeeded.
    pub(crate) fn verdict(&self) -> Option<Verdict> {
        if self.def.verifies.is_none() || self.status() != SubtaskStatus::Succeeded {
            return None;
        }
        self.result.as_ref()?.verdict.as_ref()?.known()
    }

    /// The judgment of a verification's last result, also while it waits to check reworked work
    /// again: what the rework acts on.
    pub(crate) fn last_verdict(&self) -> Option<Verdict> {
        self.verdict()
            .or_else(|| self.result.as_ref().filter(|_| self.def.verifies.is_some())?.verdict.as_ref()?.known())
    }
}

wire_enum! {
    /// Which ACP session the next attempt of a retried subtask starts in. The lead names it with every
    /// `retry`: the subtask's own last session, or a fresh one.
    // @project-doc docs/domains/20261031-run_lifecycle.md#retry
    pub(crate) enum SessionChoice {
        Continue = "continue",
        New = "new",
    }
}

/// How the next attempt of a subtask that had ended starts: what the lead's `retry` asked for, or a
/// verification checking its reworked target again. Rebuilt from `subtask.reopened` on resume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reopen {
    /// The lead's `retry`: in which session, with the findings of which verification (`from`), the
    /// lead's note for this round, and whether it revised the instructions or criteria.
    Retry { session: SessionChoice, from: Option<String>, note: Option<String>, revised: bool },
    /// The lead retried the subtask this verification checks: it checks the new result again, in
    /// its own last session.
    Reverify { target: String },
}

impl Reopen {
    /// The reopen a `subtask.reopened` event asks for; `None` for one that changes nothing about how
    /// the next attempt starts (`upstream.retry`).
    pub(crate) fn of_event(d: &Value) -> Option<Reopen> {
        let text = |k: &str| d[k].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        match ReopenReason::parse(d["reason"].as_str()?)? {
            ReopenReason::LeadRetry => Some(Reopen::Retry {
                session: d["session"].as_str().and_then(SessionChoice::parse).unwrap_or(SessionChoice::New),
                from: text("from"),
                note: text("note"),
                revised: d["description"].is_string() || d["accept"].is_array(),
            }),
            ReopenReason::TargetReworked => Some(Reopen::Reverify { target: text("target")? }),
            ReopenReason::UpstreamRetry => None,
        }
    }

    /// What `attempt.started` records about it (`data.reopen`), so the app can say why the attempt
    /// started and on whose findings.
    pub(crate) fn record(&self) -> Value {
        match self {
            Reopen::Retry { session, from, .. } => {
                let mut v = json!({ "reason": ReopenReason::LeadRetry.as_str(), "session": session.as_str() });
                if let Some(f) = from {
                    v["from"] = json!(f);
                }
                v
            }
            Reopen::Reverify { target } => {
                json!({ "reason": ReopenReason::TargetReworked.as_str(), "target": target })
            }
        }
    }

    /// Whether the attempt goes back into the subtask's own last session.
    pub(crate) fn continues_own_session(&self) -> bool {
        match self {
            Reopen::Retry { session, .. } => *session == SessionChoice::Continue,
            Reopen::Reverify { .. } => true,
        }
    }
}

/// What keeps subtasks from starting on their dependencies, as of one scheduler pass.
pub(super) struct DepGate {
    /// Subtasks that failed, were cancelled, blocked or skipped.
    pub(super) failed: HashSet<String>,
    /// Verifications that finished without approving their target: the verdict and when it was
    /// recorded (`i64::MAX` until its event is stored).
    pub(super) rejected: HashMap<String, (Verdict, i64)>,
}

impl DepGate {
    pub(super) fn of(subtasks: &[Subtask]) -> DepGate {
        DepGate {
            failed: subtasks.iter().filter(|t| t.status().failed_dependency()).map(|t| t.def.id.clone()).collect(),
            rejected: subtasks
                .iter()
                .filter_map(|t| {
                    let vd = t.verdict().filter(|vd| *vd != Verdict::Approved)?;
                    Some((t.def.id.clone(), (vd, t.success_seq().unwrap_or(i64::MAX))))
                })
                .collect(),
        }
    }

    /// The first dependency that keeps `t` from starting, with the verdict when it is a
    /// verification that did not approve its target. Such a verification holds back only the
    /// subtasks planned before its verdict, which assumed the work would pass; a subtask the lead
    /// orchestrates after reading the verdict (the fix) depends on it knowingly and starts.
    pub(super) fn holds(&self, t: &Subtask) -> Option<(String, Option<Verdict>)> {
        t.def.deps.iter().find_map(|id| {
            if self.failed.contains(id) {
                return Some((id.clone(), None));
            }
            let (vd, at) = self.rejected.get(id)?;
            (*at > t.planned_seq).then(|| (id.clone(), Some(*vd)))
        })
    }
}

/// Who paused a run: the person, or Janus when a session it reopened broke off again with nothing
/// done (`Runs::janus_pause`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PausedBy {
    Person,
    Janus,
}

#[derive(Default)]
pub struct RunState {
    pub(crate) status: RecordStatus,
    /// Only through `set_paused`, `pause_by_janus` and `paused`: a pause holds only while the
    /// status does (`RecordStatus::holds_pause`), and `Sessions::move_status` ends it when the run moves on.
    pub(crate) paused: Option<PausedBy>,
    pub(crate) subtasks: Vec<Subtask>,
    /// What each running subtask's session handed in with `janus.submit` or `janus.ask`, until its
    /// turn ends and the attempt takes it (`board::member`).
    pub(crate) handed: HashMap<String, member::Handed>,
    /// Working in place: the working-tree diff last saved as an output, so a subtask that changed
    /// nothing does not repeat what an earlier one changed.
    pub(crate) last_diff: String,
    /// The last diff of the whole run saved (`record_run_changes`): its hash, so an unchanged
    /// directory saves nothing, and its output, which the delivery lists first.
    pub(crate) run_changes: Option<(String, Output)>,
    pub(crate) lead: LeadState,
    /// What each subtask left in the working directory: the files it edited, who edited each file last,
    /// and the conflicts already reported (see `traces`).
    pub(crate) traces: janus_model::run::traces::Traces,
}

impl RunState {
    /// A subtask waits to start and nothing holds it back: every one it depends on succeeded.
    /// The scheduler does not end a run while one does.
    pub(super) fn runnable(&self) -> bool {
        let succeeded =
            |id: &String| self.subtasks.iter().any(|t| &t.def.id == id && t.status() == SubtaskStatus::Succeeded);
        self.subtasks.iter().any(|t| t.status() == SubtaskStatus::Pending && t.def.deps.iter().all(succeeded))
    }

    /// Cancelling is the run's status, not a flag of its own: nothing leaves `Cancelled`.
    pub(crate) fn cancelled(&self) -> bool {
        self.status == RecordStatus::Cancelled
    }

    /// Paused, by the person or by Janus (`PausedBy`), in a status that holds a pause
    /// (`RecordStatus::holds_pause`).
    pub(crate) fn paused(&self) -> bool {
        self.paused.is_some() && self.status.holds_pause()
    }

    /// The person pauses or resumes an active run; a finished one has nothing to pause.
    pub(crate) fn set_paused(&mut self, on: bool) -> Result<()> {
        if !self.status.holds_pause() {
            bail!("任务现在是「{}」，不能{}", self.status, if on { "暂停" } else { "继续" });
        }
        self.paused = on.then_some(PausedBy::Person);
        Ok(())
    }

    /// Janus pauses an active run itself: true when that is news, false when Janus had paused it
    /// already (the session that broke off then only adds its failure to that pause, A7). A pause
    /// of the person's becomes Janus's: the person hears why it now waits on them.
    pub(crate) fn pause_by_janus(&mut self) -> Result<bool> {
        if !self.status.holds_pause() {
            bail!("任务现在是「{}」，不能暂停", self.status);
        }
        let news = self.paused != Some(PausedBy::Janus);
        self.paused = Some(PausedBy::Janus);
        Ok(news)
    }
}

/// What the run knows about its lead beyond its main session (`HubState::main`).
#[derive(Default)]
pub(crate) struct LeadState {
    /// Changed only through its methods, which keep to the steps `LeadPhase::can_go` allows.
    phase: LeadPhase,
    /// The last event the lead has seen on the board, through `wait` or pushed into its session.
    pub(crate) cursor: i64,
    /// Where the lead's last tool call ended on the board: a message steered in after it has not
    /// reached the agent yet (`board_wait`).
    pub(crate) called_at: i64,
    /// How many of the lead's `wait` calls are in progress (an agent may make parallel calls):
    /// while any is, they hand it the board themselves and nothing is pushed.
    pub(crate) waits: usize,
    /// Janus held the report waiting and told the lead what its round leaves unresolved
    /// (`Runs::deliver_unless_unresolved`); the turn that answers ends it (`ready`). Memory only:
    /// that the round was told comes from its event, so a restart does not tell it again.
    answering: bool,
}

/// A goal run's state under its hub's lock: its own, and its sessions'.
pub(crate) type RunSt = HubState<RunState>;

/// What a goal run's lead does under its hub's lock, with its sessions' state beside its own.
pub(crate) trait LeadUnderLock {
    /// The lead reads the board: until its first goal ends, and after delivery while it works on
    /// a message. Otherwise nobody does, so questions go to the person and nothing is pushed.
    fn lead_on_duty(&self) -> bool;

    /// The lead's turn ended with `report` to deliver. The turn is over from here, under the same
    /// lock: the delivery that follows takes the person's acceptance as soon as it shows, instead
    /// of telling them the lead is still at work (`lead_off_turn` does the rest of ending the turn).
    fn lead_ready(&mut self, report: String);
}

impl LeadUnderLock for RunSt {
    // @project-doc docs/domains/20261031-goal_mode.md#question_routing
    fn lead_on_duty(&self) -> bool {
        !self.lead.phase().ended() || self.main.in_turn()
    }

    fn lead_ready(&mut self, report: String) {
        self.lead.ready(report);
        self.main.set_in_turn(false);
    }
}

/// Where the lead's goal stands. The scheduler delivers only what a turn of the lead ended with
/// (`Ready`); a round after delivery stays `Delivered` while the lead works on it, so a subtask
/// finishing meanwhile does not deliver the last round's report again.
// @project-doc docs/domains/20261031-run_lifecycle.md#delivery_conditions
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum LeadPhase {
    /// The first goal is being worked on.
    #[default]
    Pursuing,
    /// A turn of the lead ended with this report, to deliver once no subtask runs.
    Ready(String),
    /// This report was delivered; a later round is delivered when the lead's turn says so.
    Delivered(String),
    /// The lead's session broke off before its goal was done.
    Failed(String),
}

impl LeadPhase {
    pub(crate) fn ended(&self) -> bool {
        *self != LeadPhase::Pursuing
    }

    /// Whether the lead may go from `self` to `to`: its goal is (re)started on a run that has not
    /// delivered, a turn ends it once, a later round's report follows a delivery, and only a
    /// report waiting is delivered.
    fn can_go(&self, to: &LeadPhase) -> bool {
        use LeadPhase::*;
        matches!(
            (self, to),
            (Pursuing | Failed(_), Pursuing)
                | (Pursuing, Ready(_) | Failed(_))
                | (Ready(_) | Delivered(_), Ready(_))
                | (Ready(_), Delivered(_))
        )
    }
}

impl LeadState {
    pub(crate) fn phase(&self) -> &LeadPhase {
        &self.phase
    }

    /// Move to `to`; an illegal step is a bug, so tests stop on it and a release build records it
    /// and stays where it was.
    fn go(&mut self, to: LeadPhase) {
        if !self.phase.can_go(&to) {
            janus_base::config::log(format!("lead: illegal step {:?} -> {to:?}", self.phase));
            debug_assert!(false, "lead: {:?} -> {to:?}", self.phase);
            return;
        }
        self.phase = to;
    }

    /// The goal is pursued: the run starts or continues from where it stopped.
    pub(crate) fn pursue(&mut self) {
        self.go(LeadPhase::Pursuing);
    }

    /// The lead's first goal ended as `done` (a report, or a failure); `false` when it had ended
    /// before (a turn of the conversation after it).
    pub(crate) fn end_goal(&mut self, done: LeadPhase) -> bool {
        if self.phase.ended() {
            return false;
        }
        self.go(done);
        true
    }

    /// A turn of the lead ended with `report` to deliver.
    pub(crate) fn ready(&mut self, report: String) {
        self.go(LeadPhase::Ready(report));
        self.answering = false;
    }

    /// The report waiting is held while the lead answers what its round leaves unresolved.
    pub(crate) fn told_unresolved(&mut self) {
        self.answering = true;
    }

    /// The lead is answering what its round leaves unresolved: the report waiting is not
    /// delivered until that turn ends.
    pub(crate) fn answering(&self) -> bool {
        self.answering
    }

    /// The report waiting was delivered; nothing when none waits.
    pub(crate) fn delivered(&mut self) {
        if let LeadPhase::Ready(text) = &self.phase {
            self.phase = LeadPhase::Delivered(text.clone());
        }
        self.answering = false;
    }

    /// A delivered run comes back after a restart: the event log already decided it.
    pub(crate) fn restore_delivered(&mut self, report: String) {
        self.phase = LeadPhase::Delivered(report);
    }
}

/// Where a run on a git repository works: its own worktree of `repo` (see `janus_model::worktrees`).
/// A run without one works in the team directory itself.
#[derive(Clone, Debug)]
pub(crate) struct WorktreeOf {
    pub(crate) repo: PathBuf,
    /// The branch checked out in `repo` when the run started, where its result goes back unless
    /// the person chose another (`Runs::merge_target`); `None` when `repo` was on a detached
    /// `HEAD`, whose result goes to the run's own new branch.
    pub(crate) branch: Option<String>,
    /// The ignored files `.worktreeinclude` brought along when the worktree was made (only known
    /// then; a resumed run has none listed).
    pub(crate) included: Vec<String>,
    /// The person's uncommitted changes it started from, when they chose so (only known then).
    pub(crate) carried: Vec<String>,
}

impl WorktreeOf {
    /// The worktree a run's record (`runs.snapshot`) names; the files `.worktreeinclude` brought
    /// along are only known when it was made.
    pub(super) fn of_snapshot(snapshot: &RecordSnapshot) -> Option<WorktreeOf> {
        let w = snapshot.worktree.as_ref()?;
        Some(WorktreeOf { repo: w.repo.clone(), branch: w.branch.clone(), included: vec![], carried: vec![] })
    }
}

/// What a run is made of, from its creation or its record. Everything else about it starts empty.
pub(crate) struct RunRecord {
    pub(crate) id: String,
    pub(crate) goal: String,
    pub(crate) workdir: PathBuf,
    pub(crate) worktree: Option<WorktreeOf>,
    pub(crate) members: Vec<Member>,
    pub(crate) git: bool,
    pub(crate) base_ref: String,
    pub(crate) shared_context: String,
    pub(crate) goal_images: Vec<Value>,
    pub(crate) lang: janus_base::lang::Lang,
    /// The last event already in the log (see `Log::last_seq`).
    pub(crate) last_seq: i64,
    pub(crate) status: RecordStatus,
    pub(crate) asker: Asker,
    /// The goal runs that hold it (`Runs::me`).
    pub(crate) runs: std::sync::Weak<Runs>,
}

pub struct Run {
    /// The goal runs that hold it, which its sessions' hooks act through (`Holder`,
    /// `Conversant`): the session layer calls them with nothing of the service.
    runs: std::sync::Weak<Runs>,
    /// What its sessions share (`session::Hub`): its id and log, language, working directory,
    /// members and library servers.
    pub(crate) hub: Hub<RunState>,
    /// The goal the lead pursues with its collaborators.
    pub goal: String,
    pub(crate) worktree: Option<WorktreeOf>,
    pub(crate) git: bool,
    pub(crate) base_ref: String,
    /// The team's shared context when the run was created (see `shared_context_section`).
    pub(crate) shared_context: String,
    /// Images pasted with the goal, as `attachments::save` stored them (kept in the run's snapshot).
    pub(crate) goal_images: Vec<Value>,
    /// Held from checking an orchestration to putting its subtasks on the board, so two submitted at
    /// once are checked one after the other and cannot both take the same subtask id (AT-05).
    pub(crate) orchestrating: StdMutex<()>,
    pub(crate) wake: Notify,
    /// Something the lead should hear about reached the board (see `push_board`).
    pub(crate) lead_nudge: Notify,
    /// Any board-relevant event or subtask terminal change arrived (wakes `board_wait` immediately).
    pub(crate) board_wake: Notify,
    /// The person continued a paused run, or stopped it: a lead waiting for that goes on
    /// (`Runs::until_continued`).
    pub(crate) unpaused: Notify,
}

impl Run {
    /// The goal runs that hold it; `None` once the service is going away.
    pub(crate) fn runs(&self) -> Option<Arc<Runs>> {
        self.runs.upgrade()
    }

    /// The Git facts a session of this run works with, for the person to see (`data.git` of
    /// `attempt.started`): the repository, the branch accepting merges back into (`null` for a
    /// detached `HEAD`), the worktree and the commit it is at now. `None` outside a worktree.
    // @project-doc docs/interfaces/20261031-events.md#subtask_events
    pub(crate) async fn git_facts(&self) -> Option<Value> {
        let w = self.worktree.as_ref()?;
        let head =
            janus_base::git::query(&self.hub.workdir, &["rev-parse", "HEAD"]).await.ok().map(|s| s.trim().to_string());
        Some(json!({ "repo": w.repo, "branch": w.branch, "worktree": self.hub.workdir, "head": head }))
    }

    pub(crate) fn new(r: RunRecord) -> Run {
        Run {
            hub: Hub::new(
                r.id,
                r.lang,
                r.workdir,
                r.members,
                r.asker,
                janus_session::Log::new(janus_model::record::LogOwner::Run, r.last_seq),
                RunState { status: r.status, ..Default::default() },
            ),
            runs: r.runs,
            goal: r.goal,
            worktree: r.worktree,
            git: r.git,
            base_ref: r.base_ref,
            shared_context: r.shared_context,
            goal_images: r.goal_images,
            orchestrating: StdMutex::new(()),
            wake: Notify::new(),
            lead_nudge: Notify::new(),
            board_wake: Notify::new(),
            unpaused: Notify::new(),
        }
    }

    /// Whether the run still needs its agents: it works, or keeps a session open.
    pub fn holds_agents(&self) -> bool {
        let st = self.hub.st.lock().unwrap();
        st.status.is_active() || !st.sessions.is_empty()
    }

    /// How the run's lead waits for its board, by its agent's kind.
    // @project-doc docs/interfaces/20261031-board_mcp.md#wait
    pub(crate) fn board_wait(&self) -> &'static BoardWait {
        self.hub.lead().ok().and_then(|m| m.kind.profile().goal.as_ref()).map_or(&BoardWait::SHORT, |g| &g.board_wait)
    }

    /// The lead waits for the board in its own way (`NativeWait`): it was told to by `wait` and
    /// has done nothing since, or its Monitor watches the events file. What it would hear on its
    /// next `wait` is pushed to wake it.
    // @project-doc docs/domains/20261031-goal_mode.md#board_push
    pub(crate) fn lead_rests(&self) -> bool {
        self.lead_told() || self.lead_monitors()
    }

    /// `wait` told the lead how to wait in its own way, and it has done nothing since.
    pub(crate) fn lead_told(&self) -> bool {
        self.hub.with_watch(&SessionKey::Lead, 0, |w| w.told_to_wait).unwrap_or(false)
    }

    /// The lead's Monitor watches its events file (`RecordDirs::lead_events`): pushes go there.
    pub(crate) fn lead_monitors(&self) -> bool {
        self.hub.with_watch(&SessionKey::Lead, 0, |w| w.monitor_until_ms > now_ms()).unwrap_or(false)
    }

    /// The lead's call `entry` started a Monitor on its events file: until when it runs, by the
    /// timeout it asked for (Claude Code's default 5 minutes, at most 30).
    fn monitor_until(&self, runs: &Runs, entry: &Value) -> Option<i64> {
        const DEFAULT_MS: i64 = 5 * 60 * 1000;
        const MAX_MS: i64 = 30 * 60 * 1000;
        let input = &entry["rawInput"];
        let file = runs.sessions.dirs(self).lead_events();
        let watches = entry["_meta"]["claudeCode"]["toolName"] == "Monitor"
            && entry["status"] == "completed"
            && input["command"].as_str().is_some_and(|c| c.contains(&*file.to_string_lossy()));
        watches.then(|| now_ms() + input["timeout_ms"].as_i64().unwrap_or(DEFAULT_MS).clamp(0, MAX_MS))
    }

    /// `wait` told the lead to wait in its own way (`told`), or the lead moved again.
    pub(crate) fn tell_lead_rests(&self, told: bool) {
        self.hub.with_watch(&SessionKey::Lead, 0, |w| w.told_to_wait = told);
    }

    pub(crate) fn subtask_mut<'a>(st: &'a mut RunState, id: &str) -> Option<&'a mut Subtask> {
        st.subtasks.iter_mut().find(|t| t.def.id == id)
    }
}

impl Holder for Run {
    type Own = RunState;

    fn hub(&self) -> &Hub<RunState> {
        &self.hub
    }

    /// What the board waits on and what the lead has to hear about wake them; a lead that waits
    /// in its own way also hears of a finished subtask (`push_board`).
    fn written(&self, e: &Event) {
        if wakes_board_wait(e) {
            self.board_wake.notify_waiters();
        }
        if needs_lead(e) || ends_board_wait(e) {
            self.lead_nudge.notify_one();
        }
    }

    fn dirs(&self, layout: &janus_base::layout::Layout) -> janus_base::layout::RecordDirs {
        RecordKind::Goal.dirs(layout, &self.hub.id)
    }

    fn takes_over(&self) -> bool {
        true
    }

    fn tells_waits(&self) -> bool {
        true
    }

    /// The watchdog looks for calls going in circles (the lead polls the board on purpose, so
    /// only its calls other than Janus's own tools count), and the files a call edited join the
    /// run's traces.
    /// The lead doing anything but `wait` is no longer waiting as it was told; a Monitor it
    /// started on its events file watches for the board from now on, and hears at once what
    /// finished while it set it up. Stopping a background task may stop that Monitor: pushes go
    /// into its session again, and the next `wait` says how to start another.
    fn call_ended(&self, ctx: &Ctx<'_>, entry: &Value, edited: &[String], seq: i64) {
        let Some(runs) = self.runs() else { return };
        if ctx.subtask.is_some() || !janus_session::calls::janus_own(entry) {
            runs.sessions.watch_call(self, &ctx.session(), entry);
        }
        if ctx.subtask.is_none() {
            self.hub.st.lock().unwrap().lead.called_at = seq;
        }
        if ctx.subtask.is_none() && !janus_session::calls::board_wait(entry) {
            self.tell_lead_rests(false);
            if let Some(until) = self.monitor_until(&runs, entry) {
                self.hub.with_watch(&SessionKey::Lead, 0, |w| w.monitor_until_ms = until);
                self.lead_nudge.notify_one();
            } else if stops_task(entry) {
                self.hub.with_watch(&SessionKey::Lead, 0, |w| w.monitor_until_ms = 0);
            }
        }
        if !edited.is_empty() {
            match ctx.subtask {
                Some(subtask) => runs.record_edits(self, subtask, edited, seq),
                None if Actor::of(ctx.member) == Actor::Lead => runs.record_lead_edits(self, edited, seq),
                None => {}
            }
        }
    }

    fn seat_member(&self, seat: &SessionKey) -> Option<String> {
        match seat {
            SessionKey::Lead => Some("lead".to_string()),
            SessionKey::Subtask(subtask) => {
                self.hub.st.lock().unwrap().subtasks.iter().find(|t| t.def.id == *subtask).map(|t| t.member.clone())
            }
        }
    }

    /// After handing out subtasks in a round the lead only looks: a library tool it calls is put
    /// in front of it on the board, once per tool a round, and goes on the delivery as a risk.
    // @project-doc docs/domains/20261031-goal_mode.md#lead_role
    fn routed_call_ended(&self, seat: &SessionKey, tool: &str, server: &str) {
        let Some(runs) = self.runs() else { return };
        let after_plan = *seat == SessionKey::Lead
            && runs.collaborators_worked_since_delivery(self)
            && self.hub.st.lock().unwrap().traces.record_lead_tool_after_plan(tool);
        if after_plan {
            runs.sessions.emit(
                self,
                ev(EventKind::LeadRouted, Actor::Janus, format!("负责人派出子任务后调用了 {tool}"))
                    .to(Actor::Lead)
                    .data(json!({ "tool": tool, "server": server })),
            );
        }
    }

    /// A run that stops working frees its slot for the next queued one.
    fn status_changed(&self) {
        let Some(runs) = self.runs() else { return };
        runs.pump();
    }

    /// The lead rests (`Run::lead_rests`) while subtasks are still open, or one that finished has
    /// not reached it yet (pushes wait a moment for more): Janus does not ask it whether the goal
    /// is done.
    // @project-doc docs/domains/20261031-goal_mode.md#goal_settle
    fn waits_for_board(&self) -> bool {
        if !self.lead_rests() {
            return false;
        }
        let st = self.hub.st.lock().unwrap();
        st.subtasks.iter().any(|t| !t.status().terminal() || t.last_success_seq.is_some_and(|seq| seq > st.lead.cursor))
    }
}

/// Claude Code's call `entry` stopped one of its background tasks, a Monitor among them.
fn stops_task(entry: &Value) -> bool {
    matches!(entry["_meta"]["claudeCode"]["toolName"].as_str(), Some("TaskStop" | "KillShell" | "KillBash"))
}

impl Own for RunState {
    fn stopped(&self) -> bool {
        self.cancelled()
    }

    fn status(&self) -> RecordStatus {
        self.status
    }

    /// A pause ends once the run leaves the statuses that hold one (`RecordStatus::holds_pause`).
    fn take_status(&mut self, status: RecordStatus) {
        self.status = status;
        if !status.holds_pause() {
            self.paused = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Janus pauses a run once: a second session breaking off adds to its pause (A7). The person's
    /// pause becomes Janus's, which is news; a finished run holds none, and moving on ends it.
    #[test]
    fn janus_pauses_a_run_once() {
        let mut st = RunState { status: RecordStatus::Running, ..Default::default() };
        assert!(st.pause_by_janus().unwrap(), "news");
        assert!(!st.pause_by_janus().unwrap(), "paused by Janus already");
        assert!(st.paused());
        st.set_paused(false).unwrap();
        st.set_paused(true).unwrap();
        assert!(st.pause_by_janus().unwrap(), "the person's pause becomes Janus's");
        st.take_status(RecordStatus::Delivered);
        assert!(!st.paused() && st.paused.is_none());
        assert!(st.pause_by_janus().is_err());
    }

    /// The lead's goal ends once; a later round's report follows a delivery; a delivered run is
    /// not pursued again as a first goal.
    #[test]
    fn the_lead_moves_only_by_the_steps_it_may_take() {
        use LeadPhase::*;
        let mut lead = LeadState::default();
        assert!(lead.end_goal(Ready("r1".into())));
        assert!(!lead.end_goal(Failed("later".into())), "the first goal ended already");
        lead.delivered();
        assert_eq!(lead.phase(), &Delivered("r1".into()));
        lead.delivered();
        assert_eq!(lead.phase(), &Delivered("r1".into()), "nothing waits");
        lead.ready("r2".into());
        assert_eq!(lead.phase(), &Ready("r2".into()));
        for (from, to, ok) in [
            (Pursuing, Pursuing, true),
            (Failed("x".into()), Pursuing, true),
            (Delivered("x".into()), Pursuing, false),
            (Pursuing, Delivered("x".into()), false),
            (Failed("x".into()), Ready("x".into()), false),
        ] {
            assert_eq!(from.can_go(&to), ok, "{from:?} -> {to:?}");
        }
    }
}
