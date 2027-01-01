//! What each event of a conversation says in one line, in the person's language: a section's
//! divider, a note from Janus, a message in a bubble with how it went in, a submitted result, a
//! request, a tool call's verb and what it worked on. The rows (`turns`) say where an event goes;
//! this says what it reads, so no client words an event itself.

use super::acts::{self, purpose_of};
use super::asked::AskedFold;
use super::outcome::{self, Found, Submitted};
use super::output::{self, Tail};
use super::sessions::broke_off_after_delivery;
use super::state::Published;
use super::words::{Given, Words, approver, known_failure};
use super::{RunState, goal_title, image_paths, list, text, texts, truthy, visible_text};
use janus_agents::kinds::AgentKind;
use janus_agents::plan_mode;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::pill::{Pill, Tone};
use janus_base::text::{Clock, clip, duration, joined_zh, opening, short_sha};
use janus_base::tr;
use janus_library::employee::Face;
use janus_model::dispatch::{HandedBack, HandedWhy};
use janus_model::employee::hue::Hue;
use janus_model::loops::WakeReason;
use janus_model::record::Actor;
use janus_model::record::crew::CrewChanged;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::{AfterRestart, RecordStatus, RunOrigin};
use janus_model::record::{RecordKind, SoloKind};
use janus_model::session::compaction::{Compaction, CompactionState};
use janus_model::session::delivery::{Delivery, PromptChannel};
use janus_model::session::message::{MsgView, UpstreamChange, Work};
use janus_model::shown::{Act, Asked, Body, Brought, Span, fill};
use janus_model::tools::CalledTool;
use janus_model::worktrees::{PlaceWhy, Placed};
use janus_session::acp::updates::StopReason;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// One event as its conversation shows it. A reply has none: it is the agent's own text.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Line {
    /// A section's opening line: the run, a chat, a consolidation, a Loop's wake.
    Divider {
        text: String,
        /// The line below it: where a chat works.
        #[serde(skip_serializing_if = "Option::is_none")]
        sub: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        git: Option<String>,
        /// The goal's images.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        images: Vec<String>,
    },
    /// An attempt's header, its Git facts and the label of the first prompt Janus sent it.
    Attempt {
        title: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        git: Option<String>,
        prompt_label: String,
    },
    /// A note from Janus in the flow.
    Note {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        tone: Option<Tone>,
    },
    /// What Janus sent the agent: its name and a hint; the prompt itself is the event's.
    Prompt {
        label: String,
        hint: String,
    },
    /// Messages to the agent, each in a bubble with how it went in.
    Bubbles {
        items: Vec<Bubble>,
    },
    /// Something done to work, a question or an issue that is there already.
    Act(Act),
    /// A question, an approval or a form: who asks whom, and what became of it. While it waits for the
    /// person (`Asked::you`), the request's own card answers it.
    Asked(Asked),
    /// A result handed in.
    Submitted(Submitted),
    /// What a critique found.
    Found(Found),
    /// Work brought to a branch.
    Merged(Brought),
    Tool(ToolLine),
    /// Work the agent handed to an agent of its own.
    Subagent(super::subagents::SubagentLine),
    /// The agent's thinking, folded to how long it thought (`想了 12 秒`); the thinking itself is
    /// its own text.
    Thought {
        label: String,
    },
    /// Digital employees a chat proposed (`employees.proposed`), new ones and changes to saved ones,
    /// as a card in the conversation: who they are, and whether the person still has them to save
    /// (`state`) or what became of them (`status`, with those created and those changed).
    Proposal {
        proposal: i64,
        title: String,
        employees: Vec<ProposedLine>,
        state: ProposalState,
        #[serde(skip_serializing_if = "String::is_empty")]
        status: String,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        created: Vec<CreatedEmployee>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        updated: Vec<CreatedEmployee>,
    },
    /// A page an agent published.
    Artifact(ArtifactLine),
    /// Work the chat dispatched, as its card: record `id`, whose state is `Page::dispatched`'s.
    Dispatched {
        id: String,
    },
    /// What came of record `id`, which the chat dispatched: folded to `line`, opened to `text`.
    HandedBack {
        id: String,
        people: Vec<Face>,
        who: String,
        title: String,
        line: String,
        text: String,
        /// What it asks before it goes on, whose card says all of it.
        #[serde(skip_serializing_if = "Option::is_none")]
        asked: Option<Asked>,
    },
}

/// A version of an artifact an agent published (`artifact.published`), as a card in the
/// conversation: what it is, its files, and whether a newer version came since (`newest`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactLine {
    pub artifact: String,
    pub version: u32,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Its version, file count and size, in one line.
    pub meta: String,
    /// The artifact's newest version, which the card opens, and says so when it is not this one.
    pub newest: u32,
    /// What became of this version: empty while it is the newest.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
}

/// One proposed employee on its card, by its number in the proposal (`n`); the instructions are
/// read with the proposal (`GET /api/chats/{id}/proposal`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposedLine {
    pub n: String,
    pub name: String,
    pub duty: String,
    pub group: String,
    pub hue: Hue,
    pub lead: bool,
    /// A change to a saved digital employee, not a new one.
    pub change: bool,
}

/// An employee made or changed from a proposal.
#[derive(Clone, Debug, Serialize)]
pub struct CreatedEmployee {
    pub id: String,
    pub name: String,
}

/// Where a proposal stands: still to be acted on, created from, declined, or replaced by a newer
/// one before the person acted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProposalState {
    Open,
    Created,
    Declined,
    Replaced,
}

/// A message to the agent in its bubble.
#[derive(Clone, Debug, Serialize)]
pub struct Bubble {
    /// Its words, without the lines that name its images.
    pub text: String,
    pub images: Vec<String>,
    /// How it went in: queued, cut into the turn, left for the next session.
    pub via: String,
    /// Cut into the turn running: drawn apart, its `via` above it.
    pub insert: bool,
    /// Who it is from when that is not the person: the chat or the Loop that dispatched this record, the steward,
    /// or the run's lead.
    pub by: Option<SentBy>,
}

/// Which of the two dispatched a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sender {
    Chat,
    Loop,
}

/// Over what a chat, a Loop, the steward or a run's lead said in a record, there and on that record's page.
#[derive(Clone, Debug, Default, Serialize)]
pub struct SentBy {
    /// 「项目主控派给求伯君」.
    pub line: String,
    /// The chat's digital employee, or the lead; nobody for a Loop or the steward.
    pub people: Vec<Face>,
    /// The person's own words, when the steward passed them on; empty otherwise.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// It is the chat the page goes back to (`Page::from`).
    pub back: bool,
}

/// Who dispatched a record, or speaks there for the person.
#[derive(Clone, Debug)]
pub enum Speaker {
    /// A chat's digital employee, a run's lead or the steward, whose words are said to someone; `back`: `SentBy::back`.
    Named { name: String, people: Vec<Face>, back: bool },
    /// A Loop, or one that is deleted: the same is over whatever they said.
    Line(SentBy),
}

impl Speaker {
    fn steward(l: Lang) -> Speaker {
        Speaker::Named { name: l.pick("管家", "Your steward").into(), people: vec![], back: false }
    }

    /// The run's own lead, to one of its collaborators.
    fn lead(w: &Words) -> Speaker {
        Speaker::Named { name: w.lang.pick("负责人", "The lead").into(), people: vec![w.face("lead")], back: false }
    }

    /// Over what they say to `to`: as they hand the work out (「项目主控派给求伯君」), else since
    /// (「项目主控告诉求伯君」).
    fn says(&self, hands_out: bool, to: &str, l: Lang) -> SentBy {
        let (name, people, back) = match self {
            Speaker::Line(by) => return by.clone(),
            Speaker::Named { name, people, back } => (name, people.clone(), *back),
        };
        let (zh, en) = if hands_out { ("派给", "to") } else { ("告诉", "told") };
        let line = match l {
            Lang::Zh => joined_zh(&[name, zh, to]),
            Lang::En => format!("{name} {en} {to}"),
        };
        SentBy { line, people, back, ..SentBy::default() }
    }
}

/// A tool call in one line.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolLine {
    /// One of Janus's own tools: the line is all there is to read of it, what went in and came back
    /// being the agent's.
    pub board: bool,
    /// What it does, `正在运行` while it runs, `要运行` while it waits to be approved, and what it worked on.
    pub verb: String,
    pub what: String,
    /// `what` is a command or a file name, set in monospace.
    pub mono: bool,
    pub state: CallState,
    /// How it ended, or that it is waiting, in a word (`失败`, `已取消`, `等待返回`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<Pill>,
    /// The first line of what came back, once it did.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub summary: String,
    /// `改了 2 个文件`; one is named by the line itself.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub files: String,
    /// `等你审批`, `等项目主控审批` while the agent waits for someone to approve this call.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub asks: String,
    /// What the opened call leaves out of its whole input or output (`data.full`), one line each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cut: Vec<String>,
    /// The SF Symbol before the line, for the call's kind (`icon`).
    pub icon: &'static str,
    /// `用时 42 秒`, for a command, and any other call that took longer than `SLOW`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub took: String,
    /// The end of what a command wrote, under its line; its newest frame has it while it runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail: Option<Tail>,
    /// Since when a command still out has been running, for a clock on its line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<i64>,
    /// What the agent said a command is for (`data.about`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// The files the call named, to open from its line.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub open: Vec<CallFile>,
    /// While it runs: the conversation whose live preview holds its newest frame (`subtask:T1`,
    /// `member:m1`, the keys of the stream's `previews`). None while it waits to be approved: its frames
    /// say it runs.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub preview: String,
}

