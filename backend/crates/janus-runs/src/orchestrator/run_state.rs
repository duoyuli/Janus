//! A run's state as the orchestrator holds it: its members and subtasks, what each subtask stands at,
//! the lead's and sessions' state, what waits for the person, and the timing constants they go by.
//! `Runs` and its core stay in `orchestrator`; this is what it holds per run.

use super::*;
use crate::board::member;
use janus_agents::kinds::{BoardWait, NativeWait};
use janus_base::paths::{Written, slashed};
use janus_model::record::RecordKind;
use janus_model::run::critique::Critiques;
use janus_model::session::first_asked::FirstAsked;
use janus_model::worktrees::Placed;
use janus_session::calls::Caller;
use janus_session::watch::CallsOut;
use janus_session::{Ask, Before, Pending};

/// A failed attempt is tried again after this long, not at once: what made it fail (a runtime
/// that did not start, a dropped connection) often lasts a moment (AT-10). It does not grow: the agent
/// already retried by itself, and failing again with nothing done pauses the run instead.
pub const RETRY_AFTER: Duration = Duration::from_secs(30);

/// The session a subtask's next attempt loads, and what broke it off.
#[derive(Clone, Debug)]
pub struct Reload {
    pub session: String,
    pub broke: BrokeOff,
    /// The person had taken the session over when a restart broke it off: it goes on waiting
    /// for them instead of the agent carrying on alone.
    pub held: bool,
}

/// An output saved in the run, as the board, the delivery and the next attempts name it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Output {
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
pub enum BrokeOff {
    /// The orchestrator restarted while the attempt was working.
    Restart,
    /// The attempt failed (its agent exited, the provider returned an error …), with the reason.
    Failure(String),
}

impl BrokeOff {
    /// How `attempt.started` records it (`data.brokeOff`).
    pub fn record(&self) -> janus_model::run::event_data::BrokeOffKind {
        match self {
            BrokeOff::Restart => janus_model::run::event_data::BrokeOffKind::Restart,
            BrokeOff::Failure(_) => janus_model::run::event_data::BrokeOffKind::Failure,
        }
    }
}

/// Board events that need the lead are gathered this long before they go into its session, so
/// a burst arrives as one message.
pub const PUSH_SETTLE: Duration = Duration::from_secs(2);
/// How much of what someone said the board inlines.
pub const INLINE_SAID: usize = 300;
pub const INLINE_ITEM: usize = 160;

/// Where a run's driver starts: from scratch, back into the lead's goal (`resumed` when
/// continuing an interrupted run), or executing the board's subtasks after the lead is done.
pub enum Phase {
    Start,
    Execute,
    Goal { resumed: bool },
}

pub fn release_prompt(lang: janus_base::lang::Lang) -> &'static str {
    lang.pick(
        "人工介入结束。请结合上面的对话，自主完成原来的子任务。",
        "The person has handed the session back. Taking the conversation above into account, finish the original subtask on your own.",
    )
}

/// An attempt whose agent ended without handing in a result after being reminded, or kept asking
/// instead. Its session works; another attempt in it is told to carry on and goes the same way, so
/// the lead decides (TA-23).
#[derive(Debug)]
pub struct NoResult(pub String);

impl std::fmt::Display for NoResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoResult {}

/// Where a subtask is, with what only that state has: the attempt a running subtask is on, the failed
/// dependency a blocked one waits on, the subtask whose cancellation dropped a skipped one. Leaving a
/// state drops its data with it, so none of it outlives the state it belongs to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SubtaskPhase {
    #[default]
    Pending,
    Running {
        attempt: String,
    },
    Blocked {
        by: String,
    },
    /// Done; `seq` is where its `subtask.succeeded` was stored, none in the moment between settling
    /// it and storing that event.
    Succeeded {
        seq: Option<i64>,
    },
    Failed,
    Cancelled,
    /// The lead dropped it with `stop`; `because` is the upstream subtask whose cancellation took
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

