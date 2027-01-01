//! The run's state as its events leave it (`RunState::apply`): its subtasks and their attempts,
//! what each agent is doing, the requests that wait on someone, the messages on their way and the
//! deliveries. The rest of `record_view` reads it to lay out the views.

use super::outcome::Found;
use super::rest::LeadRest;
use super::*;
use janus_base::paths::Written;
use janus_base::pill::Pill;
use janus_base::problem::Problem;
use janus_model::chat::ChatChanges;
use janus_model::dispatch::{HandedWhy, Passed};
use janus_model::pending::Approval;
use janus_model::record::Actor;
use janus_model::record::crew::CrewChanged;
use janus_model::record::quota::RanOut;
use janus_model::record::status::{AfterRestart, RecordFailure, RunOrigin};
use janus_model::record::{RecordKind, SoloKind};
use janus_model::run::critique::{Critique, Critiques};
use janus_model::run::event_data::ReopenReason;
use janus_model::run::status::SubtaskStatus;
use janus_model::session::delivery::PromptChannel;
use janus_model::session::first_asked::FirstAsked;
use janus_model::session::message::{MsgView, Retraction, Upstream, UpstreamChange, Work};
use janus_model::session::status::StatusNote;
use janus_model::shown::AskedKind;
use janus_model::tools::{CalledTool, JanusTool, janus_echo};
use janus_model::worktrees::Placed;
use janus_session::action::By;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::Path;

wire_enum! {
    /// A subtask as the person sees it: the scheduler's states (`status::SubtaskStatus`) and the steps
    /// the events show on the way (ready, assigned, waiting on the person).
    #[derive(Default)]
    pub enum SubtaskShown {
        #[default]
        Pending = "pending",
        Ready = "ready",
        Assigned = "assigned",
        Running = "running",
        WaitingForInput = "waiting_for_input",
        WaitingForApproval = "waiting_for_approval",
        Blocked = "blocked",
        Succeeded = "succeeded",
        Failed = "failed",
        Cancelled = "cancelled",
        SkippedByDecision = "skipped_by_decision",
    }
}

impl SubtaskShown {
    /// The scheduler's state, before the steps the events show on the way.
    fn of(s: SubtaskStatus) -> SubtaskShown {
        match s {
            SubtaskStatus::Pending => SubtaskShown::Pending,
            SubtaskStatus::Running => SubtaskShown::Running,
            SubtaskStatus::Blocked => SubtaskShown::Blocked,
            SubtaskStatus::Succeeded => SubtaskShown::Succeeded,
            SubtaskStatus::Failed => SubtaskShown::Failed,
            SubtaskStatus::Cancelled => SubtaskShown::Cancelled,
            SubtaskStatus::SkippedByDecision => SubtaskShown::SkippedByDecision,
        }
    }

    /// A status a recovery or a record names; one this Janus does not know reads as pending.
    pub(super) fn read(s: &str) -> SubtaskShown {
        SubtaskShown::parse(s).unwrap_or_default()
    }

    /// No more work happens on it without a retry.
    pub fn is_ended(self) -> bool {
        matches!(
            self,
            SubtaskShown::Succeeded | SubtaskShown::Failed | SubtaskShown::Cancelled | SubtaskShown::SkippedByDecision
        )
    }

    /// Not started yet: waiting for its dependencies or the scheduler.
    pub(super) fn is_waiting_to_start(self) -> bool {
        matches!(self, SubtaskShown::Pending | SubtaskShown::Ready | SubtaskShown::Assigned | SubtaskShown::Blocked)
    }

    /// Its agent is on it: assigned, working, or waiting on the person in its session.
    pub(super) fn is_busy(self) -> bool {
        matches!(
            self,
            SubtaskShown::Assigned
                | SubtaskShown::Running
                | SubtaskShown::WaitingForInput
                | SubtaskShown::WaitingForApproval
        )
    }

    /// Its attempt waits for the person to answer or approve.
    fn waits_on_person(self) -> bool {
        matches!(self, SubtaskShown::WaitingForInput | SubtaskShown::WaitingForApproval)
    }
}

wire_enum! {
    /// One attempt as the person follows it: running until it fails or its subtask succeeds.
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
/// turn at all (`SubtaskView::session` is `None`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct SessionTurn {
    /// The person holds it (took over, or interrupted it).
    pub person: bool,
    /// The turn has ended and it waits for a message.
    pub idle: bool,
    /// The `session.retrying` that says the agent tries a failed model request again, until it no
    /// longer does.
    #[serde(skip)]
    pub retrying: Option<i64>,
    /// The `session.compaction` that says the agent makes room in its context, until it is done.
    #[serde(skip)]
    pub compacting: Option<i64>,
    /// A message waits for its session, which is opening: it is about to begin a turn.
    #[serde(skip)]
    pub opening: bool,
    /// A collaborator's turn ended on a question of its own; the answer begins the next one.
    #[serde(skip)]
    pub asking: bool,
}

impl SessionTurn {
    /// A session that just opened: the agent at work.
    pub const OPENED: SessionTurn =
        SessionTurn { person: false, idle: false, retrying: None, compacting: None, opening: false, asking: false };

    /// Whether the agent is at it: neither waiting for a message nor for the answer to its question.
    pub(super) fn is_going(self) -> bool {
        !self.idle && !self.asking
    }

    fn with_idle(self, idle: bool) -> SessionTurn {
        SessionTurn { idle, opening: false, asking: false, ..self }
    }

    /// The turn after `e`.
    pub(super) fn after(self, e: &Event, d: &Value) -> SessionTurn {
        match e.kind() {
            // A chat others were brought into opens next as their lead's session (`run.crew`).
            EventKind::AttemptStarted | EventKind::RunCreated | EventKind::RunCrew | EventKind::SessionHandedBack => {
                SessionTurn::OPENED
            }
            EventKind::SessionTakenOver => SessionTurn { person: true, ..self },
            // Ending with the result so far lets go of it: nobody waits for their word any more.
            EventKind::SessionInterrupted if truthy(&d["finish"]) => SessionTurn { person: false, ..self },
            EventKind::SessionInterrupted => SessionTurn { person: true, ..self },
            EventKind::SessionRetrying => SessionTurn { retrying: (!truthy(&d["over"])).then_some(e.seq), ..self },
            EventKind::SessionCompaction => {
                SessionTurn { compacting: (d["state"] == "in_progress").then_some(e.seq), ..self }
            }
            EventKind::MemberStatus if turn_over(d) => self.with_idle(true),
            EventKind::MemberStatus if still_asking(d) => SessionTurn { asking: true, ..self },
            EventKind::UserMessage | EventKind::MessageRouted if delivery_of(d) == Some(Delivery::Prompt) => {
                // A new turn: a retry or a compaction the service was stopped in is not this one's.
                SessionTurn { idle: false, retrying: None, compacting: None, asking: false, ..self }
            }
            EventKind::MessageRouted if delivery_of(d) == Some(Delivery::Next) => SessionTurn { opening: true, ..self },
            EventKind::MessageDelivered | EventKind::TurnBegan => self.with_idle(false),
            EventKind::QuestionAsked => {
                SessionTurn { asking: e.subtask.is_some() && matches!(e.actor(), Actor::Member(_)), ..self }
            }
            EventKind::QuestionAnswered | EventKind::DecisionWithdrawn => SessionTurn { asking: false, ..self },
            EventKind::LeadFailed if sessions::broke_off_after_delivery(e, d) => self.with_idle(true),
            _ => self,
        }
    }
}

/// Where a merge-back put a run's result: the branch it went to and the commit holding the
/// result there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastMerge {
    pub branch: String,
    pub result: String,
}