/// A file a call named: where it is, and how its line names it (inside the working directory relative
/// to it, else from the person's home), with the line it pointed at.
#[derive(Clone, Debug, Serialize)]
pub struct CallFile {
    pub path: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
}

/// A call that ran at least this long (ms) says how long.
const SLOW: i64 = 10_000;

/// The SF Symbol of a call of ACP kind `kind`; an MCP call's is the extension's.
pub fn icon(kind: &str, mcp: bool) -> &'static str {
    if mcp {
        return "puzzlepiece.extension";
    }
    match kind {
        "read" => "doc.text",
        "edit" => "pencil",
        "delete" => "trash",
        "move" => "arrow.right.doc.on.clipboard",
        "search" => "magnifyingglass",
        "execute" => "terminal",
        "think" => "brain",
        "fetch" => "globe",
        "switch_mode" => "arrow.triangle.2.circlepath",
        _ => "wrench.and.screwdriver",
    }
}

janus_base::wire_enum! {
    /// Where a tool call stands.
    pub enum CallState {
        /// Started and not back yet, and no newer frame of it either.
        Waiting = "waiting",
        Running = "running",
        Done = "done",
        Failed = "failed",
        /// Stopped with its turn before it came back.
        Cancelled = "cancelled",
    }
}

impl CallState {
    /// The state of call `e` (`tool.started`, or its record) with data `d`.
    fn of(e: &Event, d: &Value) -> CallState {
        use janus_model::tools::CallEnd;
        match (e.kind(), d["status"].as_str().and_then(CallEnd::parse)) {
            (EventKind::ToolStarted, _) if truthy(&d["live"]) => CallState::Running,
            (EventKind::ToolStarted, _) => CallState::Waiting,
            (_, Some(CallEnd::Failed)) => CallState::Failed,
            (_, Some(CallEnd::Cancelled)) => CallState::Cancelled,
            (_, Some(CallEnd::Completed | CallEnd::Background) | None) => CallState::Done,
        }
    }

    fn running(self) -> bool {
        matches!(self, CallState::Waiting | CallState::Running)
    }

    /// How the call ended in a word, with its command's exit code when that was not 0.
    fn badge(self, exit: Option<i64>, l: Lang) -> Option<Pill> {
        let code = exit.filter(|c| *c != 0);
        let (text, tone) = match (self, code) {
            (CallState::Waiting, _) => (l.pick("等待返回", "Waiting for result").into(), Tone::Blue),
            (CallState::Failed, Some(n)) => (tr!(l, "失败 · 退出码 {n}", "Failed · exit code {n}"), Tone::Red),
            (CallState::Failed, None) => (l.pick("失败", "Failed").into(), Tone::Red),
            (CallState::Cancelled, _) => (l.pick("已取消", "Cancelled").into(), Tone::Gray),
            (CallState::Done, Some(n)) => (tr!(l, "退出码 {n}", "Exit code {n}"), Tone::Amber),
            (CallState::Running | CallState::Done, _) => return None,
        };
        Some(Pill { text, tone })
    }
}

/// How far a tool call is, as its verb says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// It waits for someone to approve it: nothing of it has run.
    Asks,
    /// It was not approved, or the turn was stopped before it was: nothing of it ever ran.
    Never,
    Running,
    Over,
}

/// What a tool call does, in a word, for its kind.
fn verb(kind: &str, stage: Stage, l: Lang) -> &'static str {
    let [asks, never, now, over] = match kind {
        "execute" => {
            [("要运行", "Wants to run"), ("没有运行", "Did not run"), ("正在运行", "Running"), ("运行", "Ran")]
        }
        "read" => [("要读", "Wants to read"), ("没有读", "Did not read"), ("正在读", "Reading"), ("读", "Read")],
        "edit" => [("要改", "Wants to edit"), ("没有改", "Did not edit"), ("正在改", "Editing"), ("改", "Edited")],
        "delete" => [
            ("要删除", "Wants to delete"),
            ("没有删除", "Did not delete"),
            ("正在删除", "Deleting"),
            ("删除", "Delete"),
        ],
        "move" => {
            [("要移动", "Wants to move"), ("没有移动", "Did not move"), ("正在移动", "Moving"), ("移动", "Moved")]
        }
        "search" => [
            ("要搜索", "Wants to search"),
            ("没有搜索", "Did not search"),
            ("正在搜索", "Searching"),
            ("搜索", "Searched"),
        ],
        "fetch" => {
            [("要获取", "Wants to fetch"), ("没有获取", "Did not fetch"), ("正在获取", "Fetching"), ("获取", "Fetched")]
        }
        "think" => [("思考", "Think"), ("思考", "Think"), ("正在思考", "Thinking"), ("思考", "Thought")],
        _ => return "",
    };
    let (zh, en) = match stage {
        Stage::Asks => asks,
        Stage::Never => never,
        Stage::Running => now,
        Stage::Over => over,
    };
    l.pick(zh, en)
}

/// Paths inside the working directory `workdir` written relative to it, as the agent's own interface shows
/// them.
pub fn in_workdir(t: &str, workdir: &str) -> String {
    if workdir.is_empty() {
        return t.to_string();
    }
    janus_base::paths::spellings(workdir).iter().fold(t.to_string(), |t, root| t.replace(root, ""))
}

/// A call in one line: a verb for its kind and what it worked on, the command itself for a
/// command and the file's name for a file. An unknown kind reads as its own title.
pub fn label(kind: &str, input: &str, title: &str, stage: Stage, workdir: &str, l: Lang) -> (String, String, bool) {
    let v = verb(kind, stage, l).to_string();
    let path = in_workdir(input, workdir);
    match kind {
        "execute" => {
            let command = super::command::typed(input);
            (v, command.split('\n').next().unwrap_or_default().to_string(), true)
        }
        "read" | "edit" | "delete" | "move" => {
            // A plain path names the file; anything else (a range, a pattern) reads as titled.
            if !path.contains(' ') && !path.is_empty() {
                (v, path.rsplit(std::path::is_separator).next().unwrap_or(&path).to_string(), true)
            } else {
                (v, title.to_string(), false)
            }
        }
        "search" | "fetch" => (v, if input.is_empty() { title.to_string() } else { input.to_string() }, false),
        "think" => (v, String::new(), false),
        _ => (String::new(), if title.is_empty() { input.to_string() } else { title.to_string() }, false),
    }
}

/// The mark and the colour of an event noted in one line: the page's colour, and a glyph for its
/// icon.
fn mark(kind: EventKind) -> (&'static str, Option<Tone>) {
    use EventKind as K;
    let icon = match kind {
        K::RunCreated => "✦",
        K::RunCancelled | K::RunRoundStopped | K::WorkStopped => "■",
        K::RunPaused | K::QuotaRanOut => "Ⅱ",
        K::RunResumed | K::QuotaSettled => "▶",
        K::SubtaskReady => "▸",
        K::SubtaskAssigned | K::WorkDispatched => "↗",
        K::AttemptStarted => "▶",
        K::AttemptFailed => "✕",
        K::SubtaskRetryScheduled => "↻",
        K::SubtaskReopened => "↺",
        K::ResultSubmitted => "⇪",
        K::SubtaskSucceeded => "✓",
        K::OutputCreated => "▤",
        K::ContextHandoff => "⇄",
        K::QuestionAsked => "?",
        K::QuestionEscalated | K::QuestionReturned => "⇡",
        K::QuestionAnswered => "✎",
        K::AnswerDelivered => "↩",
        K::ApprovalRequested => "⚑",
        K::InputRequested => "✎",
        K::InputAnswered => "↩",
        K::ApprovalGranted => "✓",
        K::ApprovalDenied => "✕",
        K::RunDelivered => "★",
        K::RunMerged | K::WorkMerged => "✓",
        K::SubtaskFailed => "✕",
        K::SubtaskBlocked => "⊘",
        K::SubtaskUnblocked => "↺",
        K::SubtaskSkippedByDecision => "→",
        K::CritiqueOpened => "↗",
        K::IssueRaised => "⚠",
        K::IssueResolved => "✓",
        K::IssueSentBack => "↺",
        K::IssueReworked | K::IssueRequired => "✎",
        K::RunFailed | K::LeadFailed => "✕",
        K::RunInterrupted => "■",
        K::MemberStatus => "·",
        K::ToolCall | K::ToolStarted | K::BackgroundStarted | K::BackgroundEnded => "⌘",
        K::ToolCompleted => "✓",
        K::SessionPrompt => "→",
        K::ResultAmended => "✎",
        K::RunRecovered => "↻",
        K::MessageRouted | K::SessionMoved | K::SessionReplaced | K::LoopHandedOver | K::LoopRetuned => "↪",
        K::DecisionWithdrawn => "↩",
        K::MemberMessage => "❝",
        K::UserMessage => "✎",
        K::MessageDelivered => "↪",
        K::SessionParked | K::SessionRetrying | K::SessionCompaction => "◌",
        K::SessionTakenOver => "✋",
        K::SessionHandedBack => "↻",
        K::SessionInterrupted => "‖",
        K::SubtaskConflict => "⚠",
        K::LeadStalled | K::SubtaskStalled => "⏳",
        K::SubtaskSplitRequested => "✂",
        _ => "·",
    };
    (icon, super::page::event_tone(kind))
}

