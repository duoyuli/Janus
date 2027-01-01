//! What the run page shows around the board, written once for every client: the delivery folded
//! to one line, the delivery as text to copy, what the round made, the
//! inspector's lists of changes, files and deliverables, each subtask page's trace and setting,
//! and the project page's notes on where the run works.

use super::acts::purpose_of;
use super::aside::SectionNote;
use super::dispatched::{Dispatched, FromRecord};
use super::docs::{Doc, Source, tilde};
use super::issues::IssueView;
use super::review::{Review, ReviewStage};
use super::state::{Published, Publisher};
use super::words::Words;
use super::{DeliveryView, OutputView, RunState, SubtaskShown, SubtaskView, list, text, texts};
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::text::{clip, short_sha};
use janus_base::tr;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::run::event_data::OutputKind;
use janus_model::run::issues::{Issue, IssueKind};
use janus_model::run::status::MergeState;
use janus_model::tools::janus_echo;
use janus_model::worktrees::PlaceWhy;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The run page's own lines and lists (`RecordView::page`).
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    /// The page's title: a goal and a chat as the lists call them, a consolidation by what it
    /// does, a Loop's session by the Loop's name as it is now.
    pub title: String,
    /// Under the title of a stopped goal the service no longer holds: nothing can be done in it.
    pub subtitle: Option<String>,
    /// A consolidation that ended without finishing: that the memories it changed stay. `None` for one
    /// that finished or is at work, and for other runs.
    pub unfinished: Option<String>,
    /// The delivery card's headings, which say they are this round's once there was an earlier one.
    pub headings: Headings,
    /// The latest delivery in one line, while something still comes of it; `None` where it rests with
    /// the person (`ReviewStage::Delivered`, `Blocked`) and before any delivery.
    pub review_line: Option<String>,
    /// The latest delivery as text to copy: the conclusion, what it made, what is not resolved, what
    /// to decide, where the result is, and the report. `None` before any delivery.
    pub summary: Option<String>,
    /// The run card's 「子任务 2 / 3」 (succeeded of all), before the ledger's numbers; `None`
    /// before the lead hands out any.
    pub progress: Option<String>,
    /// What the latest delivery's round made.
    pub changes: Changes,
    /// The page Janus published of what the latest delivery leaves unresolved, as its card; `None` when
    /// it left nothing.
    pub issues_page: Option<super::lines::ArtifactLine>,
    /// Beside the lead's conversation: each subtask's newest diff (the whole run's first), its newest
    /// other outputs, and the documents the deliveries hand over that are not among those.
    pub inspector: Inspector,
    /// Each subtask's page, by its id.
    pub subtasks: BTreeMap<String, SubtaskPage>,
    /// Where a goal run changes files and why, and where its result goes; none for one from before that was
    /// on record.
    pub git: Option<GitPlace>,
    /// For a chat that works in a copy; none for one in the folder itself or in a directory of its own.
    pub copy: Option<ChatCopy>,
    /// What a chat that hands work out changes: nothing itself. The composer says it in the place of
    /// `copy`'s note.
    pub note: Option<String>,
    /// What the chat's digital employee dispatched; `None` before it did, and at a replayed position.
    pub dispatched: Option<Dispatched>,
    /// The chat that dispatched this record, while there is one.
    pub from: Option<FromRecord>,
    /// Over a team's goal that a chat or the steward handed out: who did, with the person's own words;
    /// `None` for the person's own, and in a chat, whose messages say it (`Bubble::by`).
    pub goal_by: Option<super::lines::SentBy>,
}

/// What the composer of a chat in a copy says.
#[derive(Clone, Debug, Serialize)]
pub struct ChatCopy {
    /// 「在副本里改」.
    pub note: String,
    /// What is not on the person's branch yet; none when all of it is.
    pub left: Option<LeftInCopy>,
}