pub struct Subtask {
    pub def: SubtaskDef,
    pub member: String,
    /// Changed only through `set_phase` (or `restore` when the board is rebuilt from events).
    pub phase: SubtaskPhase,
    pub attempts: i64,
    /// What it handed in, in its own words (`submit`): all its downstream and the lead are told.
    pub result: Option<String>,
    /// The seq of its latest `subtask.succeeded`: kept after it is reopened, since what others took
    /// from that result is judged against it. Whether it is succeeded now, and where, is
    /// `success_seq()`.
    pub last_success_seq: Option<i64>,
    pub outputs: Vec<Output>,
    /// Attempts that do not count against `max_attempts`: those made before the current retry
    /// budget started (a retry), and those that broke off by neither its nor its agent's fault.
    pub retry_base: i64,
    /// The lead's corrections to this subtask's conclusion, handed on with it (`result.amended`).
    pub amendments: Vec<String>,
    /// Where the finished subtask's result disagreed with the working directory (`traces::gaps`).
    pub trace_gaps: Vec<String>,
    /// What else its traces showed, no mismatch (`traces::notes`): files it edited outside the
    /// working directory.
    pub trace_notes: Vec<String>,
    /// Why the next attempt starts after the subtask had ended, and in which session; taken once
    /// that attempt's session is open (`reopen_taken`), so an attempt that fails before then
    /// leaves it to the next one (see `Reopen`).
    pub reopen: Option<Reopen>,
    /// The session a restart or a failure broke off, which the next attempt loads instead of
    /// starting over. It belongs to the attempt that broke off: the subtask ending, or the lead
    /// reopening it with its own choice of session, drops it.
    pub reload: Option<Reload>,
    /// An automatic retry waits for this moment before the scheduler starts it (`retry_after`
    /// after the attempt that broke off); none for any other start. Only in memory: a restart
    /// meanwhile is pause enough.
    pub retry_at: Option<std::time::Instant>,
}

impl Subtask {
    /// The subtask ended and starts again as `reopen` says: pending, its attempts counted afresh,
    /// and nothing kept that was about the old result (trace gaps, the lead's corrections).
    pub fn reopen(&mut self, reopen: Reopen) {
        self.set_phase(SubtaskPhase::Pending);
        self.retry_base = self.attempts;
        self.reopen = Some(reopen);
        self.reload = None;
        self.retry_at = None;
        self.trace_gaps.clear();
        self.trace_notes.clear();
        self.amendments.clear();
    }

    /// Whoever was to do it left the team before it ended: it waits for the lead to give it to
    /// someone, with its attempts counted afresh and nothing of theirs to go back into.
    pub fn put_back(&mut self) {
        self.set_phase(SubtaskPhase::Pending);
        self.retry_base = self.attempts;
        self.reopen = None;
        self.reload = None;
        self.retry_at = None;
    }

    /// The lead gives it to `member`, who does it from the start in a session of their own.
    pub fn give_to(&mut self, member: &str, note: Option<String>) {
        self.member = member.to_string();
        self.def.member = member.to_string();
        self.def.continues = None;
        self.reopen(Reopen::Given { note });
    }