/// What one run's conversations need to word their events.
pub(super) struct Ctx<'a> {
    pub st: &'a RunState,
    pub words: &'a Words,
    /// The run's events in its conversations, by seq.
    pub events: &'a HashMap<i64, Event>,
    pub asked: &'a AskedFold,
    /// The seqs of those that stand by themselves, not among a turn's calls.
    pub own: &'a HashSet<i64>,
    /// Now, in the reader's zone, for 「今天 …」.
    pub clock: Clock,
    /// The record's sessions are open: what one of them is at goes on.
    pub live: bool,
    /// Only these events get a line (the session the client shows); all without.
    pub only: Option<&'a HashSet<i64>>,
}

/// Every event of the run's conversations in one line, by seq.
pub(super) fn lines(c: &Ctx<'_>) -> BTreeMap<i64, Line> {
    let mut seqs: Vec<&i64> = c.events.keys().collect();
    seqs.sort();
    let mut woke: Option<i64> = None;
    let mut out = BTreeMap::new();
    for s in seqs {
        let e = &c.events[s];
        if c.only.is_none_or(|k| k.contains(s))
            && let Some(line) = line(c, e, woke)
        {
            out.insert(e.seq, line);
        }
        if e.kind() == EventKind::LoopWoke {
            woke = Some(e.ts);
        }
    }
    out
}

fn note(text: String, tone: Option<Tone>) -> Option<Line> {
    Some(Line::Note { text, tone })
}

/// Where the agent made room in its context: a line across the conversation, with why it did not below. One
/// its session no longer works on, and that never said how it ended (Janus was stopped in it), was cut short.
fn compaction_line(c: &Ctx<'_>, e: &Event, said: Compaction) -> Line {
    let over = said.state == CompactionState::InProgress && !(c.live && c.st.is_compacting(e));
    let said = if over { Compaction::new(CompactionState::Cancelled) } else { said };
    Line::Divider { text: said.text(c.words.lang), sub: said.why(c.words.lang), git: None, images: vec![] }
}