#[derive(Clone, Debug, Serialize)]
pub struct LeftInCopy {
    /// 「5 个文件还在副本里，没进 main」.
    pub text: String,
    /// Its diff, to review.
    pub diff: OutputView,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Headings {
    /// Over what the round made.
    pub result: String,
    /// Over what is not resolved, in the text to copy.
    #[serde(skip)]
    pub unresolved: String,
    /// Over the known gaps, there too.
    #[serde(skip)]
    pub gaps: String,
    /// Over what the lead leaves for the person to decide.
    pub decisions: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    /// The round's diff output, to review.
    pub diff: Option<OutputView>,
    /// 「改了 2 个文件」, with their names when there is no diff to open; empty when none changed.
    pub files: String,
    /// The pages the lead published as Artifacts in the round, as their cards in the conversation read, each at its newest version then,
    /// in the order first published.
    pub reports: Vec<super::lines::ArtifactLine>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspector {
    pub diffs: Vec<OutputView>,
    pub files: Vec<OutputView>,
    pub delivered: Vec<Doc>,
    /// Markdown files the agents' tool calls wrote, not delivered yet, outside Git: in a Git
    /// repository the diffs show what changed once a subtask is done. Files the agents only read or
    /// mentioned are not the run's files.
    pub written: Vec<Doc>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubtaskPage {
    /// Its execution trace: its own events, and those that name it, one row each.
    pub trace: Vec<TraceRow>,
    /// The subtasks that wait on it.
    pub downstream: Vec<String>,
    /// 「负责 a、b · 做完先挑错」, empty when there is nothing to say of it.
    pub structure: String,
    /// Its latest attempt's setting: Agent, isolation, session and working directory.
    pub env: Vec<Line>,
    /// The issues found with its work; for a critique, those it found.
    pub issues: Vec<IssueView>,
}

/// One row of a subtask's execution trace (the apps' `TimelineRow`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TraceRow {
    pub seq: i64,
    pub ts: i64,
    /// An attempt's start is a header of its own; every other event is a row.
    pub attempt: Option<AttemptHead>,
    /// What kind of event it is, as a symbol (`EventMark`) and its colour.
    pub mark: EventMark,
    /// Who did it, by name.
    pub who: String,
    pub text: String,
    /// What else the row shows under its text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<Detail>,
}

/// The header of an attempt in a trace.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptHead {
    /// 「尝试 2」.
    pub title: String,
    /// Its Agent by name, with the note after it (` · 接上原会话`).
    pub agent_name: String,
    /// The ACP session id, cut short.
    pub session: String,
    /// Where it works: its Git facts, else its working directory.
    pub place: String,
}

/// What a trace row shows under its text: the call and its answer (`call`), a note in a tone
/// (`note`), or a command (`code`).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    pub kind: &'static str,
    pub text: String,
    pub tone: Tone,
}

/// An event kind as a symbol and a colour: a name both clients draw their own way, and no colour
/// for the quiet ones.
#[derive(Clone, Debug, Serialize)]
pub struct EventMark {
    pub icon: &'static str,
    pub tone: Option<Tone>,
}

/// The symbol and colour of an event of `kind` (the apps' `L.icon`, `L.tone(of:)`).
pub fn event_mark(kind: EventKind) -> EventMark {
    let icon = match kind {
        EventKind::RunCreated => "created",
        EventKind::RunCancelled | EventKind::RunRoundStopped | EventKind::RunInterrupted | EventKind::WorkStopped => {
            "stop"
        }
        EventKind::RunPaused | EventKind::QuotaRanOut => "pause",
        EventKind::RunResumed | EventKind::AttemptStarted | EventKind::QuotaSettled => "start",
        EventKind::SubtaskReady => "next",
        EventKind::SubtaskAssigned | EventKind::CritiqueOpened => "assign",
        EventKind::AttemptFailed
        | EventKind::ApprovalDenied
        | EventKind::SubtaskFailed
        | EventKind::LeadFailed
        | EventKind::RunFailed => "fail",
        EventKind::SubtaskRetryScheduled | EventKind::RunRecovered | EventKind::SessionHandedBack => "retry",
        EventKind::SubtaskReopened | EventKind::IssueSentBack => "reopen",
        EventKind::ResultSubmitted => "submit",
        EventKind::SubtaskSucceeded
        | EventKind::ApprovalGranted
        | EventKind::RunMerged
        | EventKind::WorkMerged
        | EventKind::IssueResolved
        | EventKind::ToolCompleted => "done",
        EventKind::WorkDispatched => "assign",
        EventKind::OutputCreated | EventKind::ArtifactPublished => "output",
        EventKind::ContextHandoff => "handoff",
        EventKind::QuestionAsked => "question",
        EventKind::QuestionEscalated | EventKind::QuestionReturned => "escalate",
        EventKind::QuestionAnswered
        | EventKind::InputRequested
        | EventKind::ResultAmended
        | EventKind::IssueReworked
        | EventKind::IssueRequired
        | EventKind::UserMessage => "write",
        EventKind::AnswerDelivered | EventKind::InputAnswered | EventKind::DecisionWithdrawn => "reply",
        EventKind::ApprovalRequested => "flag",
        EventKind::RunDelivered => "delivered",
        EventKind::SubtaskBlocked => "blocked",
        EventKind::SubtaskSkippedByDecision | EventKind::SessionPrompt => "forward",
        EventKind::SessionParked | EventKind::SessionRetrying | EventKind::SessionCompaction => "waiting",
        EventKind::ToolCall | EventKind::ToolStarted | EventKind::BackgroundStarted | EventKind::BackgroundEnded => {
            "tool"
        }
        EventKind::MessageRouted
        | EventKind::MessageDelivered
        | EventKind::SessionMoved
        | EventKind::SessionReplaced
        | EventKind::LoopHandedOver
        | EventKind::LoopRetuned => "route",
        EventKind::MemberMessage => "quote",
        EventKind::SessionTakenOver => "hand",
        EventKind::SessionInterrupted => "interrupt",
        EventKind::SubtaskConflict | EventKind::IssueRaised => "warning",
        EventKind::LeadStalled | EventKind::SubtaskStalled => "stall",
        EventKind::SubtaskSplitRequested => "split",
        _ => "dot",
    };
    EventMark { icon, tone: event_tone(kind) }
}