    pub fn new(def: SubtaskDef, member: String) -> Subtask {
        Subtask {
            def,
            member,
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

    pub fn status(&self) -> SubtaskStatus {
        self.phase.status()
    }

    /// Move to `to`; an illegal step is a scheduler bug, so tests stop on it and a release
    /// build records it instead of silently accepting it.
    pub fn set_phase(&mut self, to: SubtaskPhase) {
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
    pub fn due(&self, now: std::time::Instant) -> bool {
        self.retry_at.is_none_or(|at| at <= now)
    }

    /// The attempt a running subtask is on.
    pub fn attempt(&self) -> Option<&str> {
        match &self.phase {
            SubtaskPhase::Running { attempt } => Some(attempt),
            _ => None,
        }
    }

    /// Whether `attempt` still owns this subtask: running, on that attempt. A cancel or retry by the
    /// lead in between ends that.
    pub fn on_attempt(&self, attempt: &str) -> bool {
        self.attempt() == Some(attempt)
    }

    /// The failed dependency a blocked subtask waits on.
    pub fn blocked_by(&self) -> Option<&str> {
        match &self.phase {
            SubtaskPhase::Blocked { by } => Some(by),
            _ => None,
        }
    }

    /// The upstream subtask whose cancellation dropped this one.
    pub fn skipped_because(&self) -> Option<&str> {
        match &self.phase {
            SubtaskPhase::SkippedByDecision { because } => because.as_deref(),
            _ => None,
        }
    }

    /// Where its current success was recorded; none unless it is succeeded now.
    pub fn success_seq(&self) -> Option<i64> {
        match self.phase {
            SubtaskPhase::Succeeded { seq } => seq,
            _ => None,
        }
    }

    /// Sent back and not started: nothing is left to do, so it stands as it was.
    pub fn keep_result(&mut self) {
        self.reopen = None;
        self.set_phase(SubtaskPhase::Succeeded { seq: None });
    }

    /// Its `subtask.succeeded` was stored at `seq`: the current success, and where it last succeeded.
    pub fn success_recorded(&mut self, seq: i64) {
        if let SubtaskPhase::Succeeded { seq: at @ None } = &mut self.phase {
            *at = Some(seq);
        }
        self.last_success_seq = Some(seq);
    }

    /// Whether what depends on it may start: it succeeded and, when the lead asked to have it
    /// critiqued first, that is over.
    pub fn ready_for_others(&self, critiques: &Critiques) -> bool {
        self.status() == SubtaskStatus::Succeeded && (!self.def.critiqued || critiques.over(&self.def.id))
    }

    /// The critique the lead asked for of its finished work goes on by itself.
    pub fn being_critiqued(&self, critiques: &Critiques) -> bool {
        self.def.critiqued && self.status() == SubtaskStatus::Succeeded && critiques.going_on(&self.def.id)
    }
}

wire_enum! {
    /// Which ACP session the next attempt of a retried subtask starts in. The lead names it with every
    /// `redo` or `send`: the subtask's own last session, or a fresh one.
    pub enum SessionChoice {
        Continue = "continue",
        New = "new",
    }
}

/// How the next attempt of a subtask that had ended starts: what the lead's `redo` or `send` asked for, or
/// the issues found in its work. Rebuilt from `subtask.reopened` on resume.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reopen {
    /// The lead's `redo` or `send`: in which session, the lead's note for this round, and whether it revised
    /// the instructions or criteria.
    Retry { session: SessionChoice, note: Option<String>, revised: bool },
    /// The lead's `redo` gave it to someone else (`member`): a new session, which learns that
    /// another began it, with the note as for a retry.
    Given { note: Option<String> },
    /// A critique left these issues with it, by id: it goes back into its own session with them.
    Issues { ids: Vec<String> },
}

impl Reopen {
    /// The reopen a `subtask.reopened` event asks for; `None` for one that changes nothing about how
    /// the next attempt starts (`upstream.retry`), or that leaves it to be given to someone
    /// (`member.left`).
    pub fn of_event(d: &Value) -> Option<Reopen> {
        let text = |k: &str| d[k].as_str().filter(|s| !s.is_empty()).map(str::to_owned);
        match ReopenReason::parse(d["reason"].as_str()?)? {
            ReopenReason::LeadRetry => Some(Reopen::Retry {
                session: d["session"].as_str().and_then(SessionChoice::parse).unwrap_or(SessionChoice::New),
                note: text("note"),
                revised: d["description"].is_string() || d["accept"].is_array(),
            }),
            ReopenReason::Issues => Some(Reopen::Issues { ids: ids_in(&d["issues"]) }),
            ReopenReason::Reassigned => Some(Reopen::Given { note: text("note") }),
            ReopenReason::UpstreamRetry | ReopenReason::MemberLeft => None,
        }
    }

    /// What `attempt.started` records about it (`data.reopen`), so the app can say why the attempt
    /// started.
    pub fn record(&self) -> Value {
        match self {
            Reopen::Retry { session, .. } => {
                json!({ "reason": ReopenReason::LeadRetry.as_str(), "session": session.as_str() })
            }
            Reopen::Given { .. } => json!({ "reason": ReopenReason::Reassigned.as_str() }),
            Reopen::Issues { ids } => json!({ "reason": ReopenReason::Issues.as_str(), "issues": ids }),
        }
    }

    /// Whether the attempt goes back into the subtask's own last session.
    pub fn continues_own_session(&self) -> bool {
        match self {
            Reopen::Retry { session, .. } => *session == SessionChoice::Continue,
            Reopen::Given { .. } => false,
            Reopen::Issues { .. } => true,
        }
    }
}

/// The ids an event lists.
pub(super) fn ids_in(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_owned)).collect()
}

/// Who paused a run: the person, or Janus when a session it reopened broke off again with nothing
/// done (`Runs::janus_pause`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PausedBy {
    Person,
    Janus,
}