/// Event `e` in one line; `woke` is when the Loop's last wake before it started.
fn line(c: &Ctx<'_>, e: &Event, woke: Option<i64>) -> Option<Line> {
    let null = Value::Null;
    let d = e.data.as_ref().unwrap_or(&null);
    let w = c.words;
    let l = w.lang;
    let and = w.and();
    let st = c.st;
    let kind = e.kind();
    let when = |ms: i64| c.clock.date_time(ms, l);
    match kind {
        EventKind::AttemptStarted => attempt_line(c, e, d),
        EventKind::RunCreated => created_line(c, e, d),
        EventKind::RunInProject => {
            let (name, at) = (text(&d["project"]["name"]), when(e.ts));
            let folder = super::docs::tilde(&text(&d["workdir"]));
            let files = match list(&d["files"]).len() {
                0 => String::new(),
                n => tr!(l, "，{n} 个文件一起搬了过来", "; {n} files moved with it"),
            };
            Some(Line::Divider {
                text: tr!(l, "放进项目「{name}」 · {at}", "Put in the project “{name}” · {at}"),
                sub: Some(match copy_line(d, l) {
                    Some(copy) => {
                        tr!(l, "从这里起在副本里改：{copy}{files}", "Works in a copy from here on: {copy}{files}")
                    }
                    None if w.dispatches => tr!(
                        l,
                        "从这里起在 {folder} 里看，不改；要改的派出去{files}",
                        "Looks in {folder} from here on, changes nothing; what needs changing is dispatched{files}"
                    ),
                    None => tr!(
                        l,
                        "从这里起在 {folder} 里直接改，不另建副本{files}",
                        "Works in {folder} itself from here on, no copy{files}"
                    ),
                }),
                git: None,
                images: vec![],
            })
        }
        EventKind::RunCrew => {
            let at = when(e.ts);
            let name = |m: &Value| text(&m["name"]);
            let (lead, others): (Vec<&Value>, Vec<&Value>) =
                list(&d["members"]).iter().partition(|m| truthy(&m["lead"]));
            let lead = lead.first().map(|m| name(m)).unwrap_or_default();
            let others = others.into_iter().map(name).collect::<Vec<_>>().join(and);
            Some(Line::Divider {
                text: tr!(l, "拉人进来 · {at}", "Others brought in · {at}"),
                sub: Some(if truthy(&d["kept"]) {
                    tr!(
                        l,
                        "{} · 前面的对话都保留",
                        "{} · everything said so far stays",
                        l.pick(
                            &joined_zh(&[&lead, "接着当负责人，和", &others, "一起做完"]),
                            &format!("{lead} goes on as the lead, with {others}")
                        )
                    )
                } else {
                    tr!(
                        l,
                        "{} · 它读前面最近的对话",
                        "{} · it reads the last things said above",
                        l.pick(
                            &joined_zh(&[&lead, "当负责人，和", &others, "一起做完"]),
                            &format!("{lead} leads, with {others}")
                        )
                    )
                }),
                git: None,
                images: vec![],
            })
        }
        EventKind::RunCrewChanged => {
            let changed = CrewChanged::deserialize(d).ok()?;
            let (at, what) = (when(e.ts), changed.what(l));
            // Before the run started, its lead plans with everyone there from the first.
            let waited = st.run.status == Some(RecordStatus::Queued) || e.ts < st.run.start;
            let then = match changed.joined.is_empty() || waited {
                true => String::new(),
                false => l.pick(" · 负责人会把新人排进来", " · the lead will bring the new people in").into(),
            };
            Some(Line::Divider {
                text: tr!(l, "队伍改了 · {at}", "The team changed · {at}"),
                sub: Some(format!("{what}{then}")),
                git: None,
                images: vec![],
            })
        }
        EventKind::MemberMessage => None,
        // The title is the lists' and the page's, not something said in the conversation.
        EventKind::RunRenamed => None,
        EventKind::MemberThought => Some(Line::Thought { label: thought_label(d["ms"].as_i64(), l) }),
        // A session option switched, written from its data in the reader's language.
        EventKind::SessionControl => {
            let failed = truthy(&d["failed"]);
            let (id, value) = control_names(c, e, d);
            let said = if failed {
                let why = text(&d["error"]);
                // Written before the reason was kept apart: as it was written.
                if why.is_empty() {
                    e.text.clone()
                } else {
                    tr!(l, "切换{id}没有成功：{why}", "Couldn't switch {id}: {why}")
                }
            } else if d["by"] != "user" {
                tr!(l, "模式切换为 {value}", "Mode switched to {value}")
            } else if d["via"] == "mode" {
                tr!(l, "你把模式切换为 {value}", "You switched the mode to {value}")
            } else {
                tr!(l, "你把{id}切换为 {value}", "You set {id} to {value}")
            };
            let kind = AgentKind::parse(&c.words.kind(&e.actor)).filter(|_| !failed);
            let said = match kind.and_then(|k| plan_mode::note(k, &d["value"], l)) {
                Some(more) => tr!(l, "{said}。{more}", "{said}. {more}"),
                None => said,
            };
            note(format!("{} {said}", if failed { "⚠" } else { "↺" }), failed.then_some(Tone::Amber))
        }
        EventKind::SessionPrompt => prompt_line(c, d),
        // A notice beside the work, from the agent in its own words or from Janus (a chat's first
        // message that could not be sent); its severity sets the colour.
        EventKind::SessionNotice => {
            let (icon, tone) = match d["severity"].as_str() {
                Some("warning") => ("⚠", Some(Tone::Amber)),
                Some("error") => ("✕", Some(Tone::Red)),
                _ => ("ⓘ", Some(Tone::Gray)),
            };
            let title = text(&d["title"]);
            let said = match d["description"].as_str().filter(|t| !t.is_empty()) {
                Some(more) => format!("{title} · {more}"),
                None => title,
            };
            note(format!("{icon} {said}"), tone)
        }
        EventKind::SessionCompaction => Compaction::deserialize(d).ok().map(|said| compaction_line(c, e, said)),
        // The agent ended its turn short of done: what happened, and what the person can do.
        EventKind::TurnStopped => {
            let said = match d["reason"].as_str().and_then(StopReason::parse) {
                Some(StopReason::MaxTokens) => l.pick(
                    "回复到了长度上限，停在半截 · 可以让它接着写",
                    "The reply hit its length limit and stopped midway · You can ask it to go on",
                ),
                Some(StopReason::MaxTurnRequests) => l.pick(
                    "这一轮的步数到了上限，Agent 停下了 · 可以让它接着做",
                    "This turn hit its step limit and the Agent stopped · You can ask it to go on",
                ),
                Some(StopReason::Refusal) => l.pick(
                    "Agent 拒绝了这个请求 · 可以换个说法，或者新开一个会话",
                    "The Agent refused this request · Try rewording it, or start a new session",
                ),
                None => return None,
            };
            note(format!("⚠ {said}"), Some(Tone::Amber))
        }
        EventKind::QuestionAsked
        | EventKind::QuestionEscalated
        | EventKind::ApprovalRequested
        | EventKind::InputRequested => c.asked.at(e.seq, st, w).map(Line::Asked),
        // The lead edited files after handing out subtasks: it only manages from then on.
        EventKind::LeadEdited => {
            let paths = texts(&d["paths"]).join(and);
            note(
                tr!(l, "⚠ 派出子任务后改了文件：{paths}", "⚠ Edited files after handing out subtasks: {paths}"),
                Some(Tone::Amber),
            )
        }
        EventKind::LeadRouted => {
            let tool = text(&d["tool"]);
            note(
                tr!(
                    l,
                    "⚠ 派出子任务后调用了资源库工具 {tool}",
                    "⚠ Called the library tool {tool} after handing out subtasks"
                ),
                Some(Tone::Amber),
            )
        }
        EventKind::ContextHandoff => {
            let from = if d["from"].is_string() { text(&d["from"]) } else { e.text.clone() };
            note(
                tr!(
                    l,
                    "⇄ 上游子任务 {from} 的结果已带入本次子任务",
                    "⇄ Results from upstream subtask {from} were included in this subtask"
                ),
                None,
            )
        }
        EventKind::BoardPosted => Some(Line::Act(acts::posted(e, l))),
        EventKind::ResultSubmitted => Some(Line::Submitted(Submitted::of(e, d, w))),
        EventKind::WorkMerged => {
            let id = text(&d["id"]);
            let work = w.dispatched.get(&id).map(|g| Span::record(&g.title, &id, g.owner));
            outcome::brought(e, d, work.into_iter().collect(), false, w).map(Line::Merged)
        }
        EventKind::SubtaskConflict => conflict_line(c, e, d),
        EventKind::UserMessage => {
            let m = st.msgs.iter().find(|m| d["id"] == m.id.as_str());
            if m.is_some_and(|m| st.left_out(m)) {
                return None;
            }
            if let Some(back) = m.filter(|m| st.shown_as_it_came(m)).and_then(|m| m.handed.as_ref()) {
                return Some(handed_line(c, back));
            }
            let via = match super::delivery_of(d) {
                Some(Delivery::Steer) => l.pick("插话 · 已插进这一轮", "Steered into this turn"),
                Some(Delivery::Queued) => l.pick("排队 · 这一轮结束后发送", "Queued · Sends after this turn"),
                Some(Delivery::Prompt) => l.pick("作为新一轮发送", "Sent as a new turn"),
                Some(Delivery::Next) => l.pick("留言 · 下次会话带给它", "Note · Delivered at its next session"),
                Some(Delivery::Pending | Delivery::Interrupt) | None => "",
            };
            let images = image_paths(d);
            Some(Line::Bubbles { items: vec![bubble(&text(&d["text"]), images, via.into(), false)] })
        }
        EventKind::MessageRouted => routed_line(c, d),
        EventKind::MessageDelivered if !d["ids"].is_null() => delivered_line(c, d),
        EventKind::MessageDelivered => {
            let (icon, tone) = mark(kind);
            note(format!("{icon} {}", e.text), tone)
        }
        // One line in the conversation; each criterion is a click away (and on the subtask page).
        EventKind::WorkDispatched => Some(Line::Dispatched { id: text(&d["id"]) }),
        EventKind::EmployeesProposed => Some(proposal(e, d, st, w)),
        EventKind::ArtifactPublished => Some(Line::Artifact(artifact(&Published::of(e, d), st, l))),
        // What Janus said in the reader's language; an agent's own words as it wrote them.
        EventKind::MemberStatus => {
            let said = w.lead_said(e, st);
            note(format!("◌ {said}"), Some(Tone::Amber))
        }
        // A Loop's wake: when it started and why, then when it ended and when the next one is.
        EventKind::LoopWoke => woke_line(c, e, d),
        // What came of work a Loop dispatched: it wakes for it, or has it at its next wake.
        EventKind::LoopDispatchEnded => HandedBack::deserialize(d).ok().map(|back| handed_line(c, &back)),
        EventKind::LoopSlept => slept_line(c, e, d, woke),
        EventKind::LoopFailed => {
            let why = text(&d["error"]);
            note(
                format!("⚠ {} · {}", when(e.ts), tr!(l, "值班没能开工：{why}", "The Loop couldn't start: {why}")),
                Some(Tone::Amber),
            )
        }
        // What it means and what to do, as the notice over the composer said while it stood.
        _ if kind == EventKind::RunFailed || broke_off_after_delivery(e, d) => {
            let (icon, tone) = mark(kind);
            let restarted = kind == EventKind::LeadFailed && AfterRestart::of(d).is_some();
            let why = if restarted { w.cut_off() } else { w.failure(&text(&d["error"]), "") };
            note(format!("{icon} {}", why.line()), tone)
        }
        EventKind::ToolCall | EventKind::ToolStarted | EventKind::ToolCompleted if purpose_of(e).is_some() => {
            acts::line(e, st, w, c.own.contains(&e.seq)).or_else(|| Some(Line::Tool(tool(c, e, d))))
        }
        EventKind::ToolCall | EventKind::ToolStarted | EventKind::ToolCompleted => Some(Line::Tool(tool(c, e, d))),
        EventKind::BackgroundEnded => Some(Line::Tool(super::background::ended(tool(c, e, d), d, l))),
        EventKind::SubagentSpawned => {
            super::subagents::first_hand(e).then(|| Line::Subagent(super::subagents::line(e, st, c.asked, w)))
        }
        // A library skill the agent read, among its calls.
        EventKind::SkillUsed => {
            let name = text(&d["skill"]);
            note(tr!(l, "用了 Skill：{name}", "Used skill: {name}"), Some(Tone::Gray))
        }
        _ => {
            let (icon, tone) = if super::page::quiet(e) { ("·", None) } else { mark(kind) };
            // Stopped by someone else than the person there, it says who itself.
            if let Some(stopped) = janus_model::record::said::stopped(e, l) {
                return note(format!("{icon} {stopped}"), tone);
            }
            let (who, said) = (w.name(&e.actor), janus_model::record::said::said(e, l));
            note(tr!(l, "{icon} {who}：{said}", "{icon} {who}: {said}"), tone)
        }
    }
}

/// An attempt starting: its title, with its Agent and model.
fn attempt_line(c: &Ctx<'_>, e: &Event, d: &Value) -> Option<Line> {
    let l = c.words.lang;
    let n = super::aside::section_note(e, l);
    let prefix = e.subtask.as_ref().map(|t| format!("{t} · ")).unwrap_or_default();
    let attempt = e.attempt.unwrap_or(0);
    let agent = text(&d["agentName"]);
    let model = text(&d["config"]["model"]);
    let model = if model.is_empty() { String::new() } else { format!(" · {model}") };
    let note = n.as_ref().map(|n| n.note.clone()).unwrap_or_default();
    Some(Line::Attempt {
        title: tr!(
            l,
            "{prefix}尝试 {attempt} · {agent}{model}{note}",
            "{prefix}Attempt {attempt} · {agent}{model}{note}"
        ),
        git: n.and_then(|n| n.git),
        prompt_label: l.pick("Janus 发出的子任务提示", "Subtask prompt from Janus").into(),
    })
}