/// The colour of an event of `kind`, the same on the page and in a conversation's lines; none
/// for the quiet ones.
pub(super) fn event_tone(kind: EventKind) -> Option<Tone> {
    match kind {
        EventKind::SubtaskSucceeded
        | EventKind::ApprovalGranted
        | EventKind::InputAnswered
        | EventKind::RunDelivered
        | EventKind::RunMerged
        | EventKind::WorkMerged => Some(Tone::Green),
        EventKind::QuestionAsked
        | EventKind::QuestionEscalated
        | EventKind::QuestionReturned
        | EventKind::ApprovalRequested
        | EventKind::InputRequested
        | EventKind::RunPaused
        | EventKind::QuotaRanOut
        | EventKind::SessionTakenOver
        | EventKind::SessionInterrupted
        | EventKind::UserMessage
        | EventKind::SubtaskConflict
        | EventKind::LeadStalled
        | EventKind::SubtaskStalled
        | EventKind::IssueRaised
        | EventKind::SubtaskSplitRequested => Some(Tone::Amber),
        EventKind::AttemptFailed
        | EventKind::ApprovalDenied
        | EventKind::RunCancelled
        | EventKind::SubtaskFailed
        | EventKind::LeadFailed
        | EventKind::RunFailed
        | EventKind::RunInterrupted => Some(Tone::Red),
        EventKind::MemberStatus
        | EventKind::ToolCall
        | EventKind::ToolCompleted
        | EventKind::BackgroundStarted
        | EventKind::BackgroundEnded
        | EventKind::TurnBegan
        | EventKind::SubtaskReady
        | EventKind::SessionParked => Some(Tone::Gray),
        EventKind::ToolStarted | EventKind::SessionPrompt => Some(Tone::Blue),
        _ => None,
    }
}

/// `e` puts a known gap on the list: something to know, so it is marked as the quiet ones are.
pub(super) fn quiet(e: &Event) -> bool {
    e.kind() == EventKind::IssueRaised && e.data.as_ref().is_some_and(|d| d["kind"] == json!(IssueKind::Gap))
}

/// One labelled line.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub label: String,
    pub value: String,
}

/// Where a run changes files, its worktree with what that was made from or the person's folder, and
/// where its result goes, for the person to read, with the places it can go instead.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitPlace {
    /// 「在副本里改，因为有 3 个文件没提交；从分支 main 的 af85866 切出」, and the uncommitted changes it
    /// started from.
    pub from: String,
    /// 「交付时合并到 main」, where the last merge-back put it, or that the latest delivery's
    /// result is held off it for work left unfinished.
    pub to: String,
    /// How to see a result that is on a new branch; none for one on the branch it started on.
    pub look: Option<Look>,
    /// The branch it started on, its own new one and the other new one the person named, the one
    /// in use chosen; empty when only one.
    pub targets: Vec<TargetChoice>,
}

