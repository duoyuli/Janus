//! A run's state as the orchestrator holds it: its members and subtasks, what each subtask stands at,
//! the lead's and sessions' state, what waits for the person, and the timing constants they go by.
//! `App` and its core stay in `orchestrator.rs`; this is what it holds per run.

use super::*;
use crate::team::goal::hand_in;

/// Spawning the runtime and opening the session; separate from the turn clock so a hung start fails fast.
pub(crate) const STARTUP_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// How long a request Janus answers in the session loop may hold it up: a steered message (after
/// which Janus stops waiting and the message stands as possibly read, `Config::steer_timeout`),
/// clearing a goal.
pub const STEER_TIMEOUT: Duration = Duration::from_secs(15);
/// The watchdog tells the lead about an attempt whose session has shown no sign of work this long.
pub const STALL_AFTER: Duration = Duration::from_secs(10 * 60);
/// A session idle this long (its turn over, nothing at work in its run) closes its agent process;
/// the next message or wake opens it again.
pub const IDLE_AFTER: Duration = Duration::from_secs(10 * 60);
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
    pub(crate) fn record(&self) -> crate::agent::run::model::events::BrokeOffKind {
        match self {
            BrokeOff::Restart => crate::agent::run::model::events::BrokeOffKind::Restart,
            BrokeOff::Failure(_) => crate::agent::run::model::events::BrokeOffKind::Failure,
        }
    }
}

/// The watchdog tells the lead about an attempt that made the same tool call this many times in a row.
pub(crate) const LOOP_REPEAT: u32 = 5;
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

/// Returned when the user cancels a run; callers stop quietly instead of recording a failure.
#[derive(Debug)]
pub struct Cancelled;
impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("已取消")
    }
}
impl std::error::Error for Cancelled {}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub id: String,
    pub name: String,
    pub duty: String,
    /// The agent it runs on (`configs` kind `agent`), and its name then.
    pub agent: String,
    pub agent_name: String,
    pub lead: bool,
    pub color: String,
    pub initials: String,
    /// Model and reasoning effort chosen on the employee; applied with session/set_config_option.
    pub model: String,
    pub effort: String,
    /// Session controls the employee chose from what its agent declares (permission mode, plan, ...),
    /// by control id. Applied to every session this member opens.
    pub session: Value,
    /// The permission mode in the agent's own words, e.g. "Full access", shown in the run's audit
    /// view; Janus itself does not check it.
    pub permission: String,
    /// Codex, Claude Code or Pi: what its agent runs.
    pub kind: AgentKind,
    /// The agent's custom prompt, appended to every prompt this member receives.
    pub prompt: String,
    /// The employee's instructions.
    pub employee_prompt: String,
    /// The library items the employee uses, as they were when the run started. Skills are copied into
    /// the member's bundle (`RunDirs::bundle`); MCP values are read when a session opens and never
    /// appear here.
    pub resources: Vec<crate::library::Resource>,
    /// The digital employee it was made from (`configs` kind `employee`).
    pub employee: String,
    /// Whether the employee may propose digital employees, as it was when the run started: a chat
    /// with such a member gets `propose_employees`.
    pub propose_employees: bool,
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
    /// (`crate::agent::run::model::worktrees::carry`); the preflight offers it when there are any.
    #[serde(default)]
    pub carry: bool,
}

/// What the person should know before a run starts in a team (`App::preflight`).
#[derive(Serialize, Default)]
pub struct Preflight {
    /// Reminders, each a sentence.
    pub warnings: Vec<String>,
    /// The files with changes not committed yet in a Git repository, which the run can start
    /// from too (`NewRun::carry`); empty outside one.
    pub uncommitted: Vec<String>,
}