/// What the copy a chat works in was made from, by the event that says it; none without a copy.
fn copy_line(d: &Value, l: Lang) -> Option<String> {
    let copy = d["worktree"].as_object()?;
    let base = short_sha(d["baseRef"].as_str().unwrap_or_default());
    let from = match copy.get("branch").and_then(Value::as_str) {
        Some(b) => tr!(l, "从 {b} 切出副本", "A copy made from {b}"),
        None => tr!(l, "从提交 {base} 切出副本", "A copy made from commit {base}"),
    };
    let count = |key: &str| copy.get(key).map_or(0, |v| list(v).len());
    let (n, left_out) = (count("carried"), count("leftOut"));
    let why = Placed::deserialize(&d["place"]).ok().map(|p| p.why);
    let mut said = match n {
        0 if why == Some(PlaceWhy::Dispatched) => {
            tr!(l, "{from}，没带你没提交的内容", "{from}, without what you have not committed")
        }
        0 => from,
        1 => tr!(l, "{from}，带上了 1 个没提交的文件", "{from}, with 1 uncommitted file"),
        _ => tr!(l, "{from}，带上了 {n} 个没提交的文件", "{from}, with {n} uncommitted files"),
    };
    if left_out > 0 {
        said += &tr!(
            l,
            "；{left_out} 个没带（各自是另一个仓库），还在你的文件夹里",
            "; {left_out} left in your folder (each is a repository of its own)"
        );
    }
    Some(said)
}

/// The divider a run opens with: a chat, a memory consolidation or a goal.
fn created_line(c: &Ctx<'_>, e: &Event, d: &Value) -> Option<Line> {
    let l = c.words.lang;
    let st = c.st;
    let when = |ms: i64| c.clock.date_time(ms, l);
    match RecordKind::parse(&text(&d["kind"])) {
        Some(RecordKind::Solo(SoloKind::Chat)) => {
            let with = if d["agent"].is_object() { &d["agent"] } else { &d["employee"] };
            let name = text(&with["name"]);
            let at = when(e.ts);
            let workdir = super::docs::tilde(&text(&d["workdir"]));
            let project = d["project"].is_object();
            Some(Line::Divider {
                text: tr!(l, "对话 · {name} · {at}", "Chat · {name} · {at}"),
                sub: Some(if let Some(copy) = copy_line(d, l) {
                    copy
                } else if project && c.words.dispatches {
                    tr!(
                        l,
                        "在 {workdir} 里看，不改；要改的派出去 · 删对话不影响这个文件夹",
                        "Looks in {workdir}, changes nothing; what needs changing is dispatched · deleting the chat leaves the folder as it is"
                    )
                } else if project {
                    tr!(
                        l,
                        "在 {workdir} 里直接改，不另建副本 · 删对话不影响这个文件夹",
                        "Works in {workdir} itself, no copy · deleting the chat leaves the folder as it is"
                    )
                } else {
                    tr!(
                        l,
                        "工作目录 {workdir} · 对话专用，删对话时一起删",
                        "Working directory {workdir} · just for this chat, deleted with it"
                    )
                }),
                git: None,
                images: vec![],
            })
        }
        Some(RecordKind::Solo(SoloKind::Consolidation)) => {
            let at = when(e.ts);
            Some(Line::Divider {
                text: tr!(l, "整理项目记忆 · {at}", "Consolidate project memory · {at}"),
                sub: None,
                git: None,
                images: vec![],
            })
        }
        _ => {
            let title = goal_title(&st.run.goal);
            Some(Line::Divider {
                text: tr!(l, "目标 · {title}", "Goal · {title}"),
                sub: None,
                git: super::aside::section_note(e, l).and_then(|n| n.git),
                images: image_paths(d),
            })
        }
    }
}

/// What Janus sent a session, named by its channel.
fn prompt_line(c: &Ctx<'_>, d: &Value) -> Option<Line> {
    let l = c.words.lang;
    let st = c.st;
    let via = if text(&d["via"]) == "developer" {
        l.pick("开发者指令", "Developer Instructions")
    } else {
        l.pick("系统提示", "System Prompt")
    };
    // 「关于你」: what it was made of, from the record.
    if PromptChannel::of(d) == Some(PromptChannel::AboutYou) {
        let (n, left) = (d["items"].as_u64().unwrap_or(0), d["leftOut"].as_u64().unwrap_or(0));
        let mut hint = tr!(
            l,
            "Wiki「我」页的做事的方式和偏好，{n} 条",
            "Ways of working and preferences from your wiki page, {n} items"
        );
        if left > 0 {
            hint.push_str(&tr!(l, "，放不下的 {left} 条没带", "; {left} more did not fit"));
        }
        let commit = janus_base::text::short_sha(d["commit"].as_str().unwrap_or_default());
        if !commit.is_empty() {
            hint.push_str(&tr!(l, "（提交 {commit}）", " (commit {commit})"));
        }
        hint.push_str(l.pick("。本次目标和你说的话优先。", ". The goal and what you say come first."));
        return Some(Line::Prompt { label: tr!(l, "关于你 · {via}", "About you · {via}"), hint });
    }
    let run_kind = st.run.kind;
    let (label, hint) = match PromptChannel::of(d) {
        Some(PromptChannel::Instructions) => (
            tr!(l, "数字员工的指令 · {via}", "Digital Employee Instructions · {via}"),
            l.pick(
                "数字员工的指令 + Agent 的自定义提示词。一对一对话只带这一份。",
                "The digital employee's instructions plus the Agent's custom prompt. A one-on-one chat gets only this.",
            ),
        ),
        Some(PromptChannel::Collaboration) => match run_kind {
            RecordKind::Solo(SoloKind::Loop) => (
                tr!(l, "值班的工作方式 · {via}", "How a Loop works · {via}"),
                l.pick(
                    "值班守则：不亲自改文件，要改的派给 Agent 或团队，做完由它核对，按提示判断能不能合并，拿不准才问你；附带共享资料。",
                    "Loop rules: never edits files itself, hands what needs changing to an Agent or a team, checks what comes back and judges by your prompt whether to merge it, asks you only when unsure; plus shared context.",
                ),
            ),
            RecordKind::Solo(SoloKind::Consolidation) => (
                tr!(l, "怎么整理项目记忆 · {via}", "How to consolidate project memory · {via}"),
                l.pick(
                    "只动记忆：合并重复的、改正过时的、删掉没用的；附带全部记忆的索引。",
                    "Memories only: merge duplicates, correct what is outdated, remove what is of no use; with the index of every memory.",
                ),
            ),
            RecordKind::Solo(SoloKind::Chat) => (
                tr!(l, "项目带给它的 · {via}", "What the Project Gives It · {via}"),
                l.pick(
                    "这个项目的共享资料和项目记忆，谁在这里做事都带着；在副本里做时，还有怎么合并回去。",
                    "This project's shared context and memory, given to whoever works here; in a copy, also how its changes are merged back.",
                ),
            ),
            RecordKind::Goal => (
                tr!(l, "团队协作说明 · {via}", "Team Collaboration · {via}"),
                l.pick(
                    "团队任务专属：分工、看板、派工和挑错规则。",
                    "Team runs only: employees, the board, dispatching, and how work is critiqued.",
                ),
            ),
        },
        Some(PromptChannel::History) => (
            tr!(l, "之前的对话 · {via}", "Earlier Conversation · {via}"),
            l.pick(
                "重开对话时带上最近的聊天，接着聊。",
                "When a chat reopens, recent messages come along so it picks up where it left off.",
            ),
        ),
        other => {
            let label = match other {
                Some(PromptChannel::Goal) => l.pick("目标提示", "Goal Prompt"),
                Some(PromptChannel::Followup) => l.pick("继续提示", "Resume Prompt"),
                Some(PromptChannel::Fix) => l.pick(
                    "提醒交结果 · 这一轮结束了还没交",
                    "Reminded to hand in · the turn ended without a result",
                ),
                Some(PromptChannel::Board) if d["monitor"] == true => l.pick(
                    "看板推送 · 写进负责人用 Monitor 盯的文件",
                    "Board Update · Written to the File the Lead Watches with Monitor",
                ),
                Some(PromptChannel::Board) => l.pick(
                    "看板推送 · 插入正在进行的这一轮",
                    "Board Update · Steered into the Active Turn",
                ),
                Some(PromptChannel::GoalCheck) => l.pick(
                    "目标确认 · 负责人停了，但目标还没完成",
                    "Goal check · The lead stopped, but the goal isn't done",
                ),
                Some(PromptChannel::Resume) => l.pick(
                    "恢复会话 · 从中断处接着推进目标",
                    "Session Restored · Continuing the Goal Where It Stopped",
                ),
                Some(PromptChannel::Crew) => l.pick(
                    "接着当负责人 · 队伍是谁、怎么协作",
                    "Goes On as the Lead · Who Is on the Team and How They Work",
                ),
                _ => l.pick("Janus 提示", "Janus Prompt"),
            };
            (label.to_string(), l.pick("Janus 发给 Agent", "Sent by Janus"))
        }
    };
    Some(Line::Prompt { label, hint: hint.into() })
}