/// How to see a result on a new branch: `text` says it, `command` is what to run.
#[derive(Clone, Debug, Serialize)]
pub struct Look {
    pub text: String,
    pub command: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetChoice {
    pub label: String,
    pub chosen: bool,
    /// The request body of `POST /api/runs/{id}/actions` that chooses it.
    pub body: Value,
}

/// The events that belong to each subtask's trace, collected as they are folded.
#[derive(Clone, Debug, Default)]
pub(super) struct TraceFold {
    events: BTreeMap<String, Vec<Event>>,
    /// Each subtask's latest `attempt.started`, for its setting.
    started: BTreeMap<String, Value>,
}

impl TraceFold {
    pub(super) fn apply(&mut self, e: &Event, d: &Value) {
        if matches!(e.kind(), EventKind::ToolStarted | EventKind::ToolCall) && janus_echo(d) {
            return;
        }
        let mut named: Vec<String> = e.subtask.iter().cloned().collect();
        let target = text(&d["target"]);
        if !target.is_empty() {
            named.push(target);
        }
        named.extend(texts(&d["subtasks"]));
        named.extend(texts(&d["unlocked"]));
        named.sort();
        named.dedup();
        for t in named {
            self.events.entry(t).or_default().push(e.clone());
        }
        if let (EventKind::AttemptStarted, Some(t)) = (e.kind(), &e.subtask) {
            self.started.insert(t.clone(), d.clone());
        }
    }
}

/// The run page's lines and lists for `view` once it has its documents and title.
pub(super) fn page(st: &RunState, traces: &TraceFold, view: &super::RecordView, w: &Words, only: Option<&str>) -> Page {
    let (review, docs, title, sessions) = (view.review.as_ref(), &view.docs, view.title.as_str(), &view.sessions);
    let headings = headings(st.deliveries.len() > 1, w.lang);
    let changes = result_of(st).map(|r| changes(st, r, w)).unwrap_or_default();
    let result = result_of(st);
    Page {
        title: page_title(st.run.kind, title, w),
        subtitle: (st.run.kind == RecordKind::Goal && view.read_only)
            .then(|| w.lang.pick("只读 · 这个任务已停止", "Read-only · This run was stopped").to_string()),
        unfinished: unfinished(st, view, w),
        review_line: match (result, review) {
            (Some(_), Some(rv)) => review_line(rv.stage, st, w),
            _ => None,
        },
        summary: result.map(|r| summary(st, r, review, &changes, &headings, title, w)),
        headings,
        progress: (!st.subtasks.is_empty()).then(|| {
            let (done, all) =
                (st.subtasks.iter().filter(|t| t.status == SubtaskShown::Succeeded).count(), st.subtasks.len());
            tr!(w.lang, "子任务 {done} / {all}", "Subtasks: {done} / {all}")
        }),
        changes,
        issues_page: result
            .and_then(|r| published(st, r, Publisher::Janus).last())
            .map(|p| super::lines::artifact(p, st, w.lang)),
        inspector: inspector(st, docs),
        subtasks: st
            .subtasks
            .iter()
            .map(|t| {
                let key = super::sessions::subtask_key(&t.id);
                let notes = sessions.get(&key).map(|v| &v.notes);
                (t.id.clone(), subtask_page(st, traces, notes, &t.id, only.is_none_or(|k| k == key), w))
            })
            .collect(),
        git: work_place(st, w),
        copy: chat_copy(st, w.lang),
        ..Page::default()
    }
}

/// The run's latest delivery, for a goal run.
fn result_of(st: &RunState) -> Option<&DeliveryView> {
    st.result().filter(|_| !st.run.kind.solo().is_some())
}

/// The delivery card's headings, `again` after an earlier delivery.
fn headings(again: bool, l: janus_base::lang::Lang) -> Headings {
    Headings {
        result: match again {
            true => l.pick("这一轮的成果", "What This Round Made"),
            false => l.pick("成果", "What It Made"),
        }
        .into(),
        unresolved: l.pick("没解决的问题", "Unresolved Problems").into(),
        gaps: l.pick("已知缺口", "Known Gaps").into(),
        decisions: l.pick("要你决定的事", "For You to Decide").into(),
    }
}

/// The page's title for a run of `kind` the lists call `listed`.
fn page_title(kind: RecordKind, listed: &str, w: &Words) -> String {
    match kind {
        RecordKind::Goal | RecordKind::Solo(SoloKind::Chat) => listed.to_string(),
        RecordKind::Solo(SoloKind::Consolidation) => {
            w.lang.pick("整理项目记忆", "Consolidate Project Memory").to_string()
        }
        RecordKind::Solo(SoloKind::Loop) => w.loop_title.clone().unwrap_or_else(|| listed.to_string()),
    }
}

/// What a consolidation's page says when it ended without finishing: why, when the agent's
/// words make a problem of it the page shows under this line, and that the memories it changed stay.
fn unfinished(st: &RunState, view: &super::RecordView, w: &Words) -> Option<String> {
    if st.run.kind != RecordKind::Solo(SoloKind::Consolidation) || view.consolidated.is_some() {
        return None;
    }
    let l = w.lang;
    match st.run.status {
        Some(RecordStatus::Failed) if !st.run.error.is_empty() => Some(
            l.pick(
                "这次整理没有完成，已经改的记忆保留，可以在项目页重新整理",
                "This consolidation did not finish. The memories already changed stay; you can consolidate again from the project page",
            )
            .into(),
        ),
        Some(RecordStatus::Failed | RecordStatus::Interrupted) => Some(
            l.pick(
                "这次整理没有完成：会话中断了。已经改的记忆保留，可以在项目页重新整理。",
                "This consolidation did not finish: the session broke off. The memories already changed stay; you can consolidate again from the project page.",
            )
            .into(),
        ),
        _ => None,
    }
}

fn review_line(stage: ReviewStage, st: &RunState, w: &Words) -> Option<String> {
    let l = w.lang;
    let line = match stage {
        ReviewStage::Delivered | ReviewStage::Blocked => return None,
        ReviewStage::Resolving => l
            .pick(
                "结果没能直接合并到你的分支，你的目录和分支都没动。负责人在处理，需要你决定时会在对话里问你，处理完再次交付。",
                "The result could not go straight onto your branch; your folder and branch are untouched. The lead is handling it, asks you in the conversation when it is your call, and delivers again.",
            )
            .into(),
        ReviewStage::LeadWorking => {
            l.pick("负责人在处理你的消息。", "The lead is working on your message.").into()
        }
        // What is left of the round is its critique, and what comes of that.
        ReviewStage::ProjectWorking if st.subtasks.iter().all(|t| t.critique.is_some() || t.status.is_ended()) => l
            .pick(
                "这一轮的成果正在挑错和修改，之后再次交付。",
                "This round's result is being critiqued and fixed; it is delivered again after that.",
            )
            .into(),
        ReviewStage::ProjectWorking => l
            .pick(
                "负责人派了新的子任务，做完后再次交付。",
                "The lead handed out new subtasks; it delivers again when they are done.",
            )
            .into(),
        ReviewStage::Asking => l
            .pick(
                "有事等你回答，在你和负责人的对话里。回答后负责人接着做。",
                "Something waits for your answer in your conversation with the lead. The lead goes on once you answer.",
            )
            .into(),
        ReviewStage::Held => l
            .pick(
                "你打断了负责人这一轮，它在等你。这一轮改的东西还没有交付。",
                "You interrupted the lead's turn and it is waiting for you. What this turn changed is not delivered yet.",
            )
            .into(),
        ReviewStage::Stopped => {
            l.pick("交付之后任务停下了，原因写在页面顶部。", "The run stopped after this delivery; the top of the page says why.").into()
        }
    };
    Some(line)
}

/// The delivery under review as text: what its card shows, and the lead's whole report.
fn summary(
    st: &RunState,
    r: &DeliveryView,
    review: Option<&Review>,
    made: &Changes,
    heads: &Headings,
    title: &str,
    w: &Words,
) -> String {
    let l = w.lang;
    let d = &r.d;
    let mut lines = vec![tr!(l, "已完成：{title}", "Completed: {title}")];
    if st.deliveries.len() > 1 {
        let n = r.n;
        lines.push(tr!(l, "第 {n} 次交付", "Delivery {n}"));
    }
    let headline = text(&d["headline"]);
    if !headline.is_empty() {
        lines.push(headline);
    }
    let mut section = |head: &str, items: Vec<String>| {
        if !items.is_empty() {
            lines.push(String::new());
            lines.push(format!("{head}{}", l.pick("：", ":")));
            lines.extend(items.into_iter().map(|i| format!("- {i}")));
        }
    };
    let reports = made.reports.iter().map(|p| {
        let (title, artifact, version) = (&p.title, &p.artifact, p.version);
        tr!(l, "{title}（Artifact {artifact} v{version}）", "{title} (artifact {artifact} v{version})")
    });
    let files = Some(made.files.clone()).filter(|f| !f.is_empty());
    section(&heads.result, reports.chain(files).collect());
    if let Some(rv) = review {
        section(&heads.unresolved, w.unresolved(rv));
        section(&heads.gaps, w.known_gaps(rv));
        section(&heads.decisions, rv.decisions.clone());
    }
    for more in [text(&d["merge"]["note"]), text(&d["summary"])] {
        if !more.is_empty() {
            lines.push(String::new());
            lines.push(more);
        }
    }
    lines.join("\n")
}

/// How many changed files are named where there is no diff to open.
const NAMED_FILES: usize = 5;

/// What the round made: its diff to review, the files it changed and the lead's reports.
fn changes(st: &RunState, r: &DeliveryView, w: &Words) -> Changes {
    let l = w.lang;
    let is_diff = |path: &str| st.outputs.iter().find(|a| a.path == path && a.kind.is_diff());
    let diff = list(&r.d["deliverables"]).iter().find_map(|a| is_diff(&text(&a["path"]))).cloned();
    let changed = texts(&r.d["changed"]);
    let n = changed.len();
    let mut files = if n == 0 { String::new() } else { tr!(l, "改了 {n} 个文件", "Files changed: {n}") };
    if diff.is_none() && n > 0 {
        let names = changed.iter().take(NAMED_FILES).cloned().collect::<Vec<_>>().join(w.and());
        let more = if n > NAMED_FILES { "…" } else { "" };
        files += &tr!(l, "：{names}{more}", " · {names}{more}");
    }
    Changes { diff, files, reports: reports(st, r, w) }
}

/// What the lead published from its own conversation in `r`'s round, between the delivery before
/// it and it: one per artifact, at the version it had reached.
fn reports(st: &RunState, r: &DeliveryView, w: &Words) -> Vec<super::lines::ArtifactLine> {
    let mut out: Vec<super::lines::ArtifactLine> = vec![];
    for p in published(st, r, Publisher::Lead) {
        let card = super::lines::artifact(p, st, w.lang);
        match out.iter_mut().find(|o| o.artifact == p.artifact) {
            Some(o) => *o = card,
            None => out.push(card),
        }
    }
    out
}

/// What `by` published in `r`'s round.
fn published<'a>(st: &'a RunState, r: &DeliveryView, by: Publisher) -> impl Iterator<Item = &'a Published> {
    let (from, to) = (r.since, r.seq);
    st.artifacts.iter().filter(move |p| p.by == by && p.seq > from && p.seq < to)
}

