//! The shared board's facts: what holds work up until someone acts (`open`). The results, handoffs
//! and decisions reach the app as the group's posts (`feed`). Facts only; `words` writes each
//! kind's title in the person's language.

use super::{Request, RequestKind, RunState, SubtaskShown, data, text, texts, truthy};
use crate::engine::record::Actor;
use crate::engine::record::events::EventKind;
use crate::engine::record::status::RecordStatus;
use crate::store::db::Event;
use crate::team::run::model::event_data::{AfterAttempt, LeadNext};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Which open item a fact is, as text: built from typed parts so two never share an id (a subtask id
/// holds letters, digits, `-` and `_` only). The person's own items keep the form the inbox
/// remembers a snooze or an ignore by.
enum PendingKey<'a> {
    Request { seq: i64, kind: &'a str },
    Loop(i64),
    LeadStall(i64),
    Paused(i64),
    QueueWait(i64),
    SeatWait(i64),
    Conflict(i64),
    Split(&'a str, i64),
    Gap(i64),
    Stall(&'a str, i64),
    LeadQuestion(&'a str, i64),
    Failed(&'a str),
    Blocked(&'a str),
}

impl PendingKey<'_> {
    fn text(&self) -> String {
        match self {
            PendingKey::Request { seq, kind } => format!("o{seq}{kind}"),
            PendingKey::Loop(seq) => format!("oloop{seq}"),
            PendingKey::LeadStall(seq) => format!("olead{seq}"),
            PendingKey::Paused(seq) => format!("opaused{seq}"),
            PendingKey::QueueWait(seq) => format!("oqueue{seq}"),
            PendingKey::SeatWait(seq) => format!("oseat{seq}"),
            PendingKey::Conflict(seq) => format!("conflict:{seq}"),
            PendingKey::Split(subtask, seq) => format!("split:{subtask}:{seq}"),
            PendingKey::Gap(seq) => format!("gap:{seq}"),
            PendingKey::Stall(subtask, seq) => format!("stall:{subtask}:{seq}"),
            PendingKey::LeadQuestion(subtask, seq) => format!("lead_question:{subtask}:{seq}"),
            PendingKey::Failed(subtask) => format!("failed:{subtask}"),
            PendingKey::Blocked(subtask) => format!("blocked:{subtask}"),
        }
    }
}

crate::base::wire::wire_enum! {
    /// What an open item is. Those up to `SeatWait` wait on the person; the rest are the lead's to
    /// settle.
    pub enum PendingKind {
        /// A collaborator's question passed on, or the lead's own decision (no subtask).
        Question = "question",
        Approval = "approval",
        Input = "input",
        /// A session whose turn ended, waiting for the person's reply.
        Session = "session",
        /// A Loop changed files in its own copy on its last wake.
        LoopTouched = "loop_touched",
        /// A Loop could not wake.
        LoopFailed = "loop_failed",
        /// The lead showed no sign of work for a while, or made the same calls again and again.
        LeadStall = "lead_stall",
        /// Janus paused the run: a session it reopened broke off again with nothing done
        /// (`run.paused` by `janus`).
        RunPaused = "run_paused",
        /// A goal run has waited long on the queue (`run.queue_waited`).
        QueueWait = "queue_wait",
        /// One of the run's sessions has waited long for an agent seat (`member.seat_waited`).
        SeatWait = "seat_wait",
        /// Two subtasks, or the lead and a subtask, edited the same files.
        Conflict = "conflict",
        /// A subtask, or the lead, edited files another subtask owns.
        Overstep = "overstep",
        SplitRequest = "split_request",
        /// A finished result disagrees with what its subtask left in the working directory.
        Trace = "trace",
        Stall = "stall",
        /// A collaborator asks the lead.
        LeadQuestion = "lead_question",
        Failed = "failed",
        /// Waiting for a dependency that did not finish.
        Blocked = "blocked",
    }
}

/// Something that holds work up until someone acts.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingFact {
    pub key: String,
    pub kind: PendingKind,
    pub seq: Option<i64>,
    /// When it arrived, for the person's items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ts: Option<i64>,
    /// The person handles it; otherwise the lead does.
    pub you: bool,
    /// What it is, in the person's language (`words`).
    pub title: String,
    /// The line below it: the subtask it is about, or who handles it.
    pub sub: String,
    /// Its kind in a word or two, for a badge.
    pub label: String,
    /// Answers in one click, where it is a plain choice: an approval's options, a question's.
    pub actions: Vec<QuickAction>,
    pub subtasks: Vec<String>,
    pub members: Vec<String>,
    /// Who asks, for the person's requests: the subtask's agent, or the agent that asked.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub who: String,
    /// The subtask it is about, with its title (the person's requests).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub subtask_title: String,
    /// What it says: the question, the command, the form's message, the reason, the report.
    pub text: String,
    /// Its items: files, trace gaps, a verification's failures.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// The decision a request answers (its key); empty for a session's turn.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub decision: String,
    /// The lead's own question, for its title.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub question: String,
    /// The answers a click can give: a question's options, or an approval's as the agent gave them.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub options: Value,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub recommend: String,
    /// What an input request asks for; none for the other kinds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<InputMode>,
    /// The other subtask of a conflict, or the dependency a blocked subtask waits for.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub other: String,
    /// A conflict or an overstep is the lead's own edit.
    pub by_lead: bool,
    /// An approval as the agent put it, which its one-click answers follow (`Words::pending_fact`).
    #[serde(skip)]
    pub approval: Option<super::words::Approval>,
    /// What the event that raised it says, for the kinds worded from its data (`Words::pending_fact`):
    /// how long the lead was quiet or what it repeated, how long a run or a session waited.
    #[serde(skip)]
    pub data: Value,
}

impl PendingFact {
    fn new(key: PendingKey<'_>, kind: PendingKind, seq: Option<i64>, you: bool) -> PendingFact {
        PendingFact {
            key: key.text(),
            kind,
            seq,
            ts: None,
            you,
            title: String::new(),
            sub: String::new(),
            label: String::new(),
            actions: vec![],
            subtasks: vec![],
            members: vec![],
            who: String::new(),
            subtask_title: String::new(),
            text: String::new(),
            lines: vec![],
            decision: String::new(),
            question: String::new(),
            options: Value::Null,
            recommend: String::new(),
            mode: None,
            other: String::new(),
            by_lead: false,
            approval: None,
            data: Value::Null,
        }
    }

    fn about(mut self, subtasks: &[&str], members: &[&str]) -> PendingFact {
        self.subtasks = subtasks.iter().map(|t| t.to_string()).collect();
        self.members = members.iter().map(|a| a.to_string()).collect();
        self
    }

    fn says(mut self, text: impl Into<String>) -> PendingFact {
        self.text = text.into();
        self
    }
}

crate::base::wire::wire_enum! {
    /// What an agent's input request (`elicitation/create`) asks for, as ACP names it.
    pub enum InputMode {
        /// Fill in a form.
        Form = "form",
        /// Open a link.
        Url = "url",
    }
}

impl InputMode {
    /// The mode of an `input.requested` event's data; none when it names no mode Janus knows.
    pub fn of(d: &Value) -> Option<InputMode> {
        d["mode"].as_str().and_then(InputMode::parse)
    }
}

/// One click that settles a request: the request body to send as it is.
#[derive(Clone, Debug, Serialize)]
pub struct QuickAction {
    pub label: String,
    pub help: String,
    /// The answer the card suggests: the one ⌘↩ gives on the Mac. At most one per request, and
    /// never an "always" option.
    pub prominent: bool,
    /// Offered but not to be picked here (`help` says why): an "always allow" while the request
    /// holds characters that do not show.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
    /// An approval's plain refusal, its first "deny once": the one ⌘⌫ gives on the Mac.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deny: bool,
    /// An approval option's kind as the agent gave it; none for an answer to a question, or a
    /// kind ACP does not name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<super::PermissionKind>,
    /// What `POST /api/runs/{id}/actions` takes for it.
    pub body: Value,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct BoardFacts {
    pub pending: Vec<PendingFact>,
}

/// A `subtask.conflict`: two subtasks (or a subtask and the lead) changing the same files, or one stepping
/// on files another owns (`owned`).
#[derive(Clone, Debug)]
pub(super) struct Conflict {
    seq: i64,
    subtask: String,
    other: String,
    paths: Vec<String>,
    owned: bool,
    by_lead: bool,
}

impl Conflict {
    pub(super) fn of(e: &Event) -> Option<Conflict> {
        let d = data(e);
        Some(Conflict {
            seq: e.seq,
            subtask: e.subtask.clone()?,
            other: text(&d["other"]),
            paths: texts(&d["paths"]),
            owned: truthy(&d["owned"]),
            by_lead: truthy(&d["byLead"]),
        })
    }

    /// A shared edit that an overstep between the same two already covers says nothing more:
    /// the board and the conversation show only the overstep (TA-35).
    pub(super) fn covered(&self, all: &[Conflict]) -> bool {
        !self.owned
            && all.iter().any(|o| {
                o.owned
                    && o.by_lead == self.by_lead
                    && HashSet::from([&o.subtask, &o.other]) == HashSet::from([&self.subtask, &self.other])
                    && self.paths.iter().all(|p| o.paths.contains(p))
            })
    }
}

/// A notice for the person, as its event left it: the board words it from its data.
#[derive(Clone)]
pub(super) struct Notice {
    seq: i64,
    ts: i64,
    data: Value,
}

impl Notice {
    fn of(e: &Event) -> Notice {
        Notice { seq: e.seq, ts: e.ts, data: e.data.clone().unwrap_or(Value::Null) }
    }

    /// The open item it is, about `subtasks` and `members`.
    fn fact(&self, key: PendingKey<'_>, kind: PendingKind, subtasks: &[&str], members: &[&str]) -> PendingFact {
        let mut o = PendingFact::new(key, kind, Some(self.seq), true).about(subtasks, members);
        o.ts = Some(self.ts);
        o.data = self.data.clone();
        o
    }
}

/// One session whose automatic reopen broke off again with nothing done, while Janus had the run
/// paused: who, on which subtask (none for the lead), and its last failure.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PauseCause {
    pub member: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub subtask: String,
    pub error: String,
}

/// Janus's own pause of the run: the `run.paused` that began it, and each session that broke off
/// again while it held, once with its last failure (A7, D9). The later ones are on record only as
/// their failure (`attempt.failed` `next: paused`, `lead.failed` `next: pause`).
#[derive(Clone)]
pub(super) struct JanusPause {
    notice: Notice,
    pub(super) causes: Vec<PauseCause>,
}

impl JanusPause {
    fn add(&mut self, cause: PauseCause) {
        self.causes.retain(|c| !(c.member == cause.member && c.subtask == cause.subtask));
        self.causes.push(cause);
    }
}

/// What the board keeps while the events go by, besides the run's state.
#[derive(Clone, Default)]
pub(super) struct BoardFold {
    /// The watchdog's latest report per subtask, until the agent moves again or a new attempt starts.
    stalls: HashMap<String, (i64, String)>,
    /// The lead's own stall goes to the person: nobody else watches the lead.
    lead_stall: Option<Notice>,
    /// Janus's own pause of the run, until the person continues it or the run moves on; their
    /// own pause has none. A restart keeps it: the run waits on the person for the same reason.
    pub(super) janus_pause: Option<JanusPause>,
    /// The run has waited long on the queue, in this spell on it.
    queue_wait: Option<Notice>,
    /// Sessions that have waited long for an agent seat, by subtask (empty for the lead's) and
    /// member, until they have one.
    seat_waits: Vec<(String, String, Notice)>,
    /// A Loop's last wake: files it changed in its copy, or why it could not wake.
    loop_notice: Option<(i64, i64, PendingKind, String, Vec<String>)>,
    conflicts: Vec<Conflict>,
    /// Collaborator split proposals waiting on the lead's decision.
    splits: HashMap<String, (i64, String)>,
    /// Finished results that disagree with what their subtask left in the working directory.
    gaps: HashMap<String, (i64, Vec<String>)>,
}

impl BoardFold {
    /// Fold one more event in; `st` is the run's state with it already applied.
    pub(super) fn apply(&mut self, st: &RunState, e: &Event) {
        let null = Value::Null;
        let d = e.data.as_ref().unwrap_or(&null);
        if let Some(subtask) = &e.subtask
            && self.stalls.contains_key(subtask)
            && (st.subtask(subtask).is_some_and(|t| t.member == e.actor) || e.kind() == EventKind::AttemptStarted)
        {
            self.stalls.remove(subtask);
        }
        // A lead stall has no "resolved" of its own besides the watchdog's: the lead moving again
        // is the resolution.
        if self.lead_stall.is_some() && e.actor() == Actor::Lead {
            self.lead_stall = None;
        }
        let subtask = e.subtask.clone().unwrap_or_default();
        match e.kind() {
            EventKind::SubtaskStalled => {
                if e.subtask.is_some() {
                    if truthy(&d["resolved"]) {
                        self.stalls.remove(&subtask);
                    } else {
                        self.stalls.insert(subtask, (e.seq, e.text.clone()));
                    }
                }
            }
            EventKind::LeadStalled => {
                self.lead_stall = (!truthy(&d["resolved"])).then(|| Notice::of(e));
            }
            EventKind::RunPaused if e.actor() == Actor::Janus => {
                let cause =
                    PauseCause { member: text(&d["member"]), subtask: text(&d["subtask"]), error: text(&d["error"]) };
                match &mut self.janus_pause {
                    // A log from before A7 paused again for each session.
                    Some(p) => p.add(cause),
                    None => self.janus_pause = Some(JanusPause { notice: Notice::of(e), causes: vec![cause] }),
                }
            }
            EventKind::RunPaused | EventKind::RunResumed => self.janus_pause = None,
            EventKind::AttemptFailed
                if d["next"].as_str().and_then(AfterAttempt::parse) == Some(AfterAttempt::Paused) =>
            {
                if let Some(p) = &mut self.janus_pause {
                    let member = st.subtask(&subtask).map(|t| t.member.clone()).unwrap_or_default();
                    p.add(PauseCause { member, subtask: subtask.clone(), error: text(&d["error"]) });
                }
            }
            EventKind::LeadFailed if d["next"].as_str().and_then(LeadNext::parse) == Some(LeadNext::Pause) => {
                if let Some(p) = &mut self.janus_pause {
                    p.add(PauseCause { member: "lead".into(), subtask: String::new(), error: text(&d["error"]) });
                }
            }
            EventKind::RunQueueWaited => self.queue_wait = Some(Notice::of(e)),
            // A new spell on the queue, or the run left it.
            EventKind::RunQueued | EventKind::RunRequeued | EventKind::RunStarting => self.queue_wait = None,
            EventKind::MemberSeatWaited => {
                let member = text(&d["member"]);
                self.seat_waits.retain(|(t, m, _)| !(*t == subtask && *m == member));
                if !truthy(&d["resolved"]) {
                    self.seat_waits.push((subtask.clone(), member, Notice::of(e)));
                }
            }
            // The session moved on from waiting, by its own word.
            EventKind::MemberStatus => {
                let member = e.actor.as_str();
                self.seat_waits.retain(|(t, m, _)| !(*t == subtask && m == member));
            }
            // A restart ended every wait; so did the run stopping, and one going on waits anew.
            EventKind::RunInterrupted | EventKind::RunFailed | EventKind::RunCancelled | EventKind::RunRecovered => {
                self.seat_waits.clear()
            }
            EventKind::LoopWoke => self.loop_notice = None,
            EventKind::LoopTouched => {
                self.loop_notice = Some((e.seq, e.ts, PendingKind::LoopTouched, e.text.clone(), texts(&d["files"])))
            }
            EventKind::LoopFailed => {
                // Why, as the system said it; the entry's title says what happened in the reader's language.
                self.loop_notice = Some((e.seq, e.ts, PendingKind::LoopFailed, text(&d["error"]), vec![]))
            }
            EventKind::SubtaskConflict => self.conflicts.extend(Conflict::of(e)),
            EventKind::SubtaskSplitRequested => {
                let reason = d["reason"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
                if e.subtask.is_some() {
                    self.splits.insert(subtask, (e.seq, reason));
                }
            }
            EventKind::QuestionAnswered => {
                self.splits.remove(&subtask);
            }
            EventKind::ResultAmended => {
                self.gaps.remove(&subtask);
            }
            EventKind::SubtaskSkippedByDecision => {
                self.splits.remove(&subtask);
            }
            EventKind::SubtaskReopened => {
                self.gaps.remove(&subtask);
                self.splits.remove(&subtask);
            }
            EventKind::SubtaskSucceeded => {
                self.splits.remove(&subtask);
                let gaps = texts(&d["traceGaps"]);
                if e.subtask.is_some() {
                    if gaps.is_empty() {
                        self.gaps.remove(&subtask);
                    } else {
                        self.gaps.insert(subtask, (e.seq, gaps));
                    }
                }
            }
            EventKind::UserMessage if e.actor() == Actor::Lead => {
                self.splits.remove(&subtask);
            }
            _ => {}
        }
        // A pause ends with a continue or the run moving on (`RecordStatus::holds_pause`); a
        // restart keeps Janus's, until the run is continued from where it stopped (D8).
        if !st.run.paused && st.run.status != Some(RecordStatus::Interrupted) {
            self.janus_pause = None;
        }
    }

    /// The board at this point, with `st` the run's state there.
    // @project-doc docs/architecture/20261031-frontend.md#event_derivation
    pub(super) fn facts(&self, st: &RunState) -> BoardFacts {
        let mut pending = self.yours(st);
        self.lead_facts(st, &mut pending);
        pending.sort_by(|a, b| b.you.cmp(&a.you).then(b.seq.unwrap_or(0).cmp(&a.seq.unwrap_or(0))));
        BoardFacts { pending }
    }

    /// What waits on the person: the requests, a Loop's last wake that changed files or failed,
    /// a lead that showed no sign of work, and a run or a session that has waited long for a slot
    /// or a seat.
    pub(super) fn yours(&self, st: &RunState) -> Vec<PendingFact> {
        let mut open: Vec<PendingFact> = st.inbox.iter().map(|r| request_fact(st, r)).collect();
        if let Some((seq, ts, kind, says, files)) = &self.loop_notice {
            let mut o =
                PendingFact::new(PendingKey::Loop(*seq), *kind, Some(*seq), true).about(&[], &["lead"]).says(says);
            o.lines = files.clone();
            o.ts = Some(*ts);
            open.push(o);
        }
        if let Some(n) = self.lead_stall.as_ref().filter(|_| st.run.active()) {
            open.push(n.fact(PendingKey::LeadStall(n.seq), PendingKind::LeadStall, &[], &["lead"]));
        }
        // Every session that broke off again, each with why (`data.causes`); one item for the
        // pause, under the key of the event that began it.
        if let Some(p) = &self.janus_pause {
            let n = &p.notice;
            let subtasks: Vec<&str> = p.causes.iter().map(|c| c.subtask.as_str()).filter(|t| !t.is_empty()).collect();
            let mut members: Vec<&str> = vec![];
            for c in &p.causes {
                if !members.contains(&c.member.as_str()) {
                    members.push(&c.member);
                }
            }
            let mut o = n.fact(PendingKey::Paused(n.seq), PendingKind::RunPaused, &subtasks, &members);
            o.who = members.first().copied().unwrap_or_default().to_string();
            o.data["causes"] = serde_json::json!(p.causes);
            if st.run.status == Some(RecordStatus::Interrupted) {
                o.data["interrupted"] = Value::Bool(true);
            }
            open.push(o);
        }
        if let Some(n) = self.queue_wait.as_ref().filter(|_| st.run.status == Some(RecordStatus::Queued)) {
            open.push(n.fact(PendingKey::QueueWait(n.seq), PendingKind::QueueWait, &[], &[]));
        }
        // A Solo has no goal: a Loop's session waits for a seat as a run's does.
        if !st.run.is_finished() {
            for (subtask, member, n) in &self.seat_waits {
                if !subtask.is_empty() && st.subtask(subtask).is_none_or(|t| t.status.is_ended()) {
                    continue;
                }
                let subtasks: &[&str] = if subtask.is_empty() { &[] } else { &[subtask] };
                let mut o = n.fact(PendingKey::SeatWait(n.seq), PendingKind::SeatWait, subtasks, &[member]);
                o.who = member.clone();
                open.push(o);
            }
        }
        open
    }

    /// Everything else that holds work up: the lead's to settle, not the person's.
    fn lead_facts(&self, st: &RunState, open: &mut Vec<PendingFact>) {
        let status = |subtask: &str| st.subtask(subtask).map(|t| t.status);
        let member = |subtask: &str| st.subtask(subtask).map(|t| t.member.clone()).unwrap_or_default();
        for c in self.conflicts.iter().filter(|c| !c.covered(&self.conflicts)) {
            let kind = if c.owned { PendingKind::Overstep } else { PendingKind::Conflict };
            let fact = if c.by_lead {
                if status(&c.subtask).is_none_or(SubtaskShown::is_ended) {
                    continue;
                }
                PendingFact::new(PendingKey::Conflict(c.seq), kind, Some(c.seq), false)
                    .about(&[&c.subtask], &[&member(&c.subtask), "lead"])
            } else {
                let running = |t: &str| status(t) == Some(SubtaskShown::Running);
                if !(if c.owned { running(&c.subtask) } else { running(&c.subtask) || running(&c.other) }) {
                    continue;
                }
                PendingFact::new(PendingKey::Conflict(c.seq), kind, Some(c.seq), false)
                    .about(&[&c.subtask, &c.other], &[&member(&c.subtask), &member(&c.other), "lead"])
            };
            let mut fact = fact;
            fact.other = c.other.clone();
            fact.by_lead = c.by_lead;
            fact.lines = c.paths.clone();
            open.push(fact);
        }
        let by_seq = |m: &HashMap<String, (i64, String)>| {
            let mut v: Vec<(String, i64, String)> = m.iter().map(|(k, (s, t))| (k.clone(), *s, t.clone())).collect();
            v.sort_by_key(|x| x.1);
            v
        };
        for (subtask, seq, says) in by_seq(&self.splits) {
            if status(&subtask).is_none_or(SubtaskShown::is_ended) {
                continue;
            }
            let o = PendingFact::new(PendingKey::Split(&subtask, seq), PendingKind::SplitRequest, Some(seq), false);
            open.push(o.about(&[&subtask], &[&member(&subtask), "lead"]).says(says));
        }
        // Until the lead redoes or corrects the subtask, or the run is handed over.
        if !(st.run.is_done() || st.run.status == Some(RecordStatus::Cancelled)) {
            let mut gaps: Vec<_> = self.gaps.iter().collect();
            gaps.sort_by_key(|(_, (seq, _))| *seq);
            for (subtask, (seq, lines)) in gaps {
                if status(subtask) != Some(SubtaskShown::Succeeded) {
                    continue;
                }
                let mut o = PendingFact::new(PendingKey::Gap(*seq), PendingKind::Trace, Some(*seq), false)
                    .about(&[subtask], &[&member(subtask), "lead"]);
                o.lines = lines.clone();
                open.push(o);
            }
        }
        for (subtask, seq, says) in by_seq(&self.stalls) {
            if status(&subtask) != Some(SubtaskShown::Running) {
                continue;
            }
            let o = PendingFact::new(PendingKey::Stall(&subtask, seq), PendingKind::Stall, Some(seq), false);
            open.push(o.about(&[&subtask], &[&member(&subtask), "lead"]).says(says));
        }
        for t in st.subtasks.iter().filter(|t| t.status == SubtaskShown::WaitingForInput) {
            let Some(q) = t.question.as_ref().filter(|q| q.answer.is_none()) else { continue };
            if st.inbox.iter().any(|r| r.kind != RequestKind::Session && r.key == q.key) {
                continue;
            }
            let o =
                PendingFact::new(PendingKey::LeadQuestion(&t.id, q.seq), PendingKind::LeadQuestion, Some(q.seq), false);
            open.push(o.about(&[&t.id], &[&t.member, "lead"]).says(&q.question));
        }
        for t in
            st.subtasks.iter().filter(|t| matches!(t.status, SubtaskShown::Failed | SubtaskShown::VerificationFailed))
        {
            let seq = t.attempts.last().map(|a| a.seq);
            let mut o = PendingFact::new(PendingKey::Failed(&t.id), PendingKind::Failed, seq, false)
                .about(&[&t.id], &[&t.member, "lead"])
                .says(&t.error);
            o.lines = t.verification_failures.clone();
            open.push(o);
        }
        for t in st.subtasks.iter().filter(|t| t.status == SubtaskShown::Blocked) {
            let mut o = PendingFact::new(PendingKey::Blocked(&t.id), PendingKind::Blocked, None, false)
                .about(&[&t.blocked_by, &t.id], &[&t.member, "lead"]);
            o.other = t.blocked_by.clone();
            open.push(o);
        }
    }
}

/// A request of the person's, as an open fact: who asks, what, and the answers one click gives.
fn request_fact(st: &RunState, r: &Request) -> PendingFact {
    let t = r.subtask.as_deref().and_then(|id| st.subtask(id));
    let kind = match r.kind {
        RequestKind::Question => PendingKind::Question,
        RequestKind::Approval => PendingKind::Approval,
        RequestKind::Input => PendingKind::Input,
        RequestKind::Session => PendingKind::Session,
    };
    let who = t.map(|t| t.member.clone()).or_else(|| r.member.clone()).unwrap_or_default();
    let mut o = PendingFact::new(PendingKey::Request { seq: r.seq, kind: r.kind.as_str() }, kind, Some(r.seq), true);
    o.subtasks = r.subtask.iter().cloned().collect();
    o.members = vec![if who.is_empty() { "lead".into() } else { who.clone() }];
    o.who = who;
    o.ts = Some(r.ts);
    o.decision = r.key.clone();
    if let Some(t) = t {
        o.subtask_title = t.title.clone();
    }
    o.recommend = text(&r.d["recommend"]);
    match r.kind {
        RequestKind::Question if r.subtask.is_some() => {
            let q = t.and_then(|t| t.question.as_ref());
            o.options = Value::from(q.map(|q| q.options.clone()).unwrap_or_default());
            o.text = q.map(|q| q.question.clone()).unwrap_or_default();
        }
        RequestKind::Question => {
            o.question = text(&r.d["question"]);
            o.options = Value::from(texts(&r.d["options"]));
        }
        RequestKind::Approval => {
            o.options = r.d["options"].clone();
            o.text = crate::base::text::show_hidden(&text(&r.d["command"]));
            o.approval = Some(super::words::Approval::of(&r.d));
        }
        RequestKind::Input => {
            o.mode = InputMode::of(&r.d);
            o.text = text(&r.d["message"]);
        }
        RequestKind::Session => {}
    }
    if o.text.is_empty() {
        o.text = text(&r.d["reason"]);
    }
    o
}
