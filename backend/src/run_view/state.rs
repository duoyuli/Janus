//! The run's state as its events leave it (`RunState::apply`): its tasks and their attempts,
//! what each agent is doing, the requests that wait on someone, the messages on their way and the
//! deliveries. The rest of `run_view` reads it to lay out the views.

use super::*;
use crate::problem::Problem;

wire_enum! {
    /// A task as the person sees it: the scheduler's states (`status::TaskStatus`) and the steps
    /// the events show on the way (ready, assigned, verifying, waiting on the person).
    #[derive(Default)]
    pub enum TaskShown {
        #[default]
        Pending = "pending",
        Ready = "ready",
        Assigned = "assigned",
        Running = "running",
        Verifying = "verifying",
        VerificationFailed = "verification_failed",
        WaitingInput = "waiting_input",
        WaitingApproval = "waiting_approval",
        Blocked = "blocked",
        Succeeded = "succeeded",
        Failed = "failed",
        Cancelled = "cancelled",
        SkippedByDecision = "skipped_by_decision",
    }
}

impl TaskShown {
    /// A status a recovery or a record names; one this Janus does not know reads as pending.
    pub(super) fn read(s: &str) -> TaskShown {
        TaskShown::parse(s).unwrap_or_default()
    }

    /// No more work happens on it without a retry.
    pub fn is_ended(self) -> bool {
        matches!(self, TaskShown::Succeeded | TaskShown::Failed | TaskShown::Cancelled | TaskShown::SkippedByDecision)
    }

    /// Not started yet: waiting for its dependencies or the scheduler.
    pub(super) fn is_waiting_to_start(self) -> bool {
        matches!(self, TaskShown::Pending | TaskShown::Ready | TaskShown::Assigned | TaskShown::Blocked)
    }

    /// Its agent is on it: assigned, working, or waiting on the person in its session.
    pub(super) fn is_busy(self) -> bool {
        matches!(self, TaskShown::Assigned | TaskShown::Running | TaskShown::WaitingInput | TaskShown::WaitingApproval)
    }

    /// Its attempt waits for the person to answer or approve.
    fn waits_on_person(self) -> bool {
        matches!(self, TaskShown::WaitingInput | TaskShown::WaitingApproval)
    }
}

wire_enum! {
    /// One attempt as the person follows it: running until it fails or its task succeeds.
    pub enum AttemptShown {
        Running = "running",
        Succeeded = "succeeded",
        Failed = "failed",
    }
}

wire_enum! {
    /// What waits on someone in a run: a question, an approval, a form, or a session whose turn
    /// ended and waits for the person's reply.
    pub enum RequestKind {
        Question = "question",
        Approval = "approval",
        Input = "input",
        Session = "session",
    }
}

/// Whose turn an open session is in, and whether that turn has ended (the session waits for a
/// message). One rule for every session, applied event by event (`after`). A closed session is no
/// turn at all (`TaskView::session` is `None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SessionTurn {
    /// The person holds it (took over, or interrupted it).
    pub person: bool,
    /// The turn has ended and it waits for a message.
    pub idle: bool,
}

impl SessionTurn {
    /// A session that just opened: the agent at work.
    pub const OPENED: SessionTurn = SessionTurn { person: false, idle: false };

    fn with_idle(self, idle: bool) -> SessionTurn {
        SessionTurn { idle, ..self }
    }