/// A conversation with one Agent (`POST /api/chats`): who it is with, a digital employee (`employee`)
/// or an Agent itself (`agent`, an agent's id), exactly one of the two; the project it works
/// in (`project`, none for a directory of its own); and its first message, if the person
/// wrote one before it started (`text`, `images`), which goes to it as soon as its session is open.
// @project-doc docs/interfaces/20261206-http_api_runs.md#chats
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct NewChat {
    #[serde(default)]
    pub employee: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub images: Vec<Value>,
    /// The session controls picked on the new-chat page, by control id (the model and the effort
    /// by theirs): this chat's session opens with them, the employee keeps its own.
    #[serde(default)]
    pub controls: serde_json::Map<String, Value>,
}

/// What a person can do inside a running attempt's ACP session.
pub enum Steer {
    Message(Msg),
    /// From the lead: joins the running turn where the agent supports steering; otherwise the
    /// turn is stopped and the message goes in right away, instead of waiting for a long turn.
    Redirect(Msg),
    Interrupt,
    TakeOver,
    HandBack,
    Finish,
    /// Close the session's agent if it is idle and nothing in its run needs it (`park`); ignored
    /// in a turn, for the reason given. The next message or wake opens it again.
    Park(parking::Parked),
    /// Switch one of the session's controls.
    Control(SessionControl),
    /// The person's new goal for the lead (`/goal …`): it stops the running turn and is the next
    /// prompt, alone, so the agent takes it as its own `/goal` (`Control::goal`).
    Goal(Msg),
    /// The person takes back their message with this id: still queued, it leaves the queue; the
    /// agent already has it, the running turn stops (`App::retract`).
    Retract(String),
}

/// A control the person switches in an open session: its id, the new value, and how the agent
/// takes it.
pub struct SessionControl {
    pub id: String,
    pub value: Value,
    pub via: ControlVia,
}

wire_enum! {
    /// How an agent switches a control: as an ACP session mode (`session/set_mode`) or as a config
    /// option (`session/set_config_option`).
    pub enum ControlVia {
        Mode = "mode",
        Config = "config",
    }
}

/// A message for a session, from the person or the lead. It is recorded the moment it is sent
/// (`user.message`, delivery "pending"); the session then says how it went in (`message.routed`)
/// and, for one that waited, when it got there (`message.delivered` with its id).
#[derive(Clone)]
pub struct Msg {
    pub id: String,
    pub text: String,
    pub from: Sender,
}

wire_enum! {
    /// Who a message to an agent is from: the person, the lead (its `reply`), or Janus (a notice
    /// or a prompt of its own). It is the message's `actor`, and heads the note it becomes.
    pub enum Sender {
        User = "user",
        Lead = "lead",
        Janus = "janus",
    }
}

/// A message kept for an agent's next session. One about a subtask goes into that subtask's session
/// only, not into whatever else the agent works on first (AT-12).
pub(crate) struct Note {
    pub msg: Msg,
    pub subtask: Option<String>,
}

impl Note {
    pub fn new(msg: Msg, subtask: &str) -> Self {
        Note { msg, subtask: (!subtask.is_empty()).then(|| subtask.to_string()) }
    }

    /// Whether this note goes into a session working on `subtask` (`None`: not on a subtask, the lead).
    pub(super) fn goes_with(&self, subtask: Option<&str>) -> bool {
        self.subtask.is_none() || self.subtask.as_deref() == subtask
    }
}

/// Who decides what an open session does once a turn ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    /// The agent works on its own: Janus sends the next prompt (or takes the result).
    Agent,
    /// The person took over (or interrupted): the session waits for their message, and its
    /// silence is theirs, not the agent's.
    Person,
    /// The person asked to end with the result so far.
    Finish,
}

/// The person's side of an open session: their commands, who holds it, and the messages that
/// wait for the turn to end. Changing who holds it also tells the watchdog, so the two never
/// disagree.
pub(crate) struct Control {
    pub(crate) rx: mpsc::UnboundedReceiver<Steer>,
    /// The agent takes messages into a running turn (`_session/steering`).
    pub(super) steering: bool,
    pub(super) hold: Hold,
    /// Janus cancelled the running turn itself, so the `cancelled` it ends with is expected.
    /// Cleared when the turn returns.
    pub(super) interrupted: bool,
    pub(super) queued: Vec<Msg>,
    /// The words that hand the session back to the agent, waiting for the slash commands queued
    /// ahead of them to run first (`wait_for_person`): they go in with the messages after them.
    pub(super) resume: Option<String>,
    /// A new goal that stopped the running turn: the next prompt, on its own and before the
    /// messages queued (a command joined to other words is not one).
    pub(crate) goal: Option<Msg>,
    pub(super) owner: Owner,
}