/// The newest output of each subtask and kind (and name, for files): an older attempt's is history.
fn latest<'a>(xs: impl Iterator<Item = &'a OutputView>) -> Vec<OutputView> {
    let mut xs: Vec<&OutputView> = xs.collect();
    xs.sort_by_key(|a| std::cmp::Reverse(a.seq));
    let mut seen = std::collections::HashSet::new();
    xs.into_iter()
        .filter(|a| seen.insert(format!("{}/{}/{}", a.subtask, a.kind, if a.kind.is_diff() { "" } else { &a.name })))
        .cloned()
        .collect()
}

fn chat_copy(st: &RunState, l: Lang) -> Option<ChatCopy> {
    if st.run.kind.solo().is_none() || st.run.repo.is_empty() {
        return None;
    }
    let left = st.run.left.as_ref().and_then(|c| {
        let diff = st.outputs.iter().rfind(|o| o.path == c.path)?.clone();
        Some(LeftInCopy { text: c.words(l)?, diff })
    });
    Some(ChatCopy { note: l.pick("在副本里改", "Works in a copy").into(), left })
}

fn inspector(st: &RunState, docs: &[Doc]) -> Inspector {
    // Once all a chat did is on the branch there is nothing to review.
    let gone = |a: &OutputView| st.run.kind.solo().is_some() && st.run.left.as_ref().is_none_or(|c| c.path != a.path);
    let mut diffs = latest(st.outputs.iter().filter(|a| a.kind.is_diff() && !gone(a)));
    // The whole run's diff first: it is what accepting brings back, the lead's own edits included.
    diffs.sort_by_key(|a| a.kind != OutputKind::RunChanges);
    let files = latest(st.outputs.iter().filter(|a| !a.kind.is_diff()));
    let delivered = docs
        .iter()
        .filter(|d| d.source == Source::Deliverable && !files.iter().any(|f| f.path == d.path))
        .cloned()
        .collect();
    let written = if st.run.git {
        vec![]
    } else {
        docs.iter()
            .filter(|d| d.source == Source::Written && !files.iter().any(|f| f.path == d.path))
            .cloned()
            .collect()
    };
    Inspector { diffs, files, delivered, written }
}

