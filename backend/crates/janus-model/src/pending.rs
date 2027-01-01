//! What holds a record's work up until someone acts (an open item, `PendingFact`), with the
//! answers one click gives (`QuickAction`); how an approval request reads as the agent put it
//! (`Approval`); a session Janus paused the run over (`PauseCause`) and who has a record paused
//! (`LoggedPause`); and what a record asks of the person now (`RecordAsks`). The view works them
//! out from the events (`janus_view`); the inbox, goal runs, the Loops and the steward read them.

use crate::json::{list, text, truthy};
use crate::session::first_asked::FirstAsked;
use crate::session::permission::PermissionKind;
use crate::session::plan_answer::PlanAnswer;
use janus_base::lang::Lang;
use janus_base::text::{clip, show_hidden};
use janus_base::tr;
use serde::Serialize;
use serde_json::Value;

janus_base::wire_enum! {
    /// What an open item is. Those up to `SeatWait` wait on the person; the rest are the lead's to
    /// settle.
    pub enum PendingKind {
        /// A collaborator's question passed on, or the lead's own decision (no subtask).
        Question = "question",
        Approval = "approval",
        Input = "input",
        /// An Agent is out of quota and its members stopped (`quota.ran_out`): on which Agent they
        /// go on.
        Quota = "quota",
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

/// Why a goal run's lead, out of its turn, needs the person to go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeadStop {
    /// They took its session over, and it waits for their word.
    Held,
    /// Nobody is at work and nothing starts by itself.
    Idle,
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
    /// Its items: files, trace gaps.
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
    /// The Agent out of quota, who stopped and which Agents they can go on on; none for the other
    /// kinds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quota: Option<QuotaAsk>,
    /// Who has a question or an approval before the person does (`Request::first`).
    #[serde(skip)]
    pub first: Option<FirstAsked>,
    /// Why it came back to the person from who had it first (`question.returned`'s data).
    #[serde(skip)]
    pub returned: Value,
    /// Why the lead waits for the person, for its own session's item; none for the other kinds.
    #[serde(skip)]
    pub lead_stop: Option<LeadStop>,
    /// An approval as the agent put it, which its one-click answers follow (`Words::pending_fact`).
    #[serde(skip)]
    pub approval: Option<Approval>,
    /// What the event that raised it says, for the kinds worded from its data (`Words::pending_fact`):
    /// how long the lead was quiet or what it repeated, how long a run or a session waited.
    #[serde(skip)]
    pub data: Value,
}

impl PendingFact {
    pub fn new(key: String, kind: PendingKind, seq: Option<i64>, you: bool) -> PendingFact {
        PendingFact {
            key,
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
            quota: None,
            first: None,
            returned: Value::Null,
            lead_stop: None,
            approval: None,
            data: Value::Null,
        }
    }

    pub fn about(mut self, subtasks: &[&str], members: &[&str]) -> PendingFact {
        self.subtasks = subtasks.iter().map(|t| t.to_string()).collect();
        self.members = members.iter().map(|a| a.to_string()).collect();
        self
    }

    pub fn says(mut self, text: impl Into<String>) -> PendingFact {
        self.text = text.into();
        self
    }
}

/// An Agent out of quota, as the person is asked about it.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaAsk {
    pub agent: AgentName,
    /// What it did to the record: who stopped, who goes on.
    pub line: String,
    /// Beside "I dealt with it": what counts as that.
    pub note: String,
    /// What the button that stays on this Agent says.
    pub go_on: String,
    /// Who stopped, by name.
    pub members: Vec<String>,
    /// The Agents they can go on on, the likeliest first.
    pub choices: Vec<QuotaChoice>,
    /// The one of them to suggest; empty when there is none.
    pub suggested: String,
    /// Until when the Agent said, as it refused, that it has no quota; empty when it did not.
    pub resets: String,
}

/// An Agent the members of one out of quota can go on on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaChoice {
    pub agent: String,
    pub name: String,
    /// It is of the same kind: another account, the models and the settings are the same.
    pub same_kind: bool,
    /// What changes for them, in words.
    pub line: String,
    /// What the button that goes on on it says.
    pub go_on: String,
}

/// An Agent by its id and name.
#[derive(Clone, Debug, Default, Serialize)]
pub struct AgentName {
    pub id: String,
    pub name: String,
}