impl Control {
    pub(super) fn new(rx: mpsc::UnboundedReceiver<Steer>, steering: bool, owner: Owner) -> Control {
        Control { rx, steering, hold: Hold::Agent, interrupted: false, queued: vec![], resume: None, goal: None, owner }
    }

    /// Something waits for the turn to end: a queued message, or the words handing the session back.
    pub(crate) fn has_queued(&self) -> bool {
        !self.queued.is_empty() || self.resume.is_some()
    }

    pub(crate) fn held_by_person(&self) -> bool {
        self.hold == Hold::Person
    }

    pub(crate) fn finishing(&self) -> bool {
        self.hold == Hold::Finish
    }

    /// Hand the session to `hold`; the watchdog leaves a session the person holds alone.
    pub(crate) fn set_hold(&mut self, run: &Run, hold: Hold) {
        self.hold = hold;
        run.set_human(&self.owner.session, self.owner.attempt, hold == Hold::Person);
    }

    /// A finished turn of the lead's conversation: the next one starts with the agent in charge.
    pub(crate) fn next_turn(&mut self, run: &Run) {
        self.interrupted = false;
        self.set_hold(run, Hold::Agent);
    }
}

/// How long an agent's text may sit unshown after its last chunk.
pub(super) const MESSAGE_QUIET: Duration = Duration::from_secs(1);

pub(crate) fn release_prompt(lang: crate::base::lang::Lang) -> &'static str {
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
    /// For a `verifies` subtask: its explicit judgment on the verified target (`approved`, `rejected`, `inconclusive`).
    pub(crate) verdict: Option<Verdict>,
    /// An unknown `verdict` string kept verbatim so `verify_result` reports it instead of coercing it.
    pub(crate) verdict_error: Option<String>,
    /// The files as they were when the result was handed in (Git working trees only).
    pub(crate) files: Option<crate::base::git::FilesState>,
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
    /// Why the next attempt starts after the subtask had ended, and in which session; taken when
    /// that attempt starts (see `Reopen`).
    pub(crate) reopen: Option<Reopen>,
    /// The session a restart or a failure broke off, which the next attempt loads instead of
    /// starting over. It belongs to the attempt that broke off: the subtask ending, or the lead
    /// reopening it with its own choice of session, drops it.
    pub(crate) reload: Option<Reload>,
}