/// Two subtasks changing the same files, or one changing another's.
fn conflict_line(c: &Ctx<'_>, e: &Event, d: &Value) -> Option<Line> {
    let l = c.words.lang;
    let and = c.words.and();
    let subtask = e.subtask.clone().unwrap_or_default();
    let other = text(&d["other"]);
    let paths = texts(&d["paths"]).join(and);
    note(
        if truthy(&d["owned"]) {
            tr!(
                l,
                "⚠ 越界：{subtask} 改了 {other} 负责的 {paths}。已提醒 {subtask} 不要再改，并告诉负责人",
                "⚠ {subtask} edited {paths}, which belongs to {other}. Janus asked {subtask} to stop editing these files and notified the lead."
            )
        } else {
            tr!(
                l,
                "⚠ {subtask} 和 {other} 同时在改 {paths}。已提醒双方先读最新内容，并告诉负责人",
                "⚠ {subtask} and {other} are both editing {paths}. Janus asked both to read the latest contents first and notified the lead."
            )
        },
        Some(Tone::Amber),
    )
}

/// A message the person or the lead sent, as it went in.
fn routed_line(c: &Ctx<'_>, d: &Value) -> Option<Line> {
    let l = c.words.lang;
    let st = c.st;
    if let Some(told) = upstream_line(c, &[text(&d["id"])]) {
        return Some(told);
    }
    let m = st.msgs.iter().find(|m| m.id == text(&d["id"])).filter(|m| !st.left_out(m))?;
    if let Some(back) = &m.handed {
        return (!st.shown_as_it_came(m)).then(|| handed_line(c, back));
    }
    let item = if super::delivery_of(d) == Some(Delivery::Steer) {
        let who = l.pick("插话", "Steer");
        let state = if m.delivered_seq.is_some() {
            l.pick("Agent 已读到", "Seen by the Agent")
        } else if truthy(&d["unconfirmed"]) {
            // No answer from the agent in time: it may have the message; Janus does not send it again.
            l.pick(
                "没等到 Agent 确认，可能已经读到了；没生效的话再发一次",
                "The Agent didn't confirm it and may have read it; if it had no effect, send it again",
            )
        } else {
            l.pick("插话 · 已插进这一轮，做完手头这步就会读到", "Steered into this turn · read after the current step")
        };
        bubble(m.shown(), m.images.clone(), taken_back(m, l).unwrap_or(format!("{who} · {state}")), true)
    } else {
        let via = || l.pick("作为新一轮发送", "Sent as a new turn").to_string();
        bubble(m.shown(), m.images.clone(), taken_back(m, l).unwrap_or_else(via), false)
    };
    Some(Line::Bubbles { items: vec![said_by(item, m, c)] })
}

/// What Janus told a collaborator of the work its own builds on, when that is all that messages `ids` say.
fn upstream_line(c: &Ctx<'_>, ids: &[String]) -> Option<Line> {
    let l = c.words.lang;
    let [id] = ids else { return None };
    let m = c.st.msgs.iter().find(|m| m.id == *id)?;
    let up = c.st.of_upstream(m)?;
    let work = [Span::subtask(&up.subtask)];
    Some(Line::Act(match up.change {
        UpstreamChange::Reworked => Act::new(
            "arrow.counterclockwise",
            fill(
                l.pick(
                    "Janus 告诉它：上游「{}」正在返工，结果可能会变",
                    "Janus told it: upstream “{}” is being reworked and may change",
                ),
                &work,
            ),
        ),
        UpstreamChange::Amended => {
            let line =
                l.pick("Janus 告诉它：上游「{}」的结论改了", "Janus told it: upstream “{}”'s conclusion was revised");
            let act = Act::new("pencil", fill(line, &work));
            // It opens to the whole even when that is short: beside the group there is little room on the line.
            match c.st.revisions.get(id) {
                Some(now) => act.saying(now, l).body(Body::Text { text: now.trim().into() }),
                None => act,
            }
        }
    }))
}

/// What came of work the chat dispatched, as the person reads it.
fn handed_line(c: &Ctx<'_>, back: &HandedBack) -> Line {
    let w = c.words;
    let l = w.lang;
    let (who, title) = (&back.who, &back.title);
    let given = w.dispatched.get(&back.id);
    let known = |g: &Given| known_failure(&back.said, &g.agent, l).filter(|_| back.why == HandedWhy::Failed);
    let said = given.and_then(known).map_or_else(|| opening(&back.said), |p| p.title);
    let line = match back.why {
        HandedWhy::Done => {
            let done = tr!(l, "{}「{title}」", "{} handed back “{title}”", l.pick(&joined_zh(&[who, "交回"]), who));
            if said.is_empty() { done } else { tr!(l, "{done}：{said}", "{done}: {said}") }
        }
        HandedWhy::Asked => tr!(l, "{}：{said}", "{} asks: {said}", l.pick(&joined_zh(&[who, "问"]), who)),
        HandedWhy::Stopped => tr!(l, "「{title}」停下了", "“{title}” was stopped"),
        HandedWhy::Failed if said.is_empty() => tr!(l, "「{title}」中断了", "“{title}” broke off"),
        HandedWhy::Failed => tr!(l, "「{title}」中断了：{said}", "“{title}” broke off: {said}"),
        HandedWhy::OutOfQuota => tr!(l, "「{title}」的额度用完了", "“{title}” is out of quota"),
    };
    let request = back.key.as_ref().filter(|_| back.why == HandedWhy::Asked).map(|key| (back.id.clone(), key.clone()));
    let asked = request.and_then(|r| {
        let mut asked = w.asked.get(&r)?.clone();
        // The line of the answer below has it.
        if !asked.note.is_empty() && c.events.values().any(|e| super::acts::answers(e, &r, w)) {
            asked.note.clear();
        }
        Some(asked)
    });
    Line::HandedBack {
        id: back.id.clone(),
        people: given.map(|g| g.people.clone()).unwrap_or_default(),
        who: who.clone(),
        title: title.clone(),
        line,
        text: back.said.clone(),
        asked,
    }
}

/// Messages delivered together, each as it went in.
fn delivered_line(c: &Ctx<'_>, d: &Value) -> Option<Line> {
    let l = c.words.lang;
    let st = c.st;
    // Each piece of work that came back, and each word of Janus's, is delivered apart (`told_apart`).
    let ids = texts(&d["ids"]);
    if let Some(m) = st.msgs.iter().find(|m| ids.contains(&m.id) && m.handed.is_some()) {
        return m.handed.as_ref().filter(|_| !st.shown_as_it_came(m)).map(|back| handed_line(c, back));
    }
    if let Some(told) = upstream_line(c, &ids) {
        return Some(told);
    }
    let items: Vec<Bubble> = ids
        .iter()
        .filter_map(|id| st.msgs.iter().find(|m| &m.id == id))
        .filter(|m| m.delivery != Delivery::Steer && !st.left_out(m))
        .map(|m| {
            let how = match m.delivery {
                Delivery::Next => l.pick("留言 · 这次会话开始时已带上", "Note · Delivered when this session started"),
                Delivery::Interrupt => {
                    l.pick("插话 · 打断上一轮后立刻送达", "Interrupted the previous turn and delivered")
                }
                _ => l.pick("排队 · 这一轮结束后发送", "Queued · Sends after this turn"),
            };
            let b = bubble(m.shown(), m.images.clone(), taken_back(m, l).unwrap_or_else(|| how.into()), false);
            said_by(b, m, c)
        })
        .collect();
    (!items.is_empty()).then_some(Line::Bubbles { items })
}

/// A Loop's wake: when it started and why.
fn woke_line(c: &Ctx<'_>, e: &Event, d: &Value) -> Option<Line> {
    let l = c.words.lang;
    let when = |ms: i64| c.clock.date_time(ms, l);
    let n = d["n"].as_i64().unwrap_or(0);
    let at = when(e.ts);
    let reason = text(&d["reason"]);
    let why = WakeReason::parse(&reason).map_or(reason, |r| r.words(l).into());
    Some(Line::Divider {
        text: tr!(l, "第 {n} 次开工 · {at} · {why}", "Wake {n} · {at} · {why}"),
        sub: None,
        git: None,
        images: vec![],
    })
}

/// A Loop's wake ending, and when the next one is; `woke` is when it started.
fn slept_line(c: &Ctx<'_>, e: &Event, d: &Value, woke: Option<i64>) -> Option<Line> {
    let l = c.words.lang;
    let when = |ms: i64| c.clock.date_time_within(ms, l);
    let next = match d["until"].as_i64() {
        Some(t) => {
            let at = when(t);
            if text(&d["reason"]) == "self" {
                tr!(l, "下次开工：{at}（它约的）", "next wake: {at} (it asked)")
            } else {
                tr!(l, "下次开工：{at}", "next wake: {at}")
            }
        }
        None => l.pick("下次等你叫它", "next when you call it").into(),
    };
    let at = when(e.ts);
    note(
        match woke {
            Some(start) => {
                let took = duration(e.ts - start, l);
                tr!(l, "○ {at} 收工（{took}）· {next}", "○ Ended {at} ({took}) · {next}")
            }
            None => tr!(l, "○ {at} 收工 · {next}", "○ Ended {at} · {next}"),
        },
        None,
    )
}