/// Where others came into a chat (`run.crew`), and what the one it was with until then is called.
#[derive(Clone, Debug)]
pub struct BroughtIn {
    pub seq: i64,
    pub was: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunInfo {
    /// `None` before the run's first event.
    pub status: Option<RecordStatus>,
    pub goal: String,
    /// What the steward passed on with the goal it dispatched, from when it was queued.
    #[serde(skip)]
    pub passed: Option<Passed>,
    /// Who put the goal on the queue.
    #[serde(skip)]
    pub goal_from: Option<RunOrigin>,
    /// It was a chat others were brought into.
    #[serde(skip)]
    pub brought_in: Option<BroughtIn>,
    /// The goal the lead works toward now, when the person has given it a new one since
    /// (the `goal` action, a `/goal` message to the lead): the newest, without the command.
    pub goal_now: Option<String>,
    /// Stored paths of the images pasted with the goal.
    pub images: Vec<String>,
    pub start: i64,
    /// The time of the newest event.
    pub now: i64,
    /// Paused by the person; leaving starting and running ends it (`move_to`).
    pub paused: bool,
    /// Interrupted while the person had it paused (`AfterRestart::keeps_pause`): it still reads
    /// as paused, and continues where it stopped.
    #[serde(skip)]
    pub stopped_paused: bool,
    /// Interrupted because Janus closed its session between turns, not cut off by a restart: it
    /// has nothing to say of it.
    #[serde(skip)]
    pub parked: bool,
    pub workdir: String,
    /// The repository the run's own worktree was made from; empty for a run working in place.
    pub repo: String,
    /// The branch a run in a worktree started on; empty when it started on a detached HEAD.
    pub branch: String,
    /// Set once commits were brought back. Its own fact, not the last
    /// merge-back's: a later one that found the result already there leaves it set, and one
    /// recorded before merge-backs named their result sets it with no `last_merge`.
    pub merged: bool,
    /// Where the last merge-back put the result; none before one. The app does not read it.
    #[serde(skip)]
    pub last_merge: Option<LastMerge>,
    /// The branch a run commits to in the person's folder itself; empty for one that does not.
    #[serde(skip)]
    pub direct: String,
    /// Where the run works and why, as judged when it started.
    #[serde(skip)]
    pub place: Option<Placed>,
    /// The branch the result goes to when chosen (`run.merge_target`); empty for where it started.
    pub target: String,
    /// The run's own new branch (`worktrees::own_branch`), for a run in a worktree.
    pub own_branch: String,
    /// How many files with uncommitted changes the run started from.
    pub carried: usize,
    /// Where it worked before: a chat's own directory before it was put in a project, its copy before
    /// others were brought in.
    #[serde(skip)]
    pub worked_in: Vec<String>,
    /// What a chat's copy has that the person's branch does not, as last told.
    #[serde(skip)]
    pub left: Option<ChatChanges>,
    /// What it last had there before all of it went to the branch; none while something is left.
    #[serde(skip)]
    pub brought: Option<ChatChanges>,
    pub git: bool,
    pub base_ref: String,
    pub error: String,
    /// A restart cut off a turn after its delivery, which `error` has no words for.
    #[serde(skip)]
    pub cut_off: bool,
    /// It failed going back into its session, which is still there (`RecordFailure::NotReopened`).
    #[serde(skip)]
    pub still_there: bool,
    /// What `error` or `cut_off` means for the person; the view fills it in (`Words::problems`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    pub kind: RecordKind,
}

impl RunInfo {
    /// Whether its last turn came to nothing: it failed, or a restart cut it off.
    pub fn broke_off(&self) -> bool {
        !self.error.is_empty() || self.cut_off
    }

    /// Whatever failed before is dealt with.
    fn got_through(&mut self) {
        self.error.clear();
        self.cut_off = false;
    }

    /// It works where `d` says (`run.created`, `run.in_project`).
    fn works_at(&mut self, d: &Value) {
        let before = std::mem::replace(&mut self.workdir, text(&d["workdir"]));
        if !before.is_empty() && before != self.workdir {
            self.worked_in.push(before);
        }
        self.repo = text(&d["worktree"]["repo"]);
        self.branch = text(&d["worktree"]["branch"]);
        self.carried = list(&d["worktree"]["carried"]).len();
        self.direct = text(&d["direct"]["branch"]);
        self.place = Placed::deserialize(&d["place"]).ok();
        self.base_ref = text(&d["baseRef"]);
    }

    /// Paths inside where it works, or worked before, written relative to there (`lines::in_workdir`).
    pub(super) fn relative(&self, t: &str) -> String {
        let all = std::iter::once(&self.workdir).chain(&self.worked_in);
        all.fold(t.to_string(), |t, dir| super::lines::in_workdir(&t, dir))
    }

    /// What approval `a` would do: a command to the letter, a path relative to where it works.
    pub(super) fn told(&self, a: &Approval) -> String {
        if a.runs { a.command.clone() } else { self.relative(&a.command) }
    }

    /// A merge-back's record (`run.merged`): whether it brought commits, and
    /// where the result is now.
    pub(super) fn merged_back(&mut self, d: &Value) {
        self.merged |= d["commit"].is_string();
        if let Some(result) = d["result"].as_str() {
            self.last_merge = Some(LastMerge { branch: text(&d["branch"]), result: result.to_string() });
        }
    }

    /// Where the result goes: the branch chosen, else the one it started on, else its own.
    pub fn merge_target(&self) -> &str {
        [&self.target, &self.branch, &self.own_branch].into_iter().find(|b| !b.is_empty()).map_or("", String::as_str)
    }

    /// Where `path` is now: a file in a chat's copy went with the copy when others were brought in.
    pub(super) fn now_at(&self, path: &str) -> String {
        let moved = |dir: &String| Path::new(path).name_from(Path::new(dir)).filter(|name| !name.is_empty());
        match self.worked_in.iter().find_map(moved).filter(|_| self.kind == RecordKind::Goal) {
            Some(name) => Path::new(&self.workdir).at(&name).written(),
            None => path.to_string(),
        }
    }

    /// The status an event moves the run to. Nothing leaves `Cancelled`: an event a driver wrote
    /// after the person cancelled (it had decided before the cancel) leaves it cancelled, as
    /// `Sessions::set_status` does. Leaving starting and running ends a pause, as in the service's
    /// memory (`RecordStatus::holds_pause`).
    fn move_to(&mut self, status: RecordStatus) {
        if self.status != Some(RecordStatus::Cancelled) {
            self.status = Some(status);
            self.paused &= status.holds_pause();
        }
    }

    pub(super) fn is_done(&self) -> bool {
        self.status == Some(RecordStatus::Delivered)
    }