janus_base::wire_enum! {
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
    pub kind: Option<PermissionKind>,
    /// What an answer to a plan does; none for any other request.
    #[serde(skip)]
    pub plan: Option<PlanAnswer>,
    /// What `POST /api/runs/{id}/actions` takes for it.
    pub body: Value,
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

/// Who has a record paused, as its log replays it: the person, or Janus itself over the sessions
/// that broke off again (`PauseCause`). A pause the run moved on from (delivered, then a message)
/// or that a continue ended does not hold. It outlives a restart; whether the person paused a run
/// since the service started is the service's memory (`GoalRuns::paused`).
#[derive(Clone, Debug, PartialEq)]
pub enum LoggedPause {
    Person,
    Janus(Vec<PauseCause>),
}

/// How much of an approval's command, and of each side of an edit it asks about, an agent that decides
/// it reads.
const COMMAND_READ: usize = 4000;
const CHANGE_READ: usize = 2000;

/// The command a call's input ran, as one line: its `command`, a list of words or a string.
pub fn command_text(input: &Value) -> Option<String> {
    match &input["command"] {
        Value::Array(parts) => Some(parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" ")),
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// An approval request as the agent put it (`approval.requested`): the call's title, and what
/// the agent says of the request itself in AIR's `_meta.jetbrains.air.permission` (a title, a
/// description, and whether refusing is the answer it suggests). Everything an agent wrote that
/// the person reads has its hidden characters spelled out (`text::show_hidden`).
#[derive(Clone, Debug)]
pub struct Approval {
    /// AIR's title, or else the call's.
    pub title: String,
    pub description: String,
    /// What it would do: the command whole and exactly as the agent wrote it (`runs`), or else what the log
    /// kept of the call's input, a path say.
    pub command: String,
    pub runs: bool,
    pub deny_first: bool,
    /// The command, a path or an edit holds a character that does not show (`text::has_hidden`).
    pub hidden: bool,
    /// The plan it hands over, whole, when that is what it asks about.
    pub plan: Option<String>,
}

impl Approval {
    pub fn of(d: &Value) -> Approval {
        let air = &d["meta"]["jetbrains"]["air"]["permission"];
        let title = if truthy(&air["title"]) { text(&air["title"]) } else { text(&d["title"]) };
        let mut seen = vec![text(&d["command"]), text(&d["title"]), title.clone(), d["rawInput"].to_string()];
        let runs = command_text(&d["rawInput"]);
        for c in list(&d["content"]).iter().filter(|c| c["type"] == "diff") {
            seen.extend([text(&c["path"]), text(&c["oldText"]), text(&c["newText"])]);
        }
        Approval {
            title: show_hidden(&title),
            description: show_hidden(&text(&air["description"])),
            // The event's own `command` is cut to a line's length.
            command: show_hidden(&runs.clone().unwrap_or_else(|| text(&d["command"]))),
            runs: runs.is_some(),
            deny_first: air["defaultToNo"] == true,
            hidden: seen.iter().any(|s| janus_base::text::has_hidden(s)),
            plan: d["plan"]["text"].as_str().map(show_hidden),
        }
    }

    /// The request whole, as an agent that decides it reads it: its title, what the agent says of it,
    /// the command and what it changes.
    pub fn as_read(&self, d: &Value, l: Lang) -> String {
        let mut said = vec![self.title(l)];
        said.extend(Some(self.description.clone()).filter(|s| !s.is_empty()));
        let command = clip(&self.command, COMMAND_READ);
        said.extend(Some(command).filter(|c| !c.is_empty() && !said.contains(c)));
        said.extend(self.plan.clone());
        for c in list(&d["content"]).iter().filter(|c| c["type"] == "diff") {
            let path = show_hidden(&text(&c["path"]));
            let part = |key: &str| clip(&show_hidden(&text(&c[key])), CHANGE_READ);
            said.push(match part("oldText") {
                old if old.is_empty() => tr!(l, "写入 {path}：\n{}", "Writes {path}:\n{}", part("newText")),
                old => {
                    tr!(l, "把 {path} 里的\n{old}\n改成\n{}", "In {path}, replaces\n{old}\nwith\n{}", part("newText"))
                }
            });
        }
        said.extend(self.hidden_note(l));
        said.join("\n")
    }

    /// What is said of a request that holds characters that do not show; none of any other.
    pub fn hidden_note(&self, l: Lang) -> Option<String> {
        let note = "其中有看不见的字符（写成 <U+…>），实际执行的可能和看上去的不一样。";
        let en =
            "It holds characters that do not show (written as <U+…>): what runs may differ from what it looks like.";
        self.hidden.then(|| l.pick(note, en).into())
    }

    /// Whether its title is the command itself, which some agents set as code.
    pub fn titled_by_command(&self) -> bool {
        let title = self.title.trim();
        let code = title.strip_prefix('`').and_then(|t| t.strip_suffix('`')).map(str::trim);
        self.runs && [Some(title), code].contains(&Some(self.command.trim()))
    }

    /// Its title, or a plain one when the agent gave none.
    pub fn title(&self, l: Lang) -> String {
        if self.plan.is_some() {
            return l.pick("动手前的计划", "The plan before it starts").into();
        }
        if self.title.is_empty() { l.pick("执行操作", "Perform an operation").into() } else { self.title.clone() }
    }
}

/// What a record asks of the person now, worded, as the inbox reads it: what waits on them, and
/// the latest delivery's data (`run.delivered`).
#[derive(Clone, Debug, Default)]
pub struct RecordAsks {
    pub pending: Vec<PendingFact>,
    pub delivered: Option<Value>,
}