fn subtask_page(
    st: &RunState,
    traces: &TraceFold,
    notes: Option<&BTreeMap<i64, SectionNote>>,
    id: &str,
    with_trace: bool,
    w: &Words,
) -> SubtaskPage {
    let l = w.lang;
    let Some(t) = st.subtask(id) else { return SubtaskPage::default() };
    let mut structure = vec![];
    if !t.owns.is_empty() {
        let owns = t.owns.join(w.and());
        structure.push(tr!(l, "负责 {owns}", "Owns {owns}"));
    }
    if let Some(c) = &t.critique {
        structure.push(w.critique_of(c));
    }
    if t.critiqued {
        structure.push(l.pick("做完先挑错，下游等它", "Critiqued once done, before what depends on it starts").into());
    }
    let null = Value::Null;
    let started = traces.started.get(id).unwrap_or(&null);
    let cfg = &started["config"];
    let mut agent = vec![];
    let name = text(&started["agentName"]);
    agent.push(if name.is_empty() { w.agent_name(&t.member) } else { name });
    let model = text(&cfg["model"]);
    if !model.is_empty() {
        let effort = text(&cfg["effort"]);
        agent.push(if effort.is_empty() { model } else { format!("{model} ({effort})") });
    }
    let mode = [text(&cfg["label"]), text(&cfg["mode"])].into_iter().find(|m| !m.is_empty());
    if let Some(mode) = mode {
        agent.push(tr!(l, "权限：{mode}", "Permissions: {mode}"));
    }
    let info = &started["agentInfo"];
    if !info.is_null() && info != &Value::Object(Default::default()) {
        agent.push(format!("{} {}", text(&info["name"]), text(&info["version"])));
    }
    agent.retain(|s| !s.is_empty());
    let enforcement = text(&started["enforcement"]);
    let last = t.attempts.last();
    let line = |label: &str, value: String| Line { label: label.into(), value };
    SubtaskPage {
        trace: traces
            .events
            .get(id)
            .filter(|_| with_trace)
            .map(|evs| evs.iter().map(|e| trace_row(e, notes.and_then(|n| n.get(&e.seq)), w)).collect())
            .unwrap_or_default(),
        downstream: st.subtasks.iter().filter(|x| x.deps.iter().any(|d| d == id)).map(|x| x.id.clone()).collect(),
        structure: structure.join(" · "),
        env: vec![
            line("Agent", agent.join(" · ")),
            line(l.pick("隔离方式", "Isolation"), if enforcement.is_empty() { "—".into() } else { enforcement }),
            line(l.pick("会话", "Sessions"), last.map(|a| a.session.clone()).unwrap_or_else(|| "—".into())),
            line(
                l.pick("工作目录", "Working Directory"),
                last.map(|a| a.workdir.clone()).unwrap_or_else(|| "—".into()),
            ),
        ],
        issues: issues(st, t, w),
    }
}

