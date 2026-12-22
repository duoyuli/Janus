//! What the run page shows around the board, written once for every client: the delivery folded
//! to one line, the delivery as text to copy, what the round changed and the deliveries before it,
//! the inspector's lists of changes, files and deliverables, each subtask page's trace and setting,
//! and the project page's notes on where the run works.

use super::aside::SectionNote;
use super::docs::{Doc, Source, tilde};
use super::evidence::{AcceptanceRow, DeliveryEvidence};
use super::review::{Review, ReviewStage};
use super::words::Words;
use super::{DeliveryView, OutputView, RunState, SubtaskShown, list, text, texts};
use janus_base::pill::Tone;
use janus_base::text::{clip, short_sha};
use janus_base::tr;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::run::event_data::OutputKind;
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
    /// The latest delivery in one line, at every stage but the two that wait for the person's
    /// review (`awaiting`, `blocked`); `None` then and before any delivery.
    pub review_line: Option<String>,
    /// The latest delivery as text to copy: the conclusion, what needs looking at, where the result
    /// is, each subtask's numbers and the report. `None` before any delivery.
    pub summary: Option<String>,
    /// The run card's 「子任务 2 / 3」 (succeeded of all), before the ledger's numbers; `None`
    /// before the lead hands out any.
    pub progress: Option<String>,
    /// What the latest delivery's round changed: the diff to review and the other deliverables.
    pub changes: Changes,
    /// The deliveries before the latest one, newest first.
    pub earlier: Vec<Earlier>,
    /// Beside the lead's conversation: each subtask's newest diff (the whole run's first), its newest
    /// other outputs, and the documents the deliveries hand over that are not among those.
    pub inspector: Inspector,
    /// Each subtask's page, by its id.
    pub subtasks: BTreeMap<String, SubtaskPage>,
    /// For a run in its own worktree: where its code came from and where it goes back.
    pub git: Option<GitPlace>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Headings {
    /// Over what the round changed.
    pub changes: String,
    /// Over the round's subtasks.
    pub subtasks: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    /// The round's diff output, to review.
    pub diff: Option<OutputView>,
    /// The other deliverables as the delivery lists them (`name`, `desc`, `path`, `seq`).
    pub others: Vec<Value>,
    /// The reports the lead published as Artifacts in the round, each at its newest version then,
    /// in the order first published.
    pub reports: Vec<ReportLink>,
    /// The round delivered reports and nothing else: no subtasks, no changed files, no other
    /// deliverables. The card then shows the reports as the result and leaves out what has nothing
    /// to say.
    pub report_only: bool,
}

/// A report the lead published in a round: what opens it and what it is called.
// @project-doc docs/domains/20261031-goal_mode.md#delivery_in_goal_mode
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportLink {
    pub artifact: String,
    pub version: u32,
    pub title: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Earlier {
    pub n: usize,
    pub seq: i64,
    /// Its conclusion, or its report's first line.
    pub line: String,
    pub accepted: bool,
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
    /// 「负责 a、b · 独立验证 T1」, empty when it owns and verifies nothing.
    pub structure: String,
    /// Its latest attempt's setting: Agent, isolation, session and working directory.
    pub env: Vec<Line>,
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
/// (`note`), a command (`code`), or the checks of a result with its risks (`checks`: the result's
/// lines are the view's `checks` at the row's seq).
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
        EventKind::RunCancelled | EventKind::RunInterrupted => "stop",
        EventKind::RunPaused | EventKind::QuotaRanOut => "pause",
        EventKind::RunResumed | EventKind::AttemptStarted | EventKind::QuotaSettled => "start",
        EventKind::SubtaskReady => "next",
        EventKind::SubtaskAssigned => "assign",
        EventKind::AttemptFailed
        | EventKind::ApprovalDenied
        | EventKind::SubtaskFailed
        | EventKind::VerificationFailed
        | EventKind::RunFailed => "fail",
        EventKind::SubtaskRetryScheduled | EventKind::RunRecovered | EventKind::SessionHandedBack => "retry",
        EventKind::SubtaskReopened => "reopen",
        EventKind::ResultSubmitted => "submit",
        EventKind::SubtaskSucceeded
        | EventKind::ApprovalGranted
        | EventKind::RunAccepted
        | EventKind::RunMerged
        | EventKind::VerificationPassed
        | EventKind::ToolCompleted => "done",
        EventKind::OutputCreated | EventKind::ArtifactPublished => "output",
        EventKind::ContextHandoff => "handoff",
        EventKind::QuestionAsked => "question",
        EventKind::QuestionEscalated => "escalate",
        EventKind::QuestionAnswered | EventKind::InputRequested | EventKind::ResultAmended | EventKind::UserMessage => {
            "write"
        }
        EventKind::AnswerDelivered | EventKind::InputAnswered | EventKind::DecisionWithdrawn => "reply",
        EventKind::ApprovalRequested => "flag",
        EventKind::RunDelivered => "delivered",
        EventKind::SubtaskBlocked => "blocked",
        EventKind::SubtaskSkippedByDecision | EventKind::SessionPrompt => "forward",
        EventKind::VerificationStarted | EventKind::SessionParked => "waiting",
        EventKind::ToolCall | EventKind::ToolStarted => "tool",
        EventKind::MessageRouted | EventKind::MessageDelivered | EventKind::SessionMoved => "route",
        EventKind::MemberMessage => "quote",
        EventKind::SessionTakenOver => "hand",
        EventKind::SessionInterrupted => "interrupt",
        EventKind::SubtaskConflict => "warning",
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
        | EventKind::RunAccepted
        | EventKind::RunMerged => Some(Tone::Green),
        EventKind::QuestionAsked
        | EventKind::QuestionEscalated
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
        | EventKind::SubtaskSplitRequested => Some(Tone::Amber),
        EventKind::AttemptFailed
        | EventKind::ApprovalDenied
        | EventKind::RunCancelled
        | EventKind::SubtaskFailed
        | EventKind::RunFailed
        | EventKind::RunInterrupted => Some(Tone::Red),
        EventKind::MemberStatus
        | EventKind::ToolCall
        | EventKind::ToolCompleted
        | EventKind::SubtaskReady
        | EventKind::SessionParked => Some(Tone::Gray),
        EventKind::ToolStarted | EventKind::SessionPrompt => Some(Tone::Blue),
        _ => None,
    }
}