/// The control switched in `e` and the choice it switched to, by the names the session's latest
/// controls before it give them (`session.controls`), else by their ids. In Chinese the control's
/// name comes padded where it meets Latin letters (`你把 model 切换为`, `你把模型切换为`).
fn control_names(c: &Ctx<'_>, e: &Event, d: &Value) -> (String, String) {
    let l = c.words.lang;
    let id = text(&d["id"]);
    let value = d["value"].as_str().map_or_else(|| d["value"].to_string(), str::to_owned);
    let offered = c
        .events
        .values()
        .filter(|x| {
            x.kind() == EventKind::SessionControls && x.seq < e.seq && x.actor == e.actor && x.subtask == e.subtask
        })
        .max_by_key(|x| x.seq);
    let (name, value) = offered
        .and_then(|x| super::aside::control_names(x.data.as_ref()?, &id, &text(&d["via"]), &value, l))
        .unwrap_or((id, value));
    if l != Lang::Zh {
        return (name, value);
    }
    let latin = |ch: Option<char>| ch.is_some_and(|ch| ch.is_ascii_alphanumeric());
    let before = if latin(name.chars().next()) { " " } else { "" };
    let after = if latin(name.chars().last()) { " " } else { "" };
    (format!("{before}{name}{after}"), value)
}

/// A thought's folded line: how long the agent thought, when Janus timed it.
fn thought_label(ms: Option<i64>, l: Lang) -> String {
    match ms {
        Some(ms) if ms >= 1000 => tr!(l, "想了 {}", "Thought for {}", duration(ms, l)),
        Some(_) => l.pick("想了一下", "Thought briefly").into(),
        None => l.pick("思考", "Thought").into(),
    }
}

/// What a bubble says under a message the person took back, in place of how it went in: that the files the agent
/// changed for it stay as they are, when it changed any.
fn taken_back(m: &MsgView, l: Lang) -> Option<String> {
    m.retracted?;
    Some(match m.work == Work::Changed {
        true => {
            l.pick("已撤回，Agent 改过的文件没有还原", "Taken back · files the Agent changed were not restored").into()
        }
        false => l.pick("已撤回", "Taken back").into(),
    })
}

fn bubble(t: &str, images: Vec<String>, via: String, insert: bool) -> Bubble {
    let text = if images.is_empty() { t.to_string() } else { visible_text(t) };
    Bubble { text, images, via, insert, by: None }
}

impl SentBy {
    /// Over what the Loop called `title` says, first and later.
    pub(super) fn of_loop(title: &str, l: Lang) -> SentBy {
        SentBy {
            line: tr!(l, "来自值班「{title}」", "From the Loop “{title}”"), back: true, ..SentBy::default()
        }
    }

    /// Over what a Loop or a chat said that is deleted now; `title`: the Loop's, where its message has it.
    pub(super) fn deleted(who: Sender, title: Option<&str>, l: Lang) -> SentBy {
        let line = match (who, title) {
            (Sender::Loop, Some(title)) => tr!(l, "来自已删除的值班「{title}」", "From the deleted Loop “{title}”"),
            (Sender::Loop, None) => l.pick("来自已删除的值班", "From a deleted Loop").into(),
            (Sender::Chat, _) => l.pick("来自已删除的对话", "From a deleted chat").into(),
        };
        SentBy { line, ..SentBy::default() }
    }

    /// Over the goal of a run, when the person is not who put it on the queue: a chat dispatched to an Agent goes
    /// on for a goal of the person's own once they bring others in.
    pub(super) fn of_goal(st: &RunState, w: &Words) -> Option<SentBy> {
        let to = w.works.as_ref()?;
        match st.run.goal_from? {
            RunOrigin::User => None,
            RunOrigin::Steward => {
                let words = st.run.passed.as_ref().map(|p| p.words.clone()).unwrap_or_default();
                Some(SentBy { words, ..Speaker::steward(w.lang).says(true, to, w.lang) })
            }
            RunOrigin::Loop | RunOrigin::Chat => Some(w.sender.as_ref()?.says(true, to, w.lang)),
        }
    }

    /// Over message `m`, when the person did not say it. The chat or the steward that dispatched a
    /// chat handed the work out with the first thing it said there, to the one it was with until others came in;
    /// a team's goal is in no message.
    pub(super) fn of(m: &MsgView, st: &RunState, w: &Words) -> Option<SentBy> {
        let alone = st.run.brought_in.as_ref().filter(|b| m.seq < b.seq);
        let says = |by: &Speaker| {
            let first = st.msgs.iter().find(|x| x.of_chat || x.of_steward);
            let chat = st.run.kind != RecordKind::Goal || alone.is_some();
            let to = alone.map(|b| &b.was).or(w.works.as_ref())?;
            Some(by.says(chat && first.is_some_and(|x| x.id == m.id), to, w.lang))
        };
        match &m.of_loop {
            Some(title) if w.sender_deleted => Some(SentBy::deleted(Sender::Loop, Some(title), w.lang)),
            Some(title) => Some(SentBy::of_loop(title, w.lang)),
            None if m.of_steward => {
                let words = m.passed.as_ref().map(|p| p.words.clone()).unwrap_or_default();
                says(&Speaker::steward(w.lang)).map(|by| SentBy { words, ..by })
            }
            None if m.by == Actor::Lead => Some(Speaker::lead(w).says(false, &w.name(&m.to), w.lang)),
            None if !m.of_chat => None,
            None => w.sender.as_ref().and_then(says),
        }
    }
}

/// `b`, which holds message `m`, with who said it when that is not the person: how that went in is nothing the
/// person sent and waits for.
fn said_by(b: Bubble, m: &MsgView, c: &Ctx<'_>) -> Bubble {
    match SentBy::of(m, c.st, c.words) {
        Some(by) => Bubble { by: Some(by), via: String::new(), ..b },
        None => b,
    }
}

/// A tool call in one line. Janus's own tools read as what they did on the board.
fn tool(c: &Ctx<'_>, e: &Event, d: &Value) -> ToolLine {
    let l = c.words.lang;
    let workdir = &c.st.run.workdir;
    let name = text(&d["tool"]);
    let state = CallState::of(e, d);
    let running = state.running();
    let output = c.st.run.relative(&text(&d["output"]));
    let (request, stage, input) = how_far(c.st, c.asked, e, running);
    let input = if input.is_empty() { e.text.clone() } else { input };
    // The first line that says something: not a Markdown fence around the output.
    let first =
        output.split('\n').find(|x| !x.trim().starts_with("```") && !x.trim().is_empty()).unwrap_or("").to_string();
    // A file changed in several places is one file.
    let changed = super::turns::changes(e).iter().map(|x| text(&x["path"])).collect::<std::collections::HashSet<_>>();
    let n = changed.len();
    let files = if n > 1 { tr!(l, "改了 {n} 个文件", "Files changed: {n}") } else { String::new() };
    let badge = state.badge(d["exit"].as_i64(), l);
    let asks = request.map(|r| approver(r.first.as_ref(), l)).unwrap_or_default();
    let cut = cut(&d["full"], l);
    let command = name == "execute" && !d["mcp"].is_object();
    let tail = match d["full"]["output"].as_str().or(d["output"].as_str()).filter(|_| command) {
        Some(out) => {
            output::tail(&c.st.run.relative(&input), &c.st.run.relative(out), d["full"]["outputChars"].is_u64(), l)
        }
        None => None,
    };
    let since = (command && stage == Stage::Running).then_some(e.ts);
    let took = match d["ms"].as_i64() {
        Some(ms) if (ms >= SLOW || command) && !running => tr!(l, "用时 {}", "Took {}", duration(ms, l)),
        _ => String::new(),
    };
    let open = list(&d["files"])
        .iter()
        .map(|f| {
            let path = c.st.run.now_at(&text(&f["path"]));
            let inside = Path::new(&path).name_from(Path::new(workdir));
            // The working directory itself has no name in it: it reads by its place.
            let inside = inside.filter(|name| !workdir.is_empty() && !name.is_empty());
            let name = inside.unwrap_or_else(|| super::docs::tilde(&path));
            CallFile { path, name, line: f["line"].as_u64() }
        })
        .collect();
    let preview = match (&e.subtask, running) {
        (_, false) => String::new(),
        _ if request.is_some() => String::new(),
        (Some(t), true) => super::sessions::subtask_key(t),
        (None, true) => super::sessions::member_key(&e.actor),
    };
    if CalledTool::janus_call(&name).is_some() {
        let (what, icon) = acts::label(e, running, c.st, c.words);
        return ToolLine {
            board: true,
            verb: String::new(),
            what,
            mono: false,
            state,
            badge,
            summary: String::new(),
            files,
            asks,
            cut: vec![],
            icon,
            took,
            tail: None,
            since: None,
            about: String::new(),
            open,
            preview,
        };
    }
    let mcp = &d["mcp"];
    let (verb, what, mono) = if mcp.is_object() {
        let at = [text(&mcp["server"]), text(&mcp["tool"])].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>();
        let used = match stage {
            Stage::Asks => ("要用", "Wants to use"),
            Stage::Never => ("没有用", "Did not use"),
            Stage::Running | Stage::Over => ("用", "Used"),
        };
        (l.pick(used.0, used.1).to_string(), at.join(" · "), false)
    } else {
        // Codex titles every change "Editing files": one file changed is named by what changed.
        let only = changed.iter().next().filter(|_| n == 1 && name == "edit");
        match only.and_then(|path| path.rsplit(std::path::is_separator).next()) {
            Some(file) => (verb(&name, stage, l).to_string(), file.to_string(), true),
            None => label(&name, &c.st.run.relative(&input), &e.text, stage, workdir, l),
        }
    };
    let verb = match d["status"].as_str().and_then(janus_model::tools::CallEnd::parse) {
        Some(janus_model::tools::CallEnd::Background) => l.pick("转到后台运行", "Sent to the background").to_string(),
        _ => verb,
    };
    ToolLine {
        board: false,
        verb,
        what,
        mono,
        state,
        badge,
        summary: if running || first.is_empty() || tail.is_some() || n > 0 {
            String::new()
        } else {
            format!("→ {}", clip(&first, 160))
        },
        files,
        asks,
        cut,
        icon: icon(&name, mcp.is_object()),
        took,
        tail,
        since,
        about: text(&d["about"]),
        open,
        preview,
    }
}