impl Subtask {
    /// The subtask ended and starts again as `reopen` says: pending, its attempts counted afresh,
    /// and nothing kept that was about the old result (trace gaps, the lead's corrections).
    pub(crate) fn reopen(&mut self, reopen: Reopen) {
        self.set_phase(SubtaskPhase::Pending);
        self.retry_base = self.attempts;
        self.reopen = Some(reopen);
        self.reload = None;
        self.trace_gaps.clear();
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
            reopen: None,
            reload: None,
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
            crate::base::config::log(format!("subtask {}: illegal status {from:?} -> {next:?}", self.def.id));
        }
        debug_assert!(from.can_transition_to(next), "subtask {}: {from:?} -> {next:?}", self.def.id);
        if next.terminal() {
            self.reload = None;
        }
        self.phase = to;
    }

    /// The board rebuilt from the event log: not a transition, the log already decided it.
    pub(super) fn restore(&mut self, phase: SubtaskPhase) {
        self.phase = phase;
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
        self.result.as_ref()?.verdict
    }

    /// The judgment of a verification's last result, also while it waits to check reworked work
    /// again: what the rework acts on.
    pub(crate) fn last_verdict(&self) -> Option<Verdict> {
        self.verdict().or_else(|| self.result.as_ref().filter(|_| self.def.verifies.is_some())?.verdict)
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

#[derive(Default)]
pub(crate) struct RunState {
    pub(crate) status: RunStatus,
    /// Only through `set_paused` and `paused`: a pause holds only while the status does
    /// (`RunStatus::holds_pause`), and `App::move_status` ends it when the run moves on.
    pub(crate) paused: bool,
    pub(crate) subtasks: Vec<Subtask>,
    /// Decisions a session waits on, by the key the app and the lead answer them with.
    pub(crate) pending: HashMap<String, Pending>,
    pub(crate) conns: HashMap<SessionKey, Arc<AcpConn>>,
    /// Control channels of open ACP sessions.
    pub(crate) live: HashMap<SessionKey, mpsc::UnboundedSender<Steer>>,
    /// Which open session each agent is in, so a person can talk to an agent without knowing its subtask.
    pub(crate) live_member: HashMap<String, SessionKey>,
    /// Messages for an agent that had no open session, by agent; delivered with its next session
    /// (one about a subtask, with that subtask's).
    pub(crate) notes: HashMap<String, Vec<Note>>,
    /// What each running subtask's session handed in with `janus.submit` or `janus.ask`, until its
    /// turn ends and the attempt takes it (`hand_in`).
    pub(crate) handed: HashMap<String, hand_in::Handed>,
    /// Working in place: the working-tree diff last saved as an output, so a subtask that changed
    /// nothing does not repeat what an earlier one changed.
    pub(crate) last_diff: String,
    /// The last diff of the whole run saved (`record_run_changes`): its hash, so an unchanged
    /// directory saves nothing, and its output, which the delivery lists first.
    pub(crate) run_changes: Option<(String, Output)>,
    /// Secret in this run's MCP URL, so only its lead reaches the team tools.
    pub(crate) mcp_token: String,
    pub(crate) lead: LeadState,
    /// Sessions whose agent can take a message into the running turn. Only they get board pushes
    /// and conflict notices: queued until the turn ends, a notice would arrive after the fact.
    pub(crate) steerable: HashSet<SessionKey>,
    /// The command list each session last recorded (`session.commands`), so an unchanged one is
    /// not recorded again; a new session of the key starts without one (`open_session`).
    pub(crate) commands: HashMap<SessionKey, String>,
    /// What each subtask left in the working directory: the files it edited, who edited each file last,
    /// and the conflicts already reported (see `traces`).
    pub(crate) traces: crate::team::goal::model::traces::Traces,
}

impl RunState {
    /// A subtask waits to start and nothing holds it back: every one it depends on succeeded.
    /// The scheduler does not end a run while one does.
    pub(super) fn runnable(&self) -> bool {
        let succeeded =
            |id: &String| self.subtasks.iter().any(|t| &t.def.id == id && t.status() == SubtaskStatus::Succeeded);
        self.subtasks.iter().any(|t| t.status() == SubtaskStatus::Pending && t.def.deps.iter().all(succeeded))
    }

    /// The control channel of the session a message to `agent` (or to `subtask`) goes to now.
    pub(super) fn session_for(&self, member: &str, subtask: &str) -> Option<mpsc::UnboundedSender<Steer>> {
        let key =
            if subtask.is_empty() { self.live_member.get(member).cloned() } else { Some(SessionKey::subtask(subtask)) };
        key.and_then(|k| self.live.get(&k).cloned())
    }

    /// Cancelling is the run's status, not a flag of its own: nothing leaves `Cancelled`.
    pub(crate) fn cancelled(&self) -> bool {
        self.status == RunStatus::Cancelled
    }

    /// Paused by the person, in a status that holds a pause (`RunStatus::holds_pause`).
    pub(crate) fn paused(&self) -> bool {
        self.paused && self.status.holds_pause()
    }

    /// Pause or resume an active run; a finished one has nothing to pause.
    pub(super) fn set_paused(&mut self, on: bool) -> Result<()> {
        if !self.status.holds_pause() {
            bail!("任务现在是「{}」，不能{}", self.status, if on { "暂停" } else { "继续" });
        }
        self.paused = on;
        Ok(())
    }
}

/// What the run knows about its lead.
#[derive(Default)]
pub(crate) struct LeadState {
    pub(crate) phase: LeadPhase,
    /// The lead's agent reports its `/goal` active: it keeps working between prompts until the
    /// goal settles (Codex), so the session is followed after a prompt returns.
    pub(crate) goal_active: bool,
    /// The last event the lead has seen on the board, through `wait` or pushed into its session.
    pub(crate) cursor: i64,
    /// The lead is inside `wait`, which hands it the board itself.
    pub(crate) waiting: bool,
    /// Its main session; changed only through the methods below.
    session: LeadSession,
}

/// The run's main session: the lead's, a chat's or a Loop's.
#[derive(Default)]
enum LeadSession {
    /// None open: before it opens, and after it ended.
    #[default]
    Closed,
    /// Open: `in_turn` while it works on a prompt (a follow-up goal included), else it waits for
    /// the next message; `used` is when it was last used (ms), and the longest unused closes first
    /// when every seat is taken or too many chats are open.
    Open { sid: String, in_turn: bool, used: i64 },
    /// Closing to free its seat (`park`), and closed: the run leaves memory soon, and the next
    /// message opens it anew.
    Parking,
}

impl LeadState {
    /// The lead reads the board: until its first goal ends, and after delivery while it works on
    /// a message. Otherwise nobody does, so questions go to the person and nothing is pushed.
    // @project-doc docs/domains/20261031-goal_mode.md#question_routing
    pub(crate) fn on_duty(&self) -> bool {
        !self.phase.ended() || self.in_turn()
    }

    /// Its session `sid` opened, waiting for its first prompt.
    pub(crate) fn opened(&mut self, sid: &str) {
        self.session = LeadSession::Open { sid: sid.to_string(), in_turn: false, used: now_ms() };
    }

    /// Its turn ended with `report` to deliver. The turn is over from here, under the same lock:
    /// the delivery that follows takes the person's acceptance as soon as it shows, instead of
    /// telling them the lead is still at work (`lead_off_turn` does the rest of ending the turn).
    pub(crate) fn ready(&mut self, report: String) {
        self.phase = LeadPhase::Ready(report);
        self.set_in_turn(false);
    }

    /// A prompt went in (`true`), or the turn it started ended (`false`).
    pub(crate) fn set_in_turn(&mut self, on: bool) {
        if let LeadSession::Open { in_turn, .. } = &mut self.session {
            *in_turn = on;
        }
    }

    /// The session is used now: it waits for the next message, or the person opened its chat.
    pub(crate) fn used_now(&mut self) {
        if let LeadSession::Open { used, .. } = &mut self.session {
            *used = now_ms();
        }
    }

    /// The session closes to free its seat.
    pub(super) fn park(&mut self) {
        self.session = LeadSession::Parking;
    }

    /// The session ended; one parked stays so until the run leaves memory.
    pub(super) fn closed(&mut self) {
        if !self.parking() {
            self.session = LeadSession::Closed;
        }
    }

    pub(crate) fn in_turn(&self) -> bool {
        matches!(self.session, LeadSession::Open { in_turn: true, .. })
    }

    pub(crate) fn parking(&self) -> bool {
        matches!(self.session, LeadSession::Parking)
    }

    /// The open session's id.
    pub(crate) fn sid(&self) -> Option<&str> {
        match &self.session {
            LeadSession::Open { sid, .. } => Some(sid),
            _ => None,
        }
    }

    /// Open and between turns, since when it was last used.
    pub(super) fn idle_since(&self) -> Option<i64> {
        match self.session {
            LeadSession::Open { in_turn: false, used, .. } => Some(used),
            _ => None,
        }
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
}

/// Whether a driver subtask (the goal or the scheduler) is alive for a run, and a way to wait until
/// none is.
pub(crate) struct Driving(pub(super) tokio::sync::watch::Sender<bool>);

impl Default for Driving {
    fn default() -> Self {
        Driving(tokio::sync::watch::channel(false).0)
    }
}

impl Driving {
    /// Take the run for a new driver; false when one is already alive.
    pub(super) fn claim(&self) -> bool {
        self.0.send_if_modified(|on| !std::mem::replace(on, true))
    }

    pub(super) fn set(&self, on: bool) {
        self.0.send_replace(on);
    }

    pub(crate) fn active(&self) -> bool {
        *self.0.borrow()
    }

    /// Returns once no driver is alive.
    pub(super) async fn idle(&self) {
        let _ = self.0.subscribe().wait_for(|on| !*on).await;
    }
}

/// Where a run on a git repository works: its own worktree of `repo` (see `crate::agent::run::model::worktrees`).
/// A run without one works in the team directory itself.
#[derive(Clone, Debug)]
pub(crate) struct WorktreeOf {
    pub(crate) repo: PathBuf,
    /// The branch checked out in `repo` when the run started, where its result goes back unless
    /// the person chose another (`App::merge_target`); `None` when `repo` was on a detached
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
    pub(super) fn of_snapshot(snapshot: &Value) -> Option<WorktreeOf> {
        let w = &snapshot["worktree"];
        Some(WorktreeOf {
            repo: w["repo"].as_str()?.into(),
            branch: w["branch"].as_str().map(str::to_owned),
            included: vec![],
            carried: vec![],
        })
    }
}

/// What a run is made of, from its creation or its record. Everything else about it starts empty.
pub(crate) struct RunRecord {
    pub(crate) id: String,
    pub(crate) kind: RunKind,
    pub(crate) goal: String,
    pub(crate) workdir: PathBuf,
    pub(crate) worktree: Option<WorktreeOf>,
    pub(crate) members: Vec<Member>,
    pub(crate) git: bool,
    pub(crate) base_ref: String,
    pub(crate) shared_context: String,
    pub(crate) goal_images: Vec<Value>,
    pub(crate) lang: crate::base::lang::Lang,
    /// The last event already in the log (see `Run::last_seq`).
    pub(crate) last_seq: i64,
    pub(crate) status: RunStatus,
    pub(crate) asker: Asker,
}

pub struct Run {
    pub id: String,
    /// A goal for the lead and its collaborators, or a conversation with one digital employee.
    pub kind: RunKind,
    /// The goal. A chat has none: it is listed by its first message (`runs.goal`, `title_chat`).
    pub goal: String,
    /// Where the run's sessions work: the worktree for a run on a git repository, otherwise the
    /// team directory.
    pub workdir: PathBuf,
    pub(crate) worktree: Option<WorktreeOf>,
    /// The members as the run was created with them (`runs.snapshot["members"]`), the lead among them.
    pub members: Vec<Member>,
    /// Who this opening of the run is for: its lead's agent waits for a seat in that order (`seats`).
    pub(super) asker: Asker,
    pub(crate) git: bool,
    pub(crate) base_ref: String,
    /// The team's shared context when the run was created (see `shared_context_section`).
    pub(crate) shared_context: String,
    /// Images pasted with the goal, as `attachments::save` stored them (kept in the run's snapshot).
    pub(crate) goal_images: Vec<Value>,
    /// What its sessions are told is in this language: the app's when the run was created.
    pub lang: crate::base::lang::Lang,
    /// The seq of the newest event in its log, as the database numbered it (`Db::insert_event`):
    /// what a reader asks for when it wants "where the log stands now".
    pub(crate) last_seq: AtomicI64,
    /// Held while an event takes its seq, is stored and broadcast, so the stream carries a
    /// run's events in seq order; the app reads a gap as missed events and reloads the run.
    /// `true` once the run is deleted: what its sessions still say on the way out is not written.
    pub(super) emitting: StdMutex<bool>,
    /// Held (shared) while a session or library server of the run makes its log file, after
    /// checking the run is not being deleted; `delete_run` takes it alone before removing the run's
    /// folders, so nothing new appears in them while they go.
    pub(crate) files: std::sync::RwLock<()>,
    /// Held from checking an orchestration to putting its subtasks on the board, so two submitted at
    /// once are checked one after the other and cannot both take the same subtask id (AT-05).
    pub(crate) orchestrating: StdMutex<()>,
    pub(crate) st: StdMutex<RunState>,
    pub(crate) wake: Notify,
    pub(crate) driving: Driving,
    /// Something the lead should hear about reached the board (see `push_board`).
    pub(crate) lead_nudge: Notify,
    /// Any board-relevant event or subtask terminal change arrived (wakes `board_wait` immediately).
    pub(crate) board_wake: Notify,
    /// The library's command servers for everyone, run for this run's sessions (`mcp_router`).
    pub(crate) router: crate::library::mcp::router::McpRouter,
    /// The watchdog's view of each open session. Its own lock: session updates touch it often,
    /// and nothing else is held while it is.
    pub(crate) watch: StdMutex<HashMap<SessionKey, Watch>>,
    /// Where reading each native session's records stopped, kept between its turns (`records`).
    pub(super) records: StdMutex<HashMap<String, crate::agent::agent_records::Reader>>,
}

/// Whose session something belongs to: the run's main session (its lead, a chat's, a Loop's or a
/// consolidation's agent) or one subtask's. The two never share a namespace, so a subtask may be
/// called anything the board allows, `lead` included. The MCP URLs say which (`…/lead`,
/// `…/subtask/<id>`), so such a subtask still gets a subtask's tools and its own token.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SessionKey {
    Lead,
    Subtask(String),
}

impl SessionKey {
    pub(crate) fn subtask(id: &str) -> SessionKey {
        SessionKey::Subtask(id.to_string())
    }

    /// The session's name inside the run, as events and the board show it: `lead`, or the
    /// subtask's id. Only for showing and recording; code that decides by session matches on the
    /// key, because a subtask may be called `lead`.
    pub(crate) fn who(&self) -> &str {
        match self {
            SessionKey::Lead => "lead",
            SessionKey::Subtask(id) => id,
        }
    }

    /// Its part of an MCP URL, after the token.
    pub(super) fn path(&self) -> String {
        match self {
            SessionKey::Lead => "lead".into(),
            SessionKey::Subtask(id) => format!("subtask/{id}"),
        }
    }
}

/// The session a pending decision came from, and for a subtask's session its attempt (the lead's is 0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Owner {
    pub(crate) session: SessionKey,
    pub(crate) attempt: i64,
}