#[derive(Default)]
pub struct RunState {
    pub status: RecordStatus,
    /// The round after a delivery was stopped (`Runs::stop_round`): the run is delivered as before, and
    /// all that was at work in it here ends, as in a cancelled run.
    pub round_stopped: bool,
    /// Only through `set_paused`, `pause_by_janus` and `paused`: a pause holds only while the
    /// status does (`RecordStatus::holds_pause`), and `Sessions::move_status` ends it when the run moves on.
    pub paused: Option<PausedBy>,
    pub subtasks: Vec<Subtask>,
    /// What each running subtask's session handed in with `submit` or `ask`, until its
    /// turn ends and the attempt takes it (`board::member`).
    pub handed: HashMap<String, member::Handed>,
    /// Working in place: the working-tree diff last saved as an output, so a subtask that changed
    /// nothing does not repeat what an earlier one changed.
    pub last_diff: String,
    /// The last diff of the whole run saved (`record_run_changes`): its hash, so an unchanged
    /// directory saves nothing, and its output, which the delivery lists first.
    pub run_changes: Option<(String, Output)>,
    pub lead: LeadState,
    /// What each subtask left in the working directory: the files it edited, who edited each file last,
    /// and the conflicts already reported (see `traces`).
    pub traces: janus_model::run::traces::Traces,
}

impl RunState {
    /// Nothing goes on in it: cancelled, which is the run's status and nothing leaves, or stopped in a
    /// round after its delivery.
    pub fn cancelled(&self) -> bool {
        self.status == RecordStatus::Cancelled || self.round_stopped
    }

    /// Paused, by the person or by Janus (`PausedBy`), in a status that holds a pause
    /// (`RecordStatus::holds_pause`).
    pub fn paused(&self) -> bool {
        self.paused.is_some() && self.status.holds_pause()
    }

    /// The person pauses or resumes an active run; a finished one has nothing to pause.
    pub fn set_paused(&mut self, on: bool) -> Result<()> {
        if !self.status.holds_pause() {
            bail!("任务现在是「{}」，不能{}", self.status, if on { "暂停" } else { "继续" });
        }
        self.paused = on.then_some(PausedBy::Person);
        Ok(())
    }

    /// Janus pauses an active run itself: true when that is news, false when Janus had paused it
    /// already (the session that broke off then only adds its failure to that pause, A7). A pause
    /// of the person's becomes Janus's: the person hears why it now waits on them.
    pub fn pause_by_janus(&mut self) -> Result<bool> {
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
pub struct LeadState {
    /// Changed only through its methods, which keep to the steps `LeadPhase::can_go` allows.
    phase: LeadPhase,
    /// The last event the lead has seen on the board, through `wait` or pushed into its session.
    pub cursor: i64,
    /// Where the lead's last tool call ended on the board: a message steered in after it has not
    /// reached the agent yet (`board_wait`).
    pub called_at: i64,
    /// How many of the lead's `wait` calls are in progress (an agent may make parallel calls):
    /// while any is, they hand it the board themselves and nothing is pushed.
    pub waits: usize,
    /// Janus held the report waiting and told the lead something of its round (what is left
    /// undone, what a critique came to); the turn that answers ends it (`ready`). Memory only: what
    /// it was told comes from its events, so a restart does not tell it again.
    answering: bool,
    /// Its session ended in the middle of a turn, and none has opened since.
    cut_off: bool,
    session: LeadSession,
}

/// Who sees to the lead's main session once it ends (`Runs::follow_lead`): a round that goes on waits
/// for it to come back, instead of being delivered with what it was in the middle of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LeadSession {
    /// Nobody: none was opened yet, or it does not come back.
    #[default]
    Gone,
    /// It is open, or it just ended and what comes next is being decided.
    Followed,
    /// It ended between turns: it is opened again once the round has something for it.
    Resting,
}

/// A goal run's state under its hub's lock: its own, and its sessions'.
pub type RunSt = HubState<RunState>;

/// What a goal run's lead does under its hub's lock, with its sessions' state beside its own.
pub trait LeadUnderLock {
    /// The lead's turn ended with `report` to deliver. The turn is over from here, under the same
    /// lock: a request of the person's right after the delivery that follows does not find the lead
    /// still at work (`lead_off_turn` does the rest of ending the turn).
    fn lead_ready(&mut self, report: String);
}

impl LeadUnderLock for RunSt {
    fn lead_ready(&mut self, report: String) {
        self.lead.ready(report);
        self.main.set_in_turn(false);
    }
}

/// Where the lead's goal stands. The scheduler delivers only what a turn of the lead ended with
/// (`Ready`); a round after delivery stays `Delivered` while the lead works on it, so a subtask
/// finishing meanwhile does not deliver the last round's report again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LeadPhase {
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
    pub fn ended(&self) -> bool {
        *self != LeadPhase::Pursuing
    }