/// The approval call `e` waits for, how far it is (`running`: it has not ended), and what it is to work on.
pub(super) fn how_far<'a>(
    st: &'a RunState,
    asked: &AskedFold,
    e: &Event,
    running: bool,
) -> (Option<&'a super::Request>, Stage, String) {
    let input = text(&super::data(e)["input"]);
    match awaits_approval(st, e) {
        // The call may have begun before the agent had written all of what it is to do.
        Some(r) => (Some(r), Stage::Asks, janus_base::text::show_hidden(&text(&r.d["command"]))),
        None if asked.held_back(e) => (None, Stage::Never, input),
        None => (None, if running { Stage::Running } else { Stage::Over }, input),
    }
}

/// The approval the agent that made call `e` waits for: one still open names the call (`toolCallId`),
/// from the same agent in the same subtask.
fn awaits_approval<'a>(st: &'a RunState, e: &Event) -> Option<&'a super::Request> {
    let call = text(&super::data(e)["callId"]);
    st.inbox.iter().filter(|_| !call.is_empty()).find(|r| {
        r.kind == super::RequestKind::Approval
            && r.member.as_deref() == Some(e.actor.as_str())
            && r.subtask == e.subtask
            && text(&r.d["toolCallId"]) == call
    })
}

/// What a call's record (`full`, `session::calls`) left out: the end of a long input, the
/// start of a long output.
fn cut(full: &Value, l: Lang) -> Vec<String> {
    let mut out = vec![];
    let kept = |k: &str| full[k].as_str().map_or(0, |t| t.trim_end_matches('…').chars().count());
    if let Some(m) = full["inputChars"].as_u64() {
        let n = kept("input");
        out.push(tr!(l, "输入只保留了前 {n} 字，共 {m} 字", "Input: only the first {n} of {m} characters are kept"));
    }
    if let Some(m) = full["outputChars"].as_u64() {
        let n = kept("output");
        out.push(tr!(l, "输出只保留了最后 {n} 字，共 {m} 字", "Output: only the last {n} of {m} characters are kept"));
    }
    out
}

/// The card of a published version, in the conversation (`Line::Artifact`) and in the delivery that
/// hands it over (`Changes::reports`) or lists what it leaves unresolved in it (`Page::issues_page`).
pub(super) fn artifact(p: &Published, st: &RunState, l: Lang) -> ArtifactLine {
    let (version, files) = (p.version, p.files);
    let newest = st.newest_version(&p.artifact).max(version);
    let size = janus_base::text::file_size(p.size);
    ArtifactLine {
        artifact: p.artifact.clone(),
        version,
        title: p.title.clone(),
        description: p.description.clone(),
        meta: match (l, files) {
            (Lang::En, 1) => format!("v{version} · 1 file · {size}"),
            _ => tr!(l, "v{version} · {files} 个文件 · {size}", "v{version} · {files} files · {size}"),
        },
        newest,
        status: if newest > version {
            tr!(l, "最新的是 v{newest}，打开看最新版", "The latest is v{newest}, and Open shows it")
        } else {
            String::new()
        },
    }
}

/// The card of the proposal `e` (`Line::Proposal`).
fn proposal(e: &Event, d: &Value, st: &RunState, w: &Words) -> Line {
    let l = w.lang;
    // A change is of someone who has a color; a new one, who has no picture yet, goes by its name.
    fn known_as(e: &Value) -> &str {
        e["changes"].as_str().or(e["name"].as_str()).unwrap_or_default()
    }
    let hues = w.looks.together(list(&d["employees"]).iter().map(|e| (known_as(e), truthy(&e["lead"]))));
    let employees: Vec<ProposedLine> = list(&d["employees"])
        .iter()
        .enumerate()
        .map(|(i, employee)| ProposedLine {
            n: (i + 1).to_string(),
            name: text(&employee["name"]),
            duty: text(&employee["duty"]),
            group: text(&employee["group"]),
            hue: hues[known_as(employee)],
            lead: truthy(&employee["lead"]),
            change: employee["changes"].is_string(),
        })
        .collect();
    let m = employees.iter().filter(|employee| employee.change).count();
    let n = employees.len() - m;
    let saved = |people: &[(String, String)]| -> Vec<CreatedEmployee> {
        people.iter().map(|(id, name)| CreatedEmployee { id: id.clone(), name: name.clone() }).collect()
    };
    let (state, created, updated) = match st.proposals.settled.get(&e.seq) {
        Some(super::Settled::Created { made, updated }) => (ProposalState::Created, saved(made), saved(updated)),
        Some(super::Settled::Declined) => (ProposalState::Declined, vec![], vec![]),
        None if st.proposals.newest == e.seq => (ProposalState::Open, vec![], vec![]),
        None => (ProposalState::Replaced, vec![], vec![]),
    };
    let names = |people: &[CreatedEmployee]| {
        people.iter().map(|employee| employee.name.as_str()).collect::<Vec<_>>().join(w.and())
    };
    let status = match state {
        ProposalState::Open => String::new(),
        ProposalState::Created => {
            let (k, j) = (created.len(), updated.len());
            let mut done = vec![];
            if k > 0 {
                done.push(tr!(l, "已创建 {k} 位：{}", "Created {k}: {}", names(&created)));
            }
            if j > 0 {
                done.push(tr!(l, "已修改 {j} 位：{}", "Changed {j}: {}", names(&updated)));
            }
            done.join(l.pick("；", "; "))
        }
        ProposalState::Declined if m == 0 => l.pick("没有创建这一批", "None of them were created").into(),
        ProposalState::Declined => l.pick("没有保存这一批", "None of them were saved").into(),
        ProposalState::Replaced => l.pick("已被新的一批替换", "Replaced by a newer proposal").into(),
    };
    let title = match (n, m) {
        (n, 0) => tr!(l, "提议了 {n} 位数字员工", "Proposed {n} digital employees"),
        (0, m) => tr!(l, "提议修改 {m} 位数字员工", "Proposed changes to {m} digital employees"),
        (n, m) => {
            tr!(l, "提议了 {n} 位新的数字员工，修改 {m} 位", "Proposed {n} new digital employees and changes to {m}")
        }
    };
    Line::Proposal { proposal: e.seq, title, employees, state, status, created, updated }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Kinds the page draws with one icon read with one glyph in a line, in that icon's colour.
    /// A published artifact is left out, its line being the artifact's card, and so is a subtask let
    /// go after a block: its line reads ↺ where the page draws the quiet dot.
    #[test]
    fn a_line_marks_an_event_as_the_page_does() {
        let mut glyphs: BTreeMap<&str, BTreeMap<&str, Vec<EventKind>>> = BTreeMap::new();
        for &kind in EventKind::ALL {
            let (glyph, tone) = mark(kind);
            let page = super::super::page::event_mark(kind);
            assert_eq!(tone, page.tone, "{kind}");
            if kind != EventKind::ArtifactPublished && kind != EventKind::SubtaskUnblocked {
                glyphs.entry(page.icon).or_default().entry(glyph).or_default().push(kind);
            }
        }
        for (icon, by_glyph) in &glyphs {
            assert_eq!(by_glyph.len(), 1, "{icon}: {by_glyph:?}");
        }
        assert_eq!(glyphs["fail"].keys().next(), Some(&"✕"));
        assert_eq!(glyphs["done"].keys().next(), Some(&"✓"));
        assert_eq!(glyphs["dot"].keys().next(), Some(&"·"));
        assert_eq!(mark(EventKind::SubtaskUnblocked).0, "↺", "a subtask let go reads as reopened");
    }
}
