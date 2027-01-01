//! A conversation in turns, the way Lody shows one: each turn opens with what was sent to the
//! agent, its work (thinking, tool calls, notes along the way) folds to one line once it is done,
//! and the reply that ended it stays in view with the files it changed. What must not be missed
//! (requests, results, errors, messages cut into the turn, Janus's warnings) never folds.
//!
//! The rows are worked out at one display level (`detail`) with nothing opened or folded by hand;
//! each row says what the person's own click changes (`fold`, `open`), so a client only applies its
//! clicks and never regroups the events. The summary shows what was said, asked and delivered: every
//! turn starts folded to its line, a running one too, which then names the step the agent is on. A
//! chat's running turn is open instead, and folds once its reply is there (`unfold`). The detail opens
//! every turn and every group of calls.

use super::acts::{self, Said, purpose_of};
use super::asked::AskedFold;
use super::board::Conflict;
use super::unfold::{self, Begun};
use super::{RunState, data, list, text, truthy};
use crate::Words;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::tr;
use janus_model::calls::{Counted, Purpose, counted};
use janus_model::dispatch::HandedWhy;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::RecordFailure;
use janus_model::record::{Actor, RecordKind};
use janus_model::session::delivery::{Delivery, PromptChannel};
use janus_model::session::message::MsgView;
use janus_model::tools::{CallEnd, janus_echo};
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// What an event is to a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    /// Starts a section of the conversation: the run, an attempt, a Loop's wake.
    Section,
    /// What Janus put into the session's system layer, listed under its section.
    Injected,
    /// Sent to the agent as a new turn: a person's message, a prompt from Janus.
    Opener,
    /// Stays in view when the turn folds.
    Pinned,
    Tool,
    Message,
    /// The rest of the agent's work: thinking, status, switches.
    Work,
}

fn present(v: &Value) -> bool {
    !v.is_null()
}

pub(super) fn role(e: &Event) -> Role {
    let d = data(e);
    match e.kind() {
        EventKind::RunCreated
        | EventKind::RunInProject
        | EventKind::RunCrew
        | EventKind::RunCrewChanged
        | EventKind::AttemptStarted
        | EventKind::LoopWoke => Role::Section,
        EventKind::ContextHandoff => Role::Injected,
        EventKind::SessionPrompt => match PromptChannel::of(d) {
            // The system layer: how to work with the other members, the employee's own instructions, a
            // reopened chat's recent exchanges.
            Some(c) if c.in_system_layer() => Role::Injected,
            // Pushed into the turn already running, like a message cut into it.
            Some(PromptChannel::Board) => Role::Pinned,
            _ => Role::Opener,
        },
        EventKind::UserMessage if d["handed"]["why"] == HandedWhy::Asked.as_str() => Role::Pinned,
        EventKind::UserMessage => Role::Opener,
        EventKind::TurnBegan => Role::Opener,
        EventKind::QuestionAnswered if answers_a_collaborator(e) => Role::Opener,
        EventKind::MessageRouted => {
            if super::delivery_of(d) == Some(Delivery::Steer) {
                Role::Pinned
            } else {
                Role::Opener
            }
        }
        EventKind::MessageDelivered => {
            if present(&d["ids"]) {
                Role::Opener
            } else {
                Role::Pinned
            }
        }
        EventKind::ToolCall | EventKind::ToolStarted | EventKind::ToolCompleted => Role::Tool,
        EventKind::MemberMessage => Role::Message,
        // The session's own status lines (`member.status` once a turn is idle) say where it stands: they stay.
        EventKind::MemberThought
        | EventKind::SkillUsed
        | EventKind::SubagentSpawned
        | EventKind::SessionControl
        | EventKind::QuestionAnswered
        | EventKind::ApprovalGranted
        | EventKind::ApprovalDenied
        | EventKind::InputAnswered => Role::Work,
        _ => Role::Pinned,
    }
}

/// Whether `e` hands work to an agent of the agent's own.
fn handed(e: &Event) -> bool {
    e.kind() == EventKind::SubagentSpawned
}

/// Whether `e` answers a collaborator's question. Asking ended its turn, so the next one begins here.
fn answers_a_collaborator(e: &Event) -> bool {
    e.kind() == EventKind::QuestionAnswered && e.subtask.is_some() && matches!(e.to(), Some(Actor::Member(_)))
}

/// Whether a conversation shows `e` at all, besides its tool calls (`tool_hidden`).
/// `conflicts`: every conflict recorded in the run.
fn visible(e: &Event, st: &RunState, conflicts: &[&Event]) -> bool {
    let d = data(e);
    let msg = |id: &str| st.msgs.iter().find(|m| m.id == id);
    match e.kind() {
        EventKind::UserMessage => !present(&d["id"]) || msg(&text(&d["id"])).is_some_and(|m| st.shown_as_it_came(m)),
        // The card of what was asked says who settled it and with what; the answer opens a turn all the same
        // (`untold`).
        EventKind::QuestionAnswered => answers_a_collaborator(e),
        EventKind::ApprovalGranted | EventKind::ApprovalDenied | EventKind::InputAnswered => false,
        // The lead's goal confirmed, with nothing said besides (`without_marker`).
        EventKind::MemberMessage => !text(&d["text"]).is_empty(),
        EventKind::QuestionEscalated => st.run.kind != RecordKind::Goal && e.subtask.is_none(),
        EventKind::SubagentSpawned => super::subagents::first_hand(e),
        // A Loop has no goal to open its session with; each wake is marked where it starts.
        EventKind::RunCreated => d["kind"] != "loop",
        // Shown beside the conversation (plan, controls, commands, usage, a retry), not in it.
        EventKind::MemberPlan
        | EventKind::SessionControls
        | EventKind::SessionCommands
        | EventKind::SessionUsage
        | EventKind::SessionRetrying => false,
        // Stepping on another subtask's files says more than "both edited it": show only that.
        EventKind::SubtaskConflict => {
            let all: Vec<Conflict> = conflicts.iter().filter_map(|x| Conflict::of(x)).collect();
            Conflict::of(e).is_none_or(|c| !c.covered(&all))
        }
        // One left out still opens its turn (`untold`).
        EventKind::MessageRouted => msg(&text(&d["id"])).is_some_and(|m| match text(&d["delivery"]).as_str() {
            "steer" => !st.left_out(m) || st.of_upstream(m).is_some(),
            "prompt" => true,
            _ => false,
        }),
        // A steered message is shown where it was inserted; applying it only updates that bubble.
        EventKind::MessageDelivered => {
            if !present(&d["ids"]) {
                return true;
            }
            super::texts(&d["ids"]).iter().any(|id| msg(id).is_some_and(|m| m.delivery != Delivery::Steer))
        }
        _ => true,
    }
}

