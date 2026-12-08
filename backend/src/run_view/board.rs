//! The shared board's facts: what holds work up until someone acts (`open`). The results, handoffs
//! and decisions reach the app as the group's posts (`feed`). Facts only; `words` writes each
//! kind's title in the person's language.
// @project-doc docs/architecture/20261031-frontend.md#event_derivation

use super::{Request, RequestKind, RunState, TaskShown, text, texts, truthy};
use crate::db::Event;
use crate::events::{BoardPostKind, EventKind};
use crate::status::RunStatus;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Which open item a fact is, as text: built from typed parts so two never share an id (a task id
/// holds letters, digits, `-` and `_` only). The person's own items keep the form the inbox
/// remembers a snooze or an ignore by.
enum OpenKey<'a> {
    Request { seq: i64, kind: &'a str },
    Loop(i64),
    LeadStall(i64),
    Conflict(i64),
    Split(&'a str, i64),
    Gap(i64),
    Stall(&'a str, i64),
    Blocker(i64),
    LeadQuestion(&'a str, i64),
    Failed(&'a str),
    Blocked(&'a str),
}

impl OpenKey<'_> {
    fn text(&self) -> String {
        match self {
            OpenKey::Request { seq, kind } => format!("o{seq}{kind}"),
            OpenKey::Loop(seq) => format!("oloop{seq}"),
            OpenKey::LeadStall(seq) => format!("olead{seq}"),
            OpenKey::Conflict(seq) => format!("conflict:{seq}"),
            OpenKey::Split(task, seq) => format!("split:{task}:{seq}"),
            OpenKey::Gap(seq) => format!("gap:{seq}"),
            OpenKey::Stall(task, seq) => format!("stall:{task}:{seq}"),
            OpenKey::Blocker(seq) => format!("blocker:{seq}"),
            OpenKey::LeadQuestion(task, seq) => format!("lead_question:{task}:{seq}"),
            OpenKey::Failed(task) => format!("failed:{task}"),
            OpenKey::Blocked(task) => format!("blocked:{task}"),
        }
    }
}

crate::wire::wire_enum! {
    /// What an open item is. The first six wait on the person; the rest are the lead's to settle.
    pub enum OpenKind {
        /// A collaborator's question passed on, or the lead's own decision (no task).
        Question = "question",
        Approval = "approval",
        Input = "input",
        /// A session whose turn ended, waiting for the person's reply.
        Session = "session",
        /// A Loop changed files in its own copy on its last wake.
        LoopTouched = "loop_touched",
        /// A Loop could not wake.
        LoopFailed = "loop_failed",
        /// The lead may be stuck.
        LeadStall = "lead_stall",
        /// Two tasks, or the lead and a task, edited the same files.
        Conflict = "conflict",
        /// A task, or the lead, edited files another task owns.
        Overstep = "overstep",
        SplitRequest = "split_request",
        /// A finished result disagrees with what its task left in the workspace.
        Trace = "trace",
        Stall = "stall",
        Blocker = "blocker",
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
pub struct OpenFact {
    pub key: String,
    pub kind: OpenKind,
    pub seq: Option<i64>,
    /// When it arrived, for the person's items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ts: Option<i64>,
    /// The person handles it; otherwise the lead does.
    pub you: bool,
    /// What it is, in the person's language (`words`).
    pub title: String,
    /// The line below it: the task it is about, or who handles it.
    pub sub: String,
    /// Its kind in a word or two, for a badge.
    pub label: String,
    /// Answers in one click, where it is a plain choice: an approval's options, a question's.
    pub actions: Vec<QuickAction>,
    pub tasks: Vec<String>,
    pub agents: Vec<String>,
    /// Who asks, for the person's requests: the task's agent, or the agent that asked.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub who: String,
    /// The task it is about, with its title (the person's requests).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub task_title: String,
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
    /// The other task of a conflict, or the dependency a blocked task waits for.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub other: String,
    /// A conflict or an overstep is the lead's own edit.
    pub by_lead: bool,
    /// An approval as the agent put it, which its one-click answers follow (`Words::open_fact`).
    #[serde(skip)]
    pub approval: Option<super::words::Approval>,
}

impl OpenFact {
    fn new(key: OpenKey<'_>, kind: OpenKind, seq: Option<i64>, you: bool) -> OpenFact {
        OpenFact {
            key: key.text(),
            kind,
            seq,
            ts: None,
            you,
            title: String::new(),
            sub: String::new(),
            label: String::new(),
            actions: vec![],
            tasks: vec![],
            agents: vec![],
            who: String::new(),
            task_title: String::new(),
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
        }
    }

    fn about(mut self, tasks: &[&str], agents: &[&str]) -> OpenFact {
        self.tasks = tasks.iter().map(|t| t.to_string()).collect();
        self.agents = agents.iter().map(|a| a.to_string()).collect();
        self
    }

    fn says(mut self, text: impl Into<String>) -> OpenFact {
        self.text = text.into();
        self
    }
}

crate::wire::wire_enum! {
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
    pub kind: Option<super::words::PermissionKind>,
    /// What `POST /api/runs/{id}/actions` takes for it.
    pub body: Value,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct BoardFacts {
    pub open: Vec<OpenFact>,
}

#[derive(Clone, Debug)]
struct Conflict {
    seq: i64,
    task: String,
    other: String,
    paths: Vec<String>,
    owned: bool,
    by_lead: bool,
}

/// What the board keeps while the events go by, besides the run's state.
#[derive(Clone, Default)]
pub(super) struct BoardFold {
    blockers: Vec<(i64, String, String, String)>,
    /// The watchdog's latest report per task, until the agent moves again or a new attempt starts.
    stalls: HashMap<String, (i64, String)>,
    /// The lead's own stall goes to the person: nobody else watches the lead.
    lead_stall: Option<(i64, i64, String)>,
    /// A Loop's last wake: files it changed in its copy, or why it could not wake.
    loop_notice: Option<(i64, i64, OpenKind, String, Vec<String>)>,
    conflicts: Vec<Conflict>,
    /// Collaborator split proposals waiting on the lead's decision.
    splits: HashMap<String, (i64, String)>,
    /// Finished results that disagree with what their task left in the workspace.
    gaps: HashMap<String, (i64, Vec<String>)>,
}

impl BoardFold {
    /// Fold one more event in; `st` is the run's state with it already applied.
    pub(super) fn apply(&mut self, st: &RunState, e: &Event) {
        let null = Value::Null;
        let d = e.data.as_ref().unwrap_or(&null);
        if let Some(task) = &e.task
            && self.stalls.contains_key(task)
            && (st.task(task).is_some_and(|t| t.agent == e.actor) || e.kind() == EventKind::AttemptStarted)
        {
            self.stalls.remove(task);
        }
        // A lead stall has no "resolved" of its own besides the watchdog's: the lead moving again
        // is the resolution.
        if self.lead_stall.is_some() && e.actor == "lead" {
            self.lead_stall = None;
        }
        let task = e.task.clone().unwrap_or_default();
        match e.kind() {
            EventKind::TaskStalled => {
                if e.task.is_some() {
                    if truthy(&d["resolved"]) {
                        self.stalls.remove(&task);
                    } else {
                        self.stalls.insert(task, (e.seq, e.text.clone()));
                    }
                }
            }
            EventKind::LeadStalled => {
                self.lead_stall = (!truthy(&d["resolved"])).then(|| (e.seq, e.ts, e.text.clone()));
            }
            EventKind::LoopWoke => self.loop_notice = None,
            EventKind::LoopTouched => {
                self.loop_notice = Some((e.seq, e.ts, OpenKind::LoopTouched, e.text.clone(), texts(&d["files"])))
            }
            EventKind::LoopFailed => {
                // Why, as the system said it; the entry's title says what happened in the reader's language.
                self.loop_notice = Some((e.seq, e.ts, OpenKind::LoopFailed, text(&d["error"]), vec![]))
            }
            EventKind::TaskConflict => {
                if e.task.is_some() {
                    self.conflicts.push(Conflict {
                        seq: e.seq,
                        task,
                        other: text(&d["other"]),
                        paths: texts(&d["paths"]),
                        owned: truthy(&d["owned"]),
                        by_lead: truthy(&d["byLead"]),
                    });
                }
            }
            EventKind::TaskSplitRequested => {
                let reason = d["reason"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
                if e.task.is_some() {
                    self.splits.insert(task, (e.seq, reason));
                }
            }
            EventKind::BoardPosted => {
                let says = d["text"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
                let kind = BoardPostKind::of(d);
                if kind == BoardPostKind::Blocker {
                    self.blockers.push((e.seq, task, says, e.actor.clone()));
                }
            }
            EventKind::QuestionAnswered => {
                self.splits.remove(&task);
            }
            EventKind::ResultAmended => {
                self.gaps.remove(&task);
            }
            EventKind::TaskSkippedByDecision => {
                self.splits.remove(&task);
            }
            EventKind::TaskReopened => {
                self.gaps.remove(&task);
                self.splits.remove(&task);
            }
            EventKind::TaskSucceeded => {
                self.splits.remove(&task);
                let gaps = texts(&d["traceGaps"]);
                if e.task.is_some() {
                    if gaps.is_empty() {
                        self.gaps.remove(&task);
                    } else {
                        self.gaps.insert(task, (e.seq, gaps));
                    }
                }
            }
            EventKind::UserMessage if e.actor == "lead" => {
                self.splits.remove(&task);
            }
            _ => {}
        }
    }

    /// The board at this point, with `st` the run's state there.
    // @project-doc docs/architecture/20261031-frontend.md#event_derivation
    pub(super) fn facts(&self, st: &RunState) -> BoardFacts {
        let mut open = self.yours(st);
        self.lead_facts(st, &mut open);
        open.sort_by(|a, b| b.you.cmp(&a.you).then(b.seq.unwrap_or(0).cmp(&a.seq.unwrap_or(0))));
        BoardFacts { open }
    }

    /// What waits on the person: the requests, a Loop's last wake that changed files or failed,
    /// and a lead that may be stuck.
    pub(super) fn yours(&self, st: &RunState) -> Vec<OpenFact> {
        let mut open: Vec<OpenFact> = st.inbox.iter().map(|r| request_fact(st, r)).collect();
        if let Some((seq, ts, kind, says, files)) = &self.loop_notice {
            let mut o = OpenFact::new(OpenKey::Loop(*seq), *kind, Some(*seq), true).about(&[], &["lead"]).says(says);
            o.lines = files.clone();
            o.ts = Some(*ts);
            open.push(o);
        }
        if let Some((seq, ts, says)) = &self.lead_stall
            && st.run.active()
        {
            let mut o = OpenFact::new(OpenKey::LeadStall(*seq), OpenKind::LeadStall, Some(*seq), true);
            o.ts = Some(*ts);
            open.push(o.about(&[], &["lead"]).says(says));
        }
        open
    }

    /// Everything else that holds work up: the lead's to settle, not the person's.
    fn lead_facts(&self, st: &RunState, open: &mut Vec<OpenFact>) {
        let status = |task: &str| st.task(task).map(|t| t.status);
        let agent = |task: &str| st.task(task).map(|t| t.agent.clone()).unwrap_or_default();
        // A shared edit that an overstep already covers is the same fact: keep the overstep.
        let covered = |c: &Conflict| {
            !c.owned
                && self.conflicts.iter().any(|o| {
                    o.owned
                        && o.by_lead == c.by_lead
                        && HashSet::from([&o.task, &o.other]) == HashSet::from([&c.task, &c.other])
                        && c.paths.iter().all(|p| o.paths.contains(p))
                })
        };
        for c in self.conflicts.iter().filter(|c| !covered(c)) {
            let kind = if c.owned { OpenKind::Overstep } else { OpenKind::Conflict };
            let fact = if c.by_lead {
                if status(&c.task).is_none_or(TaskShown::is_ended) {
                    continue;
                }
                OpenFact::new(OpenKey::Conflict(c.seq), kind, Some(c.seq), false)
                    .about(&[&c.task], &[&agent(&c.task), "lead"])
            } else {
                let running = |t: &str| status(t) == Some(TaskShown::Running);
                if !(if c.owned { running(&c.task) } else { running(&c.task) || running(&c.other) }) {
                    continue;
                }
                OpenFact::new(OpenKey::Conflict(c.seq), kind, Some(c.seq), false)
                    .about(&[&c.task, &c.other], &[&agent(&c.task), &agent(&c.other), "lead"])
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
        for (task, seq, says) in by_seq(&self.splits) {
            if status(&task).is_none_or(TaskShown::is_ended) {
                continue;
            }
            let o = OpenFact::new(OpenKey::Split(&task, seq), OpenKind::SplitRequest, Some(seq), false);
            open.push(o.about(&[&task], &[&agent(&task), "lead"]).says(says));
        }
        // Until the lead redoes or corrects the task, or the run is handed over.
        if !(st.run.is_done() || st.run.status == Some(RunStatus::Cancelled)) {
            let mut gaps: Vec<_> = self.gaps.iter().collect();
            gaps.sort_by_key(|(_, (seq, _))| *seq);
            for (task, (seq, lines)) in gaps {
                if status(task) != Some(TaskShown::Succeeded) {
                    continue;
                }
                let mut o = OpenFact::new(OpenKey::Gap(*seq), OpenKind::Trace, Some(*seq), false)
                    .about(&[task], &[&agent(task), "lead"]);
                o.lines = lines.clone();
                open.push(o);
            }
        }
        for (task, seq, says) in by_seq(&self.stalls) {
            if status(&task) != Some(TaskShown::Running) {
                continue;
            }
            let o = OpenFact::new(OpenKey::Stall(&task, seq), OpenKind::Stall, Some(seq), false);
            open.push(o.about(&[&task], &[&agent(&task), "lead"]).says(says));
        }
        for (seq, task, says, actor) in &self.blockers {
            if status(task).is_some_and(TaskShown::is_ended) {
                continue;
            }
            let o = OpenFact::new(OpenKey::Blocker(*seq), OpenKind::Blocker, Some(*seq), false);
            open.push(o.about(&[task], &[actor, "lead"]).says(says));
        }
        for t in st.tasks.iter().filter(|t| t.status == TaskShown::WaitingInput) {
            let Some(q) = t.question.as_ref().filter(|q| q.answer.is_none()) else { continue };
            if st.inbox.iter().any(|r| r.kind != RequestKind::Session && r.key == q.key) {
                continue;
            }
            let o = OpenFact::new(OpenKey::LeadQuestion(&t.id, q.seq), OpenKind::LeadQuestion, Some(q.seq), false);
            open.push(o.about(&[&t.id], &[&t.agent, "lead"]).says(&q.question));
        }
        for t in st.tasks.iter().filter(|t| matches!(t.status, TaskShown::Failed | TaskShown::VerificationFailed)) {
            let seq = t.attempts.last().map(|a| a.seq);
            let mut o = OpenFact::new(OpenKey::Failed(&t.id), OpenKind::Failed, seq, false)
                .about(&[&t.id], &[&t.agent, "lead"])
                .says(&t.error);
            o.lines = t.verification_failures.clone();
            open.push(o);
        }
        for t in st.tasks.iter().filter(|t| t.status == TaskShown::Blocked) {
            let mut o = OpenFact::new(OpenKey::Blocked(&t.id), OpenKind::Blocked, None, false)
                .about(&[&t.blocked_by, &t.id], &[&t.agent, "lead"]);
            o.other = t.blocked_by.clone();
            open.push(o);
        }
    }
}

/// A request of the person's, as an open fact: who asks, what, and the answers one click gives.
fn request_fact(st: &RunState, r: &Request) -> OpenFact {
    let t = r.task.as_deref().and_then(|id| st.task(id));
    let kind = match r.kind {
        RequestKind::Question => OpenKind::Question,
        RequestKind::Approval => OpenKind::Approval,
        RequestKind::Input => OpenKind::Input,
        RequestKind::Session => OpenKind::Session,
    };
    let who = t.map(|t| t.agent.clone()).or_else(|| r.agent.clone()).unwrap_or_default();
    let mut o = OpenFact::new(OpenKey::Request { seq: r.seq, kind: r.kind.as_str() }, kind, Some(r.seq), true);
    o.tasks = r.task.iter().cloned().collect();
    o.agents = vec![if who.is_empty() { "lead".into() } else { who.clone() }];
    o.who = who;
    o.ts = Some(r.ts);
    o.decision = r.key.clone();
    if let Some(t) = t {
        o.task_title = t.title.clone();
    }
    o.recommend = text(&r.d["recommend"]);
    match r.kind {
        RequestKind::Question if r.task.is_some() => {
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
            o.text = crate::text::show_hidden(&text(&r.d["command"]));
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