    /// Whether the lead may go from `self` to `to`: its goal is (re)started on a run that has not
    /// delivered, a turn ends it once, a later round's report follows a delivery, only a report
    /// waiting is delivered, and a round it was needed for fails without it.
    fn can_go(&self, to: &LeadPhase) -> bool {
        use LeadPhase::*;
        matches!(
            (self, to),
            (Pursuing | Failed(_), Pursuing)
                | (Pursuing, Ready(_) | Failed(_))
                | (Ready(_) | Delivered(_), Ready(_) | Failed(_))
                | (Ready(_), Delivered(_))
        )
    }
}

impl LeadState {
    pub fn phase(&self) -> &LeadPhase {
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
    pub fn pursue(&mut self) {
        self.go(LeadPhase::Pursuing);
    }

    /// The lead's first goal ended as `done` (a report, or a failure); `false` when it had ended
    /// before (a turn of the conversation after it).
    pub fn end_goal(&mut self, done: LeadPhase) -> bool {
        if self.phase.ended() {
            return false;
        }
        self.go(done);
        true
    }

    /// A turn of the lead ended with `report` to deliver.
    pub fn ready(&mut self, report: String) {
        self.go(LeadPhase::Ready(report));
        self.answering = false;
    }

    /// The report waiting is held while the lead answers what it was just told of its round.
    pub fn told(&mut self) {
        self.answering = true;
    }

    /// The lead is answering what it was told of its round: the report waiting is not delivered
    /// until that turn ends.
    pub fn answering(&self) -> bool {
        self.answering
    }

    /// Its session ended in the middle of a turn.
    pub fn turn_cut_off(&mut self) {
        self.cut_off = true;
    }

    /// Whether what it was last asked came to nothing, its session having ended in that turn.
    pub fn cut_off(&self) -> bool {
        self.cut_off
    }

    /// Its session opened, and what ends it is followed.
    pub fn followed(&mut self) {
        self.cut_off = false;
        self.session = LeadSession::Followed;
    }

    /// Its session ended between turns, with a round going on that may still have something for it.
    pub fn rests(&mut self) {
        self.session = LeadSession::Resting;
    }

    /// Its session does not come back: the round goes on without it.
    pub fn gone(&mut self) {
        self.session = LeadSession::Gone;
    }

    /// Its session comes back, or is open: what is said to it is read.
    pub fn comes_back(&self) -> bool {
        self.session != LeadSession::Gone
    }

    /// Its session is gone for good in the middle of a round that needs it, for `error`.
    pub fn give_up(&mut self, error: String) {
        self.go(LeadPhase::Failed(error));
        self.answering = false;
        self.gone();
    }

    /// The report waiting was delivered; nothing when none waits.
    pub fn delivered(&mut self) {
        if let LeadPhase::Ready(text) = &self.phase {
            self.phase = LeadPhase::Delivered(text.clone());
        }
        self.answering = false;
    }

    /// A delivered run comes back after a restart: the event log already decided it.
    pub fn restore_delivered(&mut self, report: String) {
        self.phase = LeadPhase::Delivered(report);
    }
}

/// Where a run on a git repository works: its own worktree of `repo` (see `janus_model::worktrees`).
/// A run without one works in the project directory itself (`Direct` in a repository with commits).
#[derive(Clone, Debug)]
pub struct WorktreeOf {
    pub repo: PathBuf,
    /// The branch checked out in `repo` when the run started, where its result goes back unless
    /// the person chose another (`Runs::merge_target`); `None` when `repo` was on a detached
    /// `HEAD`, whose result goes to the run's own new branch.
    pub branch: Option<String>,
    /// The ignored files `.worktreeinclude` brought along when the worktree was made (only known
    /// then; a resumed run has none listed).
    pub included: Vec<String>,
    /// The person's uncommitted changes it started from, when they chose so (only known then).
    pub carried: Vec<String>,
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
pub struct RunRecord {
    pub id: String,
    pub goal: String,
    pub workdir: PathBuf,
    pub worktree: Option<WorktreeOf>,
    pub direct: Option<Direct>,
    /// See `Run::placed`.
    pub placed: Option<Placed>,
    /// See `Run::tree`.
    pub tree: Tree,
    pub members: Vec<Member>,
    pub git: bool,
    pub base_ref: String,
    pub shared_context: String,
    pub goal_images: Vec<Value>,
    pub lang: janus_base::lang::Lang,
    /// The last event already in the log (see `Log::last_seq`).
    pub last_seq: i64,
    pub status: RecordStatus,
    pub asker: Asker,
    /// The goal runs that hold it (`Runs::me`).
    pub runs: std::sync::Weak<Runs>,
}

pub struct Run {
    /// The goal runs that hold it, which its sessions' hooks act through (`Holder`,
    /// `Conversant`): the session layer calls them with nothing of the service.
    runs: std::sync::Weak<Runs>,
    /// What its sessions share (`session::Hub`): its id and log, language, working directory,
    /// members and library servers.
    pub hub: Hub<RunState>,
    /// The goal the lead pursues with its collaborators.
    pub goal: String,
    pub worktree: Option<WorktreeOf>,
    /// The repository it changes in the person's folder itself; never with a worktree. `None` for
    /// both, it works in a folder Janus commits nothing in.
    pub direct: Option<Direct>,
    /// Where it works and why, as judged at its start (only known then).
    pub placed: Option<Placed>,
    /// The files it works on: what they are compared as, and what git is asked about.
    pub tree: Tree,
    pub git: bool,
    pub base_ref: String,
    /// The project's shared context when the run was created (see `shared_context_section`).
    pub shared_context: String,
    /// Images pasted with the goal, as `attachments::save` stored them (kept in the run's snapshot).
    pub goal_images: Vec<Value>,
    /// Held from checking an orchestration to putting its subtasks on the board, so two submitted at
    /// once are checked one after the other and cannot both take the same subtask id (AT-05); and
    /// while issues are put on record, for their ids.
    pub orchestrating: StdMutex<()>,
    /// Where the critiques of its work stand and what they found, every event folded in as it is
    /// written. Taken after `hub.st` when both are, and never held while an event is written.
    pub critiques: StdMutex<Critiques>,
    /// Held by the scheduler from deciding that the run is delivered to having delivered it (or
    /// put what comes first on the board), so the person does not take the lead over in between:
    /// a lead they hold keeps the delivery waiting. Taken before `hub.st`.
    pub delivering: StdMutex<()>,
    pub wake: Notify,
    /// Something the lead should hear about reached the board (see `push_board`).
    pub lead_nudge: Notify,
    /// Any board-relevant event or subtask terminal change arrived (wakes `board_wait` immediately).
    pub board_wake: Notify,
    /// The person continued a paused run, or stopped it: a lead waiting for that goes on
    /// (`Runs::until_continued`).
    pub unpaused: Notify,
}

impl Run {
    /// The goal runs that hold it; `None` once the service is going away.
    pub fn runs(&self) -> Option<Arc<Runs>> {
        self.runs.upgrade()
    }