/// Whether `e`, which opens a turn, brought its agent nothing but what the conversation leaves out
/// (`RunState::left_out`) or showed as it came (`RunState::shown_as_it_came`): the turn stands with no row over it.
fn untold(e: &Event, st: &RunState) -> bool {
    let d = data(e);
    let ids = match e.kind() {
        EventKind::MessageRouted => vec![text(&d["id"])],
        EventKind::MessageDelivered => super::texts(&d["ids"]),
        // Nobody's words opened it: what it says tells enough.
        EventKind::QuestionAnswered | EventKind::TurnBegan => return true,
        _ => return false,
    };
    let elsewhere = |m: &MsgView| {
        m.delivery == Delivery::Steer || st.left_out(m) && st.of_upstream(m).is_none() || st.shown_as_it_came(m)
    };
    !ids.is_empty() && ids.iter().all(|id| st.msgs.iter().any(|m| m.id == *id && elsewhere(m)))
}

/// A tool call the conversation leaves out: an agent's own report of a call to one of Janus's tools
/// (`janus_echo`; Janus's record of it is the one shown), a call still marked running once it came back
/// (`done`: when each `actor:callId` last did; an agent may count its calls from the start again each turn), and
/// one cancelled with its turn before it gave anything back.
fn tool_hidden(e: &Event, done: &HashMap<String, i64>) -> bool {
    let d = data(e);
    let kind = e.kind();
    let empty = kind == EventKind::ToolCall
        && d["status"] == "cancelled"
        && text(&d["output"]).is_empty()
        && list(&d["diffs"]).is_empty();
    janus_echo(d)
        || empty
        || (kind == EventKind::ToolStarted
            && done.get(&format!("{}:{}", e.actor, text(&d["callId"]))).is_some_and(|&at| at > e.seq))
}

/// The events of a conversation it shows as rows: tool calls not left out, the rest visible.
pub(super) fn shown<'a>(evs: &[&'a Event], st: &RunState, conflicts: &[&Event]) -> Vec<&'a Event> {
    // Calls that came back: Janus's board tools (`tool.completed`) and the agent's own (`tool.call`
    // with the id its running row had).
    let done: HashMap<String, i64> = evs
        .iter()
        .filter(|e| {
            e.kind() == EventKind::ToolCompleted || (e.kind() == EventKind::ToolCall && truthy(&data(e)["callId"]))
        })
        .map(|e| (format!("{}:{}", e.actor, text(&data(e)["callId"])), e.seq))
        .collect();
    let repeated = repeated_modes(evs);
    let told = told_beside(evs);
    let outdated = outdated_compactions(evs);
    evs.iter()
        .copied()
        .filter(|e| match e.kind() {
            EventKind::RunFailed => !told.contains(&e.seq),
            EventKind::SessionCompaction => !outdated.contains(&e.seq),
            EventKind::ToolCall | EventKind::ToolStarted | EventKind::ToolCompleted => !tool_hidden(e, &done),
            EventKind::SessionControl => !repeated.contains(&e.seq),
            _ => visible(e, st, conflicts),
        })
        .collect()
}

/// The failures an event right beside them says: a Loop's wake that failed on the same error, an Agent out of
/// quota, a session not gone back into for the same reason as just before: looking at a chat tries again.
fn told_beside(evs: &[&Event]) -> HashSet<i64> {
    evs.windows(2)
        .filter_map(|w| match (w[0].kind(), w[1].kind()) {
            (EventKind::LoopFailed, EventKind::RunFailed) => {
                (data(w[0])["error"] == data(w[1])["error"]).then_some(w[1].seq)
            }
            (EventKind::RunFailed, EventKind::QuotaRanOut) => Some(w[0].seq),
            (EventKind::RunFailed, EventKind::RunFailed) => {
                let again = RecordFailure::of(data(w[1])) == RecordFailure::NotReopened && data(w[0]) == data(w[1]);
                again.then_some(w[1].seq)
            }
            _ => None,
        })
        .collect()
}

/// What was said of each compaction before its newest word on it (`Compaction`).
fn outdated_compactions(evs: &[&Event]) -> HashSet<i64> {
    let mut newest: HashMap<i64, i64> = HashMap::new();
    evs.iter()
        .filter(|e| e.kind() == EventKind::SessionCompaction)
        .filter_map(|e| newest.insert(data(e)["of"].as_i64().unwrap_or(e.seq), e.seq))
        .collect()
}

/// The agent's reports of the mode its session already ran in, each session followed through its
/// options and switches on record (`ModeTrack`): recorded before Janus stopped recording them,
/// they switched nothing.
fn repeated_modes(evs: &[&Event]) -> HashSet<i64> {
    let mut modes: HashMap<(&str, Option<&str>), janus_agents::session_options::ModeTrack> = HashMap::new();
    let mut out = HashSet::new();
    for e in evs.iter().filter(|e| matches!(e.kind(), EventKind::SessionControls | EventKind::SessionControl)) {
        if !modes.entry((e.actor.as_str(), e.subtask.as_deref())).or_default().event(e) {
            out.insert(e.seq);
        }
    }
    out
}

/// What a turn's tools did, counted for its folded line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Stats {
    pub commands: usize,
    pub reads: usize,
    pub searches: usize,
    pub edited: usize,
    pub other: usize,
    /// Pages it published (`janus.publish_artifact`).
    pub published: usize,
    /// How things stand looked at, and the list of issues.
    pub looked: usize,
    pub issues: usize,
    pub waited: usize,
    /// Calls of Janus's own that were refused.
    pub refused: usize,
    /// Agents of its own it handed work to.
    pub subagents: usize,
}