/// What a pending decision asks for: an answer to a question, or a reply to an agent's request
/// (an approval or a form).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    Question,
    Request,
}

/// A decision someone waits on. It belongs to the session that asked: when that session ends,
/// its decisions are withdrawn; nothing about it is read from the shape of its key.
pub(crate) struct Pending {
    pub(crate) owner: Owner,
    pub(crate) ask: Ask,
    pub(super) tx: oneshot::Sender<Decision>,
}

impl Pending {
    /// A question the lead handed the person (`ask_user`, a goal's or a Loop's): nobody waits on
    /// it, so it stays open after the lead's turn and session end and the answer reaches the lead
    /// whenever it comes. Every other decision is its session's.
    // @project-doc docs/domains/20261031-goal_mode.md#question_routing
    pub(super) fn outlives_session(&self) -> bool {
        self.owner.session == SessionKey::Lead && self.ask == Ask::Question
    }
}

/// What the watchdog knows about a running attempt: when its session last showed any sign of
/// work, what phase/tool it is currently in, and recent tool calls for loop detection.
#[derive(Default)]
pub(crate) struct Watch {
    pub(super) attempt: i64,
    pub(crate) started_ms: i64,
    pub(super) last_ms: i64,
    /// This quiet spell was already reported; any sign of work starts a new one.
    pub(super) idle_noticed: bool,
    /// The person holds the session (takeover or interrupt), so its silence is theirs.
    pub(super) human: bool,
    /// Questions, approvals and forms of this attempt waiting on a person (`Held` guards).
    pub(super) waits: u32,
    /// Current phase and latest tool title, shown in `janus.wait` live pulse on timeout.
    pub(crate) phase: MemberStatus,
    pub(crate) last_tool: String,
    /// Recent finished tool calls, for loop detection.
    pub(super) calls: lifecycle::CallLoop,
}