    /// The turn after `e`.
    pub(super) fn after(self, e: &Event, d: &Value) -> SessionTurn {
        match e.kind() {
            EventKind::AttemptStarted | EventKind::RunCreated | EventKind::ControlReleased => SessionTurn::OPENED,
            EventKind::ControlTaken => SessionTurn { person: true, idle: self.idle },
            EventKind::SessionInterrupted if truthy(&d["finish"]) => self,
            EventKind::SessionInterrupted => SessionTurn { person: true, idle: self.idle },
            EventKind::AgentStatus if d["turn"] == "idle" => self.with_idle(true),
            EventKind::UserMessage | EventKind::MessageRouted if d["delivery"] == "prompt" => self.with_idle(false),
            EventKind::MessageDelivered => self.with_idle(false),
            _ => self,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunInfo {
    /// `None` before the run's first event.
    pub status: Option<RunStatus>,
    pub goal: String,
    /// The goal the lead works toward now, when the person has given it a new one since
    /// (the `goal` action, a `/goal` message to the lead): the newest, without the command.
    pub goal_now: Option<String>,
    /// Stored paths of the images pasted with the goal.
    pub images: Vec<String>,
    pub start: i64,
    /// The time of the newest event.
    pub now: i64,
    /// Paused by the person; leaving planning and running ends it (`move_to`).
    pub paused: bool,
    pub cwd: String,
    /// The repository the run's own worktree was made from; empty for a run working in place.
    pub repo: String,
    /// The branch a run in a worktree started on; empty when it started on a detached HEAD.
    pub branch: String,
    /// Set once an acceptance or a delivery merged a result back.
    pub merged: bool,
    /// The branch the last merge-back went to and the commit holding the result there; empty
    /// before one.
    pub merged_into: String,
    pub merged_at: String,
    /// The branch the result goes to when chosen (`run.merge_target`); empty for where it started.
    pub target: String,
    /// The run's own new branch (`worktrees::own_branch`), for a run in a worktree.
    pub own_branch: String,
    /// How many files with uncommitted changes the run started from.
    pub carried: usize,
    pub git: bool,
    pub base_ref: String,
    pub workspace: String,
    pub error: String,
    /// What `error` means for the person; the view fills it in (`Words::problems`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    pub kind: RunKind,
}

impl RunInfo {
    /// A merge-back's record (`run.merged`, `risk.accepted`): where the result is now.
    pub(super) fn merged_back(&mut self, d: &Value) {
        if let Some(result) = d["result"].as_str() {
            self.merged_into = text(&d["branch"]);
            self.merged_at = result.to_string();
        }
    }

    /// Where the result goes: the branch chosen, else the one it started on, else its own.
    pub fn merge_target(&self) -> &str {
        [&self.target, &self.branch, &self.own_branch].into_iter().find(|b| !b.is_empty()).map_or("", String::as_str)
    }

    /// The status an event moves the run to. Nothing leaves `Cancelled`: an event a driver wrote
    /// after the person cancelled (it had decided before the cancel) leaves it cancelled, as
    /// `App::set_status` does. Leaving planning and running ends a pause, as in the service's
    /// memory (`RunStatus::holds_pause`).
    fn move_to(&mut self, status: RunStatus) {
        if self.status != Some(RunStatus::Cancelled) {
            self.status = Some(status);
            self.paused &= status.holds_pause();
        }
    }

    pub(super) fn is_done(&self) -> bool {
        matches!(self.status, Some(RunStatus::Delivered | RunStatus::Accepted))
    }

    pub(super) fn is_finished(&self) -> bool {
        matches!(
            self.status,
            Some(
                RunStatus::Delivered
                    | RunStatus::Accepted
                    | RunStatus::Cancelled
                    | RunStatus::Failed
                    | RunStatus::Interrupted
            )
        )
    }

    /// Its goal is known and it has not finished.
    pub(super) fn active(&self) -> bool {
        !self.goal.is_empty() && !self.is_finished()
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptView {
    pub n: i64,
    pub session: String,
    pub workspace: String,
    pub start: i64,
    pub status: AttemptShown,
    /// Its status in the reader's words and colour; the view fills it in (`Words::pills`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pill: Option<Pill>,
    pub seq: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What `error` means for the person; the view fills it in (`Words::problems`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    /// When it stopped running (succeeded, failed, cancelled, interrupted); `None` while it runs.
    pub end: Option<i64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputView {
    pub name: String,
    pub kind: OutputKind,
    pub path: String,
    pub desc: String,
    pub hash: String,
    pub bytes: Option<i64>,
    /// The task it belongs to; empty for the whole run's diff (`run_diff`).
    pub task: String,
    pub attempt: i64,
    pub seq: i64,
    pub by: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionView {
    pub key: String,
    pub question: String,
    pub options: Vec<String>,
    pub blocking: bool,
    pub seq: i64,
    pub from: String,
    pub answer: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskView {
    pub id: String,
    pub title: String,
    pub desc: String,
    pub agent: String,
    pub deps: Vec<String>,
    pub accept: Vec<String>,
    pub status: TaskShown,
    /// Its status in the reader's words and colour; the view fills it in (`Words::pills`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pill: Option<Pill>,
    pub attempts: Vec<AttemptView>,
    pub progress: f64,
    pub outputs: Vec<OutputView>,
    /// Its open session's turn; `None` while it has none.
    pub session: Option<SessionTurn>,
    pub blocked_by: String,
    /// The checks of its result, as the agent handed them in.
    pub checks: Vec<Value>,
    pub verification_failures: Vec<String>,
    pub error: String,
    /// What `error` means for the person; the view fills it in (`Words::problems`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    pub question: Option<QuestionView>,
    pub amendments: Vec<String>,
    pub summary: String,
    pub evidence: Vec<String>,
    /// The risks the executor reported with its result.
    pub risks: Vec<String>,
    /// Files the task owns, as its orchestration gave them.
    pub owns: Vec<String>,
    pub verifies: String,
    pub continues: String,
    pub handoff: String,
    pub verdict: Option<String>,
    /// Where the finished result disagrees with what the task left in the workspace.
    pub trace_gaps: Vec<String>,
}

impl TaskView {
    pub(super) fn new(x: &Value) -> TaskView {
        TaskView {
            id: text(&x["id"]),
            title: text(&x["title"]),
            desc: text(&x["desc"]),
            agent: text(&x["agent"]),
            deps: texts(&x["deps"]),
            accept: texts(&x["accept"]),
            status: TaskShown::Pending,
            pill: None,
            attempts: vec![],
            progress: 0.0,
            outputs: vec![],
            session: None,
            blocked_by: String::new(),
            checks: vec![],
            verification_failures: vec![],
            error: String::new(),
            problem: None,
            question: None,
            amendments: vec![],
            summary: String::new(),
            evidence: vec![],
            risks: vec![],
            owns: texts(&x["owns"]),
            verifies: text(&x["verifies"]),
            continues: text(&x["continues"]),
            handoff: String::new(),
            verdict: None,
            trace_gaps: vec![],
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
    pub phase: AgentPhase,
    pub note: String,
    /// What Janus said of it in its latest status (`data.note`) and the seat count with it, so
    /// the member line reads in the reader's language; none once something else is noted.
    #[serde(skip)]
    pub said: Option<(StatusNote, u64)>,
    pub progress: Option<f64>,
    /// The time of its newest event.
    pub beat: i64,
    pub session: Option<String>,
}

impl AgentView {
    /// What it is doing now, as an event put it.
    pub(super) fn say(&mut self, text: String) {
        self.note = text;
        self.said = None;
    }

    /// Its note in `lang`: Janus's own words in the reader's language, an agent's as it wrote them.
    pub fn note_in(&self, lang: Lang) -> String {
        self.said.map_or_else(|| self.note.clone(), |(n, seats)| n.text(lang, seats))
    }
}

/// A message sent to a session, followed from being sent to its delivery.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MsgView {
    pub id: String,
    pub text: String,
    pub by: String,
    pub to: String,
    pub task: Option<String>,
    pub seq: i64,
    /// Stored paths of the images sent with it.
    pub images: Vec<String>,
    /// How it went in (`messages::Delivery`), `pending` until the server routed it.
    pub delivery: String,
    pub routed_task: Option<String>,
    pub routed_seq: Option<i64>,
    pub delivered_seq: Option<i64>,
    /// The person took it back (`message.retracted`), and whether the agent had read it by then.
    pub retracted: Option<Retraction>,
}

wire_enum! {
    /// When the person took a message back (`message.retracted`, `data.read`).
    pub enum Retraction {
        /// Before it reached the agent: it never will.
        Unread = "unread",
        /// The agent had it: the person's next message tells it to go by that one instead.
        Read = "read",
    }
}

/// Something in a run that waits on the person: a decision the backend waits on (`key`), or a
/// session whose turn ended (`task`, or `agent` outside any task).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub kind: RequestKind,
    /// The backend's key of the decision it answers; empty for a session's turn.
    pub key: String,
    pub seq: i64,
    /// When it arrived.
    pub ts: i64,
    pub task: Option<String>,
    pub agent: Option<String>,
    /// The rest of the request as it was asked: reason, recommend, question, options, schema,
    /// url, command …
    pub d: Value,
}

impl Request {
    fn session_of(&self, target: &SessionTarget) -> bool {
        self.kind == RequestKind::Session
            && match target {
                SessionTarget::Task(t) => self.task.as_deref() == Some(t),
                SessionTarget::Agent(a) => self.task.is_none() && self.agent.as_deref() == Some(a),
            }
    }
}

/// Whose session a turn belongs to: a task's, or an agent's outside any task.
pub(super) enum SessionTarget {
    Task(String),
    Agent(String),
}

/// One delivery (`run.delivered`): what the lead handed over at the end of a round.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryView {
    /// The delivery as recorded, each piece of its evidence with its task apart
    /// (`with_evidence_tasks`).
    pub d: Value,
    pub seq: i64,
    pub ts: i64,
    pub accepted: Option<i64>,
    /// Which delivery of the run it is, from 1.
    pub n: usize,
    /// The seq of the delivery before it (0 for the first): its round is what happened after it.
    pub since: i64,
}

/// A version published in the run, as `artifact.published` records it.
#[derive(Clone, Debug)]
pub struct Published {
    pub seq: i64,
    pub artifact: String,
    pub version: u32,
    pub title: String,
    /// Published from the lead's own conversation (or a chat's, or a loop's), not a subtask's.
    pub by_lead: bool,
}

/// The run's state at one point of its log. `tasks` are in the order the lead put them on the
/// board.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunState {
    pub run: RunInfo,
    pub tasks: Vec<TaskView>,
    pub agents: BTreeMap<String, AgentView>,
    /// What waits on someone, in the order it arrived.
    pub inbox: Vec<Request>,
    pub outputs: Vec<OutputView>,
    /// The answer each settled request got, by its key.
    pub answers: BTreeMap<String, Value>,
    pub msgs: Vec<MsgView>,
    /// Every delivery, oldest first; the last is the one under review.
    pub deliveries: Vec<DeliveryView>,
    /// The lead's own turn in its conversation (over its events outside any task).
    pub lead_turn: SessionTurn,
    /// The lead's newest reply in its own conversation, for a page that shows where the lead is
    /// without its whole conversation (the web client's run page).
    pub lead_reply: Option<LeadReply>,
    /// What became of each proposal of digital employees, for its card in the conversation.
    #[serde(skip)]
    pub proposals: Proposals,
    /// Every version published in the run, oldest first (`artifact.published`): its cards ask
    /// for the newest of theirs, a delivery for what the lead published in its round.
    #[serde(skip)]
    pub artifacts: Vec<Published>,
    /// The newest event folded in.
    pub seq: i64,
    /// The person's messages to the lead outside any task, for the requests a round answers.
    #[serde(skip)]
    pub(super) lead_asks: Vec<(i64, String)>,
    /// Each session's events (`sessions::target`), and each agent's own turn over its events.
    #[serde(skip)]
    pub(super) sessions: sessions::SessionFold,
}

/// A reply the lead wrote (`agent.message` outside any task).
#[derive(Clone, Debug, Serialize)]
pub struct LeadReply {
    pub seq: i64,
    pub ts: i64,
    pub text: String,
}

impl Default for SessionTurn {
    fn default() -> SessionTurn {
        SessionTurn::OPENED
    }
}

impl RunState {
    /// The newest version of `artifact` published so far.
    pub fn newest_version(&self, artifact: &str) -> u32 {
        self.artifacts.iter().filter(|p| p.artifact == artifact).map(|p| p.version).max().unwrap_or(0)
    }
    pub fn task(&self, id: &str) -> Option<&TaskView> {
        self.tasks.iter().find(|t| t.id == id)
    }

    pub(super) fn task_mut(&mut self, id: &str) -> Option<&mut TaskView> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }

    pub(super) fn agent(&mut self, id: &str) -> &mut AgentView {
        self.agents.entry(id.to_string()).or_default()
    }

    fn msg_mut(&mut self, id: &str) -> Option<&mut MsgView> {
        self.msgs.iter_mut().find(|m| m.id == id)
    }

    /// The latest delivery, the one under review.
    pub fn result(&self) -> Option<&DeliveryView> {
        self.deliveries.last()
    }

    /// The lead's reply that waits for the person: its turn is over, the agent holds the
    /// session, and nothing the person said to it came after the reply.
    pub fn reply_waiting(&self) -> Option<&LeadReply> {
        let turn = self.lead_turn;
        let reply = self.lead_reply.as_ref().filter(|_| turn.idle && !turn.person)?;
        let said =
            self.msgs.iter().filter(|m| m.by == "user" && m.task.is_none() && m.to == "lead").map(|m| m.seq).max();
        (said.unwrap_or(0) < reply.seq).then_some(reply)
    }

    fn drop_session(&mut self, target: SessionTarget) {
        self.inbox.retain(|r| !r.session_of(&target));
    }

    fn drop_key(&mut self, key: &str) {
        self.inbox.retain(|r| r.kind == RequestKind::Session || r.key != key);
    }

    fn has_session(&self, target: SessionTarget) -> bool {
        self.inbox.iter().any(|r| r.session_of(&target))
    }

    /// Its session closes: no turn, no waiting reply, and its attempt stops at `now`.
    fn end_live(&mut self, task: &str) {
        let now = self.run.now;
        if let Some(t) = self.task_mut(task) {
            t.session = None;
            if let Some(at) = t.attempts.last_mut().filter(|a| a.end.is_none()) {
                at.end = Some(now);
            }
        }
        self.drop_session(SessionTarget::Task(task.into()));
    }

    /// A message the person or an agent sent was put into a turn: the task's session goes on.
    fn prompted(&mut self, e: &Event, d: &Value) {
        let task = e.task.as_deref().filter(|t| self.task(t).is_some());
        if let Some(id) = task {
            let t = self.task_mut(id).expect("task");
            t.session = t.session.map(|s| s.after(e, d));
            let agent = t.agent.clone();
            self.drop_session(SessionTarget::Task(id.into()));
            self.agent(&agent).phase = AgentPhase::Thinking;
        } else if let Some(to) = &e.to {
            self.drop_session(SessionTarget::Agent(to.clone()));
        }
    }

    /// Fold one more event in.
    // @project-doc docs/architecture/20261031-frontend.md#event_derivation
    pub fn apply(&mut self, e: &Event) {
        let null = Value::Null;
        let d = e.data.as_ref().unwrap_or(&null);
        self.run.now = e.ts;
        self.seq = e.seq;
        self.sessions.apply(e, d);
        if e.in_lead_session() {
            self.lead_turn = self.lead_turn.after(e, d);
        }
        if e.kind() == EventKind::AgentMessage && e.task.is_none() && e.actor == "lead" {
            self.lead_reply = Some(LeadReply { seq: e.seq, ts: e.ts, text: text(&d["text"]) });
        }
        self.proposals.apply(e, d);
        if e.kind() == EventKind::ArtifactPublished {
            self.artifacts.push(Published {
                seq: e.seq,
                artifact: text(&d["artifact"]),
                version: d["version"].as_u64().unwrap_or(0) as u32,
                title: text(&d["title"]),
                by_lead: e.task.is_none(),
            });
        }
        if !e.actor.is_empty() && e.actor != "user" && e.actor != "janus" {
            self.agent(&e.actor).beat = e.ts;
        }
        let mut t = e.task.clone().filter(|t| self.task(t).is_some());
        match e.kind() {
            EventKind::RunQueued => {
                self.run.move_to(RunStatus::Queued);
                self.run.goal = text(&d["goal"]);
                self.run.images = image_paths(d);
                self.run.start = e.ts;
            }
            EventKind::RunStarting => self.run.move_to(RunStatus::Planning),
            EventKind::RunRequeued => self.run.move_to(RunStatus::Queued),
            EventKind::RunCreated => self.on_created(e, d),
            EventKind::OrchestrationAccepted => {
                for x in list(&d["tasks"]) {
                    let nt = TaskView::new(x);
                    match self.tasks.iter().position(|t| t.id == nt.id) {
                        Some(i) => self.tasks[i] = nt,
                        None => self.tasks.push(nt),
                    }
                }
                self.agent("lead").phase = AgentPhase::Coordinating;
                // New work after a delivery: the run is running again until it is delivered anew,
                // so the earlier delivery is not offered for acceptance meanwhile (FL-10).
                if self.run.is_done() {
                    self.run.move_to(RunStatus::Running);
                }
            }
            EventKind::GoalStatus => self.agent("lead").say(e.text.clone()),
            EventKind::DecisionWithdrawn => {
                self.drop_key(&text(&d["key"]));
                if let Some(t) = t.as_deref().and_then(|id| self.task_mut(id))
                    && t.status.waits_on_person()
                {
                    t.status = TaskShown::Running;
                }
            }
            EventKind::RunCancelled => {
                self.run.move_to(RunStatus::Cancelled);
                self.inbox.clear();
                for x in &mut self.tasks {
                    x.session = None;
                    // Only what was still to do is cancelled; a failed or dropped task stays as it ended.
                    if !x.status.is_ended() {
                        x.status = TaskShown::Cancelled;
                    }
                    if let Some(at) = x.attempts.last_mut().filter(|a| a.end.is_none()) {
                        at.end = Some(e.ts);
                    }
                }
            }
            EventKind::RunPaused => self.run.paused = true,
            EventKind::RunResumed => self.run.paused = false,
            EventKind::ResultSubmitted => {
                if let Some(t) = t.as_deref().and_then(|id| self.task_mut(id)) {
                    t.checks = list(&d["checks"]).to_vec();
                    t.risks = texts(&d["risks"]);
                    t.handoff = text(&d["handoff"]);
                    if let Some(v) = verdict(&d["verdict"]) {
                        t.verdict = Some(v);
                    }
                }
            }
            EventKind::VerificationStarted => {
                if let Some(t) = t.as_deref().and_then(|id| self.task_mut(id)) {
                    t.status = TaskShown::Verifying;
                }
            }
            // The checks and their methods the backend checked; `task.succeeded` repeats them with
            // the conclusion, so a replayed or resumed run still shows them from one place.
            EventKind::VerificationPassed | EventKind::VerificationFailed => {
                if let Some(t) = t.as_deref().and_then(|id| self.task_mut(id)) {
                    if !list(&d["checks"]).is_empty() {
                        t.checks = list(&d["checks"]).to_vec();
                    }
                    if e.kind() == EventKind::VerificationFailed {
                        t.status = TaskShown::VerificationFailed;
                        t.verification_failures = texts(&d["failures"]);
                    }
                }
            }
            EventKind::TaskReady => {
                let ids = if d["tasks"].is_null() { e.task.iter().cloned().collect() } else { texts(&d["tasks"]) };
                for id in ids {
                    if let Some(x) = self.task_mut(&id) {
                        x.status = TaskShown::Ready;
                    }
                }
            }
            EventKind::TaskAssigned => {
                if let Some(t) = t.as_deref().and_then(|id| self.task_mut(id)) {
                    t.status = TaskShown::Assigned;
                }
            }
            EventKind::TaskBlocked => {
                if let Some(t) = t.as_deref().and_then(|id| self.task_mut(id)) {
                    t.status = TaskShown::Blocked;
                    t.blocked_by = text(&d["dependency"]);
                }
            }
            EventKind::TaskUnblocked => {
                if let Some(t) =
                    t.as_deref().and_then(|id| self.task_mut(id)).filter(|t| t.status == TaskShown::Blocked)
                {
                    t.status = TaskShown::Pending;
                }
            }
            EventKind::TaskSkippedByDecision => {
                if let Some(id) = t.take() {
                    self.task_mut(&id).expect("task").status = TaskShown::SkippedByDecision;
                    self.end_live(&id);
                }
            }
            EventKind::AttemptStarted => self.on_attempt_started(e, d, t.as_deref()),
            EventKind::AgentStatus => self.on_agent_status(e, d, t.as_deref()),
            EventKind::ToolStarted => {
                let a = self.agent(&e.actor);
                a.phase = if d["tool"] == "janus.wait" { AgentPhase::WaitingForAgent } else { AgentPhase::RunningTool };
                a.say(e.text.clone());
            }
            EventKind::ToolCompleted => {
                if ["janus.wait", "janus.reply", "janus.orchestrate"].contains(&text(&d["tool"]).as_str()) {
                    let lead = e.actor == "lead";
                    let a = self.agent(&e.actor);
                    a.phase = if lead { AgentPhase::Coordinating } else { AgentPhase::Thinking };
                    a.say(e.text.clone());
                }
            }
            EventKind::ControlTaken | EventKind::SessionInterrupted => {
                if let Some(x) = t.as_deref().and_then(|id| self.task_mut(id)) {
                    x.session = x.session.map(|s| s.after(e, d));
                }
            }
            EventKind::ControlReleased => {
                if let Some(id) = t.as_deref() {
                    let x = self.task_mut(id).expect("task");
                    x.session = x.session.map(|s| s.after(e, d));
                    self.drop_session(SessionTarget::Task(id.into()));
                } else if let Some(to) = &e.to {
                    self.drop_session(SessionTarget::Agent(to.clone()));
                }
            }
            EventKind::UserMessage => self.on_user_message(e, d),
            EventKind::MessageRouted => {
                let delivery = text(&d["delivery"]);
                if let Some(m) = self.msg_mut(&text(&d["id"])) {
                    if is_delivery(&delivery) {
                        m.delivery = delivery.clone();
                    }
                    m.routed_task = e.task.clone();
                    m.routed_seq = Some(e.seq);
                }
                if delivery == "prompt" {
                    self.prompted(e, d);
                }
            }
            EventKind::MessageRetracted => {
                if let Some(m) = self.msg_mut(&text(&d["id"])) {
                    m.retracted = Some(if truthy(&d["read"]) { Retraction::Read } else { Retraction::Unread });
                }
            }
            EventKind::MessageDelivered => {
                if let Some(x) = t.as_deref().and_then(|id| self.task_mut(id)) {
                    x.session = x.session.map(|s| s.after(e, d));
                }
                for id in texts(&d["ids"]) {
                    if let Some(m) = self.msg_mut(&id) {
                        m.delivered_seq = Some(e.seq);
                    }
                }
            }
            EventKind::QuestionAsked => self.on_question_asked(e, d, t.as_deref()),
            // A collaborator's question passed on to the person, or a decision the lead hands over
            // itself (no task).
            EventKind::QuestionEscalated => self.on_question_escalated(e, d),
            EventKind::QuestionAnswered => {
                let key = text(&d["key"]);
                self.answers.insert(key.clone(), d["answer"].clone());
                self.drop_key(&key);
                if let Some(id) = t.as_deref() {
                    let x = self.task_mut(id).expect("task");
                    if x.status == TaskShown::WaitingInput {
                        x.status = TaskShown::Running;
                    }
                    if let Some(q) = &mut x.question {
                        q.answer = Some(text(&d["answer"]));
                    }
                    let agent = x.agent.clone();
                    self.agent(&agent).phase = AgentPhase::Thinking;
                }
            }
            EventKind::ApprovalRequested | EventKind::InputRequested => self.on_request(e, d, t.as_deref()),
            EventKind::InputAnswered => {
                let key = text(&d["key"]);
                self.answers.insert(key.clone(), d["action"].clone());
                self.drop_key(&key);
                if let Some(x) = t.as_deref().and_then(|id| self.task_mut(id))
                    && x.status == TaskShown::WaitingInput
                {
                    x.status = TaskShown::Running;
                }
                if let Some(to) = &e.to {
                    self.agent(to).phase = AgentPhase::Thinking;
                }
            }
            EventKind::ApprovalGranted | EventKind::ApprovalDenied => {
                let key = text(&d["key"]);
                let granted = e.kind() == EventKind::ApprovalGranted;
                self.answers.insert(key.clone(), json!(if granted { "granted" } else { "denied" }));
                self.drop_key(&key);
                if let Some(x) = t.as_deref().and_then(|id| self.task_mut(id))
                    && x.status == TaskShown::WaitingApproval
                {
                    x.status = TaskShown::Running;
                    let agent = x.agent.clone();
                    self.agent(&agent).phase = AgentPhase::RunningTool;
                }
            }
            // The lead deals with a failure (it reads it on the board), so nothing waits for the
            // person.
            EventKind::TaskFailed => {
                if let Some(x) = t.as_deref().and_then(|id| self.task_mut(id)) {
                    x.status = TaskShown::Failed;
                    x.error = text(&d["error"]);
                }
            }
            EventKind::RunFailed => {
                self.run.move_to(RunStatus::Failed);
                self.run.error = d["error"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
            }
            EventKind::RunInterrupted => self.on_interrupted(e),
            // The lead's agent closed while idle to give its seat back: a chat or a Loop's session
            // reads as closed, as after a restart; a goal keeps its status.
            EventKind::SessionParked => {
                if matches!(self.run.kind, RunKind::Chat | RunKind::Loop) {
                    self.run.move_to(RunStatus::Interrupted);
                }
                let a = self.agent("lead");
                a.phase = AgentPhase::Idle;
                a.say(e.text.clone());
            }
            EventKind::RunRecovered => {
                self.run.status = RunStatus::parse(&text(&d["phase"]));
                // A resumed run schedules again: whatever pause came before the restart is over
                // (FL-12).
                self.run.paused = false;
                for x in list(&d["tasks"]) {
                    if let Some(rt) = self.task_mut(&text(&x["id"])) {
                        rt.status = TaskShown::read(&text(&x["status"]));
                        rt.blocked_by = text(&x["blockedBy"]);
                        rt.session = None;
                    }
                }
            }
            EventKind::OutputCreated => self.on_output(e, d, t.as_deref()),
            EventKind::AttemptFailed => {
                if let Some(id) = t.as_deref() {
                    self.end_live(id);
                    let x = self.task_mut(id).expect("task");
                    if let Some(at) = x.attempts.last_mut() {
                        at.status = AttemptShown::Failed;
                        at.error = Some(text(&d["error"]));
                    }
                    // The scheduler says what follows: another attempt, or the task failed (its
                    // `task.failed` comes next, and until then it is not shown as waiting to start).
                    if d["next"].as_str().and_then(crate::events::AfterAttempt::parse)
                        != Some(crate::events::AfterAttempt::Failed)
                    {
                        x.status = TaskShown::Ready;
                    }
                    let agent = x.agent.clone();
                    let a = self.agent(&agent);
                    a.phase = AgentPhase::Error;
                    a.say(text(&d["error"]));
                    a.progress = None;
                }
            }
            EventKind::ResultAmended => {
                if let Some(x) = t.as_deref().and_then(|id| self.task_mut(id)) {
                    x.amendments.push(text(&d["text"]));
                }
            }
            EventKind::SessionPrompt => {
                if d["channel"] == "fix"
                    && let Some(x) = t.as_deref().and_then(|id| self.task_mut(id))
                {
                    x.status = TaskShown::Running;
                }
            }
            EventKind::TaskReopened => self.on_reopened(d, t.as_deref()),
            EventKind::TaskSucceeded => self.on_succeeded(d, t.as_deref()),
            EventKind::RunDelivered => self.on_delivered(e, d),
            EventKind::RiskAccepted => {
                self.run.move_to(RunStatus::Accepted);
                if let Some(r) = self.deliveries.last_mut() {
                    r.accepted = Some(e.ts);
                }
                if d["commit"].is_string() {
                    self.run.merged = true;
                }
                self.run.merged_back(d);
            }
            // A delivery brought the result to the person's branch.
            EventKind::RunMerged => {
                if d["commit"].is_string() {
                    self.run.merged = true;
                }
                self.run.merged_back(d);
            }
            EventKind::RunMergeTarget => self.run.target = text(&d["branch"]),
            _ => {}
        }
    }

    /// The run as it was created: its goal, kind, team and settings.
    fn on_created(&mut self, e: &Event, d: &Value) {
        self.run.move_to(RunStatus::Running);
        self.run.goal = text(&d["goal"]);
        self.run.images = image_paths(d);
        self.run.start = e.ts;
        self.run.cwd = text(&d["cwd"]);
        self.run.repo = text(&d["worktree"]["repo"]);
        self.run.branch = text(&d["worktree"]["branch"]);
        self.run.carried = list(&d["worktree"]["carried"]).len();
        if !self.run.repo.is_empty() {
            self.run.own_branch = crate::worktrees::own_branch(&e.run_id);
        }
        self.run.git = truthy(&d["git"]);
        self.run.base_ref = text(&d["baseRef"]);
        self.run.workspace = text(&d["workspace"]);
        self.run.kind = RunKind::parse(&text(&d["kind"])).unwrap_or_default();
        self.agent("lead").phase = AgentPhase::Thinking;
    }

    /// An attempt of task `t` starting: a new attempt on its page, its agent at work.
    fn on_attempt_started(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        if let Some(id) = t {
            let session = d["session"].as_str().map(str::to_owned);
            let x = self.task_mut(id).expect("task");
            if let Some(prev) = x.attempts.last_mut().filter(|a| a.end.is_none()) {
                prev.end = Some(e.ts);
            }
            let n = e.attempt.unwrap_or(x.attempts.len() as i64 + 1);
            x.attempts.push(AttemptView {
                n,
                session: text(&d["session"]),
                workspace: text(&d["workspace"]),
                start: e.ts,
                status: AttemptShown::Running,
                pill: None,
                seq: e.seq,
                error: None,
                problem: None,
                end: None,
            });
            x.session = Some(SessionTurn::OPENED);
            x.status = TaskShown::Running;
            x.progress = 5.0;
            let agent = x.agent.clone();
            let a = self.agent(&agent);
            a.session = session;
            a.phase = AgentPhase::Thinking;
            a.say(String::new());
            a.progress = Some(5.0);
        }
    }

    /// An agent saying where it is; at the end of its turn, its session waits for the person.
    fn on_agent_status(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        let single = self.run.kind.single_session();
        let a = self.agent(&e.actor);
        a.phase = AgentPhase::parse(&text(&d["phase"])).unwrap_or_default();
        a.say(e.text.clone());
        a.said = StatusNote::parse(&text(&d["note"])).map(|n| (n, d["seats"].as_u64().unwrap_or(0)));
        a.progress = d["progress"].as_f64();
        if !d["session"].is_null() {
            a.session = d["session"].as_str().map(str::to_owned);
        }
        if let (Some(x), Some(p)) = (t.and_then(|id| self.task_mut(id)), d["progress"].as_f64()) {
            x.progress = p;
        }
        // A chat's session opened (again): the conversation is going, whatever ended the
        // last one.
        if single && !d["session"].is_null() {
            self.run.move_to(RunStatus::Running);
            self.run.error.clear();
        }
        // A chat (or a Loop) waiting for the next message is its normal state, not
        // something to handle.
        if d["turn"] == "idle" && !single {
            if let Some(id) = t {
                let x = self.task_mut(id).expect("task");
                x.session = x.session.map(|s| s.after(e, d));
                if !self.has_session(SessionTarget::Task(id.into())) {
                    self.inbox.push(Request {
                        kind: RequestKind::Session,
                        key: String::new(),
                        seq: e.seq,
                        ts: e.ts,
                        task: Some(id.into()),
                        agent: None,
                        d: json!({}),
                    });
                }
            // After a delivery the review says where the lead is, so its turn ending is not
            // a second entry.
            } else if !(e.actor == "lead" && self.result().is_some())
                && !self.has_session(SessionTarget::Agent(e.actor.clone()))
            {
                self.inbox.push(Request {
                    kind: RequestKind::Session,
                    key: String::new(),
                    seq: e.seq,
                    ts: e.ts,
                    task: None,
                    agent: Some(e.actor.clone()),
                    d: json!({}),
                });
            }
        }
    }

    /// A message the person sent.
    fn on_user_message(&mut self, e: &Event, d: &Value) {
        if let Some(id) = d["id"].as_str() {
            if e.actor == "user" && e.to.as_deref() == Some("lead") && e.task.is_none() {
                self.lead_asks.push((e.seq, visible_text(&text(&d["text"]))));
                if let Some(goal) = text(&d["text"]).trim_start().strip_prefix("/goal ") {
                    self.run.goal_now = Some(goal.trim().to_string());
                }
            }
            self.msgs.push(MsgView {
                id: id.into(),
                text: text(&d["text"]),
                by: e.actor.clone(),
                to: e.to.clone().unwrap_or_default(),
                task: e.task.clone(),
                seq: e.seq,
                images: image_paths(d),
                delivery: "pending".into(),
                routed_task: None,
                routed_seq: None,
                delivered_seq: None,
                retracted: None,
            });
        } else if d["delivery"] == "prompt" {
            self.prompted(e, d);
        }
    }

    /// A collaborator asking the lead.
    fn on_question_asked(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        if let Some(id) = t {
            let x = self.task_mut(id).expect("task");
            x.status = TaskShown::WaitingInput;
            x.question = Some(QuestionView {
                key: text(&d["key"]),
                question: text(&d["question"]),
                options: texts(&d["options"]),
                blocking: truthy(&d["blocking"]),
                seq: e.seq,
                from: e.actor.clone(),
                answer: None,
            });
            let a = self.agent(&e.actor);
            a.phase = AgentPhase::WaitingForInput;
            a.say(e.text.clone());
        }
    }

    /// A question the lead handed the person.
    fn on_question_escalated(&mut self, e: &Event, d: &Value) {
        let key = text(&d["key"]);
        self.drop_key(&key);
        let mut asked = json!({ "reason": d["reason"], "recommend": d["recommend"] });
        if e.task.is_none() {
            asked["question"] = d["question"].clone();
            asked["options"] = if truthy(&d["options"]) { d["options"].clone() } else { json!([]) };
            asked["from"] = json!(e.actor);
        }
        self.inbox.push(Request {
            kind: RequestKind::Question,
            key,
            seq: e.seq,
            ts: e.ts,
            task: e.task.clone(),
            agent: None,
            d: asked,
        });
    }

    /// An agent asking the person to approve or answer.
    fn on_request(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        let approval = e.kind() == EventKind::ApprovalRequested;
        if let Some(x) = t.and_then(|id| self.task_mut(id)) {
            x.status = if approval { TaskShown::WaitingApproval } else { TaskShown::WaitingInput };
        }
        self.inbox.push(Request {
            kind: if approval { RequestKind::Approval } else { RequestKind::Input },
            key: text(&d["key"]),
            seq: e.seq,
            ts: e.ts,
            task: e.task.clone(),
            agent: Some(e.actor.clone()),
            d: d.clone(),
        });
        let a = self.agent(&e.actor);
        a.phase = if approval { AgentPhase::WaitingApproval } else { AgentPhase::WaitingForInput };
        a.say(e.text.clone());
    }

    /// The run stopping with Janus, and what it waits for.
    fn on_interrupted(&mut self, e: &Event) {
        self.run.move_to(RunStatus::Interrupted);
        // A Loop's questions outlive its session: the answer wakes it whenever it comes.
        if self.run.kind == RunKind::Loop {
            self.inbox.retain(|r| r.kind == RequestKind::Question);
        } else {
            self.inbox.clear();
        }
        for x in &mut self.tasks {
            x.session = None;
            if let Some(at) = x.attempts.last_mut().filter(|a| a.end.is_none()) {
                at.end = Some(e.ts);
            }
        }
        for a in self.agents.values_mut() {
            a.phase = AgentPhase::Idle;
        }
    }

    /// A file a task (or the lead) made.
    fn on_output(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        // Every output Janus saves is one of these kinds; one that says another is no
        // output the page can show.
        let Some(kind) = d["kind"].as_str().and_then(OutputKind::parse) else { return };
        let a = OutputView {
            name: text(&d["name"]),
            kind,
            path: text(&d["path"]),
            desc: text(&d["desc"]),
            hash: text(&d["hash"]),
            bytes: d["bytes"].as_i64(),
            task: e.task.clone().unwrap_or_default(),
            attempt: e.attempt.unwrap_or(0),
            seq: e.seq,
            by: e.actor.clone(),
        };
        if let Some(x) = t.and_then(|id| self.task_mut(id)) {
            x.outputs.push(a.clone());
        }
        self.outputs.push(a);
    }

    /// Task `t` sent back for another try.
    fn on_reopened(&mut self, d: &Value, t: Option<&str>) {
        if let Some(id) = t {
            let x = self.task_mut(id).expect("task");
            x.amendments.clear();
            x.trace_gaps.clear();
            x.verdict = None;
            x.handoff.clear();
            if let Some(ins) = d["instructions"].as_str().filter(|s| !s.is_empty()) {
                x.desc = ins.into();
            }
            // Rework with revised criteria: the new checks are about these (FL-11).
            if !list(&d["accept"]).is_empty() {
                x.accept = texts(&d["accept"]);
            }
            x.status = TaskShown::Ready;
            // Tasks held by this one's failure wait for it again instead of showing as stuck.
            for y in &mut self.tasks {
                if y.status == TaskShown::Blocked && y.blocked_by == id {
                    y.status = TaskShown::Pending;
                }
            }
            if self.run.is_done() {
                self.run.move_to(RunStatus::Running);
            }
        }
    }

    /// Task `t` done, with its result.
    fn on_succeeded(&mut self, d: &Value, t: Option<&str>) {
        if let Some(id) = t {
            let x = self.task_mut(id).expect("task");
            x.status = TaskShown::Succeeded;
            x.progress = 100.0;
            x.summary = text(&d["summary"]);
            x.evidence = texts(&d["evidence"]);
            x.handoff = text(&d["handoff"]);
            if let Some(v) = verdict(&d["verdict"]) {
                x.verdict = Some(v);
            }
            // The conclusion carries the whole result: its checks with their methods and
            // its risks.
            x.checks = list(&d["checks"]).to_vec();
            x.risks = texts(&d["risks"]);
            if d["acceptedBy"] != "lead" {
                x.trace_gaps = texts(&d["traceGaps"]);
            }
            self.end_live(id);
            let x = self.task_mut(id).expect("task");
            if let Some(at) = x.attempts.last_mut().filter(|a| a.status == AttemptShown::Running) {
                at.status = AttemptShown::Succeeded;
            }
            let agent = x.agent.clone();
            let a = self.agent(&agent);
            a.phase = if agent == "lead" { AgentPhase::Coordinating } else { AgentPhase::Idle };
            a.say(String::new());
            a.progress = None;
        }
    }

    /// The lead delivering the goal.
    fn on_delivered(&mut self, e: &Event, d: &Value) {
        let since = self.deliveries.last().map_or(0, |r| r.seq);
        self.deliveries.push(DeliveryView {
            d: with_evidence_tasks(d.clone()),
            seq: e.seq,
            ts: e.ts,
            accepted: None,
            n: self.deliveries.len() + 1,
            since,
        });
        self.run.move_to(RunStatus::Delivered);
        let a = self.agent("lead");
        a.phase = AgentPhase::Idle;
        a.say(String::new());
        self.lead_turn = SessionTurn { person: false, idle: true };
        self.drop_session(SessionTarget::Agent("lead".into()));
    }

    /// What the person asked the lead between the delivery before the one at `seq` (`since`) and
    /// it: the requests this round answers.
    pub fn round_requests(&self, r: &DeliveryView) -> Vec<(i64, String)> {
        if r.n <= 1 {
            return vec![];
        }
        // A message the person took back is not something this round answers.
        let taken_back = |seq: i64| self.msgs.iter().any(|m| m.seq == seq && m.retracted.is_some());
        self.lead_asks.iter().filter(|(seq, _)| *seq > r.since && *seq < r.seq && !taken_back(*seq)).cloned().collect()
    }
}

/// A delivery's evidence names its task in front of each piece, as Janus writes it
/// (`orchestrator/lifecycle.rs`: "T1：…", in any language): the view gives the task apart
/// (`task`) and the piece without it, so no client splits the text.
fn with_evidence_tasks(mut d: Value) -> Value {
    for e in d["evidence"].as_array_mut().into_iter().flatten() {
        let piece = text(&e["text"]);
        let Some((task, rest)) = piece.split_once('：') else { continue };
        let mut chars = task.chars();
        let is_id = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '-');
        if is_id {
            e["task"] = json!(task);
            e["text"] = json!(rest);
        }
    }
    d
}