impl Stats {
    /// Over the tool calls among `items`; a file named by its path in `workdir` and by its full path
    /// is one file.
    pub(super) fn of(items: &[&Event], workdir: &str) -> Stats {
        let subagents = items.iter().filter(|e| e.kind() == EventKind::SubagentSpawned).count();
        let mut s = Stats { subagents, ..Stats::default() };
        let mut calls = HashSet::new();
        let mut paths = HashSet::new();
        let rel = |p: &str| -> String {
            let inside = Path::new(p).name_from(Path::new(workdir)).filter(|_| !workdir.is_empty());
            inside.unwrap_or_else(|| janus_base::paths::read(p))
        };
        for e in items.iter().filter(|e| role(e) == Role::Tool) {
            let d = data(e);
            let id = if truthy(&d["callId"]) {
                format!("{}:{}", e.actor, text(&d["callId"]))
            } else {
                format!("seq:{}", e.seq)
            };
            if !calls.insert(id) {
                continue;
            }
            let tool = text(&d["tool"]);
            match purpose_of(e) {
                Some(_) if acts::refused(e) => s.refused += 1,
                Some(Purpose::Look) => s.looked += 1,
                Some(Purpose::LookIssues) => s.issues += 1,
                Some(Purpose::Wait) => s.waited += 1,
                Some(Purpose::Publish) => s.published += 1,
                Some(Purpose::Other) => s.other += 1,
                // What it did is said in its own place.
                Some(_) => {}
                None => match tool.as_str() {
                    "execute" => s.commands += 1,
                    "read" => s.reads += 1,
                    "search" | "fetch" => s.searches += 1,
                    "edit" | "delete" | "move" => {}
                    _ => s.other += 1,
                },
            }
            for p in super::texts(&d["paths"]) {
                paths.insert(rel(&p));
            }
            for x in changes(e) {
                paths.insert(rel(&text(&x["path"])));
            }
        }
        s.edited = paths.len();
        s
    }

    /// `运行 3 条命令 · 读 2 个文件 · 改 1 个文件`, only what happened.
    pub(super) fn text(&self, l: Lang) -> String {
        let of = |n: usize, zh: [&'static str; 2], en: [&'static str; 2]| Counted { zh, en }.text(n, l);
        counted([
            of(self.commands, ["运行", "条命令"], ["Ran ", "command"]),
            of(self.reads, ["读", "个文件"], ["Read ", "file"]),
            of(self.searches, ["搜索", "次"], ["Searched ", "time"]),
            of(self.edited, ["改", "个文件"], ["Edited ", "file"]),
            of(self.subagents, ["派出", "个子 Agent"], ["Started ", "subagent"]),
            of(self.waited, ["等协作者进展", "次"], ["Waited for the collaborators ", "time"]),
            Counted::LOOKED.text(self.looked, l),
            of(self.issues, ["看问题", "次"], ["Looked at the issues ", "time"]),
            of(self.published, ["发布 Artifact", "次"], ["Published ", "artifact"]),
            of(self.other, ["其他操作", "次"], ["", "other action"]),
            Counted::REFUSED.text(self.refused, l),
        ])
    }
}

/// The space above a row, as a client lays the conversation out: turns and sections stand apart,
/// the blocks of one turn sit close.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Gap {
    /// The first row.
    None,
    /// Before what opens a turn or a section.
    Round,
    /// Between the blocks of one turn: the agent's line, its reply, its changed files.
    Block,
    /// Half a block: an item inside a turn, a prompt under the message it carries.
    Half,
    /// Between the lines of a turn's work.
    Line,
    /// Before the agent's words along the way.
    Loose,
}

/// A file a turn changed: its path, the lines added and removed over all its edits, and each edit
/// that changed it (an event's seq and the place of the change in its `diffs`, whose lines the
/// view's `diffs` hold).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EditedFile {
    pub path: String,
    pub added: usize,
    pub removed: usize,
    pub changes: Vec<ChangeRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct ChangeRef {
    pub seq: i64,
    pub index: usize,
}

/// One row of a conversation. `id`s are stable while events arrive: an event's own seq, or a
/// negative id made from the seq that starts what the row stands for. `turn` is the turn a row
/// belongs to (the seq of its first event); a `fold` row is left out while the person has that
/// turn's line (`head`) folded.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Row {
    /// A section's opening event and what Janus injected under it.
    #[serde(rename_all = "camelCase")]
    Section { id: i64, seq: i64, injected: Vec<i64>, gap: Gap },
    /// What opened a turn, or any single event shown as itself.
    #[serde(rename_all = "camelCase")]
    Item { id: i64, seq: i64, turn: Option<i64>, fold: bool, gap: Gap },
    /// The agent's name and what its turn did. `open` is how it starts (nil when the turn did
    /// nothing but reply, so there is nothing to fold); `summary` the finished turn's line,
    /// `stats` what a running turn's line adds after its clock (from `start`). In the summary a
    /// running turn's line also names the step the agent is on: `step`, the seq of its newest call,
    /// whose line (and live frame) the client words it by. `heading`: what a running turn's agent last
    /// said it was thinking about (`headings`).
    #[serde(rename_all = "camelCase")]
    Head {
        id: i64,
        turn: i64,
        member: String,
        running: bool,
        open: Option<bool>,
        start: i64,
        end: i64,
        stats: String,
        summary: String,
        step: Option<i64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        heading: Option<String>,
        /// The first row of its work that is here (`older`): a client whose person reads further up asks for the
        /// next view from it, so that nothing goes from under them.
        #[serde(skip_serializing_if = "Option::is_none")]
        kept: Option<i64>,
        gap: Gap,
    },
    /// Tool calls and thinking in a row: one line (`summary`) that opens to every call. `open` is
    /// how it starts, nil when the calls show under no line of their own.
    #[serde(rename_all = "camelCase")]
    Activity { id: i64, events: Vec<i64>, open: Option<bool>, summary: String, turn: i64, fold: bool, gap: Gap },
    /// The `count` older rows of a turn's work that were left out (`older`): `from` asks for the next of them.
    #[serde(rename_all = "camelCase")]
    Older { id: i64, turn: i64, count: usize, from: i64, fold: bool, gap: Gap },
    /// The agent's text, `reply` when it is what ended the turn. In the summary, an earlier turn's
    /// long reply shows its opening (`summary`) until the person opens it (`open` how it starts).
    #[serde(rename_all = "camelCase")]
    Text {
        id: i64,
        events: Vec<i64>,
        reply: bool,
        turn: i64,
        fold: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        open: Option<bool>,
        gap: Gap,
    },
    /// The files the turn changed. `while_folded`: its changes show in place, where the running turn
    /// made them, so the card stands only while the person has that turn folded.
    #[serde(rename_all = "camelCase")]
    Edits {
        id: i64,
        turn: i64,
        files: Vec<EditedFile>,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        while_folded: bool,
        gap: Gap,
    },
    /// A project update in the lead's conversation (`feed::merge`): it stands apart like a
    /// turn and never folds with one. In the summary, a result shows as one line (`Post::brief`)
    /// until the person opens it (`feed::summarize_results`).
    #[serde(rename_all = "camelCase")]
    Post {
        id: i64,
        post: Box<super::feed::Post>,
        #[serde(skip_serializing_if = "Option::is_none")]
        open: Option<bool>,
        gap: Gap,
    },
}

