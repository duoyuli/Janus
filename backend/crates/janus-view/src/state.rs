//! The run's state as its events leave it (`RunState::apply`): its subtasks and their attempts,
//! what each agent is doing, the requests that wait on someone, the messages on their way and the
//! deliveries. The rest of `record_view` reads it to lay out the views.

use super::*;
use janus_base::pill::Pill;
use janus_base::problem::Problem;
use janus_model::record::Actor;
use janus_model::record::crew::CrewChanged;
use janus_model::record::quota::RanOut;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::run::event_data::ReopenReason;
use janus_model::run::status::SubtaskStatus;
use janus_model::session::message::{MsgView, Retraction};
use janus_model::session::withdrawal::Withdrawal;
use janus_model::tools::{CalledTool, JanusTool};
use serde::Deserialize;
use std::collections::BTreeSet;

wire_enum! {
    /// A subtask as the person sees it: the scheduler's states (`status::SubtaskStatus`) and the steps
    /// the events show on the way (ready, assigned, verifying, waiting on the person).
    #[derive(Default)]
    pub enum SubtaskShown {
        #[default]
        Pending = "pending",
        Ready = "ready",
        Assigned = "assigned",
        Running = "running",
        Verifying = "verifying",
        VerificationFailed = "verification_failed",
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

    /// Its agent is on it: assigned, working, its result being checked (or found short, and about
    /// to be fixed in the same session), or waiting on the person in its session.
    pub(super) fn is_busy(self) -> bool {
        matches!(
            self,
            SubtaskShown::Assigned
                | SubtaskShown::Running
                | SubtaskShown::Verifying
                | SubtaskShown::VerificationFailed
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
            EventKind::AttemptStarted | EventKind::RunCreated | EventKind::SessionHandedBack => SessionTurn::OPENED,
            EventKind::SessionTakenOver => SessionTurn { person: true, idle: self.idle },
            EventKind::SessionInterrupted if truthy(&d["finish"]) => self,
            EventKind::SessionInterrupted => SessionTurn { person: true, idle: self.idle },
            EventKind::MemberStatus if turn_over(d) => self.with_idle(true),
            EventKind::UserMessage | EventKind::MessageRouted if delivery_of(d) == Some(Delivery::Prompt) => {
                self.with_idle(false)
            }
            EventKind::MessageDelivered => self.with_idle(false),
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

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunInfo {
    /// `None` before the run's first event.
    pub status: Option<RecordStatus>,
    pub goal: String,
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
    pub workdir: String,
    /// The repository the run's own worktree was made from; empty for a run working in place.
    pub repo: String,
    /// The branch a run in a worktree started on; empty when it started on a detached HEAD.
    pub branch: String,
    /// Set once an acceptance or a delivery brought commits back. Its own fact, not the last
    /// merge-back's: a later one that found the result already there leaves it set, and an
    /// acceptance recorded before merge-backs named their result sets it with no `last_merge`.
    pub merged: bool,
    /// Where the last merge-back put the result; none before one. The app does not read it.
    #[serde(skip)]
    pub last_merge: Option<LastMerge>,
    /// The branch the result goes to when chosen (`run.merge_target`); empty for where it started.
    pub target: String,
    /// The run's own new branch (`worktrees::own_branch`), for a run in a worktree.
    pub own_branch: String,
    /// How many files with uncommitted changes the run started from.
    pub carried: usize,
    pub git: bool,
    pub base_ref: String,
    pub error: String,
    /// What `error` means for the person; the view fills it in (`Words::problems`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    pub kind: RecordKind,
}

impl RunInfo {
    /// A merge-back's record (`run.merged`, `run.accepted`): whether it brought commits, and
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
        matches!(self.status, Some(RecordStatus::Delivered | RecordStatus::Accepted))
    }

    pub(super) fn is_finished(&self) -> bool {
        matches!(
            self.status,
            Some(
                RecordStatus::Delivered
                    | RecordStatus::Accepted
                    | RecordStatus::Cancelled
                    | RecordStatus::Failed
                    | RecordStatus::Interrupted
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
    /// Files the subtask owns, as its orchestration gave them.
    pub owns: Vec<String>,
    pub verifies: String,
    pub continues: String,
    pub handoff: String,
    pub verdict: Option<Verdict>,
    /// Where the finished result disagrees with what the subtask left in the working directory.
    pub trace_gaps: Vec<String>,
    /// What else its traces showed, no mismatch: files it changed outside the working directory.
    pub trace_notes: Vec<String>,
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
            trace_notes: vec![],
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberView {
    pub phase: MemberStatus,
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

impl MemberView {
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

/// Something in a run that waits on the person: a decision the backend waits on (`key`), or a
/// session whose turn ended (`subtask`, or `agent` outside any subtask).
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
    /// A session's turn: the key of the conversation it waits in (`subtask:T1`, `member:lead`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}

impl Request {
    fn session_of(&self, target: &SessionTarget) -> bool {
        self.kind == RequestKind::Session
            && match target {
                SessionTarget::Subtask(t) => self.subtask.as_deref() == Some(t),
                SessionTarget::Member(a) => self.subtask.is_none() && self.member.as_deref() == Some(a),
            }
    }
}

/// Whose session a turn belongs to: a subtask's, or an agent's outside any subtask.
pub(super) enum SessionTarget {
    Subtask(String),
    Member(String),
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

/// The run's state at one point of its log. `subtasks` are in the order the lead put them on the
/// board.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunState {
    pub run: RunInfo,
    pub subtasks: Vec<SubtaskView>,
    pub members: BTreeMap<String, MemberView>,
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
    /// The answer each settled request got, by its key.
    pub answers: BTreeMap<String, Value>,
    /// Why each of the lead's questions withdrawn while the run went on left, by its key
    /// (`decision.withdrawn`'s `data.reason`).
    #[serde(skip)]
    pub withdrawn: BTreeMap<String, Withdrawal>,
    pub msgs: Vec<MsgView>,
    /// Every delivery, oldest first; the last is the one under review.
    pub deliveries: Vec<DeliveryView>,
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
    /// The person's messages to the lead outside any subtask, for the requests a round answers.
    #[serde(skip)]
    pub(super) lead_asks: Vec<(i64, String)>,
    /// Each session's events (`sessions::target`), and each agent's own turn over its events.
    #[serde(skip)]
    pub(super) sessions: sessions::SessionFold,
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

    /// The lead's own turn in its conversation: the same fold its composer reads.
    pub fn lead_turn(&self) -> SessionTurn {
        self.sessions.turn("lead")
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
    fn end_live(&mut self, subtask: &str) {
        let now = self.run.now;
        if let Some(t) = self.subtask_mut(subtask) {
            t.session = None;
            if let Some(at) = t.attempts.last_mut().filter(|a| a.end.is_none()) {
                at.end = Some(now);
            }
        }
        self.drop_session(SessionTarget::Subtask(subtask.into()));
    }

    /// A message the person or an agent sent was put into a turn: the subtask's session goes on.
    fn prompted(&mut self, e: &Event, d: &Value) {
        let subtask = e.subtask.as_deref().filter(|t| self.subtask(t).is_some());
        if let Some(id) = subtask {
            let t = self.subtask_mut(id).expect("subtask");
            t.session = t.session.map(|s| s.after(e, d));
            let member = t.member.clone();
            self.drop_session(SessionTarget::Subtask(id.into()));
            self.member(&member).phase = MemberStatus::Thinking;
        } else if let Some(to) = &e.to {
            self.drop_session(SessionTarget::Member(to.clone()));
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
        janus_model::record::quota::follow(&mut self.quota, e);
        if e.kind() == EventKind::MemberMessage && e.subtask.is_none() && e.actor() == Actor::Lead {
            self.lead_reply = Some(LeadReply { seq: e.seq, ts: e.ts, text: text(&d["text"]) });
        }
        self.proposals.apply(e, d);
        if e.kind() == EventKind::ArtifactPublished {
            self.artifacts.push(Published {
                seq: e.seq,
                artifact: text(&d["artifact"]),
                version: d["version"].as_u64().unwrap_or(0) as u32,
                title: text(&d["title"]),
                by_lead: e.subtask.is_none(),
            });
        }
        if let Some(member) = e.actor().member().filter(|m| !m.is_empty()) {
            self.member(member).beat = e.ts;
        }
        let mut t = e.subtask.clone().filter(|t| self.subtask(t).is_some());
        // Where the scheduler put the subtask, read as a restart reads it.
        if let Some(s) = SubtaskStatus::after(e.kind())
            && let Some(x) = t.as_deref().and_then(|id| self.subtask_mut(id))
        {
            x.status = SubtaskShown::of(s);
        }
        match e.kind() {
            EventKind::RunQueued => {
                self.run.move_to(RecordStatus::Queued);
                self.run.goal = text(&d["goal"]);
                self.run.images = image_paths(d);
                self.run.start = e.ts;
            }
            EventKind::RunStarting => self.run.move_to(RecordStatus::Starting),
            EventKind::RunRequeued => self.run.move_to(RecordStatus::Queued),
            EventKind::RunCreated => self.on_created(e, d),
            EventKind::OrchestrationAccepted => {
                for x in list(&d["subtasks"]) {
                    let nt = SubtaskView::new(x);
                    match self.subtasks.iter().position(|t| t.id == nt.id) {
                        Some(i) => self.subtasks[i] = nt,
                        None => self.subtasks.push(nt),
                    }
                }
                self.member("lead").phase = MemberStatus::Coordinating;
                // New work after a delivery: the run is running again until it is delivered anew,
                // so the earlier delivery is not offered for acceptance meanwhile (FL-10).
                if self.run.is_done() {
                    self.run.move_to(RecordStatus::Running);
                }
            }
            EventKind::GoalStatus => self.member("lead").say(e.text.clone()),
            EventKind::DecisionWithdrawn => {
                let key = text(&d["key"]);
                if let Some(why) = d["reason"].as_str().and_then(Withdrawal::parse) {
                    self.withdrawn.insert(key.clone(), why);
                }
                self.drop_key(&key);
                if let Some(t) = t.as_deref().and_then(|id| self.subtask_mut(id))
                    && t.status.waits_on_person()
                {
                    t.status = SubtaskShown::Running;
                }
            }
            EventKind::RunCancelled => {
                self.run.move_to(RecordStatus::Cancelled);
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
            EventKind::ResultSubmitted => {
                if let Some(t) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
                    t.checks = list(&d["checks"]).to_vec();
                    t.risks = texts(&d["risks"]);
                    t.handoff = text(&d["handoff"]);
                    if let Some(v) = verdict(&d["verdict"]) {
                        t.verdict = Some(v);
                    }
                }
            }
            EventKind::VerificationStarted => {
                if let Some(t) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
                    t.status = SubtaskShown::Verifying;
                }
            }
            // The checks and their methods the backend checked; `subtask.succeeded` repeats them with
            // the conclusion, so a replayed or resumed run still shows them from one place.
            EventKind::VerificationPassed | EventKind::VerificationFailed => {
                if let Some(t) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
                    if !list(&d["checks"]).is_empty() {
                        t.checks = list(&d["checks"]).to_vec();
                    }
                    if e.kind() == EventKind::VerificationFailed {
                        t.status = SubtaskShown::VerificationFailed;
                        t.verification_failures = texts(&d["failures"]);
                    }
                }
            }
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
            EventKind::ToolStarted => {
                let a = self.member(&e.actor);
                a.phase = if CalledTool::of(&text(&d["tool"])).is(JanusTool::Wait) {
                    MemberStatus::WaitingForMember
                } else {
                    MemberStatus::RunningTool
                };
                a.say(e.text.clone());
            }
            EventKind::ToolCompleted => {
                let called = CalledTool::of(&text(&d["tool"]));
                if [JanusTool::Wait, JanusTool::Reply, JanusTool::Orchestrate].into_iter().any(|t| called.is(t)) {
                    let lead = e.actor() == Actor::Lead;
                    let a = self.member(&e.actor);
                    a.phase = if lead { MemberStatus::Coordinating } else { MemberStatus::Thinking };
                    a.say(e.text.clone());
                }
            }
            EventKind::SessionTakenOver | EventKind::SessionInterrupted => {
                if let Some(x) = t.as_deref().and_then(|id| self.subtask_mut(id)) {
                    x.session = x.session.map(|s| s.after(e, d));
                }
            }
            EventKind::SessionHandedBack => {
                if let Some(id) = t.as_deref() {
                    let x = self.subtask_mut(id).expect("subtask");
                    x.session = x.session.map(|s| s.after(e, d));
                    self.drop_session(SessionTarget::Subtask(id.into()));
                } else if let Some(to) = &e.to {
                    self.drop_session(SessionTarget::Member(to.clone()));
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
            EventKind::QuestionAnswered => {
                let key = text(&d["key"]);
                self.answers.insert(key.clone(), d["answer"].clone());
                self.drop_key(&key);
                if let Some(id) = t.as_deref() {
                    let x = self.subtask_mut(id).expect("subtask");
                    if x.status == SubtaskShown::WaitingForInput {
                        x.status = SubtaskShown::Running;
                    }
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
                self.drop_key(&key);
                if let Some(x) = t.as_deref().and_then(|id| self.subtask_mut(id))
                    && x.status == SubtaskShown::WaitingForInput
                {
                    x.status = SubtaskShown::Running;
                }
                if let Some(to) = &e.to {
                    self.member(to).phase = MemberStatus::Thinking;
                }
            }
            EventKind::ApprovalGranted | EventKind::ApprovalDenied => {
                let key = text(&d["key"]);
                let granted = e.kind() == EventKind::ApprovalGranted;
                self.answers.insert(key.clone(), json!(if granted { "granted" } else { "denied" }));
                self.drop_key(&key);
                if let Some(x) = t.as_deref().and_then(|id| self.subtask_mut(id))
                    && x.status == SubtaskShown::WaitingForApproval
                {
                    x.status = SubtaskShown::Running;
                    let member = x.member.clone();
                    self.member(&member).phase = MemberStatus::RunningTool;
                }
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
                self.run.error = d["error"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
            }
            EventKind::RunInterrupted => self.on_interrupted(e),
            // The lead's agent closed while idle to give its seat back: a chat or a Loop's session
            // reads as closed, as after a restart; a goal keeps its status.
            EventKind::SessionParked => {
                if matches!(self.run.kind, RecordKind::Solo(SoloKind::Chat) | RecordKind::Solo(SoloKind::Loop)) {
                    self.run.move_to(RecordStatus::Interrupted);
                }
                let a = self.member("lead");
                a.phase = MemberStatus::Idle;
                a.say(e.text.clone());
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
                    a.say(text(&d["error"]));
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
            EventKind::RunAccepted => {
                self.run.move_to(RecordStatus::Accepted);
                if let Some(r) = self.deliveries.last_mut() {
                    r.accepted = Some(e.ts);
                }
                self.run.merged_back(d);
            }
            // Its chat works in the project's folder from here on.
            EventKind::RunInProject => self.run.workdir = text(&d["workdir"]),
            // Others were brought into the chat: from here on it is a goal run.
            EventKind::RunCrew => self.run.kind = RecordKind::Goal,
            // A delivery brought the result to its branch, or the person put it on one after a
            // delivery that could not: that delivery says so from then on.
            EventKind::RunMerged => {
                self.run.merged_back(d);
                if e.actor() == Actor::User
                    && let Some(r) = self.deliveries.last_mut()
                {
                    janus_model::run::merge::put_by_person(&mut r.d, d);
                }
            }
            EventKind::RunMergeTarget => self.run.target = text(&d["branch"]),
            _ => {}
        }
    }

    /// The run as it was created: its goal, kind, project and settings.
    fn on_created(&mut self, e: &Event, d: &Value) {
        self.run.move_to(RecordStatus::Running);
        self.run.goal = text(&d["goal"]);
        self.run.images = image_paths(d);
        self.run.start = e.ts;
        self.run.workdir = text(&d["workdir"]);
        self.run.repo = text(&d["worktree"]["repo"]);
        self.run.branch = text(&d["worktree"]["branch"]);
        self.run.carried = list(&d["worktree"]["carried"]).len();
        if !self.run.repo.is_empty() {
            self.run.own_branch = janus_model::worktrees::own_branch(&e.record_id);
        }
        self.run.git = truthy(&d["git"]);
        self.run.base_ref = text(&d["baseRef"]);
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
            a.say(String::new());
            a.progress = Some(5.0);
        }
    }

    /// An agent saying where it is; at the end of its turn, its session waits for the person.
    fn on_member_status(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        let single = self.run.kind.solo().is_some();
        let a = self.member(&e.actor);
        a.phase = MemberStatus::parse(&text(&d["status"])).unwrap_or_default();
        a.say(e.text.clone());
        a.said = StatusNote::parse(&text(&d["note"])).map(|n| (n, d["seats"].as_u64().unwrap_or(0)));
        a.progress = d["progress"].as_f64();
        if !d["session"].is_null() {
            a.session = d["session"].as_str().map(str::to_owned);
        }
        if let (Some(x), Some(p)) = (t.and_then(|id| self.subtask_mut(id)), d["progress"].as_f64()) {
            x.progress = p;
        }
        // A chat's session opened (again): the conversation is going, whatever ended the
        // last one.
        if single && !d["session"].is_null() {
            self.run.move_to(RecordStatus::Running);
            self.run.error.clear();
        }
        // A chat (or a Loop) waiting for the next message is its normal state, not
        // something to handle.
        if turn_over(d) && !single {
            if let Some(id) = t {
                let x = self.subtask_mut(id).expect("subtask");
                x.session = x.session.map(|s| s.after(e, d));
                if !self.has_session(SessionTarget::Subtask(id.into())) {
                    self.inbox.push(Request {
                        kind: RequestKind::Session,
                        key: String::new(),
                        seq: e.seq,
                        ts: e.ts,
                        subtask: Some(id.into()),
                        member: None,
                        d: json!({}),
                        session: Some(sessions::subtask_key(id)),
                    });
                }
            // After a delivery the review says where the lead is, so its turn ending is not
            // a second entry.
            } else if !(e.actor() == Actor::Lead && self.result().is_some())
                && !self.has_session(SessionTarget::Member(e.actor.clone()))
            {
                self.inbox.push(Request {
                    kind: RequestKind::Session,
                    key: String::new(),
                    seq: e.seq,
                    ts: e.ts,
                    subtask: None,
                    member: Some(e.actor.clone()),
                    d: json!({}),
                    session: Some(sessions::member_key(&e.actor)),
                });
            }
        }
    }

    /// A message the person sent.
    fn on_user_message(&mut self, e: &Event, d: &Value) {
        if let Some(id) = d["id"].as_str() {
            if e.actor() == Actor::User && e.to() == Some(Actor::Lead) && e.subtask.is_none() {
                self.lead_asks.push((e.seq, visible_text(&text(&d["text"]))));
                if let Some(goal) = janus_model::session::goal_settle::goal_set(&text(&d["text"])) {
                    self.run.goal_now = Some(goal.to_string());
                }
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
            x.question = Some(QuestionView {
                key: text(&d["key"]),
                question: text(&d["question"]),
                options: texts(&d["options"]),
                blocking: truthy(&d["blocking"]),
                seq: e.seq,
                from: e.actor.clone(),
                answer: None,
            });
            let a = self.member(&e.actor);
            a.phase = MemberStatus::WaitingForInput;
            a.say(e.text.clone());
        }
    }

    /// A question the lead handed the person.
    fn on_question_escalated(&mut self, e: &Event, d: &Value) {
        let key = text(&d["key"]);
        self.drop_key(&key);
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
            session: None,
        });
    }

    /// An agent asking the person to approve or answer.
    fn on_request(&mut self, e: &Event, d: &Value, t: Option<&str>) {
        let approval = e.kind() == EventKind::ApprovalRequested;
        if let Some(x) = t.and_then(|id| self.subtask_mut(id)) {
            x.status = if approval { SubtaskShown::WaitingForApproval } else { SubtaskShown::WaitingForInput };
        }
        self.inbox.push(Request {
            kind: if approval { RequestKind::Approval } else { RequestKind::Input },
            key: text(&d["key"]),
            seq: e.seq,
            ts: e.ts,
            subtask: e.subtask.clone(),
            member: Some(e.actor.clone()),
            d: d.clone(),
            session: None,
        });
        let a = self.member(&e.actor);
        a.phase = if approval { MemberStatus::WaitingForApproval } else { MemberStatus::WaitingForInput };
        a.say(e.text.clone());
    }

    /// The run stopping with Janus, and what it waits for.
    fn on_interrupted(&mut self, e: &Event) {
        self.run.move_to(RecordStatus::Interrupted);
        // A Loop's questions outlive its session: the answer wakes it whenever it comes.
        if self.run.kind == RecordKind::Solo(SoloKind::Loop) {
            self.inbox.retain(|r| r.kind == RequestKind::Question);
        } else {
            self.inbox.clear();
        }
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

    /// Subtask `t` sent back for another try.
    fn on_reopened(&mut self, d: &Value, t: Option<&str>) {
        if let Some(id) = t {
            let x = self.subtask_mut(id).expect("subtask");
            x.amendments.clear();
            x.trace_gaps.clear();
            x.trace_notes.clear();
            x.verdict = None;
            x.handoff.clear();
            if let Some(description) = d["description"].as_str().filter(|s| !s.is_empty()) {
                x.description = description.into();
            }
            // Rework with revised criteria: the new checks are about these (FL-11).
            if !list(&d["accept"]).is_empty() {
                x.accept = texts(&d["accept"]);
            }
            // Given to someone else, who starts in a session of their own.
            if let Some(member) = d["member"].as_str() {
                x.member = member.into();
                x.continues.clear();
            }
            if self.run.is_done() {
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
            x.evidence = texts(&d["evidence"]);
            x.handoff = text(&d["handoff"]);
            if let Some(v) = verdict(&d["verdict"]) {
                x.verdict = Some(v);
            }
            // The conclusion carries the whole result: its checks with their methods and
            // its risks.
            x.checks = list(&d["checks"]).to_vec();
            x.risks = texts(&d["risks"]);
            if janus_model::record::actor::named(&d["acceptedBy"]) != Some(Actor::Lead) {
                x.trace_gaps = texts(&d["traceGaps"]);
                x.trace_notes = texts(&d["traceNotes"]);
            }
            self.end_live(id);
            let x = self.subtask_mut(id).expect("subtask");
            if let Some(at) = x.attempts.last_mut().filter(|a| a.status == AttemptShown::Running) {
                at.status = AttemptShown::Succeeded;
            }
            let member = x.member.clone();
            let a = self.member(&member);
            a.phase = if Actor::of(&member) == Actor::Lead { MemberStatus::Coordinating } else { MemberStatus::Idle };
            a.say(String::new());
            a.progress = None;
        }
    }

    /// The lead delivering the goal.
    fn on_delivered(&mut self, e: &Event, d: &Value) {
        let since = self.deliveries.last().map_or(0, |r| r.seq);
        self.deliveries.push(DeliveryView {
            d: d.clone(),
            seq: e.seq,
            ts: e.ts,
            accepted: None,
            n: self.deliveries.len() + 1,
            since,
        });
        self.run.move_to(RecordStatus::Delivered);
        let a = self.member("lead");
        a.phase = MemberStatus::Idle;
        a.say(String::new());
        self.drop_session(SessionTarget::Member("lead".into()));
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