/// The issues found with subtask `t`'s work; for a critique, those it found.
fn issues(st: &RunState, t: &SubtaskView, w: &Words) -> Vec<IssueView> {
    let about = |i: &&Issue| match t.critique {
        Some(_) => i.critique.as_ref() == Some(&t.id),
        None => i.subtask.as_ref() == Some(&t.id),
    };
    st.critiques.issues.all().iter().filter(about).map(|i| IssueView::of(i, w)).collect()
}

/// Where the run works and where its result goes (`GitPlace`).
fn work_place(st: &RunState, w: &Words) -> Option<GitPlace> {
    if st.run.kind.solo().is_some() {
        return None;
    }
    let merge = st.result().and_then(|r| MergeState::of_delivery(&r.d));
    if !st.run.repo.is_empty() {
        return Some(git_place(&st.run, merge, w));
    }
    let (l, r) = (w.lang, &st.run);
    let from = r.place.as_ref()?.words(l);
    let to = if r.direct.is_empty() {
        l.pick("改动直接在文件夹里，Janus 不提交", "The changes stay in the folder; Janus commits nothing").to_string()
    } else {
        let b = &r.direct;
        match (merge, &r.last_merge) {
            (Some(MergeState::Held), _) => {
                tr!(l, "改动还没提交到 {b}：有没完成的", "Changes not committed to {b} yet: work left unfinished")
            }
            (Some(MergeState::Waiting), _) => tr!(
                l,
                "改动还没提交到 {b}：等别的活改完这个文件夹",
                "Changes not committed to {b} yet: something else is changing this folder"
            ),
            (Some(MergeState::Blocked), _) => tr!(l, "改动还没提交到 {b}", "Changes not committed to {b} yet"),
            (_, Some(last)) => {
                let at = short_sha(&last.result);
                tr!(l, "改动已提交到 {b}（{at}）", "Changes committed to {b} ({at})")
            }
            (_, None) => tr!(l, "交付时提交到 {b}", "Committed to {b} on delivery"),
        }
    };
    Some(GitPlace { from, to, look: None, targets: vec![] })
}

fn git_place(r: &super::RunInfo, merge: Option<MergeState>, w: &Words) -> GitPlace {
    let l = w.lang;
    let held = merge == Some(MergeState::Held);
    let base = short_sha(&r.base_ref);
    let mut from = if r.branch.is_empty() {
        tr!(l, "从提交 {base} 切出", "Made from commit {base}")
    } else {
        let b = &r.branch;
        tr!(l, "从分支 {b} 的 {base} 切出", "Made from {base} on branch {b}")
    };
    if r.carried > 0 {
        let n = r.carried;
        from += &tr!(l, "，带上了 {n} 个没提交的文件", ", with {n} uncommitted files");
    }
    // One from when every team worked in a copy has nothing to explain.
    if let Some(place) = r.place.as_ref().filter(|p| p.why != PlaceWhy::Team) {
        let why = place.words(l);
        from = tr!(l, "{why}；{from}", "{why}. {from}");
    }
    let target = r.merge_target();
    let new = target != r.branch;
    let last = r.last_merge.as_ref().filter(|m| !held && merge != Some(MergeState::Waiting) && m.branch == target);
    let to = if held {
        tr!(l, "结果还没放进 {target}：有没完成的", "Result not on {target} yet: work left unfinished")
    } else if merge == Some(MergeState::Waiting) {
        tr!(
            l,
            "结果还没放进 {target}：等另一个任务改完这个文件夹",
            "Result not on {target} yet: another run is changing this folder"
        )
    } else if let Some(last) = last {
        let at = short_sha(&last.result);
        match new {
            true => tr!(l, "结果在新分支 {target}（{at}）", "Result on the new branch {target} ({at})"),
            false => tr!(l, "结果已合并到 {target}（{at}）", "Result merged into {target} ({at})"),
        }
    } else if new {
        tr!(l, "交付时放到新分支 {target}", "Goes to the new branch {target} on delivery")
    } else {
        tr!(l, "交付时合并回 {target}", "Merged back into {target} on delivery")
    };
    let choice = |b: &str, label: String| TargetChoice {
        label,
        chosen: b == target,
        body: json!({ "type": "mergeTarget", "branch": b }),
    };
    let targets = if r.branch.is_empty() {
        vec![]
    } else {
        let b = &r.branch;
        let onto = |o: &str| choice(o, tr!(l, "放到新分支 {o}", "Onto the new branch {o}"));
        let mut all = vec![choice(b, tr!(l, "合并回原分支 {b}", "Back into branch {b}")), onto(&r.own_branch)];
        if new && target != r.own_branch {
            all.push(onto(target));
        }
        all
    };
    let look = last.filter(|_| new).map(|_| {
        let (repo, command) = (&r.repo, janus_model::worktrees::look_at(target));
        let text = tr!(
            l,
            "你现在的分支和目录没有动。要看结果，在 {repo} 里运行 {command}",
            "Your own branch and folder were left as they are. To see the result, run {command} in {repo}"
        );
        Look { text, command }
    });
    GitPlace { from, to, look, targets }
}