impl Row {
    pub(super) fn id(&self) -> i64 {
        match self {
            Row::Section { id, .. }
            | Row::Item { id, .. }
            | Row::Head { id, .. }
            | Row::Activity { id, .. }
            | Row::Older { id, .. }
            | Row::Text { id, .. }
            | Row::Edits { id, .. }
            | Row::Post { id, .. } => *id,
        }
    }

    /// The turn this row is left out with while that is folded.
    pub(super) fn folds_with(&self) -> Option<i64> {
        match self {
            Row::Item { turn: Some(turn), fold: true, .. }
            | Row::Text { turn, fold: true, .. }
            | Row::Activity { turn, fold: true, .. }
            | Row::Older { turn, .. } => Some(*turn),
            _ => None,
        }
    }

    /// The space above this row.
    pub(super) fn gap_mut(&mut self) -> &mut Gap {
        match self {
            Row::Section { gap, .. }
            | Row::Item { gap, .. }
            | Row::Head { gap, .. }
            | Row::Activity { gap, .. }
            | Row::Older { gap, .. }
            | Row::Text { gap, .. }
            | Row::Edits { gap, .. }
            | Row::Post { gap, .. } => gap,
        }
    }
}

/// The turns of `rows` whose line is folded, with the rows the person opened or folded (`open`,
/// by id, true when opened).
pub fn folded_turns(rows: &[Row], open: &dyn Fn(i64) -> Option<bool>) -> HashSet<i64> {
    rows.iter()
        .filter_map(|r| match r {
            Row::Head { id, turn, open: Some(start), .. } if !open(*id).unwrap_or(*start) => Some(*turn),
            _ => None,
        })
        .collect()
}

/// Whether row `r` shows while the turns in `folded` are folded.
pub fn shows(r: &Row, folded: &HashSet<i64>) -> bool {
    match r {
        Row::Edits { turn, while_folded: true, .. } => folded.contains(turn),
        _ => r.folds_with().is_none_or(|turn| !folded.contains(&turn)),
    }
}

/// The events a client draws of `rows` as they start, with the rows the person opened (`open`, by
/// id): what is in a folded turn, and the calls of a folded group (which shows one line of its
/// own), are not drawn until they are opened. A group of one call is that call's line; the step a
/// running turn's line names is drawn there.
pub fn in_view(rows: &[Row], open: &[i64]) -> HashSet<i64> {
    let opened = |id: &i64, start: Option<bool>| open.contains(id) || start != Some(false);
    let folded = folded_turns(rows, &|id| open.contains(&id).then_some(true));
    let mut out = HashSet::new();
    for r in rows.iter().filter(|r| shows(r, &folded)) {
        match r {
            Row::Section { seq, injected, .. } => out.extend(std::iter::once(*seq).chain(injected.iter().copied())),
            Row::Item { seq, .. } => {
                out.insert(*seq);
            }
            Row::Text { events, .. } => out.extend(events.iter().copied()),
            Row::Head { step: Some(seq), .. } => {
                out.insert(*seq);
            }
            Row::Activity { id, events, open: start, .. } if events.len() == 1 || opened(id, *start) => {
                out.extend(events.iter().copied())
            }
            _ => {}
        }
    }
    out
}

// Rows made of several events take negative ids from the seq they start at, one slot of eight per
// seq, so they never meet an event's own (positive) seq or each other.
pub fn head_id(turn: i64) -> i64 {
    -(turn * 8 + 1)
}
pub fn activity_id(seq: i64) -> i64 {
    -(seq * 8 + 2)
}
pub fn edits_id(turn: i64) -> i64 {
    -(turn * 8 + 3)
}
pub fn post_id(seq: i64) -> i64 {
    -(seq * 8 + 4)
}
pub fn older_id(turn: i64) -> i64 {
    -(turn * 8 + 5)
}

/// One turn: what opened it and everything the agent did until the next one.
struct Turn<'a> {
    /// The seq of its first event.
    id: i64,
    opener: Option<&'a Event>,
    items: Vec<&'a Event>,
    start: i64,
    end: i64,
    /// The seq of its last event.
    last: i64,
    /// Which of its Janus calls are said elsewhere (`settle`); those with an event of their own are out
    /// of `items` then.
    said: Said,
    /// Whose work it is, once `settle` took calls out.
    by: String,
}

impl<'a> Turn<'a> {
    fn new(e: &'a Event, opener: bool) -> Turn<'a> {
        Turn {
            id: e.seq,
            opener: opener.then_some(e),
            items: vec![],
            start: e.ts,
            end: e.ts,
            last: e.seq,
            said: Said::default(),
            by: String::new(),
        }
    }

    /// Tell what its calls did from what they looked at (`acts`); `over` once it goes on no more.
    fn settle(&mut self, over: bool, o: &Options<'_>) {
        let by = self.member();
        if !by.is_empty() {
            self.by = by;
        }
        self.said = Said::of(&self.items, over, o.st, o.words);
        let away = &self.said.away;
        self.items.retain(|e| !away.contains(&e.seq));
    }

    /// What `e` is to this turn: a call with a line of its own stays in view.
    fn role(&self, e: &Event) -> Role {
        if self.said.here.contains(&e.seq) { Role::Pinned } else { role(e) }
    }

    fn push(&mut self, e: &'a Event) {
        self.items.push(e);
        // What comes back to a Loop, or was left in the background, may come long after its turn: no work of
        // that turn's.
        if !matches!(e.kind(), EventKind::LoopDispatchEnded | EventKind::BackgroundEnded) {
            self.end = self.end.max(e.ts);
        }
        self.last = self.last.max(e.seq);
    }

    /// Its last event.
    fn newest(&self) -> Option<&'a Event> {
        self.items.last().copied().or(self.opener)
    }

    /// Whose work the turn is: the first agent that did something in it.
    fn member(&self) -> String {
        self.items
            .iter()
            .find(|e| e.actor().member().is_some() && role(e) != Role::Pinned)
            .map(|e| e.actor.clone())
            .or_else(|| self.opener.and_then(|o| o.to.clone()))
            .unwrap_or_default()
    }

    /// The call a running turn's line names after its counts: its newest. A look at how things stand that came
    /// back is in the counts, and says nothing more; nor does a call from before something it did since.
    fn step(&self) -> Option<i64> {
        let newest = self.items.iter().rev().find(|e| self.role(e) == Role::Tool)?;
        let looked = newest.kind() != EventKind::ToolStarted && purpose_of(newest).is_some_and(Purpose::quiet);
        let since = self.said.away.iter().chain(&self.said.here).any(|s| *s > newest.seq)
            || self.items.iter().any(|e| handed(e) && e.seq > newest.seq);
        (!looked && !since).then_some(newest.seq)
    }