    /// The Git facts a session of this run works with, for the person to see (`data.git` of
    /// `attempt.started`): the repository, the branch accepting merges back into (`null` for a
    /// detached `HEAD`), the worktree (`null` in the person's folder) and the commit it is at now. `None`
    /// where Janus commits nothing.
    pub async fn git_facts(&self) -> Option<Value> {
        let (repo, branch) = match (&self.worktree, &self.direct) {
            (Some(w), _) => (&w.repo, w.branch.as_ref()),
            (None, Some(d)) => (&d.repo, Some(&d.branch)),
            (None, None) => return None,
        };
        let worktree = self.worktree.as_ref().map(|_| &self.hub.workdir);
        let head =
            janus_base::git::query(&self.hub.workdir, &["rev-parse", "HEAD"]).await.ok().map(|s| s.trim().to_string());
        Some(json!({ "repo": repo, "branch": branch, "worktree": worktree, "head": head }))
    }

    pub fn new(r: RunRecord) -> Run {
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
            direct: r.direct,
            placed: r.placed,
            tree: r.tree,
            git: r.git,
            base_ref: r.base_ref,
            shared_context: r.shared_context,
            goal_images: r.goal_images,
            orchestrating: StdMutex::new(()),
            critiques: StdMutex::default(),
            delivering: StdMutex::default(),
            wake: Notify::new(),
            lead_nudge: Notify::new(),
            board_wake: Notify::new(),
            unpaused: Notify::new(),
        }
    }

    /// The lead reads the board: until its first goal ends, after delivery while it works on
    /// a message, and while its report waits for the critique of the work. Otherwise nobody does,
    /// so questions go to the person and nothing is pushed.
    pub fn lead_on_duty(&self, st: &RunSt) -> bool {
        !st.lead.phase().ended()
            || st.main.in_turn()
            || (st.lead.answering() && st.lead.comes_back())
            || self.lead_waits_for_critique(st)
    }