/// One event of a subtask's trace, as the subtask page shows it.
fn trace_row(e: &Event, note: Option<&SectionNote>, w: &Words) -> TraceRow {
    let l = w.lang;
    let null = Value::Null;
    let d = e.data.as_ref().unwrap_or(&null);
    let kind = e.kind();
    let attempt = (kind == EventKind::AttemptStarted).then(|| {
        let n = e.attempt.unwrap_or(0);
        AttemptHead {
            title: tr!(l, "尝试 {n}", "Attempt {n}"),
            agent_name: format!("{}{}", text(&d["agentName"]), note.map(|x| x.note.as_str()).unwrap_or("")),
            session: clip(&text(&d["session"]), 40),
            place: note.and_then(|x| x.git.clone()).unwrap_or_else(|| {
                let path = text(&d["workdir"]);
                tr!(l, "工作目录 {path}", "Working directory {path}")
            }),
        }
    });
    let plain = |kind: &'static str, text: String, tone: Tone| Some(Detail { kind, text, tone });
    let detail = match kind {
        EventKind::ToolCall | EventKind::ToolStarted | EventKind::ToolCompleted if purpose_of(e).is_some() => None,
        EventKind::ToolCall | EventKind::ToolStarted | EventKind::ToolCompleted => {
            let after = if kind == EventKind::ToolStarted {
                l.pick("等待返回…", "Waiting for the result…").to_string()
            } else {
                format!("→ {}", clip(&text(&d["output"]), 200))
            };
            plain("call", format!("{} {}\n{after}", text(&d["tool"]), clip(&text(&d["input"]), 200)), Tone::Gray)
        }
        EventKind::QuestionAsked => {
            let (q, options) = (text(&d["question"]), texts(&d["options"]).join(" / "));
            plain("note", tr!(l, "{q}\n选项：{options}", "{q}\nOptions: {options}"), Tone::Gray)
        }
        EventKind::QuestionAnswered if !text(&d["note"]).is_empty() => {
            let n = text(&d["note"]);
            plain("note", tr!(l, "补充说明：{n}", "Note: {n}"), Tone::Gray)
        }
        EventKind::AttemptFailed => plain("note", text(&d["error"]), Tone::Red),
        EventKind::SubtaskRetryScheduled => {
            let s = text(&d["strategy"]);
            let strategy = tr!(l, "重试策略：{s}", "Retry strategy: {s}");
            // How long it waits before the next attempt, as the scheduler set it (`retryAt`).
            let text = match d["retryAt"].as_i64().map(|at| ((at - e.ts).max(0) + 999) / 1000) {
                Some(secs) => {
                    tr!(l, "最早 {secs} 秒后重试。{strategy}", "Retrying in {secs}s at the earliest. {strategy}")
                }
                None => strategy,
            };
            plain("note", text, Tone::Gray)
        }
        EventKind::OutputCreated => plain(
            "note",
            format!("{}\n{} · sha256 {}…", text(&d["desc"]), tilde(&text(&d["path"])), text(&d["hash"])),
            Tone::Gray,
        ),
        EventKind::ResultSubmitted => {
            let unresolved = super::outcome::gaps(d, l);
            (!unresolved.is_empty()).then(|| Detail { kind: "note", text: unresolved.join("\n"), tone: Tone::Gray })
        }
        EventKind::ApprovalRequested if !d["plan"].is_null() => plain("note", text(&d["plan"]["text"]), Tone::Gray),
        EventKind::ApprovalRequested => {
            plain("code", format!("$ {}", janus_base::text::show_hidden(&text(&d["command"]))), Tone::Gray)
        }
        _ => None,
    };
    TraceRow {
        seq: e.seq,
        ts: e.ts,
        attempt,
        mark: if quiet(e) { EventMark { icon: "dot", tone: None } } else { event_mark(kind) },
        who: w.name(&e.actor),
        text: super::acts::in_a_word(e, l),
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Once a delivery is past review, one line says who it waits on; a delivery still waiting
    /// for the person is shown whole, with no line.
    #[test]
    fn a_delivery_past_review_says_who_it_waits_on() {
        let w = Words::of(janus_base::lang::Lang::En, &json!({}), jiff::tz::TimeZone::UTC);
        let st = RunState::default();
        let line = |stage: ReviewStage| review_line(stage, &st, &w);
        assert_eq!(line(ReviewStage::Delivered), None);
        assert_eq!(line(ReviewStage::Blocked), None);
        let waits_on = [
            (ReviewStage::Resolving, "The lead is handling it"),
            (ReviewStage::LeadWorking, "working on your message"),
            (ReviewStage::ProjectWorking, "critiqued and fixed"),
            (ReviewStage::Asking, "in your conversation with the lead"),
            (ReviewStage::Held, "You interrupted the lead's turn"),
            (ReviewStage::Stopped, "The run stopped after this delivery"),
        ];
        for (stage, says) in waits_on {
            let said = line(stage).unwrap();
            assert!(said.contains(says), "{stage:?}: {said}");
        }
    }
}