    /// The agent's text that ended the turn, as `start..end` of its items: its last words and the
    /// messages before them back to its last piece of work. Pinned items in between and after them
    /// (a result handed in, a request) do not end the reply; calls it made after its last words
    /// (from `end`) are work. While the turn runs, its newest words are its reply so far only
    /// while nothing but pinned items came after them.
    fn reply(&self, running: bool) -> Option<(usize, usize)> {
        let last = self.items.iter().rposition(|e| e.kind() == EventKind::MemberMessage)?;
        let mut i = last;
        while i > 0 && matches!(self.role(self.items[i - 1]), Role::Message | Role::Pinned) {
            i -= 1;
        }
        // The first message of the reply: pinned items before it are not part of it.
        while i < last && self.items[i].kind() != EventKind::MemberMessage {
            i += 1;
        }
        let n = self.items.len();
        let end = self.items[last..]
            .iter()
            .position(|e| !matches!(self.role(e), Role::Message | Role::Pinned))
            .map_or(n, |k| last + k);
        (!running || end == n).then_some((i, end))
    }
}

enum Part<'a> {
    Section(&'a Event, Vec<&'a Event>),
    Turn(Turn<'a>),
}

/// The turns of a conversation's shown events, in order, with the sections between them.
fn parts<'a>(evs: &[&'a Event]) -> Vec<Part<'a>> {
    let mut out: Vec<Part<'a>> = vec![];
    let mut turn: Option<Turn<'a>> = None;
    for &e in evs {
        match role(e) {
            Role::Section => {
                out.extend(turn.take().map(Part::Turn));
                out.push(Part::Section(e, vec![]));
            }
            Role::Injected => {
                // Under the section it belongs to when nothing was said since; otherwise in the turn.
                if let Some(t) = turn.as_mut() {
                    t.push(e);
                } else if let Some(Part::Section(_, injected)) = out.last_mut() {
                    injected.push(e);
                } else {
                    out.push(Part::Section(e, vec![]));
                }
            }
            Role::Opener => {
                // Janus's prompt carrying the message that just opened the turn belongs to that turn.
                // So does the answer, when that message is what answered.
                let follows = matches!(e.kind(), EventKind::SessionPrompt | EventKind::QuestionAnswered);
                if let Some(t) = turn.as_mut().filter(|t| follows && t.opener.is_some() && t.items.is_empty()) {
                    if e.kind() == EventKind::SessionPrompt {
                        t.push(e);
                    }
                    continue;
                }
                out.extend(turn.take().map(Part::Turn));
                turn = Some(Turn::new(e, true));
            }
            _ => turn.get_or_insert_with(|| Turn::new(e, false)).push(e),
        }
    }
    out.extend(turn.map(Part::Turn));
    out
}

/// How a conversation's rows are worked out.
pub(super) struct Options<'a> {
    /// A chat's summary: its running turn starts open (`unfold`).
    pub unfolds: bool,
    /// Where the calls of the conversation began.
    pub begun: &'a Begun,
    /// Every turn and every group of calls opens, and what Janus put into the system layer is
    /// listed; otherwise (the summary) every turn starts folded to its line, running or not.
    pub detail: bool,
    /// The conversation's newest turn is still running.
    pub busy: bool,
    /// A past position: its newest turn may have been running then.
    pub replaying: bool,
    /// The session's working directory.
    pub workdir: &'a str,
    pub lang: Lang,
    /// Each changed file's lines by event and change, `(seq, index) → (added, removed)`.
    pub counts: &'a dyn Fn(i64, usize) -> (usize, usize),
    pub st: &'a RunState,
    /// What the work its calls name is called.
    pub words: &'a Words,
    /// What was asked, and what came of it.
    pub asked: &'a AskedFold,
    /// The seqs of what a waiting lead heard, oldest first (`Post::is_news`).
    pub news: &'a [i64],
    /// The member whose conversation it is.
    pub whose: &'a str,
}