    /// The lead is on something the delivery waits for, or was when its session broke off and goes back
    /// to it; also while it is not decided yet whether it does.
    pub fn lead_at_work(&self, st: &RunSt) -> bool {
        match st.main.sid() {
            Some(_) => st.lead.answering() || st.main.in_turn(),
            None => st.lead.comes_back() && (st.lead.answering() || st.lead.session == LeadSession::Followed),
        }
    }

    /// Its report waits for the critique of the work, and its session is there to hear of it.
    pub fn lead_waits_for_critique(&self, st: &RunSt) -> bool {
        matches!(st.lead.phase(), LeadPhase::Ready(_))
            && st.main.sid().is_some()
            && self.critiques.lock().unwrap().last(None).is_some()
    }

    /// Whether the run still needs its agents: it works, or keeps a session open.
    pub fn holds_agents(&self) -> bool {
        let st = self.hub.st.lock().unwrap();
        st.status.is_active() || !st.sessions.is_empty()
    }

    /// How the run's lead waits for its board, by its agent's kind.
    pub fn board_wait(&self) -> &'static BoardWait {
        self.hub.lead().ok().and_then(|m| m.kind.profile().goal.as_ref()).map_or(&BoardWait::SHORT, |g| &g.board_wait)
    }

    /// What the lead does now instead of holding a `wait` call. A Monitor wakes it after its turn
    /// ended, which Janus follows only while its goal is active; in any other turn, one after a
    /// delivery, the end is its report, so it is held there and reads the results first.
    pub fn lead_waits_by(&self) -> NativeWait {
        match self.board_wait().native {
            NativeWait::Monitor if !self.hub.st.lock().unwrap().main.goal_active() => NativeWait::Hold,
            native => native,
        }
    }

    /// The lead's `wait` is held although its agent has a Monitor (`lead_waits_by`): the end of
    /// this turn is its report.
    pub fn lead_turn_reports(&self) -> bool {
        self.board_wait().native == NativeWait::Monitor && self.lead_waits_by() == NativeWait::Hold
    }

    /// The lead waits for the board in its own way (`NativeWait`): it sleeps, whoever told it to,
    /// it was told to by `wait` and has done nothing since, or its Monitor watches the events
    /// file. What it would hear on its next `wait` is pushed to wake it.
    pub fn lead_rests(&self) -> bool {
        self.lead_sleeps() || self.lead_told() || self.lead_monitors()
    }

    /// The lead has its own `sleep` tool running (`Holder::sleeps_in`).
    pub(crate) fn lead_sleeps(&self) -> bool {
        self.hub.with_watch(&SessionKey::Lead, 0, |w| w.calls_out == CallsOut::Sleep).unwrap_or(false)
    }

    /// `wait` told the lead how to wait in its own way, and it has done nothing since.
    pub fn lead_told(&self) -> bool {
        self.hub.with_watch(&SessionKey::Lead, 0, |w| w.told_to_wait).unwrap_or(false)
    }

    /// The lead's Monitor watches its events file (`RecordDirs::lead_events`): pushes go there.
    pub fn lead_monitors(&self) -> bool {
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
            && input["command"].as_str().is_some_and(|c| slashed(c).contains(&slashed(&file.written())));
        watches.then(|| now_ms() + input["timeout_ms"].as_i64().unwrap_or(DEFAULT_MS).clamp(0, MAX_MS))
    }

    /// `wait` told the lead to wait in its own way (`told`), or the lead moved again.
    pub fn tell_lead_rests(&self, told: bool) {
        self.hub.with_watch(&SessionKey::Lead, 0, |w| w.told_to_wait = told);
    }

    /// A subtask finished since the lead last read the board. A critique's end is never pushed.
    fn finish_unheard(st: &RunSt) -> bool {
        let unheard =
            |t: &Subtask| t.def.critique.is_none() && t.last_success_seq.is_some_and(|seq| seq > st.lead.cursor);
        st.subtasks.iter().any(unheard)
    }

    /// Whether subtask `id` is a critique Janus put on the board.
    pub fn is_critique(&self, id: &str) -> bool {
        self.hub.st.lock().unwrap().subtasks.iter().any(|t| t.def.id == id && t.def.critique.is_some())
    }