/// One labelled line.
#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub label: String,
    pub value: String,
}

/// Where a run's worktree was made from and where its result goes, for the person to read, with
/// the places it can go instead.
// @project-doc docs/architecture/20261206-macos_run_page.md#run_group
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitPlace {
    /// 「从分支 main 的 af85866 切出」, and the uncommitted changes it started from.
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
// @project-doc docs/architecture/20261206-macos_screens.md#run_page
pub(super) fn page(st: &RunState, traces: &TraceFold, view: &super::RecordView, w: &Words, only: Option<&str>) -> Page {
    let (review, delivery, docs, title, sessions) =
        (view.review.as_ref(), view.delivery.as_ref(), &view.docs, view.title.as_str(), &view.sessions);
    let result = st.result().filter(|_| !st.run.kind.solo().is_some());
    Page {
        title: page_title(st.run.kind, title, w),
        subtitle: (st.run.kind == RecordKind::Goal && view.read_only)
            .then(|| w.lang.pick("只读 · 这个任务已停止", "Read-only · This run was stopped").to_string()),
        unfinished: unfinished(st, view, w),
        headings: headings(st.deliveries.len() > 1, w.lang),
        review_line: match (result, review) {
            (Some(r), Some(rv)) => review_line(r, rv.stage, w),
            _ => None,
        },
        summary: result.map(|r| summary(st, r, review, delivery, title, w)),
        progress: (!st.subtasks.is_empty()).then(|| {
            let (done, all) =
                (st.subtasks.iter().filter(|t| t.status == SubtaskShown::Succeeded).count(), st.subtasks.len());
            tr!(w.lang, "子任务 {done} / {all}", "Subtasks: {done} / {all}")
        }),
        changes: result.map(|r| changes(st, r)).unwrap_or_default(),
        earlier: result.map(|r| earlier(st, r)).unwrap_or_default(),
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
        git: (!st.run.repo.is_empty()).then(|| git_place(&st.run, held(st), w)),
    }
}

/// The delivery card's headings, `again` after an earlier delivery.
fn headings(again: bool, l: janus_base::lang::Lang) -> Headings {
    let (changes, subtasks) = match again {
        true => {
            (l.pick("这一轮改了什么", "What This Round Changed"), l.pick("这一轮的子任务", "This Round's Subtasks"))
        }
        false => (l.pick("改了什么", "What Changed"), l.pick("子任务", "Subtasks")),
    };
    Headings { changes: changes.into(), subtasks: subtasks.into() }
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

/// A delivery in one line: its conclusion, or its report's first line.
fn first_line(d: &Value) -> String {
    let headline = text(&d["headline"]);
    let t = if headline.is_empty() { text(&d["summary"]) } else { headline };
    t.lines().next().unwrap_or("").to_string()
}

fn review_line(r: &DeliveryView, stage: ReviewStage, w: &Words) -> Option<String> {
    let l = w.lang;
    let line = match stage {
        ReviewStage::Awaiting | ReviewStage::Blocked => return None,
        ReviewStage::Resolving => l
            .pick(
                "结果没能直接合并到你的分支，你的目录和分支都没动。负责人在处理，需要你决定时会在对话里问你，处理完再次交付。",
                "The result could not go straight onto your branch; your folder and branch are untouched. The lead is handling it, asks you in the conversation when it is your call, and delivers again.",
            )
            .into(),
        ReviewStage::LeadWorking => {
            l.pick("负责人在处理你的消息，处理完再验收。", "The lead is working on your message. Accept once it is done.").into()
        }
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
        ReviewStage::Accepted => {
            let when = r.accepted.map(|t| clock(t, &w.zone)).unwrap_or_default();
            let mut line = tr!(l, "你已于 {when} 验收了这次交付。", "You accepted this delivery at {when}.");
            let note = text(&r.d["merge"]["note"]);
            if !note.is_empty() {
                line.push(' ');
                line.push_str(&note);
            }
            line
        }
        ReviewStage::Stopped => {
            l.pick("交付之后任务停下了，原因写在页面顶部。", "The run stopped after this delivery; the top of the page says why.").into()
        }
    };
    Some(line)
}

/// A time of day in the reader's zone, to the second (the app's `L.clock`).
fn clock(ms: i64, zone: &jiff::tz::TimeZone) -> String {
    janus_base::text::Clock { now: ms, zone: zone.clone() }.format(ms, "%H:%M:%S")
}

/// The delivery under review as text: the conclusion, what needs looking at, where the result is,
/// each subtask's numbers, and the report.
fn summary(
    st: &RunState,
    r: &DeliveryView,
    review: Option<&Review>,
    delivery: Option<&DeliveryEvidence>,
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
    for p in reports(st, r) {
        let (title, artifact, version) = (&p.title, &p.artifact, p.version);
        lines.push(tr!(
            l,
            "报告：{title}（Artifact {artifact} v{version}）",
            "Report: {title} (artifact {artifact} v{version})"
        ));
    }
    let signals = review.map(|rv| rv.signals.as_slice()).unwrap_or_default();
    if !signals.is_empty() {
        lines.push(String::new());
        lines.push(l.pick("需要你看的：", "To look at:").into());
        for s in signals {
            let detail = &s.detail;
            let more = if detail.is_empty() { String::new() } else { tr!(l, "（{detail}）", " ({detail})") };
            lines.push(format!("- {}{more}", s.text));
        }
    }
    let note = text(&d["merge"]["note"]);
    if !note.is_empty() {
        lines.push(String::new());
        lines.push(note);
    }
    lines.push(String::new());
    lines.push(delivery.map(|e| e.facts.clone()).unwrap_or_default());
    let rows = delivery.map(|e| e.subtasks.as_slice()).unwrap_or_default();
    if !rows.is_empty() {
        lines.push(String::new());
        lines.push(l.pick("逐条验收：", "Acceptance checklist:").into());
        lines.extend(rows.iter().map(|a| checklist_line(a, w)));
    }
    let report = text(&d["summary"]);
    if !report.is_empty() {
        lines.push(String::new());
        lines.push(report);
    }
    lines.join("\n")
}

/// One subtask in the copied checklist: criteria passed, evidence, and who verified it.
fn checklist_line(a: &AcceptanceRow, w: &Words) -> String {
    let l = w.lang;
    let verified: Vec<String> = a
        .verifications
        .iter()
        .map(|v| {
            let subtask = text(&v["subtask"]);
            if v["passed"] == true {
                tr!(l, "{subtask} 通过", "{subtask} passed")
            } else {
                let label = text(&v["label"]);
                tr!(l, "{subtask} 未确认（{label}）", "{subtask} unconfirmed ({label})")
            }
        })
        .collect();
    let (subtask, passed, criteria, counts) = (&a.subtask, a.passed, a.criteria, &a.counts);
    let mut line = tr!(
        l,
        "- {subtask}：通过 {passed}/{criteria} · 证据：{counts}",
        "- {subtask}: passed {passed} of {criteria} · Evidence: {counts}"
    );
    if !verified.is_empty() {
        line.push_str(l.pick(" · 独立验证：", " · Independent verification: "));
        line.push_str(&verified.join(w.and()));
    }
    if a.unverified {
        line.push_str(l.pick(" · 没有独立验证", " · No independent verification"));
    }
    line
}

/// The round's diff to review, the deliverables that are not it, and the lead's reports.
fn changes(st: &RunState, r: &DeliveryView) -> Changes {
    let is_diff = |path: &str| st.outputs.iter().find(|a| a.path == path && a.kind.is_diff());
    let deliverables = list(&r.d["deliverables"]);
    let reports = reports(st, r);
    let subtasks = list(&r.d["acceptance"]).iter().any(|a| !text(&a["subtask"]).is_empty());
    Changes {
        diff: deliverables.iter().find_map(|a| is_diff(&text(&a["path"]))).cloned(),
        others: deliverables.iter().filter(|a| is_diff(&text(&a["path"])).is_none()).cloned().collect(),
        report_only: !reports.is_empty() && !subtasks && deliverables.is_empty() && list(&r.d["changed"]).is_empty(),
        reports,
    }
}

/// What the lead published from its own conversation in `r`'s round, between the delivery before
/// it and it: one per artifact, at the version it had reached.
fn reports(st: &RunState, r: &DeliveryView) -> Vec<ReportLink> {
    let mut out: Vec<ReportLink> = vec![];
    for p in st.artifacts.iter().filter(|p| p.by_lead && p.seq > r.since && p.seq < r.seq) {
        let link = ReportLink { artifact: p.artifact.clone(), version: p.version, title: p.title.clone() };
        match out.iter_mut().find(|o| o.artifact == p.artifact) {
            Some(o) => *o = link,
            None => out.push(link),
        }
    }
    out
}

fn earlier(st: &RunState, r: &DeliveryView) -> Vec<Earlier> {
    st.deliveries
        .iter()
        .filter(|e| e.seq < r.seq)
        .rev()
        .map(|e| Earlier { n: e.n, seq: e.seq, line: first_line(&e.d), accepted: e.accepted.is_some() })
        .collect()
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

fn inspector(st: &RunState, docs: &[Doc]) -> Inspector {
    let mut diffs = latest(st.outputs.iter().filter(|a| a.kind.is_diff()));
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
    if !t.verifies.is_empty() {
        let v = &t.verifies;
        structure.push(tr!(l, "独立验证 {v}", "Independently verifies {v}"));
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
        agent.push(tr!(l, "权限 {mode}", "Permissions: {mode}"));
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
    }
}

/// The latest delivery's result waits in the worktree, not accepted yet (`held_off_branch`).
fn held(st: &RunState) -> bool {
    st.result().is_some_and(super::review::held_off_branch)
}

fn git_place(r: &super::RunInfo, held: bool, w: &Words) -> GitPlace {
    let l = w.lang;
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
    let target = r.merge_target();
    let new = target != r.branch;
    let last = r.last_merge.as_ref().filter(|m| !held && m.branch == target);
    let to = if held {
        tr!(l, "结果还没放进 {target}：有没完成的", "Result not on {target} yet: work left unfinished")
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
            let risks = texts(&d["risks"]);
            let text = if risks.is_empty() {
                String::new()
            } else {
                let r = risks.join(l.pick("；", " · "));
                tr!(l, "风险：{r}", "Risks: {r}")
            };
            Some(Detail { kind: "checks", text, tone: Tone::Amber })
        }
        EventKind::ApprovalRequested => {
            plain("code", format!("$ {}", janus_base::text::show_hidden(&text(&d["command"]))), Tone::Gray)
        }
        _ => None,
    };
    TraceRow {
        seq: e.seq,
        ts: e.ts,
        attempt,
        mark: event_mark(kind),
        who: w.name(&e.actor),
        text: janus_model::record::said::said(e, l),
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Once a delivery is past review, one line says who it waits on; a delivery still waiting
    /// for the person is shown whole, with no line. An accepted one says when, and how it merged.
    #[test]
    fn a_delivery_past_review_says_who_it_waits_on() {
        let w = Words::of(janus_base::lang::Lang::En, &json!({}), jiff::tz::TimeZone::UTC);
        let r = DeliveryView {
            d: json!({ "merge": { "note": "Merged into main." } }),
            seq: 9,
            ts: 0,
            accepted: Some(3_723_000),
            n: 1,
            since: 0,
        };
        let line = |stage: ReviewStage| review_line(&r, stage, &w);
        assert_eq!(line(ReviewStage::Awaiting), None);
        assert_eq!(line(ReviewStage::Blocked), None);
        assert_eq!(
            line(ReviewStage::Accepted).as_deref(),
            Some("You accepted this delivery at 01:02:03. Merged into main.")
        );
        let waits_on = [
            (ReviewStage::Resolving, "The lead is handling it"),
            (ReviewStage::LeadWorking, "working on your message"),
            (ReviewStage::ProjectWorking, "new subtasks"),
            (ReviewStage::Asking, "in your conversation with the lead"),
            (ReviewStage::Held, "You interrupted the lead's turn"),
            (ReviewStage::Stopped, "The run stopped after this delivery"),
        ];
        for (stage, says) in waits_on {
            let said = line(stage).unwrap();
            assert!(said.contains(says), "{stage:?}: {said}");
        }
        let no_note = DeliveryView { d: json!({}), ..r };
        let w = Words::of(janus_base::lang::Lang::Zh, &json!({}), jiff::tz::TimeZone::UTC);
        assert_eq!(
            review_line(&no_note, ReviewStage::Accepted, &w).as_deref(),
            Some("你已于 01:02:03 验收了这次交付。")
        );
    }
}