impl Options<'_> {
    /// What `items` did. A call that was not approved did nothing.
    fn stats(&self, items: &[&Event]) -> Stats {
        let made: Vec<&Event> = items.iter().copied().filter(|e| !self.asked.held_back(e)).collect();
        Stats::of(&made, self.workdir)
    }

    /// `stats` of the turns from seq `from` to `to` in one line: with what came while they waited.
    fn stats_line(&self, stats: &Stats, from: i64, to: i64) -> String {
        let l = self.lang;
        let n = self.news.iter().filter(|s| (from..=to).contains(*s)).count();
        let news = match (n, l) {
            _ if stats.waited == 0 || n == 0 => String::new(),
            (1, Lang::En) => "1 new message".into(),
            _ => tr!(l, "收到 {n} 条新消息", "{n} new messages"),
        };
        [news, stats.text(l)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

/// Whether section `e` starts the session of `turn`, the newest before it, anew: an attempt, a Loop's wake.
/// A subtask the lead does itself starts beside the lead's own turn, which may go on.
fn starts_anew(e: &Event, turn: Option<&Turn<'_>>, st: &RunState) -> bool {
    match e.kind() {
        EventKind::LoopWoke => true,
        EventKind::AttemptStarted if e.to() == Some(Actor::Lead) => {
            let same = |t: &Turn<'_>| t.newest().is_some_and(|x| x.subtask == e.subtask);
            st.is_going(e.subtask.as_deref()) && turn.is_none_or(|t| same(t) || !may_go_on(t, st))
        }
        EventKind::AttemptStarted => true,
        _ => false,
    }
}

/// Whether `turn` may still go on while its conversation is busy. The lead's has more than one session: its own,
/// and that of each subtask it does itself.
fn may_go_on(turn: &Turn<'_>, st: &RunState) -> bool {
    let Some(e) = turn.newest() else { return true };
    let itself = |id: &&str| st.subtask(id).is_some_and(|t| Actor::of(&t.member) == Actor::Lead);
    match e.subtask.as_deref().filter(itself) {
        Some(id) => st.is_going(Some(id)),
        None => !(e.actor() == Actor::Lead || e.to() == Some(Actor::Lead)) || st.is_going(None),
    }
}

/// The rows to show for a conversation's shown events.
pub(super) fn rows(evs: &[&Event], o: &Options<'_>) -> Vec<Row> {
    let in_order = if o.unfolds { o.begun.in_order(evs) } else { evs.to_vec() };
    let evs = in_order.as_slice();
    let mut parts = parts(evs);
    let newest = parts.iter().rposition(|p| matches!(p, Part::Turn(_)));
    let before = newest.and_then(|k| if let Part::Turn(t) = &parts[k] { Some(t) } else { None });
    let anew = parts[newest.map_or(0, |k| k + 1)..].iter().rev().find_map(|p| match p {
        Part::Section(e, _) if starts_anew(e, before, o.st) => Some(*e),
        _ => None,
    });
    // The turn that may still be going on. Once its session started anew it is over, and the next one, which
    // did nothing yet, has its line already.
    let last_turn = match anew {
        Some(e) if o.busy => {
            parts.push(Part::Turn(Turn { by: e.to.clone().unwrap_or_default(), ..Turn::new(e, false) }));
            Some(parts.len() - 1)
        }
        Some(_) => None,
        None if o.busy => parts.iter().rposition(|p| matches!(p, Part::Turn(t) if may_go_on(t, o.st))),
        None => newest,
    };
    let mut rows: Vec<Row> = vec![];
    // Finished turns that only waited on the collaborators, gathered until something else happens.
    let mut waits: Vec<Turn<'_>> = vec![];
    // Since when the session has been at it, right after it started anew: its first turn counts from there,
    // running and over alike.
    let mut since: Option<i64> = None;
    // Whose turn one is that nobody spoke in yet: who the attempt went to, or whose conversation it is.
    let mut whose = o.whose.to_string();
    for (k, p) in parts.into_iter().enumerate() {
        let running = o.busy && Some(k) == last_turn;
        if let Part::Turn(mut t) = p {
            // A message somebody sent it later is where the turn it opens starts.
            let sent = t.opener.is_some_and(|e| e.kind() != EventKind::SessionPrompt);
            t.start = since.take().filter(|_| !sent).unwrap_or(t.start);
            // A turn that is over has no call still running: one started and never back was cut
            // off with it (a turn stopped before Janus recorded such calls cancelled, an agent
            // that died), with nothing to show.
            if !running && !(o.replaying && Some(k) == last_turn) {
                t.items.retain(|e| e.kind() != EventKind::ToolStarted);
            }
            t.settle(!running && !(o.replaying && Some(k) == last_turn), o);
            if t.by.is_empty() {
                t.by.clone_from(&whose);
            }
            if !running && waits_only(&t) {
                waits.push(t);
                continue;
            }
            flush_waits(&mut rows, &mut waits, o);
            turn_rows(&mut rows, t, running, o);
            continue;
        }
        flush_waits(&mut rows, &mut waits, o);
        if let Part::Section(e, injected) = p {
            since = matches!(e.kind(), EventKind::AttemptStarted | EventKind::LoopWoke).then_some(e.ts);
            if let Some(to) = e.to.as_ref().filter(|_| e.kind() == EventKind::AttemptStarted) {
                whose.clone_from(to);
            }
            // The system layer is how Janus set the session up, not what was said in it.
            let injected = if o.detail { injected.iter().map(|x| x.seq).collect() } else { vec![] };
            rows.push(Row::Section { id: e.seq, seq: e.seq, injected, gap: Gap::Round });
        }
    }
    flush_waits(&mut rows, &mut waits, o);
    if !o.detail {
        summarize_replies(&mut rows, evs);
    }
    gaps(&mut rows, evs);
    rows
}

/// How many characters of a long reply or result the summary shows before it is opened.
pub const SUMMARY_CHARS: usize = 200;

/// In the summary, each earlier turn's long reply shows its opening, worked out here once
/// (`text::excerpt`); the newest reply shows whole. A finished run's conversation is mostly the
/// lead's long reports, and drawing every one whole made its page slow to open.
fn summarize_replies(rows: &mut [Row], evs: &[&Event]) {
    let newest = rows.iter().rposition(|r| matches!(r, Row::Text { reply: true, .. }));
    let by_seq: std::collections::HashMap<i64, &Event> = evs.iter().map(|e| (e.seq, *e)).collect();
    for (k, r) in rows.iter_mut().enumerate() {
        let Row::Text { events, reply: true, summary, open, .. } = r else { continue };
        if Some(k) == newest {
            continue;
        }
        let words: String = events.iter().filter_map(|s| by_seq.get(s)).map(|e| text(&data(e)["text"])).collect();
        if let Some(b) = janus_base::text::excerpt(&words, SUMMARY_CHARS) {
            *summary = Some(b);
            *open = Some(false);
        }
    }
}

/// A finished turn that only waited on the collaborators: Janus woke it or it went on by itself (no
/// message from the person opened it), it only waited and looked at how things stand, said nothing
/// and asked nothing. A lead between dispatching and the results does many of these.
fn waits_only(t: &Turn<'_>) -> bool {
    if t.opener.is_some_and(|o| o.kind() != EventKind::SessionPrompt) {
        return false;
    }
    if !t.said.away.is_empty() || !t.said.here.is_empty() {
        return false;
    }
    let mut waited = false;
    for e in &t.items {
        let quiet = match role(e) {
            Role::Tool => {
                waited = true;
                purpose_of(e).is_some_and(Purpose::quiet)
            }
            Role::Injected => true,
            Role::Opener => e.kind() == EventKind::SessionPrompt,
            Role::Work => e.kind() == EventKind::MemberThought,
            // Its status, and what Janus pushed into the wait (the project's posts say it).
            Role::Pinned => {
                e.kind() == EventKind::MemberStatus
                    || (e.kind() == EventKind::SessionPrompt
                        && PromptChannel::of(data(e)) == Some(PromptChannel::Board))
            }
            Role::Message | Role::Section => false,
        };
        if !quiet {
            return false;
        }
    }
    waited
}

/// Turns that only waited (`waits_only`): two or more in a row are one folded line,
/// 「等协作者进展 · 14 轮 · 收到 5 条新消息」, under the first one's id so the place stays put; one alone
/// is shown as it is. Opened, the line shows every call.
fn flush_waits(rows: &mut Vec<Row>, waits: &mut Vec<Turn<'_>>, o: &Options<'_>) {
    if waits.len() < 2 {
        for t in waits.drain(..) {
            turn_rows(rows, t, false, o);
        }
        return;
    }
    let turns: Vec<Turn<'_>> = std::mem::take(waits);
    let (id, start, end, member) = (turns[0].id, turns[0].start, turns[turns.len() - 1].end, turns[0].by.clone());
    let to = turns[turns.len() - 1].last;
    let all: Vec<&Event> = turns.iter().flat_map(|t| t.items.iter().copied()).collect();
    let stats = o.stats(&all);
    let n = turns.len();
    let head = tr!(o.lang, "等协作者进展 · {n} 轮", "Waited for the collaborators · {n} rounds");
    // The rounds are said already.
    let news = o.stats_line(&stats, id, to);
    let times = Stats { waited: stats.waited, ..Stats::default() }.text(o.lang);
    let stats = news.split(" · ").filter(|s| *s != times).collect::<Vec<_>>().join(" · ");
    rows.push(Row::Head {
        id: head_id(id),
        turn: id,
        member,
        running: false,
        open: Some(false),
        start,
        end,
        summary: if stats.is_empty() { head } else { format!("{head} · {stats}") },
        stats,
        step: None,
        heading: None,
        kept: None,
        gap: Gap::None,
    });
    for t in &turns {
        if let Some(opener) = t.opener {
            rows.push(item(opener, Some(id), true));
        }
        rows.extend(work_rows(&t.items, id, false, &t.said, o));
    }
}

fn item(e: &Event, turn: Option<i64>, fold: bool) -> Row {
    Row::Item { id: e.seq, seq: e.seq, turn, fold, gap: Gap::None }
}

fn turn_rows(rows: &mut Vec<Row>, mut t: Turn<'_>, running: bool, o: &Options<'_>) {
    if let Some(opener) = t.opener.filter(|e| !untold(e, o.st)) {
        rows.push(item(opener, Some(t.id), false));
    }
    // Janus's prompt carrying the opening message sits with it, above the agent's line.
    while let Some(&first) = t.items.first().filter(|e| role(e) == Role::Opener) {
        rows.push(item(first, Some(t.id), false));
        t.items.remove(0);
    }
    // A running turn has its line from the start: in the summary it is all that says the agent is
    // at it.
    if t.items.is_empty() && !running {
        return;
    }
    // In the summary a running turn's newest words, after its last call, stay in view as its reply
    // so far while its work is folded; at the detail level nothing is its reply until it ends.
    let reply = if running && o.detail { None } else { t.reply(running) };
    let work: Vec<&Event> = t.items[..reply.map_or(t.items.len(), |r| r.0)].to_vec();
    let after: Vec<&Event> = reply.map_or(vec![], |r| t.items[r.1..].to_vec());
    let unfolded = o.unfolds && (running || unfold::cut_short(&t.items, reply.is_some()));
    let has_work = !after.is_empty() || work.iter().any(|e| !matches!(t.role(e), Role::Pinned | Role::Opener));
    if has_work || reply.is_some() || running {
        let calls: Vec<&Event> = t.items.iter().copied().filter(|e| t.role(e) == Role::Tool || handed(e)).collect();
        let stats = o.stats_line(&o.stats(&calls), t.id, t.last);
        let summary = if running {
            String::new()
        } else {
            let worked = janus_base::text::duration(t.end - t.start, o.lang);
            let mut parts = vec![tr!(o.lang, "工作了 {worked}", "Worked for {worked}")];
            parts.extend((!stats.is_empty()).then(|| stats.clone()));
            // A turn over without a reply says so, unless a line of its own says how it ended.
            if reply.is_none() && !waits_only(&t) && !t.items.iter().any(|e| ended_it(e)) {
                parts.push(o.lang.pick("没有回复", "No reply").into());
            }
            parts.join(" · ")
        };
        let step = (running && !o.detail).then(|| t.step()).flatten();
        rows.push(Row::Head {
            id: head_id(t.id),
            turn: t.id,
            member: t.by.clone(),
            running,
            // The detail level opens every turn; the summary folds each to its line, its work a
            // click away, but for one a chat is at or that was cut short.
            open: has_work.then_some(o.detail || unfolded),
            start: t.start,
            end: t.end,
            stats,
            summary,
            step,
            heading: if running { unfold::heading(&t.items) } else { None },
            kept: None,
            gap: Gap::None,
        });
    }
    rows.extend(work_rows(&work, t.id, running, &t.said, o));
    if let Some((reply, end)) = reply {
        let mut texts: Vec<&Event> = vec![];
        let flush = |texts: &mut Vec<&Event>, rows: &mut Vec<Row>| {
            if let Some(first) = texts.first() {
                rows.push(Row::Text {
                    id: first.seq,
                    events: texts.iter().map(|e| e.seq).collect(),
                    reply: true,
                    turn: t.id,
                    fold: false,
                    summary: None,
                    open: None,
                    gap: Gap::None,
                });
                texts.clear();
            }
        };
        for &e in &t.items[reply..end] {
            let message = e.kind() == EventKind::MemberMessage;
            if message && texts.first().is_none_or(|f| f.actor == e.actor) {
                texts.push(e);
                continue;
            }
            flush(&mut texts, rows);
            if message {
                texts.push(e);
            } else {
                rows.push(item(e, Some(t.id), false));
            }
        }
        flush(&mut texts, rows);
        // Calls after its last words: work, folded with the turn.
        rows.extend(work_rows(&after, t.id, running, &t.said, o));
    }
    let files = edited(&t.items, o.counts);
    if !files.is_empty() {
        let while_folded = running && unfolded;
        rows.push(Row::Edits { id: edits_id(t.id), turn: t.id, files, while_folded, gap: Gap::None });
    }
}

/// A group of calls' line: `运行 2 条命令 · 读 1 个文件 · 思考`.
fn activity_summary(events: &[&Event], o: &Options<'_>) -> String {
    let mut parts: Vec<String> = vec![o.stats(events).text(o.lang)];
    parts.retain(|s| !s.is_empty());
    if events.iter().any(|e| e.kind() == EventKind::MemberThought) {
        parts.push(o.lang.pick("思考", "Thought").into());
    }
    if parts.is_empty() { tr!(o.lang, "{} 个操作", "{} actions", events.len()) } else { parts.join(" · ") }
}

fn activity(events: &[&Event], turn: i64, open: Option<bool>, o: &Options<'_>) -> Row {
    Row::Activity {
        id: activity_id(o.begun.seq(events[0])),
        events: events.iter().map(|e| e.seq).collect(),
        open,
        summary: activity_summary(events, o),
        turn,
        fold: true,
        gap: Gap::None,
    }
}

/// A line that says how a turn ended short of a reply: interrupted, stopped by the agent, failed.
pub(super) fn ended_it(e: &Event) -> bool {
    match e.kind() {
        EventKind::SessionInterrupted
        | EventKind::TurnStopped
        | EventKind::AttemptFailed
        | EventKind::LeadFailed
        | EventKind::SubtaskFailed
        | EventKind::RunFailed
        | EventKind::RunCancelled
        | EventKind::RunRoundStopped
        | EventKind::RunInterrupted
        | EventKind::LoopFailed => true,
        EventKind::SessionNotice => data(e)["severity"] == "error",
        _ => false,
    }
}

/// The work of a turn, open: groups of calls, the agent's text between them, notes. Everything
/// but what is pinned folds with the turn.
fn work_rows(work: &[&Event], turn: i64, running: bool, said: &Said, o: &Options<'_>) -> Vec<Row> {
    let mut rows: Vec<Row> = vec![];
    let mut group: Vec<&Event> = vec![];
    let mut text: Vec<&Event> = vec![];
    let flush_group = |group: &mut Vec<&Event>, rows: &mut Vec<Row>| {
        if !group.is_empty() {
            rows.push(activity(group, turn, Some(o.detail), o));
            group.clear();
        }
    };
    let flush_text = |text: &mut Vec<&Event>, rows: &mut Vec<Row>| {
        if let Some(first) = text.first() {
            rows.push(Row::Text {
                id: first.seq,
                events: text.iter().map(|e| e.seq).collect(),
                reply: false,
                turn,
                fold: true,
                summary: None,
                open: None,
                gap: Gap::None,
            });
            text.clear();
        }
    };
    for &e in work {
        let r = if said.here.contains(&e.seq) { Role::Pinned } else { role(e) };
        if r == Role::Tool && o.unfolds && unfold::stands_alone(e) {
            flush_text(&mut text, &mut rows);
            flush_group(&mut group, &mut rows);
            rows.push(activity(&[e], turn, Some(true), o));
        // A skill read sits among the calls it came from.
        } else if r == Role::Tool || matches!(e.kind(), EventKind::MemberThought | EventKind::SkillUsed) {
            flush_text(&mut text, &mut rows);
            group.push(e);
        } else if r == Role::Message {
            flush_group(&mut group, &mut rows);
            if text.first().is_some_and(|f| f.actor != e.actor) {
                flush_text(&mut text, &mut rows);
            }
            text.push(e);
        } else {
            flush_group(&mut group, &mut rows);
            flush_text(&mut text, &mut rows);
            // A subagent at work stays in view, whatever its turn does, and so does one that failed in a chat.
            let kids = &o.st.subagents;
            let stays = matches!(r, Role::Pinned | Role::Opener)
                || (handed(e) && (kids.at_work(e, o.words) || (o.unfolds && kids.failed(e))));
            rows.push(item(e, Some(turn), !stays));
        }
    }
    flush_group(&mut group, &mut rows);
    flush_text(&mut text, &mut rows);
    let last = rows.iter().rposition(|r| matches!(r, Row::Activity { .. }));
    let sole = rows.len() == 1 && last.is_some();
    // Calls are all the turn did: the turn's own line sums them up, so they need no line of their own.
    // A chat's was in view while it went on (`unfold`), and looks the same once it is over.
    if sole
        && !o.unfolds
        && let Row::Activity { open, .. } = &mut rows[0]
    {
        *open = None;
        return rows;
    }
    // While the turn runs, its newest calls are open: that is where the agent is now. Not in a chat, where
    // they would fold again as soon as it went on.
    if let Some(k) = last.filter(|_| running && !o.unfolds)
        && let Row::Activity { open, .. } = &mut rows[k]
    {
        *open = Some(true);
    }
    rows
}

/// What call `e` changed: nothing where it failed or was cancelled, whose record has what it would have.
pub(super) fn changes(e: &Event) -> &[Value] {
    let d = data(e);
    match d["status"].as_str().and_then(CallEnd::parse) {
        Some(CallEnd::Failed | CallEnd::Cancelled) => &[],
        _ => list(&d["diffs"]),
    }
}

/// The files the calls of a turn changed, with lines added and removed over all their edits.
fn edited(items: &[&Event], counts: &dyn Fn(i64, usize) -> (usize, usize)) -> Vec<EditedFile> {
    let mut files: Vec<EditedFile> = vec![];
    for e in items.iter().filter(|e| e.kind() == EventKind::ToolCall) {
        for (index, x) in changes(e).iter().enumerate() {
            let path = text(&x["path"]);
            let (added, removed) = counts(e.seq, index);
            let change = ChangeRef { seq: e.seq, index };
            match files.iter_mut().find(|f| f.path == path) {
                Some(f) => {
                    f.changes.push(change);
                    f.added += added;
                    f.removed += removed;
                }
                None => files.push(EditedFile { path, added, removed, changes: vec![change] }),
            }
        }
    }
    files
}

/// The files a conversation's turns changed, each once with every change to it, the one changed
/// last first.
pub fn edited_files(rows: &[Row]) -> Vec<EditedFile> {
    let turns = rows.iter().filter_map(|r| match r {
        Row::Edits { files, .. } => Some(files),
        _ => None,
    });
    let mut out: Vec<EditedFile> = vec![];
    for f in turns.flatten() {
        let mut f = f.clone();
        if let Some(i) = out.iter().position(|o| o.path == f.path) {
            let before = out.remove(i);
            f.added += before.added;
            f.removed += before.removed;
            f.changes.splice(0..0, before.changes);
        }
        out.push(f);
    }
    out.reverse();
    out
}

/// The space above each row, after the row before it (`Gap`).
fn gaps(rows: &mut [Row], evs: &[&Event]) {
    let opener = |seq: i64| evs.iter().find(|e| e.seq == seq).is_some_and(|e| role(e) == Role::Opener);
    let mut prev_opener = false;
    for (i, r) in rows.iter_mut().enumerate() {
        let (gap, is_opener) = match r {
            Row::Section { .. } => (Gap::Round, false),
            Row::Item { seq, .. } => {
                let o = opener(*seq);
                // A prompt right under the message it carries sits with it.
                (
                    if prev_opener {
                        Gap::Half
                    } else if o {
                        Gap::Round
                    } else {
                        Gap::Half
                    },
                    o,
                )
            }
            Row::Head { .. } | Row::Edits { .. } => (Gap::Block, false),
            Row::Activity { .. } | Row::Older { .. } => (Gap::Line, false),
            Row::Text { reply, .. } => (if *reply { Gap::Block } else { Gap::Loose }, false),
            Row::Post { .. } => (Gap::Round, false),
        };
        *r.gap_mut() = if i == 0 { Gap::None } else { gap };
        prev_opener = is_opener;
    }
}