/// While alive, the session waits on a person and the watchdog leaves it alone; dropping it
/// starts the quiet clock again.
pub(crate) struct Held<'a> {
    pub(super) run: &'a Run,
    pub(super) session: SessionKey,
    pub(super) attempt: i64,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.run.with_watch(&self.session, self.attempt, |w| {
            w.waits = w.waits.saturating_sub(1);
            w.last_ms = now_ms();
        });
    }
}

impl Run {
    /// The Git facts a session of this run works with, for the person to see (`data.git` of
    /// `attempt.started`): the repository, the branch accepting merges back into (`null` for a
    /// detached `HEAD`), the worktree and the commit it is at now. `None` outside a worktree.
    // @project-doc docs/interfaces/20261031-events.md#event_types
    pub(crate) async fn git_facts(&self) -> Option<Value> {
        let w = self.worktree.as_ref()?;
        let head =
            crate::base::git::query(&self.workdir, &["rev-parse", "HEAD"]).await.ok().map(|s| s.trim().to_string());
        Some(json!({ "repo": w.repo, "branch": w.branch, "worktree": self.workdir, "head": head }))
    }

    pub(crate) fn new(r: RunRecord) -> Run {
        Run {
            id: r.id,
            kind: r.kind,
            goal: r.goal,
            workdir: r.workdir,
            worktree: r.worktree,
            members: r.members,
            asker: r.asker,
            git: r.git,
            base_ref: r.base_ref,
            shared_context: r.shared_context,
            goal_images: r.goal_images,
            lang: r.lang,
            last_seq: AtomicI64::new(r.last_seq),
            emitting: StdMutex::new(false),
            files: std::sync::RwLock::new(()),
            orchestrating: StdMutex::new(()),
            st: StdMutex::new(RunState { status: r.status, ..Default::default() }),
            wake: Notify::new(),
            driving: Driving::default(),
            lead_nudge: Notify::new(),
            board_wake: Notify::new(),
            watch: Default::default(),
            records: Default::default(),
            router: Default::default(),
        }
    }