    pub(super) fn is_finished(&self) -> bool {
        matches!(
            self.status,
            Some(RecordStatus::Delivered | RecordStatus::Cancelled | RecordStatus::Failed | RecordStatus::Interrupted)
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
    /// Who made it: the subtask may be given to another later.
    #[serde(skip)]
    pub member: String,
    pub session: String,
    /// The path it works in, for its subtask's setting; no client reads it.
    #[serde(skip)]
    pub workdir: String,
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
    /// The subtask it belongs to; empty for the whole run's diff (`run_changes`).
    pub subtask: String,
    pub attempt: i64,
    pub seq: i64,
    pub by: Actor,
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
    /// It was passed on to the person: no longer the lead's to answer.
    #[serde(skip)]
    pub escalated: bool,
}

impl QuestionView {
    /// It still waits for the lead.
    pub(super) fn is_leads(&self) -> bool {
        self.answer.is_none() && !self.escalated
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtaskView {
    pub id: String,
    pub title: String,
    pub description: String,
    pub member: String,
    pub deps: Vec<String>,
    pub accept: Vec<String>,
    pub status: SubtaskShown,
    /// Its status in the reader's words and colour; the view fills it in (`Words::pills`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pill: Option<Pill>,
    /// Which attempt it is on, once it has been tried more than once ("第 2 次尝试"); the view
    /// fills it in (`Words::pills`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt_label: Option<String>,
    pub attempts: Vec<AttemptView>,
    pub progress: f64,
    pub outputs: Vec<OutputView>,
    /// Its open session's turn; `None` while it has none.
    pub session: Option<SessionTurn>,
    pub blocked_by: String,
    pub error: String,
    /// What `error` means for the person; the view fills it in (`Words::problems`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    pub question: Option<QuestionView>,
    pub amendments: Vec<String>,
    pub summary: String,
    /// Files the subtask owns, as its orchestration gave them.
    pub owns: Vec<String>,
    /// It is a critique Janus put on the board: which round, and of what.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub critique: Option<Critique>,
    /// The lead asked to have its work critiqued before what depends on it starts.
    pub critiqued: bool,
    pub continues: String,
}

impl SubtaskView {
    pub(super) fn new(x: &Value) -> SubtaskView {
        SubtaskView {
            id: text(&x["id"]),
            title: text(&x["title"]),
            description: text(&x["description"]),
            member: text(&x["member"]),
            deps: texts(&x["deps"]),
            accept: texts(&x["accept"]),
            status: SubtaskShown::Pending,
            pill: None,
            attempt_label: None,
            attempts: vec![],
            progress: 0.0,
            outputs: vec![],
            session: None,
            blocked_by: String::new(),
            error: String::new(),
            problem: None,
            question: None,
            amendments: vec![],
            summary: String::new(),
            owns: texts(&x["owns"]),
            critique: Critique::deserialize(&x["critique"]).ok(),
            critiqued: truthy(&x["critiqued"]),
            continues: text(&x["continues"]),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberView {
    pub phase: MemberStatus,
    /// The event that last said what it is doing, read in the reader's language (`note_in`).
    #[serde(skip)]
    pub said: Option<Box<Event>>,
    /// The error its last attempt ended with, instead of an event's words.
    #[serde(skip)]
    pub error: String,
    pub progress: Option<f64>,
    /// The time of its newest event.
    pub beat: i64,
    pub session: Option<String>,
}

impl MemberView {
    /// What it is doing now, as `e` puts it.
    pub(super) fn say(&mut self, e: &Event) {
        self.said = Some(Box::new(e.clone()));
        self.error.clear();
    }

    /// Nothing more to say of it.
    pub(super) fn hush(&mut self) {
        self.said = None;
        self.error.clear();
    }

    /// What it is doing in `lang`: Janus's own words in the reader's language, an agent's as it
    /// wrote them.
    pub fn note_in(&self, lang: Lang) -> String {
        self.said.as_ref().map_or_else(|| self.error.clone(), |e| super::acts::in_a_word(e, lang))
    }
}

/// Something in a run that waits on the person: a decision the backend waits on (`key`), or a
/// session that waits for them (`subtask`'s, or the lead's own outside any subtask).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub kind: RequestKind,
    /// The backend's key of the decision it answers; empty for a session's turn.
    pub key: String,
    pub seq: i64,
    /// When it arrived.
    pub ts: i64,
    pub subtask: Option<String>,
    pub member: Option<String>,
    /// The rest of the request as it was asked: reason, recommend, question, options, schema,
    /// url, command …
    pub d: Value,
    /// Whoever handed out the work has the question or approval and answers it first; the person may
    /// answer it too, and is asked once it comes back to them (`question.returned`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<FirstAsked>,
    #[serde(skip)]
    /// A session's turn: the key of the conversation it waits in (`subtask:T1`, `member:lead`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

impl Request {
    /// The turn of subtask `id`'s session.
    fn is_turn_of(&self, id: &str) -> bool {
        self.kind == RequestKind::Session && self.subtask.as_deref() == Some(id)
    }

    /// The turn of the lead's own session (`RunState::follow_lead`).
    pub(super) fn is_leads_turn(&self) -> bool {
        self.kind == RequestKind::Session && self.subtask.is_none()
    }
}

/// How a subtask and its member stand while an approval or a form (`kind`) is out.
fn waiting(kind: RequestKind) -> (SubtaskShown, MemberStatus) {
    match kind {
        RequestKind::Approval => (SubtaskShown::WaitingForApproval, MemberStatus::WaitingForApproval),
        RequestKind::Question | RequestKind::Input | RequestKind::Session => {
            (SubtaskShown::WaitingForInput, MemberStatus::WaitingForInput)
        }
    }
}

/// One delivery (`run.delivered`): what the lead handed over at the end of a round.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryView {
    /// The delivery as recorded, with where its result is now (`merge`: the person may have put
    /// it on a branch since).
    pub d: Value,
    pub seq: i64,
    pub ts: i64,
    /// Which delivery of the run it is, from 1.
    pub n: usize,
    /// The seq of the delivery before it (0 for the first): its round is what happened after it.
    pub since: i64,
}

/// Whose page a published one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Publisher {
    /// The lead, from its own conversation (or a chat's agent, or a Loop's).
    Lead,
    /// A collaborator, in a subtask: only runs of an earlier Janus have these.
    Member,
    /// Janus: what a delivery leaves unresolved.
    Janus,
}

/// A version published in the run, as `artifact.published` records it.
#[derive(Clone, Debug)]
pub struct Published {
    pub seq: i64,
    pub artifact: String,
    pub version: u32,
    pub title: String,
    pub description: String,
    /// How many files it has and how large they are together, in bytes.
    pub files: u64,
    pub size: u64,
    pub by: Publisher,
}

impl Published {
    pub fn of(e: &Event, d: &Value) -> Published {
        Published {
            seq: e.seq,
            artifact: text(&d["artifact"]),
            version: d["version"].as_u64().unwrap_or(0) as u32,
            title: text(&d["title"]),
            description: text(&d["description"]),
            files: d["files"].as_u64().unwrap_or(0),
            size: d["size"].as_u64().unwrap_or(0),
            by: match e.subtask {
                _ if !e.published_work() => Publisher::Janus,
                Some(_) => Publisher::Member,
                None => Publisher::Lead,
            },
        }
    }
}

/// The run's state at one point of its log. `subtasks` are in the order the lead put them on the
/// board.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunState {
    pub run: RunInfo,
    pub subtasks: Vec<SubtaskView>,
    pub members: BTreeMap<String, MemberView>,
    /// What the agents run in the background now.
    #[serde(skip)]
    pub(super) background: super::background::BackgroundFold,
    /// What waits on someone, in the order it arrived.
    pub inbox: Vec<Request>,
    /// The Agents out of quota whose members stopped, until the person says who goes on: the board's
    /// items say so (`BoardFold::yours`).
    #[serde(skip)]
    pub quota: Vec<RanOut>,
    /// The members who left the team (`run.crew_changed`), by id.
    #[serde(skip)]
    pub left: BTreeSet<String>,
    pub outputs: Vec<OutputView>,
    /// What was found wrong with the work, and where the critiques stand.
    #[serde(skip)]
    pub critiques: Critiques,
    /// The answer each settled request got, by its key.
    pub answers: BTreeMap<String, Value>,
    pub msgs: Vec<MsgView>,
    /// Every delivery, oldest first; the last is the one under review.
    pub deliveries: Vec<DeliveryView>,
    /// The lead's newest reply in its own conversation, for what shows where the lead is without its
    /// whole conversation.
    pub lead_reply: Option<LeadReply>,
    /// The lead's last turn, or what was to begin one, was stopped, and it was told nothing since. Its
    /// session closing and opening again changes nothing of that, as it does of `SessionTurn`.
    #[serde(skip)]
    pub(super) lead_stopped: bool,
    /// The lead ended its goal: from then on its report is Janus's to deliver, or to wake it over.
    #[serde(skip)]
    pub(super) lead_reported: bool,
    /// What the lead waited for as each of its turns ended, by that event's seq.
    #[serde(skip)]
    pub(super) lead_rests: BTreeMap<i64, LeadRest>,
    /// What became of each proposal of digital employees, for its card in the conversation.
    #[serde(skip)]
    pub proposals: Proposals,
    /// Every version published in the run, oldest first (`artifact.published`): its cards ask
    /// for the newest of theirs, a delivery for what the lead published in its round.
    #[serde(skip)]
    pub artifacts: Vec<Published>,
    /// The issues of before that each critique found still there, by its id, as it last handed in.
    #[serde(skip)]
    pub(super) still_there: HashMap<String, Vec<String>>,
    /// What each message about a revised conclusion (`UpstreamChange::Amended`) told of it, by its id: a later
    /// revision has a message of its own.
    #[serde(skip)]
    pub(super) revisions: HashMap<String, String>,
    /// The newest event folded in.
    pub seq: i64,
    /// Each session's events (`sessions::target`), and each agent's own turn over its events.
    #[serde(skip)]
    pub(super) sessions: sessions::SessionFold,
    /// The agents its agents handed work to by themselves.
    #[serde(skip)]
    pub(super) subagents: super::subagents::SubagentFold,
}

/// A reply the lead wrote (`member.message` outside any subtask).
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
    /// How many times whoever made attempt `n` at subtask `id` had been at it by then: 1 for one who took it
    /// over from another, whatever number the attempt is.
    pub(super) fn own_attempts(&self, id: &str, n: i64) -> i64 {
        let made: &[AttemptView] = self.subtask(id).map_or(&[], |t| &t.attempts);
        let Some(this) = made.iter().rfind(|a| a.n == n) else { return n };
        made.iter().filter(|a| a.n <= n && a.member == this.member).count() as i64
    }

    /// Whether message `m` is Janus's own word to an agent: the conversation leaves it out, as what it is about has
    /// a place of its own (the request's card, the wake; in a team, the group's lines and cards). What came back
    /// or was handed over by another shows as theirs.
    pub(super) fn left_out(&self, m: &MsgView) -> bool {
        m.by == Actor::Janus && m.handed.is_none() && !m.of_chat && m.of_loop.is_none()
    }

    /// Whether what `m` says is shown where it came: a question or an approval of dispatched work, which waits
    /// for the turn to end while its card may be answered.
    pub(super) fn shown_as_it_came(&self, m: &MsgView) -> bool {
        matches!(m.delivery, Delivery::Queued | Delivery::Next)
            && m.handed.as_ref().is_some_and(|back| back.why == HandedWhy::Asked)
    }

    /// What message `m`, one of those left out, told a collaborator of the work its own builds on: a line of its
    /// conversation. The lead's is the group, which says it in a line of its own.
    pub(super) fn of_upstream<'a>(&self, m: &'a MsgView) -> Option<&'a Upstream> {
        m.upstream.as_ref().filter(|_| self.left_out(m) && Actor::of(&m.to) != Actor::Lead)
    }

    /// Every failure's problem reported with run `id`'s logs (`problem::Logs::Run`).
    pub fn report_problems_with_logs(&mut self, id: &str) {
        let logs = janus_base::problem::Logs::Run { id: id.to_string() };
        let attempts = self
            .subtasks
            .iter_mut()
            .flat_map(|t| std::iter::once(&mut t.problem).chain(t.attempts.iter_mut().map(|a| &mut a.problem)));
        for p in std::iter::once(&mut self.run.problem).chain(attempts).flatten() {
            p.logs = Some(logs.clone());
        }
    }

    /// The newest version of `artifact` published so far.
    pub fn newest_version(&self, artifact: &str) -> u32 {
        self.artifacts.iter().filter(|p| p.artifact == artifact).map(|p| p.version).max().unwrap_or(0)
    }

    /// The record itself waits for an Agent's quota: its lead is on it, or its only member.
    pub(super) fn out_of_quota(&self) -> bool {
        self.quota.iter().any(|w| self.run.kind != RecordKind::Goal || w.members.iter().any(|m| m == "lead"))
    }

    /// Whether `member` waits for quota, its own or the lead's: nobody goes on without the lead.
    pub(super) fn waits_for_quota(&self, member: &str) -> bool {
        self.out_of_quota() || self.quota.iter().any(|w| w.members.iter().any(|m| m == member))
    }

    pub fn subtask(&self, id: &str) -> Option<&SubtaskView> {
        self.subtasks.iter().find(|t| t.id == id)
    }

    pub(super) fn subtask_mut(&mut self, id: &str) -> Option<&mut SubtaskView> {
        self.subtasks.iter_mut().find(|t| t.id == id)
    }

    pub(super) fn member(&mut self, id: &str) -> &mut MemberView {
        self.members.entry(id.to_string()).or_default()
    }

    fn msg_mut(&mut self, id: &str) -> Option<&mut MsgView> {
        self.msgs.iter_mut().find(|m| m.id == id)
    }

    /// The lead's turn in its conversation: its own session's, and it is not over while a subtask it does
    /// itself goes on.
    pub fn lead_turn(&self) -> SessionTurn {
        let own = self.sessions.turn("lead");
        let does = |t: &&SubtaskView| Actor::of(&t.member) == Actor::Lead;
        match self.subtasks.iter().filter(does).find_map(|t| t.session.filter(|s| s.is_going())) {
            Some(s) => SessionTurn {
                idle: false,
                retrying: own.retrying.or(s.retrying),
                compacting: own.compacting.or(s.compacting),
                ..own
            },
            None => own,
        }
    }

    /// Whether the session `e` (`session.compaction`) is of still makes the room it tells of.
    pub(super) fn is_compacting(&self, e: &Event) -> bool {
        let turn = match e.subtask.as_deref() {
            Some(id) => self.subtask(id).and_then(|t| t.session),
            None => Some(self.sessions.turn(&e.actor)),
        };
        turn.is_some_and(|t| t.is_going() && t.compacting == Some(e.seq))
    }

    /// Whether the session `subtask` names goes on: the subtask's, or the lead's own.
    pub(super) fn is_going(&self, subtask: Option<&str>) -> bool {
        match subtask {
            Some(id) => self.subtask(id).and_then(|t| t.session).is_some_and(SessionTurn::is_going),
            None => self.sessions.turn("lead").is_going(),
        }
    }

    /// The latest delivery, the one under review.
    pub fn result(&self) -> Option<&DeliveryView> {
        self.deliveries.last()
    }

    /// The lead's reply that waits for the person: its turn is over, the agent holds the
    /// session, and nothing the person said to it came after the reply.
    pub fn reply_waiting(&self) -> Option<&LeadReply> {
        let turn = self.lead_turn();
        let reply = self.lead_reply.as_ref().filter(|_| turn.idle && !turn.person)?;
        let said = self
            .msgs
            .iter()
            .filter(|m| m.by == Actor::User && m.subtask.is_none() && m.to == Actor::Lead.as_str())
            .map(|m| m.seq)
            .max();
        (said.unwrap_or(0) < reply.seq).then_some(reply)
    }

    fn drop_session(&mut self, subtask: &str) {
        self.inbox.retain(|r| !r.is_turn_of(subtask));
    }

    /// Subtask `t`'s collaborator waits for the lead's answer, and for nothing from the person.
    pub(super) fn waits_on_lead(&self, t: &SubtaskView) -> bool {
        let asks_person = |r: &Request| r.kind != RequestKind::Session && r.subtask.as_deref() == Some(&t.id);
        t.status == SubtaskShown::WaitingForInput
            && t.question.as_ref().is_some_and(QuestionView::is_leads)
            && !self.inbox.iter().any(asks_person)
    }

    /// What subtask `t`'s collaborator asked that somebody has before the person, and who, while nothing of it
    /// waits on the person.
    pub(super) fn first_asked(&self, t: &SubtaskView) -> Option<(&FirstAsked, AskedKind)> {
        let of = |r: &&Request| r.kind != RequestKind::Session && r.subtask.as_deref() == Some(&t.id);
        let open: Vec<&Request> = self.inbox.iter().filter(of).collect();
        let r = open.first().filter(|_| open.iter().all(|r| r.first.is_some()))?;
        let kind = match r.kind {
            RequestKind::Approval => AskedKind::Approval,
            RequestKind::Input => AskedKind::Form,
            RequestKind::Question | RequestKind::Session => AskedKind::Question,
        };
        Some((r.first.as_ref()?, kind))
    }

    /// What waits on the person: every request but the questions the chat that dispatched the run has.
    pub(super) fn waiting(&self) -> impl Iterator<Item = &Request> {
        self.inbox.iter().filter(|r| r.first.is_none())
    }

    fn drop_key(&mut self, key: &str) {
        self.inbox.retain(|r| r.kind == RequestKind::Session || r.key != key);
    }

    /// What member `id` asked that is still open, an approval or a form: an agent may have several out at once.
    pub(super) fn asks(&self, id: &str) -> Option<&Request> {
        self.inbox
            .iter()
            .find(|r| matches!(r.kind, RequestKind::Approval | RequestKind::Input) && r.member.as_deref() == Some(id))
    }

    /// The approval or form `key` is settled. Whoever asked goes on, now doing `phase`, unless it waits for
    /// another one it asked beside it.
    fn request_settled(&mut self, key: &str, subtask: Option<&str>, phase: MemberStatus) {
        let asked = self.inbox.iter().find(|r| r.key == key).and_then(|r| Some((r.member.clone()?, waiting(r.kind))));
        self.drop_key(key);
        let Some((asker, was)) = asked else { return };
        let now = self.asks(&asker).map(|r| waiting(r.kind)).unwrap_or((SubtaskShown::Running, phase));
        if let Some(x) = subtask.and_then(|id| self.subtask_mut(id)).filter(|x| x.status == was.0) {
            x.status = now.0;
        }
        let a = self.member(&asker);
        if a.phase == was.1 {
            a.phase = now.1;
        }
    }

    /// Its session closes: no turn, no waiting reply, and its attempt stops at `now`.
    fn end_live(&mut self, subtask: &str) {
        let now = self.run.now;
        if let Some(t) = self.subtask_mut(subtask) {
            t.session = None;
            if let Some(at) = t.attempts.last_mut().filter(|a| a.end.is_none()) {
                at.end = Some(now);
            }
        }
        self.drop_session(subtask);
    }

    /// A message the person or an agent sent was put into a turn: the subtask's session goes on.
    fn prompted(&mut self, e: &Event, d: &Value) {
        let subtask = e.subtask.as_deref().filter(|t| self.subtask(t).is_some());
        if let Some(id) = subtask {
            let t = self.subtask_mut(id).expect("subtask");
            t.session = t.session.map(|s| s.after(e, d));
            let member = t.member.clone();
            self.drop_session(id);
            self.member(&member).phase = MemberStatus::Thinking;
        }
    }

    /// Follow what the agent does with the message it read last (`MsgView::work`).
    fn works_on(&mut self, e: &Event, d: &Value) {
        let in_it = |m: &&mut MsgView, who: Option<&str>| {
            m.routed_subtask.as_ref().or(m.subtask.as_ref()) == e.subtask.as_ref() && who == Some(m.to.as_str())
        };
        match e.kind() {
            EventKind::SessionPrompt if PromptChannel::of(d).is_some_and(PromptChannel::opens_turn) => {
                let taken = self.msgs.iter_mut().filter(|m| m.retracted.is_some() && in_it(m, e.to.as_deref()));
                taken.for_each(|m| {
                    if m.work == Work::None {
                        m.work = Work::Over;
                    }
                });
            }
            EventKind::ToolCall | EventKind::ToolStarted
                if matches!(d["tool"].as_str(), Some("edit" | "delete" | "move" | "execute")) =>
            {
                let read = |m: &&mut MsgView| m.delivered_seq.is_some() || m.delivery.reached_turn();
                let mut of_person =
                    self.msgs.iter_mut().rev().filter(|m| m.by == Actor::User && in_it(m, Some(&e.actor)));
                if let Some(m) = of_person.find(read).filter(|m| m.work == Work::None) {
                    m.work = Work::Changed;
                }
            }
            _ => {}
        }
    }

    /// Fold one more event in.
    pub fn apply(&mut self, e: &Event) {
        let null = Value::Null;
        let d = e.data.as_ref().unwrap_or(&null);
        self.run.now = e.ts;
        self.seq = e.seq;
        self.sessions.apply(e, d);
        self.background.apply(e, d);
        self.works_on(e, d);
        janus_model::record::quota::follow(&mut self.quota, e);
        if e.kind() == EventKind::MemberMessage && e.subtask.is_none() && e.actor() == Actor::Lead {
            let said = text(&d["text"]);
            let said = janus_model::session::goal_settle::unmarked(&said).unwrap_or(said);
            // Its goal confirmed and nothing said besides, what it said before stands.
            let mut before = || self.lead_reply.take().map(|r| r.text).unwrap_or_default();
            let text = if said.is_empty() { before() } else { said };
            self.lead_reply = Some(LeadReply { seq: e.seq, ts: e.ts, text });
        }
        match e.kind() {
            EventKind::SessionInterrupted if e.in_lead_session() => self.lead_stopped = !truthy(&d["finish"]),
            EventKind::RunRoundStopped => self.lead_stopped = true,
            EventKind::RunDelivered => self.lead_stopped = false,
            EventKind::MessageDelivered if e.in_lead_session() => self.lead_stopped = false,
            EventKind::MessageRouted
                if e.in_lead_session()
                    && matches!(delivery_of(d), Some(Delivery::Prompt | Delivery::Next | Delivery::Interrupt)) =>
            {
                self.lead_stopped = false;
            }
            _ => {}
        }
        self.proposals.apply(e, d);
        if e.kind() == EventKind::ArtifactPublished {
            self.artifacts.push(Published::of(e, d));
        }
        if let Some(member) = e.actor().member().filter(|m| !m.is_empty()) {
            self.member(member).beat = e.ts;
        }
        let mut t = e.subtask.clone().filter(|t| self.subtask(t).is_some());
        // Where the scheduler put the subtask, read as a restart reads it.
        self.critiques.read(e);
        if let Some(s) = SubtaskStatus::after(e.kind())
            && let Some(x) = t.as_deref().and_then(|id| self.subtask_mut(id))
        {
            x.status = SubtaskShown::of(s);
        }
        match e.kind() {
            EventKind::RunQueued => {
                self.run.move_to(RecordStatus::Queued);
                self.run.passed = Passed::of(d);
                self.run.goal_from = d["origin"]["kind"].as_str().and_then(RunOrigin::parse);
                self.goal_is(d);
                self.run.images = image_paths(d);
                self.run.start = e.ts;
            }
            EventKind::RunStarting => self.run.move_to(RecordStatus::Starting),
            EventKind::RunRequeued => self.run.move_to(RecordStatus::Queued),
            EventKind::RunCreated => self.on_created(e, d),
            EventKind::CritiqueOpened | EventKind::OrchestrationAccepted => {
                self.on_board(d);
                if e.kind() == EventKind::OrchestrationAccepted {
                    self.member("lead").phase = MemberStatus::Coordinating;
                }
                // New work after a delivery, or a look at what changed since: the run is running again
                // until it is delivered anew, so the earlier delivery is not the one to look at
                // meanwhile (FL-10).
                if self.run.is_done() {
                    self.run.move_to(RecordStatus::Running);
                }
            }
            EventKind::GoalStatus => self.member("lead").say(e),
            EventKind::DecisionWithdrawn => {
                let key = text(&d["key"]);
                self.request_settled(&key, t.as_deref(), MemberStatus::Thinking);
                let others = t.as_deref().is_some_and(|t| {
                    self.inbox.iter().any(|r| r.kind != RequestKind::Session && r.subtask.as_deref() == Some(t))
                });
                if let Some(t) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
                    t.session = t.session.map(|s| s.after(e, d));
                    if t.status.waits_on_person() && !others {
                        t.status = SubtaskShown::Running;
                    }
                }
            }
            kind @ (EventKind::RunCancelled | EventKind::RunRoundStopped) => {
                self.run.move_to(match kind {
                    EventKind::RunCancelled => RecordStatus::Cancelled,
                    _ => RecordStatus::Delivered,
                });
                self.run.got_through();
                self.inbox.clear();
                for x in &mut self.subtasks {
                    x.session = None;
                    // Only what was still to do is cancelled; a failed or dropped subtask stays as it ended.
                    if !x.status.is_ended() {
                        x.status = SubtaskShown::Cancelled;
                    }
                    if let Some(at) = x.attempts.last_mut().filter(|a| a.end.is_none()) {
                        at.end = Some(e.ts);
                    }
                }
            }
            EventKind::RunPaused => self.run.paused = true,
            EventKind::RunResumed => self.run.paused = false,
            EventKind::SubtaskReady => {
                let ids =
                    if d["subtasks"].is_null() { e.subtask.iter().cloned().collect() } else { texts(&d["subtasks"]) };
                for id in ids {
                    if let Some(x) = self.subtask_mut(&id) {
                        x.status = SubtaskShown::Ready;
                    }
                }
            }
            EventKind::SubtaskAssigned => {
                if let Some(t) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
                    t.status = SubtaskShown::Assigned;
                }
            }
            EventKind::SubtaskBlocked => {
                if let Some(t) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
                    t.blocked_by = text(&d["dependency"]);
                }
            }
            EventKind::SubtaskSkippedByDecision => {
                if let Some(id) = t.take() {
                    self.end_live(&id);
                }
            }
            EventKind::AttemptStarted => self.on_attempt_started(e, d, t.as_deref()),
            EventKind::MemberStatus => self.on_member_status(e, d, t.as_deref()),
            // The agent's own report of a call to Janus's: Janus's record says where it is.
            EventKind::ToolStarted if janus_echo(d) => {}
            // A call beside the one it asks about: it waits for the answer all the same.
            EventKind::ToolStarted if self.asks(&e.actor).is_some() => {}
            EventKind::ToolStarted => {
                let a = self.member(&e.actor);
                a.phase = if CalledTool::of(&text(&d["tool"])).is(JanusTool::Wait) {
                    MemberStatus::WaitingForMember
                } else {
                    MemberStatus::of_call(&text(&d["tool"]), &e.text)
                };
                a.say(e);
            }
            // The call it was last said to be in, with the name it got while it ran.
            EventKind::ToolCall => {
                let same = |said: &Event| {
                    said.kind() == EventKind::ToolStarted
                        && said.data.as_ref().is_some_and(|s| s["callId"].is_string() && s["callId"] == d["callId"])
                };
                if let Some(said) = self.member(&e.actor).said.as_mut().filter(|said| same(said)) {
                    said.text = e.text.clone();
                }
            }
            EventKind::ToolCompleted => {
                if let (Some(id), Some(args)) = (&e.subtask, Found::reported(e)) {
                    self.still_there.insert(id.clone(), Found::earlier(args, true));
                }
                let coordinates = |t: JanusTool| t.sends() || matches!(t, JanusTool::Wait | JanusTool::Orchestrate);
                let called = CalledTool::of(&text(&d["tool"])).janus();
                if self.run.kind == RecordKind::Goal && called.is_some_and(coordinates) {
                    let lead = e.actor() == Actor::Lead;
                    let a = self.member(&e.actor);
                    a.phase = if lead { MemberStatus::Coordinating } else { MemberStatus::Thinking };
                    a.say(e);
                }
            }
            EventKind::SessionTakenOver
            | EventKind::SessionInterrupted
            | EventKind::SessionRetrying
            | EventKind::SessionCompaction => {
                if let Some(x) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
                    x.session = x.session.map(|s| s.after(e, d));
                }
            }
            EventKind::SessionHandedBack => {
                if let Some(id) = t.as_deref() {
                    let x = self.subtask_mut(id).expect("subtask");
                    x.session = x.session.map(|s| s.after(e, d));
                    self.drop_session(id);
                }
            }
            EventKind::UserMessage => self.on_user_message(e, d),
            EventKind::MessageRouted => {
                let delivery = delivery_of(d);
                if let Some(m) = self.msg_mut(&text(&d["id"])) {
                    if let Some(delivery) = delivery {
                        m.delivery = delivery;
                    }
                    m.routed_subtask = e.subtask.clone();
                    m.routed_seq = Some(e.seq);
                }
                if delivery == Some(Delivery::Prompt) {
                    self.prompted(e, d);
                }
            }
            EventKind::MessageRetracted => {
                if let Some(m) = self.msg_mut(&text(&d["id"])) {
                    m.retracted = Some(if truthy(&d["read"]) { Retraction::Read } else { Retraction::Unread });
                }
            }
            EventKind::MessageDelivered => {
                if let Some(x) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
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
            // itself (no subtask).
            EventKind::QuestionEscalated => self.on_question_escalated(e, d),
            EventKind::QuestionReturned => {
                let key = text(&d["key"]);
                let asks = |r: &&mut Request| matches!(r.kind, RequestKind::Question | RequestKind::Approval);
                if let Some(r) = self.inbox.iter_mut().filter(asks).find(|r| r.key == key) {
                    r.first = None;
                    r.d["returned"] = d.clone();
                    r.ts = e.ts;
                }
            }
            EventKind::QuestionAnswered => {
                let key = text(&d["key"]);
                self.answers.insert(key.clone(), d["answer"].clone());
                self.drop_key(&key);
                if let Some(id) = t.as_deref() {
                    let x = self.subtask_mut(id).expect("subtask");
                    if x.status == SubtaskShown::WaitingForInput {
                        x.status = SubtaskShown::Running;
                    }
                    x.session = x.session.map(|s| s.after(e, d));
                    if let Some(q) = &mut x.question {
                        q.answer = Some(text(&d["answer"]));
                    }
                    let member = x.member.clone();
                    self.member(&member).phase = MemberStatus::Thinking;
                }
            }
            EventKind::ApprovalRequested | EventKind::InputRequested => self.on_request(e, d, t.as_deref()),
            EventKind::InputAnswered => {
                let key = text(&d["key"]);
                self.answers.insert(key.clone(), d["action"].clone());
                self.request_settled(&key, t.as_deref(), MemberStatus::Thinking);
            }
            EventKind::ApprovalGranted | EventKind::ApprovalDenied => {
                let key = text(&d["key"]);
                let granted = e.kind() == EventKind::ApprovalGranted;
                self.answers.insert(key.clone(), json!(if granted { "granted" } else { "denied" }));
                self.request_settled(&key, t.as_deref(), MemberStatus::RunningTool);
            }
            // The lead deals with a failure (it reads it on the board), so nothing waits for the
            // person.
            EventKind::SubtaskFailed => {
                if let Some(x) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
                    x.error = text(&d["error"]);
                }
            }
            EventKind::RunFailed => {
                self.run.move_to(RecordStatus::Failed);
                self.run.cut_off = false;
                self.run.still_there = RecordFailure::of(d) == RecordFailure::NotReopened;
                self.run.error = d["error"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
            }
            // What it delivered stands, and why the turn after it came to nothing with it.
            EventKind::LeadFailed if sessions::broke_off_after_delivery(e, d) => {
                self.run.error = text(&d["error"]);
                self.run.cut_off = AfterRestart::of(d).is_some();
            }
            // The person dealt with it, or a stand-in took over: the quota is no reason any more.
            EventKind::QuotaSettled if self.run.kind.solo().is_some() => self.run.error.clear(),
            EventKind::RunInterrupted => self.on_interrupted(e, d),
            // The lead's agent closed while idle to give its seat back: a chat or a Loop's session
            // reads as closed, as after a restart; a goal keeps its status.
            EventKind::SessionParked => {
                if matches!(self.run.kind, RecordKind::Solo(SoloKind::Chat) | RecordKind::Solo(SoloKind::Loop)) {
                    self.run.move_to(RecordStatus::Interrupted);
                    self.run.parked = true;
                }
                let a = self.member("lead");
                a.phase = MemberStatus::Idle;
                a.say(e);
            }
            EventKind::RunRecovered => {
                self.run.status = RecordStatus::parse(&text(&d["status"]));
                // A resumed run schedules again: whatever pause came before the restart is over
                // (FL-12).
                self.run.paused = false;
                for x in list(&d["subtasks"]) {
                    if let Some(rt) = self.subtask_mut(&text(&x["id"])) {
                        rt.status = SubtaskShown::read(&text(&x["status"]));
                        rt.blocked_by = text(&x["blockedBy"]);
                        rt.session = None;
                    }
                }
            }
            EventKind::OutputCreated => self.on_output(e, d, t.as_deref()),
            EventKind::AttemptFailed => {
                if let Some(id) = t.as_deref() {
                    self.end_live(id);
                    let x = self.subtask_mut(id).expect("subtask");
                    if let Some(at) = x.attempts.last_mut() {
                        at.status = AttemptShown::Failed;
                        at.error = Some(text(&d["error"]));
                    }
                    // The scheduler says what follows: another attempt, or the subtask failed (its
                    // `subtask.failed` comes next, and until then it is not shown as waiting to start).
                    if d["next"].as_str().and_then(janus_model::run::event_data::AfterAttempt::parse)
                        != Some(janus_model::run::event_data::AfterAttempt::Failed)
                    {
                        x.status = SubtaskShown::Ready;
                    }
                    let member = x.member.clone();
                    let a = self.member(&member);
                    a.phase = MemberStatus::Error;
                    a.hush();
                    a.error = text(&d["error"]);
                    a.progress = None;
                }
            }
            EventKind::ResultAmended => {
                if let Some(x) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
                    x.amendments.push(text(&d["text"]));
                }
            }
            EventKind::SessionPrompt => {
                if PromptChannel::of(d) == Some(PromptChannel::Fix)
                    && let Some(x) = t.as_deref().and_then(|id| self.subtask_mut(id))
                {
                    x.status = SubtaskShown::Running;
                }
            }
            EventKind::SubtaskReopened => {
                self.on_reopened(d, t.as_deref());
                // Whoever was on it left: their session went with them.
                let why = d["reason"].as_str().and_then(ReopenReason::parse);
                if let Some(id) = t.filter(|_| why == Some(ReopenReason::MemberLeft)) {
                    self.end_live(&id);
                }
            }
            EventKind::RunCrewChanged => {
                if let Ok(c) = CrewChanged::deserialize(d) {
                    self.left.extend(c.left.into_iter().map(|m| m.id));
                    for m in &c.joined {
                        self.left.remove(&m.id);
                    }
                }
            }
            EventKind::SubtaskSucceeded => self.on_succeeded(d, t.as_deref()),
            EventKind::RunDelivered => self.on_delivered(e, d),
            // Its chat works in the project from here on.
            EventKind::RunInProject => self.run.works_at(d),
            EventKind::ChatChanges => self.on_left(e, d),
            // Others were brought into the chat: from here on it is a goal run, whose own diff comes with
            // what it delivers.
            EventKind::RunCrew => {
                self.run.kind = RecordKind::Goal;
                self.run.brought_in = Some(BroughtIn { seq: e.seq, was: text(&d["was"]) });
                self.run.left = None;
                self.outputs.retain(|o| o.kind != OutputKind::RunChanges);
            }
            // A delivery brought the result to its branch, or it went there after one, as the person
            // asked: that delivery says so from then on.
            EventKind::RunMerged | EventKind::RunMergeAsked | EventKind::RunMergeHandedBack => {
                if e.kind() == EventKind::RunMerged {
                    self.run.merged_back(d);
                }
                if let Some(r) = self.deliveries.last_mut() {
                    janus_model::run::merge::follow_up(&mut r.d, e.kind(), d);
                }
            }
            EventKind::RunMergeTarget => self.run.target = text(&d["branch"]),
            _ => {}
        }
        self.follow_lead(e, d);
    }

    /// The goal the event with data `d` starts the run with, as the person reads it (`Passed`).
    fn goal_is(&mut self, d: &Value) {
        self.run.goal = self.run.passed.as_ref().map_or_else(|| text(&d["goal"]), |p| p.text.clone());
    }

    /// The run as it was created: its goal, kind, project and settings.
    fn on_created(&mut self, e: &Event, d: &Value) {
        self.run.move_to(RecordStatus::Running);
        // Whoever was taken out before the start never was in it: the members come from here.
        self.left.clear();
        self.goal_is(d);
        self.run.images = image_paths(d);
        self.run.start = e.ts;
        self.run.works_at(d);
        if !self.run.repo.is_empty() {
            self.run.own_branch = janus_model::worktrees::own_branch(&e.record_id);
        }
        self.run.git = truthy(&d["git"]);
        self.run.kind = RecordKind::parse(&text(&d["kind"])).unwrap_or_default();
        self.member("lead").phase = MemberStatus::Thinking;
    }

    /// An attempt of subtask `t` starting: a new attempt on its page, its agent at work.
    fn on_attempt_started(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        if let Some(id) = t {
            let session = d["session"].as_str().map(str::to_owned);
            let x = self.subtask_mut(id).expect("subtask");
            if let Some(prev) = x.attempts.last_mut().filter(|a| a.end.is_none()) {
                prev.end = Some(e.ts);
            }
            let n = e.attempt.unwrap_or(x.attempts.len() as i64 + 1);
            x.attempts.push(AttemptView {
                n,
                member: e.to.clone().unwrap_or_else(|| x.member.clone()),
                session: text(&d["session"]),
                workdir: text(&d["workdir"]),
                start: e.ts,
                status: AttemptShown::Running,
                pill: None,
                seq: e.seq,
                error: None,
                problem: None,
                end: None,
            });
            x.session = Some(SessionTurn::OPENED);
            x.status = SubtaskShown::Running;
            x.progress = 5.0;
            let member = x.member.clone();
            let a = self.member(&member);
            a.session = session;
            a.phase = MemberStatus::Thinking;
            a.hush();
            a.progress = Some(5.0);
        }
    }

    /// An agent saying where it is. At the end of a turn in a subtask's session, which only
    /// happens while the person holds it, that session waits for them; what the lead's own turn
    /// ending means follows from the whole run (`follow_lead`).
    fn on_member_status(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        let mut phase = MemberStatus::parse(&text(&d["status"])).unwrap_or_default();
        if still_asking(d) {
            // The answer may have come while that turn was ending: then it is at work on it.
            let Some(x) = t.and_then(|id| self.subtask_mut(id)) else { return };
            let Some(q) = x.question.as_ref().filter(|q| q.answer.is_none()) else { return };
            // The lead passed it on: it is the person's to answer still.
            if q.escalated {
                phase = MemberStatus::WaitingForInput;
            }
            x.session = x.session.map(|s| s.after(e, d));
            self.sessions.follow(e, d);
        }
        let single = self.run.kind.solo().is_some();
        let a = self.member(&e.actor);
        a.phase = phase;
        a.say(e);
        a.progress = d["progress"].as_f64();
        if !d["session"].is_null() {
            a.session = d["session"].as_str().map(str::to_owned);
        }
        if let (Some(x), Some(p)) = (t.and_then(|id| self.subtask_mut(id)), d["progress"].as_f64()) {
            x.progress = p;
        }
        // A chat's session opened (again): the conversation is going, whatever ended the
        // last one. Why that one failed is still to be dealt with (`Words::problems`).
        if single && !d["session"].is_null() {
            self.run.move_to(RecordStatus::Running);
        }
        // A turn that ended in its own time got through; a session that opened and waits has yet to try. In a
        // goal, a turn of the lead's after its delivery.
        let converses = single || (e.in_lead_session() && self.run.status == Some(RecordStatus::Delivered));
        let opened = StatusNote::parse(&text(&d["note"])) == Some(StatusNote::SessionOpen);
        if converses && turn_over(d) && !opened {
            self.run.got_through();
        }
        // A chat (or a Loop) waiting for the next message is its normal state, not
        // something to handle.
        if turn_over(d)
            && !single
            && let Some(id) = t
        {
            let x = self.subtask_mut(id).expect("subtask");
            x.session = x.session.map(|s| s.after(e, d));
            if !self.inbox.iter().any(|r| r.is_turn_of(id)) {
                self.inbox.push(Request {
                    kind: RequestKind::Session,
                    key: String::new(),
                    seq: e.seq,
                    ts: e.ts,
                    subtask: Some(id.into()),
                    member: None,
                    d: json!({}),
                    first: None,
                    session: Some(sessions::subtask_key(id)),
                });
            }
        }
        if t.is_none()
            && e.actor() == Actor::Lead
            && let Some(StatusNote::GoalDone | StatusNote::ReportReady) = d["note"].as_str().and_then(StatusNote::parse)
        {
            self.lead_reported = true;
        }
    }

    /// A message the person sent.
    fn on_user_message(&mut self, e: &Event, d: &Value) {
        if let Some(id) = d["id"].as_str() {
            if e.actor() == Actor::User
                && e.to() == Some(Actor::Lead)
                && e.subtask.is_none()
                && let Some(goal) = janus_model::session::goal_settle::goal_set(&text(&d["text"]))
            {
                self.run.goal_now = Some(goal.to_string());
            }
            let upstream = Upstream::deserialize(&d["upstream"]).ok();
            if let Some(up) = upstream.as_ref().filter(|up| up.change == UpstreamChange::Amended)
                && let Some(now) = self.subtask(&up.subtask).and_then(|t| t.amendments.last().cloned())
            {
                self.revisions.insert(id.into(), now);
            }
            self.msgs.push(MsgView {
                id: id.into(),
                text: text(&d["text"]),
                by: e.actor(),
                to: e.to.clone().unwrap_or_default(),
                subtask: e.subtask.clone(),
                seq: e.seq,
                images: image_paths(d),
                delivery: Delivery::Pending,
                routed_subtask: None,
                routed_seq: None,
                delivered_seq: None,
                retracted: None,
                work: Work::None,
                handed: janus_model::dispatch::HandedBack::deserialize(&d["handed"]).ok(),
                of_steward: By::steward_said(d),
                of_page: By::page_said(d),
                passed: Passed::of(d),
                of_chat: By::chat_said(d),
                of_loop: By::loop_said(d).then(|| text(&d["byName"])),
                upstream,
            });
        } else if delivery_of(d) == Some(Delivery::Prompt) {
            self.prompted(e, d);
        }
    }

    /// A collaborator asking the lead.
    fn on_question_asked(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        if let Some(id) = t {
            let x = self.subtask_mut(id).expect("subtask");
            x.status = SubtaskShown::WaitingForInput;
            x.session = x.session.map(|s| s.after(e, d));
            x.question = Some(QuestionView {
                key: text(&d["key"]),
                question: text(&d["question"]),
                options: texts(&d["options"]),
                blocking: truthy(&d["blocking"]),
                seq: e.seq,
                from: e.actor.clone(),
                answer: None,
                escalated: false,
            });
            let a = self.member(&e.actor);
            a.phase = MemberStatus::WaitingForMember;
            a.say(e);
        }
    }

    /// A question the lead handed the person.
    fn on_question_escalated(&mut self, e: &Event, d: &Value) {
        let key = text(&d["key"]);
        self.drop_key(&key);
        if let Some(x) = e.subtask.as_deref().and_then(|id| self.subtask_mut(id))
            && let Some(q) = x.question.as_mut().filter(|q| q.key == key)
        {
            q.escalated = true;
            let member = x.member.clone();
            self.member(&member).phase = MemberStatus::WaitingForInput;
        }
        let mut asked = json!({ "reason": d["reason"], "recommend": d["recommend"] });
        if e.subtask.is_none() {
            asked["question"] = d["question"].clone();
            asked["options"] = if truthy(&d["options"]) { d["options"].clone() } else { json!([]) };
            asked["from"] = json!(e.actor);
        }
        self.inbox.push(Request {
            kind: RequestKind::Question,
            key,
            seq: e.seq,
            ts: e.ts,
            subtask: e.subtask.clone(),
            member: None,
            d: asked,
            first: FirstAsked::of(d),
            session: None,
        });
    }

    /// An agent asking for an approval, or the person to answer.
    fn on_request(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        let kind = if e.kind() == EventKind::ApprovalRequested { RequestKind::Approval } else { RequestKind::Input };
        if let Some(x) = t.and_then(|id| self.subtask_mut(id)) {
            x.status = waiting(kind).0;
        }
        self.inbox.push(Request {
            kind,
            key: text(&d["key"]),
            seq: e.seq,
            ts: e.ts,
            subtask: e.subtask.clone(),
            member: Some(e.actor.clone()),
            d: d.clone(),
            first: FirstAsked::of(d),
            session: None,
        });
        let a = self.member(&e.actor);
        a.phase = waiting(kind).1;
        a.say(e);
    }

    /// The run stopping with Janus, and what it waits for.
    fn on_interrupted(&mut self, e: &Event, d: &Value) {
        self.run.move_to(RecordStatus::Interrupted);
        self.run.stopped_paused = AfterRestart::keeps_pause(d);
        self.run.parked = false;
        // The lead's and a Loop's own questions outlive the session (`Pending::outlives_session`): the
        // answer brings a run back and wakes a Loop whenever it comes.
        self.inbox.retain(|r| r.kind == RequestKind::Question && r.subtask.is_none());
        for x in &mut self.subtasks {
            x.session = None;
            if let Some(at) = x.attempts.last_mut().filter(|a| a.end.is_none()) {
                at.end = Some(e.ts);
            }
        }
        for a in self.members.values_mut() {
            a.phase = MemberStatus::Idle;
        }
    }

    /// A file a subtask (or the lead) made.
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
            subtask: e.subtask.clone().unwrap_or_default(),
            attempt: e.attempt.unwrap_or(0),
            seq: e.seq,
            by: e.actor(),
        };
        if let Some(x) = t.and_then(|id| self.subtask_mut(id)) {
            x.outputs.push(a.clone());
        }
        self.outputs.push(a);
    }

    /// What a chat's copy has that the branch does not: its diff is the chat's changes to review. One told
    /// before stays among the outputs, so comments begun on it can still be sent.
    fn on_left(&mut self, e: &Event, d: &Value) {
        let had = self.run.left.take().or(self.run.brought.take());
        self.run.left = ChatChanges::deserialize(d).ok().filter(|c| c.files > 0);
        self.run.brought = had.filter(|_| self.run.left.is_none());
        if let Some(c) = &self.run.left {
            self.outputs.push(OutputView {
                name: c.name.clone(),
                kind: OutputKind::RunChanges,
                path: c.path.clone(),
                desc: String::new(),
                hash: c.hash.clone(),
                bytes: None,
                subtask: String::new(),
                attempt: 0,
                seq: e.seq,
                by: e.actor(),
            });
        }
    }

    /// The subtasks `d` puts on the board.
    fn on_board(&mut self, d: &Value) {
        for x in list(&d["subtasks"]) {
            let nt = SubtaskView::new(x);
            match self.subtasks.iter().position(|t| t.id == nt.id) {
                Some(i) => self.subtasks[i] = nt,
                None => self.subtasks.push(nt),
            }
        }
    }

    /// Subtask `t` sent back for another try.
    fn on_reopened(&mut self, d: &Value, t: Option<&str>) {
        if let Some(id) = t {
            let x = self.subtask_mut(id).expect("subtask");
            x.amendments.clear();
            if let Some(description) = d["description"].as_str().filter(|s| !s.is_empty()) {
                x.description = description.into();
            }
            // Rework with revised criteria: the new attempt is about these (FL-11).
            if !list(&d["accept"]).is_empty() {
                x.accept = texts(&d["accept"]);
            }
            // Given to someone else, who starts in a session of their own.
            if let Some(member) = d["member"].as_str() {
                x.member = member.into();
                x.continues.clear();
            }
            // Its member leaving starts nothing: a delivery stays the one to look at.
            let left = d["reason"].as_str().and_then(ReopenReason::parse) == Some(ReopenReason::MemberLeft);
            if self.run.is_done() && !left {
                self.run.move_to(RecordStatus::Running);
            }
        }
    }

    /// Subtask `t` done, with its result.
    fn on_succeeded(&mut self, d: &Value, t: Option<&str>) {
        if let Some(id) = t {
            let x = self.subtask_mut(id).expect("subtask");
            x.progress = 100.0;
            x.summary = text(&d["summary"]);
            // Kept as it was: whoever has it did nothing for it, and may be at work on another.
            if d["kept"] == true {
                return;
            }
            self.end_live(id);
            let x = self.subtask_mut(id).expect("subtask");
            if let Some(at) = x.attempts.last_mut().filter(|a| a.status == AttemptShown::Running) {
                at.status = AttemptShown::Succeeded;
            }
            let member = x.member.clone();
            let a = self.member(&member);
            a.phase = if Actor::of(&member) == Actor::Lead { MemberStatus::Coordinating } else { MemberStatus::Idle };
            a.hush();
            a.progress = None;
        }
    }

    /// The lead delivering the goal.
    fn on_delivered(&mut self, e: &Event, d: &Value) {
        let since = self.deliveries.last().map_or(0, |r| r.seq);
        self.deliveries.push(DeliveryView { d: d.clone(), seq: e.seq, ts: e.ts, n: self.deliveries.len() + 1, since });
        self.run.move_to(RecordStatus::Delivered);
        self.run.got_through();
        let a = self.member("lead");
        a.phase = MemberStatus::Idle;
        a.hush();
    }
}