    pub fn subtask_mut<'a>(st: &'a mut RunState, id: &str) -> Option<&'a mut Subtask> {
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
        self.critiques.lock().unwrap().read(e);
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

    fn missed_while_held(&self, ctx: &Ctx<'_>) -> Option<Msg> {
        self.runs().filter(|_| ctx.subtask.is_none())?.board_missed(self)
    }

    fn tells_waits(&self) -> bool {
        true
    }

    /// The watchdog looks for calls going in circles (the lead polls the board and sleeps on
    /// purpose, so only its calls other than Janus's own tools and its sleep count), and the
    /// files a call edited join the run's traces.
    /// The lead doing anything but `wait` is no longer waiting as it was told; a Monitor it
    /// started on its events file watches for the board from now on, and hears at once what
    /// finished while it set it up. Stopping a background task may stop that Monitor: pushes go
    /// into its session again, and the next `wait` says how to start another.
    fn call_ended(&self, ctx: &Ctx<'_>, entry: &Value, edited: &[String], seq: i64) {
        let Some(runs) = self.runs() else { return };
        let by = Caller::of(&self.hub, ctx.member);
        if ctx.subtask.is_some() || !(janus_session::calls::janus_own(entry, &by) || self.sleeps_in(ctx, entry)) {
            runs.sessions.watch_call(self, &ctx.session(), entry);
        }
        if ctx.subtask.is_none() {
            self.hub.st.lock().unwrap().lead.called_at = seq;
        }
        if ctx.subtask.is_none() && !janus_session::calls::board_wait(entry, &by) {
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

    fn before_prompt(&self, _ctx: &Ctx<'_>) -> Before {
        match self.runs() {
            Some(runs) => runs.turn_begins(self),
            None => Box::pin(std::future::ready(())),
        }
    }

    fn sleeps_in(&self, ctx: &Ctx<'_>, call: &Value) -> bool {
        ctx.subtask.is_none()
            && self.board_wait().native == NativeWait::Sleep
            && janus_session::calls::codex_sleep(call)
    }

    fn approval_goes_to(&self, ctx: &Ctx<'_>) -> Option<FirstAsked> {
        self.runs()?.approval_first(self, ctx)
    }

    fn approval_put(&self, key: &str, first: &FirstAsked) {
        if let Some(runs) = self.runs() {
            runs.approval_put(self, key, first);
        }
    }

    /// A subtask that finished while the lead was at work was not pushed: now it is.
    fn fell_asleep(&self) {
        self.lead_nudge.notify_one();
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
    /// in front of it on the board, once per tool a round.
    fn routed_call_ended(&self, seat: &SessionKey, tool: &str, server: &str) {
        let Some(runs) = self.runs() else { return };
        let after_plan = *seat == SessionKey::Lead
            && runs.lead_only_manages(self)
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

    /// A run that stops working frees its slot for the next queued one, and the person's folder for
    /// the results that wait for it.
    fn status_changed(&self) {
        let Some(runs) = self.runs() else { return };
        runs.pump();
        if self.direct.is_some() {
            runs.merge_waiting_soon();
        }
    }

    fn quota_settled(&self) {
        if let Some(runs) = self.runs() {
            runs.go_on_after_quota(self);
        }
    }

    /// The lead rests (`Run::lead_rests`) while subtasks are still open, or one that finished has
    /// not reached it yet (pushes wait a moment for more): Janus does not ask it whether the goal
    /// is done.
    fn waits_for_board(&self) -> bool {
        if !self.lead_rests() {
            return false;
        }
        let st = self.hub.st.lock().unwrap();
        self.going_on(&st) || Self::finish_unheard(&st)
    }

    /// The lead asleep hears from its board yet: the person owes it an answer (`ask`), a
    /// finish is on its way to it, or a subtask goes on that does not wait for its own answer.
    /// Nothing does when a push already went to it since its last call ended and it sleeps on:
    /// its agent turned the message down, or lost it. (Codex's `sleep` also returns at once on a
    /// message that came before it and was not read.)
    fn wakes_sleeper(&self) -> bool {
        let st = self.hub.st.lock().unwrap();
        if st.lead.called_at > 0 && st.lead.cursor > st.lead.called_at {
            return false;
        }
        let asks = |t: &Subtask| {
            let session = SessionKey::subtask(&t.def.id);
            st.pending.values().any(|p| p.ask == Ask::Question && p.owner.session == session)
        };
        st.pending.values().any(Pending::outlives_session) || Self::finish_unheard(&st) || self.going_on_but(&st, asks)
    }

    fn work_open(&self) -> bool {
        self.going_on(&self.hub.st.lock().unwrap())
    }

    fn operates_computer(&self) -> bool {
        true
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
        lead.told();
        lead.give_up("gone".into());
        assert_eq!((lead.phase(), lead.answering()), (&Failed("gone".into()), false));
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