    /// Whether the run still needs its agents: it works, or keeps a session open.
    pub fn holds_agents(&self) -> bool {
        let st = self.st.lock().unwrap();
        st.status.is_active() || !st.conns.is_empty()
    }

    pub(crate) fn member(&self, id: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.id == id)
    }

    /// The member who leads the run; every run has one.
    pub(crate) fn lead(&self) -> Result<&Member> {
        self.members.iter().find(|m| m.lead).context("no lead")
    }

    /// What the person calls member `id`: its name, or the id itself when no member has it.
    pub(crate) fn member_name<'a>(&'a self, id: &'a str) -> &'a str {
        self.member(id).map_or(id, |m| m.name.as_str())
    }

    pub(crate) fn subtask_mut<'a>(st: &'a mut RunState, id: &str) -> Option<&'a mut Subtask> {
        st.subtasks.iter_mut().find(|t| t.def.id == id)
    }

    /// Change what the watchdog knows about attempt `n` of a session, if that attempt is open.
    pub(super) fn with_watch<T>(&self, session: &SessionKey, n: i64, f: impl FnOnce(&mut Watch) -> T) -> Option<T> {
        self.watch.lock().unwrap().get_mut(session).filter(|w| w.attempt == n).map(f)
    }

    /// The session waits on a person until the returned guard is dropped.
    pub(crate) fn held(&self, session: &SessionKey, n: i64) -> Held<'_> {
        self.with_watch(session, n, |w| w.waits += 1);
        Held { run: self, session: session.clone(), attempt: n }
    }

    /// The person took over (or interrupted) the session, or handed it back.
    pub(super) fn set_human(&self, session: &SessionKey, n: i64, human: bool) {
        self.with_watch(session, n, |w| {
            w.human = human;
            w.last_ms = now_ms();
        });
    }
}
