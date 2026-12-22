//! The project's updates on the run page: what the project said and did, as posts in the order it
//! happened, put into the person's conversation with the lead and into each subtask's topic.
//! The group is the lead's conversation with the posts everyone should see put in at their place
//! (`merge`): subtasks dispatched, started and handed over, results, what a critique found, rework, conflicts,
//! what got stuck, what waits on the person, and each delivery. Each subtask's topic holds everything
//! said about it, the back and forth between its collaborator and the lead included. Written here
//! for every client (docs/decisions/20261126-backend_owns_derived_state.md).

use super::review::{Review, ReviewStage};
use super::turns::{Gap, Row};
use super::words::Words;
use super::{RunState, list, text, texts, truthy, visible_text};
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::text::clip;
use janus_base::tr;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::event_data::{ReopenReason, failures_in};
use janus_model::run::issues::Issue;
use janus_session::watch::StallReason;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

janus_base::wire_enum! {
    /// What a post is.
    pub enum PostKind {
        /// The lead put subtasks on the board (`subtasks`).
        Dispatch = "dispatch",
        /// An attempt at a subtask started.
        Start = "start",
        /// A subtask's result (`checks` by its seq), or what a critique found.
        Result = "result",
        /// A subtask failed, or an attempt at it did.
        Failed = "failed",
        /// A subtask sent back: by the lead, or by Janus with the issues found with it.
        Rework = "rework",
        /// The lead cancelled a subtask, revised its conclusion, took its result itself or leaves an
        /// issue as it is.
        Lead = "lead",
        /// Two subtasks, or the lead and a subtask, edited the same files.
        Conflict = "conflict",
        /// A subtask or the lead seems stuck, a subtask waits for a dependency that failed, or the
        /// critiques stopped getting anywhere.
        Stuck = "stuck",
        /// A collaborator's post on the board: progress or a note; or an issue somebody reported.
        Note = "note",
        /// A collaborator asks the lead, or proposes to split its subtask.
        Question = "question",
        /// A message to a collaborator from the person or the lead, or an answer to its question.
        Message = "message",
        /// Something that waits on the person (`key`): a question passed on, an approval, a form.
        Ask = "ask",
        /// A delivery (`n`).
        Delivery = "delivery",
    }
}

/// A subtask a dispatch put on the board, and what it covers.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PostSubtask {
    pub id: String,
    /// 「负责 ledger/api.py · 依赖 T1」 or 「挑 T2 的错 · 第 1 轮」.
    pub scope: String,
}

/// One post.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    pub seq: i64,
    pub ts: i64,
    pub kind: PostKind,
    /// Who says it: a member's id, `user` or `janus`.
    pub by: Actor,
    /// The subtask it is about: its topic shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtask: Option<String>,
    /// The other subtask a conflict is about: its topic shows it too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
    /// In the conversation with the lead too, not only in its subtask's topic.
    pub group: bool,
    /// What it is, in a few words: 「交了结果」「挑出 2 个问题」. Empty for plain words.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    /// What it says: the agent's own words, or Janus's line.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The lines under it: a handoff, a question's options, an answer's note.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// A result's numbers: 「验收 3/3 · 测试 2 条、检查 1 条」.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub meta: String,
    /// A dispatch's subtasks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<PostSubtask>,
    /// The decision an ask is (`RequestCard::key`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// How an ask was settled, once it is no longer open: 「你回答：…」「已批准」.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub settled: String,
    /// A delivery's number, from 1.
    #[serde(skip_serializing_if = "is_zero")]
    pub n: usize,
    /// Waits on the person now: an open ask, the delivery awaiting acceptance. Drawn as a mention.
    pub you: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The posts beside the conversation with the lead: each subtask's topic, and what waits on the person.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Feed {
    /// Everything said about each subtask, by its id, oldest first.
    pub topics: BTreeMap<String, Vec<Post>>,
    /// The posts in the conversation with the lead that wait on the person, oldest first: where 「@你」 jumps.
    pub mentions: Vec<i64>,
}

/// The event kinds posts are made from.
const KINDS: &[EventKind] = &[
    EventKind::OrchestrationAccepted,
    EventKind::CritiqueOpened,
    EventKind::CritiqueStalled,
    EventKind::IssueRaised,
    EventKind::IssueDeclined,
    EventKind::IssueSentBack,
    EventKind::ContextHandoff,
    EventKind::AttemptStarted,
    EventKind::AttemptFailed,
    EventKind::SubtaskSucceeded,
    EventKind::SubtaskFailed,
    EventKind::SubtaskReopened,
    EventKind::SubtaskSkippedByDecision,
    EventKind::ResultAmended,
    EventKind::SubtaskConflict,
    EventKind::SubtaskStalled,
    EventKind::LeadStalled,
    EventKind::SubtaskBlocked,
    EventKind::BoardPosted,
    EventKind::QuestionAsked,
    EventKind::QuestionAnswered,
    EventKind::SubtaskSplitRequested,
    EventKind::UserMessage,
    EventKind::QuestionEscalated,
    EventKind::ApprovalRequested,
    EventKind::InputRequested,
    EventKind::RunDelivered,
];

/// What the feed keeps while the events go by: the events posts are made from. Posts are worded
/// when the view is asked for, in the person's language and with the state at that point.
#[derive(Clone, Default)]
pub(super) struct FeedFold {
    events: Vec<Event>,
}

impl FeedFold {
    pub(super) fn apply(&mut self, e: &Event) {
        if KINDS.contains(&e.kind()) {
            self.events.push(e.clone());
        }
    }

    /// Every post at this point, oldest first.
    pub(super) fn posts(&self, st: &RunState, review: Option<&Review>, w: &Words) -> Vec<Post> {
        let mut out = vec![];
        // The handoffs a subtask's next attempt starts with, by subtask.
        let mut handed: HashMap<String, Vec<String>> = HashMap::new();
        let delivered = st.deliveries.len();
        for e in &self.events {
            let d = e.data.as_ref().unwrap_or(&Value::Null);
            if e.kind() == EventKind::ContextHandoff {
                let from = text(&d["from"]);
                if let Some(t) = &e.subtask
                    && !from.is_empty()
                {
                    handed.entry(t.clone()).or_default().push(from);
                }
                continue;
            }
            if let Some(mut p) = post(e, d, st, &mut handed, w) {
                p.you = match p.kind {
                    PostKind::Ask => st.inbox.iter().any(|r| r.key == p.key && !r.key.is_empty()),
                    PostKind::Delivery => p.n == delivered && review.is_some_and(|r| r.stage == ReviewStage::Awaiting),
                    _ => false,
                };
                if p.kind == PostKind::Ask && !p.you {
                    p.settled = settled(st, &p.key, e.kind(), w);
                }
                out.push(p);
            }
        }
        out
    }
}

/// The post one event makes, if any.
fn post(e: &Event, d: &Value, st: &RunState, handed: &mut HashMap<String, Vec<String>>, w: &Words) -> Option<Post> {
    let l = w.lang;
    let subtask = e.subtask.clone().filter(|t| st.subtask(t).is_some());
    let name = |id: &str| w.name(id);
    let mut p = Post {
        seq: e.seq,
        ts: e.ts,
        kind: PostKind::Note,
        by: e.actor(),
        subtask: subtask.clone(),
        other: None,
        group: false,
        title: String::new(),
        text: String::new(),
        lines: vec![],
        meta: String::new(),
        subtasks: vec![],
        key: String::new(),
        settled: String::new(),
        n: 0,
        you: false,
        tone: None,
    };
    let id = subtask.clone().unwrap_or_default();
    match e.kind() {
        EventKind::OrchestrationAccepted | EventKind::CritiqueOpened => {
            p.kind = PostKind::Dispatch;
            p.by = e.actor();
            p.group = true;
            p.subtasks = list(&d["subtasks"])
                .iter()
                .map(|x| {
                    let tid = text(&x["id"]);
                    PostSubtask { scope: scope(st, &tid, w), id: tid }
                })
                .collect();
            let n = p.subtasks.len();
            p.title = match e.kind() {
                EventKind::CritiqueOpened => l.pick("安排挑错", "Asks for a critique").into(),
                _ => tr!(l, "派了 {n} 件事", "Dispatched {n}"),
            };
        }
        EventKind::AttemptStarted => {
            let t = st.subtask(&id)?;
            p.kind = PostKind::Start;
            p.by = Actor::of(&t.member);
            p.group = true;
            let who = name(&t.member);
            let n = e.attempt.unwrap_or(1);
            let from = handed.remove(&id).unwrap_or_default();
            p.text = match n > 1 {
                true => tr!(l, "{who} 第 {n} 次做 {id}", "{who} starts attempt {n} at {id}"),
                false => tr!(l, "{who} 开始 {id}", "{who} starts {id}"),
            };
            if !from.is_empty() {
                let from = from.join(w.and());
                p.text = tr!(l, "{from} 的结果交给了 {id} · ", "{from} handed over to {id} · ") + &p.text;
            }
        }
        EventKind::AttemptFailed => {
            p.kind = PostKind::Failed;
            p.by = Actor::Janus;
            let n = e.attempt.unwrap_or(1);
            p.text = match failures_in(d)[..] {
                [] => tr!(l, "第 {n} 次没做成：{}", "Attempt {n} did not finish: {}", clip(&text(&d["error"]), 200)),
                _ => l
                    .pick("交上来的结果没有达到验收标准", "The result handed in does not meet its acceptance criteria")
                    .into(),
            };
            p.lines = texts(&d["failures"]);
            p.tone = Some(Tone::Amber);
            subtask.as_ref()?;
        }
        EventKind::SubtaskSucceeded if d["critique"].is_object() => {
            p.kind = PostKind::Result;
            p.by = Actor::of(&st.subtask(&id)?.member);
            p.group = true;
            let of = |c: &Option<String>| c.as_deref() == Some(id.as_str());
            let found: Vec<&Issue> = st.critiques.issues.all().iter().filter(|i| of(&i.critique)).collect();
            let gone: Vec<&str> =
                st.critiques.issues.all().iter().filter(|i| of(&i.resolved)).map(|i| i.id.as_str()).collect();
            let n = found.len();
            (p.title, p.tone) = match n {
                _ if n > 0 => (tr!(l, "挑出 {n} 个问题", "Issues found: {n}"), Some(Tone::Amber)),
                _ if d["skipped"] == true => {
                    (l.pick("你提前结束了挑错", "You ended the critique early").into(), Some(Tone::Amber))
                }
                _ => (l.pick("没有发现新问题", "Found nothing new").into(), Some(Tone::Green)),
            };
            p.text = found.iter().map(|i| i.line(l)).collect::<Vec<_>>().join("\n");
            if !gone.is_empty() {
                let gone = gone.join(w.and());
                p.lines.push(tr!(l, "确认已经解决：{gone}", "Confirmed resolved: {gone}"));
            }
        }
        EventKind::SubtaskSucceeded => {
            let t = st.subtask(&id)?;
            p.kind = PostKind::Result;
            p.by = Actor::of(&t.member);
            p.group = true;
            p.text = text(&d["summary"]);
            let accepted_by_lead = janus_model::record::actor::named(&d["acceptedBy"]) == Some(Actor::Lead);
            (p.title, p.tone) = match accepted_by_lead {
                true => (l.pick("负责人接受了结果", "The lead took the result").into(), Some(Tone::Amber)),
                false => (l.pick("交了结果", "Handed in").into(), Some(Tone::Green)),
            };
            if accepted_by_lead {
                p.by = Actor::Lead;
                p.text = d["reason"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
            }
            let handoff = text(&d["handoff"]);
            if !handoff.is_empty() {
                p.lines.push(tr!(l, "交接给下游：{handoff}", "For downstream: {handoff}"));
            }
            for r in texts(&d["risks"]) {
                p.lines.push(tr!(l, "风险：{r}", "Risk: {r}"));
            }
            for g in texts(&d["traceGaps"]) {
                p.lines.push(tr!(l, "对不上：{g}", "Mismatch: {g}"));
            }
            p.lines.extend(texts(&d["traceNotes"]));
            p.meta = checks_line(list(&d["checks"]), w);
        }
        EventKind::SubtaskFailed => {
            p.kind = PostKind::Failed;
            p.by = Actor::Janus;
            p.group = true;
            p.tone = Some(Tone::Red);
            p.text = if d["reason"] == janus_model::run::event_data::FailReason::Verification.as_str() {
                tr!(l, "{id} 没通过验收，不会自动重试", "{id} failed its acceptance and will not be retried")
            } else {
                tr!(l, "{id} 失败了：{}", "{id} failed: {}", clip(&text(&d["error"]), 200))
            };
            subtask.as_ref()?;
        }
        EventKind::SubtaskReopened => {
            subtask.as_ref()?;
            let reason = d["reason"].as_str().and_then(ReopenReason::parse);
            if reason == Some(ReopenReason::Issues) {
                p.kind = PostKind::Rework;
                p.by = Actor::Janus;
                p.group = true;
                p.tone = Some(Tone::Amber);
                p.title = tr!(l, "把问题发回 {id} 去改", "Sends the issues back to {id}");
                p.text = issue_lines(st, &texts(&d["issues"]), l);
            } else if matches!(reason, Some(ReopenReason::LeadRetry | ReopenReason::Reassigned)) {
                p.kind = PostKind::Rework;
                p.by = Actor::Lead;
                p.group = true;
                p.tone = Some(Tone::Amber);
                p.title = if reason == Some(ReopenReason::Reassigned) {
                    tr!(l, "把 {id} 交给 {}", "Give {id} to {}", w.name(&text(&d["member"])))
                } else {
                    tr!(l, "返工 {id}", "Rework {id}")
                };
                p.text =
                    [text(&d["note"]), text(&d["description"])].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            } else {
                p.kind = PostKind::Start;
                p.by = Actor::Janus;
                p.text = match reason {
                    Some(ReopenReason::MemberLeft) => tr!(
                        l,
                        "做 {id} 的人离开了队伍，等负责人另派",
                        "Whoever was on {id} left the team; the lead gives it to someone else"
                    ),
                    _ => tr!(l, "上游重做，{id} 也重新开始", "Upstream is redone, so {id} starts over"),
                };
            }
        }
        // What a critique found is in its own post; this is one the lead or an assignee reported.
        EventKind::IssueRaised => {
            if !d["critique"].is_null() {
                return None;
            }
            p.group = true;
            p.tone = Some(Tone::Amber);
            p.title = l.pick("报告了一个问题", "Reports an issue").into();
            p.subtask = d["subtask"].as_str().filter(|t| st.subtask(t).is_some()).map(str::to_owned);
            p.text = issue_lines(st, &[text(&d["id"])], l);
        }
        EventKind::IssueDeclined => {
            p.kind = PostKind::Lead;
            p.group = true;
            let issue = text(&d["id"]);
            p.title = tr!(l, "{issue} 不改", "Leaves {issue} as it is");
            p.subtask =
                st.critiques.issues.get(&issue).and_then(|i| i.subtask.clone()).filter(|t| st.subtask(t).is_some());
            p.text = text(&d["reason"]);
        }
        // Those that went back to a subtask are said there (`subtask.reopened`).
        EventKind::IssueSentBack => {
            let ids = texts(&d["lead"]);
            if ids.is_empty() {
                return None;
            }
            p.kind = PostKind::Rework;
            p.group = true;
            p.tone = Some(Tone::Amber);
            p.title = l.pick("交给负责人处理的问题", "Issues for the lead to deal with").into();
            p.text = issue_lines(st, &ids, l);
        }
        EventKind::CritiqueStalled => {
            p.kind = PostKind::Stuck;
            p.group = true;
            p.tone = Some(Tone::Amber);
            let ids = texts(&d["issues"]).join(w.and());
            p.text = tr!(
                l,
                "连续两轮挑错，要改的问题没有减少，由负责人决定：{ids}",
                "Two rounds of critique in a row left as much to fix; the lead decides: {ids}"
            );
        }
        EventKind::SubtaskSkippedByDecision => {
            subtask.as_ref()?;
            p.kind = PostKind::Lead;
            p.by = if e.actor() == Actor::Lead { Actor::Lead } else { Actor::Janus };
            p.group = true;
            let reason = text(&d["reason"]);
            p.text = if reason.is_empty() {
                tr!(l, "取消了 {id}", "Cancelled {id}")
            } else {
                tr!(l, "取消了 {id}：{reason}", "Cancelled {id}: {reason}")
            };
        }
        EventKind::ResultAmended => {
            subtask.as_ref()?;
            p.kind = PostKind::Lead;
            p.by = Actor::Lead;
            p.group = true;
            p.title = tr!(l, "修订了 {id} 的结论", "Revised {id}'s conclusion");
            p.text = d["text"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
        }
        EventKind::SubtaskConflict => {
            subtask.as_ref()?;
            p.kind = PostKind::Conflict;
            p.by = Actor::Janus;
            p.group = true;
            p.tone = Some(Tone::Amber);
            let other = text(&d["other"]);
            let paths = texts(&d["paths"]).join(w.and());
            p.text = if truthy(&d["byLead"]) {
                tr!(l, "负责人改了 {id} 在改的 {paths}", "The lead edited {paths}, which {id} is working on")
            } else if truthy(&d["owned"]) {
                tr!(
                    l,
                    "{id} 改了 {other} 负责的 {paths}，已提醒它别再改",
                    "{id} edited {paths}, which {other} owns; told it to stop"
                )
            } else {
                tr!(
                    l,
                    "{id} 和 {other} 都改了 {paths}，已提醒双方先读最新内容",
                    "{id} and {other} both edited {paths}; told both to read the latest first"
                )
            };
            p.other = Some(other).filter(|o| st.subtask(o).is_some());
        }
        EventKind::SubtaskStalled => {
            if truthy(&d["resolved"]) {
                return None;
            }
            subtask.as_ref()?;
            p.kind = PostKind::Stuck;
            p.by = Actor::Janus;
            p.group = true;
            p.tone = Some(Tone::Amber);
            p.text = stalled(&id, d, w);
        }
        EventKind::LeadStalled => {
            if truthy(&d["resolved"]) {
                return None;
            }
            p.kind = PostKind::Stuck;
            p.by = Actor::Janus;
            p.subtask = None;
            p.group = true;
            p.tone = Some(Tone::Amber);
            p.text = stalled(&name("lead"), d, w);
        }
        EventKind::SubtaskBlocked => {
            subtask.as_ref()?;
            p.kind = PostKind::Stuck;
            p.by = Actor::Janus;
            p.group = true;
            p.tone = Some(Tone::Red);
            let dep = text(&d["dependency"]);
            p.text = tr!(l, "{id} 等的 {dep} 没做成，停在这里", "{id} waits for {dep}, which did not finish");
        }
        EventKind::BoardPosted => {
            subtask.as_ref()?;
            p.kind = PostKind::Note;
            p.text = d["text"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
            p.title = janus_model::run::event_data::BoardPostKind::of(d).label(l).into();
        }
        EventKind::QuestionAsked => {
            subtask.as_ref()?;
            p.kind = PostKind::Question;
            p.title = l.pick("提问", "Question").into();
            p.text = text(&d["question"]);
            p.lines = texts(&d["options"]);
        }
        EventKind::SubtaskSplitRequested => {
            subtask.as_ref()?;
            p.kind = PostKind::Question;
            let n = list(&d["subtasks"]).len();
            p.title = tr!(l, "提议拆成 {n} 件", "Proposes splitting into {n}");
            p.text = d["reason"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
        }
        EventKind::QuestionAnswered => {
            subtask.as_ref()?;
            p.kind = PostKind::Message;
            p.title = l.pick("回答", "Answer").into();
            p.text = text(&d["answer"]);
            p.lines = [text(&d["note"])].into_iter().filter(|s| !s.is_empty()).collect();
        }
        // A message to a collaborator with its own id: the person's or the lead's, once; Janus's
        // notices to it stay in its conversation.
        EventKind::UserMessage => {
            subtask.as_ref()?;
            if d["id"].is_null() || !matches!(e.actor(), Actor::User | Actor::Lead) {
                return None;
            }
            p.kind = PostKind::Message;
            p.group = e.actor() == Actor::User;
            p.text = visible_text(&d["text"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone()));
            if st.msgs.iter().any(|m| d["id"] == m.id.as_str() && m.retracted.is_some()) {
                p.lines = vec![l.pick("已撤回", "Taken back").into()];
            }
        }
        EventKind::QuestionEscalated => {
            p.kind = PostKind::Ask;
            p.by = Actor::Lead;
            p.group = true;
            p.key = text(&d["key"]);
            p.text = match subtask.as_deref().and_then(|t| st.subtask(t)).and_then(|t| t.question.as_ref()) {
                Some(q) if d["question"].is_null() => q.question.clone(),
                _ => text(&d["question"]),
            };
            let reason = text(&d["reason"]);
            if !reason.is_empty() {
                p.lines.push(reason);
            }
        }
        EventKind::ApprovalRequested | EventKind::InputRequested => {
            // The lead's own requests are in its conversation already.
            subtask.as_ref()?;
            p.kind = PostKind::Ask;
            p.group = true;
            p.key = text(&d["key"]);
            p.title = if e.kind() == EventKind::ApprovalRequested {
                l.pick("等你审批", "Needs approval")
            } else {
                l.pick("等你输入", "Needs input")
            }
            .into();
            p.text = if e.kind() == EventKind::ApprovalRequested {
                janus_model::pending::Approval::of(d).title(l)
            } else {
                text(&d["message"])
            };
        }
        EventKind::RunDelivered => {
            p.kind = PostKind::Delivery;
            p.by = Actor::Lead;
            p.subtask = None;
            p.group = true;
            p.n = st.deliveries.iter().find(|r| r.seq == e.seq)?.n;
            // Its conclusion in a line, for when a later delivery took its place.
            p.text = [text(&d["headline"]), text(&d["summary"])]
                .into_iter()
                .map(|s| super::goal_title(&s))
                .find(|s| !s.is_empty())
                .unwrap_or_default();
        }
        _ => return None,
    }
    Some(p)
}

/// The issues `ids` name, as whoever found them wrote them.
fn issue_lines(st: &RunState, ids: &[String], l: Lang) -> String {
    ids.iter().filter_map(|id| st.critiques.issues.get(id)).map(|i| i.line(l)).collect::<Vec<_>>().join("\n")
}

/// What a subtask covers, in a line: the files it owns and the subtasks it waits for, or what it
/// critiques.
fn scope(st: &RunState, id: &str, w: &Words) -> String {
    let l = w.lang;
    let Some(t) = st.subtask(id) else { return String::new() };
    if let Some(c) = &t.critique {
        return w.critique_of(c);
    }
    let mut parts = vec![];
    if !t.owns.is_empty() {
        let owns = t.owns.join(w.and());
        parts.push(tr!(l, "负责 {owns}", "Owns {owns}"));
    }
    if !t.deps.is_empty() {
        let deps = t.deps.join(w.and());
        parts.push(tr!(l, "依赖 {deps}", "After {deps}"));
    }
    parts.join(" · ")
}

/// A result's acceptance in a line: how many criteria passed, and by which methods.
fn checks_line(checks: &[Value], w: &Words) -> String {
    let l = w.lang;
    if checks.is_empty() {
        return String::new();
    }
    let n = checks.len();
    let ok = checks.iter().filter(|c| truthy(&c["passed"])).count();
    let mut counts: Vec<(&str, usize)> = vec![];
    for c in checks {
        let m = c["method"].as_str().unwrap_or("");
        let label = match m {
            "test" => l.pick("测试", "test"),
            "command" => l.pick("命令", "command"),
            "inspection" => l.pick("检查", "inspection"),
            "reasoning" => l.pick("推理", "reasoning"),
            "unverified" => l.pick("未核实", "unverified"),
            _ => continue,
        };
        match counts.iter_mut().find(|(k, _)| *k == label) {
            Some(x) => x.1 += 1,
            None => counts.push((label, 1)),
        }
    }
    let methods: Vec<String> = counts.iter().map(|(k, c)| tr!(l, "{k} {c} 条", "{c} {k}")).collect();
    let head = tr!(l, "验收 {ok}/{n}", "Criteria {ok}/{n}");
    if methods.is_empty() { head } else { format!("{head} · {}", methods.join(w.and())) }
}

/// What a stall report says about `who`.
fn stalled(who: &str, d: &Value, w: &Words) -> String {
    let l = w.lang;
    if d["reason"].as_str().and_then(StallReason::parse) == Some(StallReason::Loop) {
        let tool = text(&d["tool"]);
        let n = d["repeats"].as_i64().unwrap_or(0);
        tr!(
            l,
            "{who} 在重复同一个调用（{tool}，{n} 次），可能卡住了",
            "{who} keeps repeating one call ({tool}, {n} times) and may be stuck"
        )
    } else {
        let mins = d["idleMs"].as_i64().unwrap_or(0) / 60_000;
        tr!(l, "{who} {mins} 分钟没有动静，可能卡住了", "{who} has been quiet for {mins} min and may be stuck")
    }
}

/// How an ask no longer open was settled.
fn settled(st: &RunState, key: &str, kind: EventKind, w: &Words) -> String {
    let l = w.lang;
    match st.answers.get(key) {
        Some(Value::String(s)) if kind == EventKind::ApprovalRequested => {
            if s == "granted" { l.pick("已批准", "Approved") } else { l.pick("已拒绝", "Denied") }.into()
        }
        Some(_) if kind == EventKind::InputRequested => l.pick("已回复", "Answered").into(),
        Some(v) => {
            let a = match v {
                Value::String(s) => s.clone(),
                v => v.to_string(),
            };
            tr!(l, "回答：{}", "Answered: {}", clip(&a, 200))
        }
        None => match st.withdrawn.get(key) {
            Some(why) => why.settled(l).into(),
            None => l.pick("已撤回", "Withdrawn").into(),
        },
    }
}

/// The rows of the lead's conversation with the team's posts put in at their place: before the
/// first row that starts after them. A post stands apart like a turn, and so does the row after it.
/// The board's pushes into the lead's turn say again what the posts say, so the conversation leaves them
/// out (`pushes`: their seqs).
pub(super) fn merge(rows: &mut Vec<Row>, posts: &[Post], pushes: &[i64]) {
    if posts.iter().all(|p| !p.group) {
        return;
    }
    rows.retain(|r| !matches!(r, Row::Item { seq, .. } if pushes.contains(seq)));
    let start = |r: &Row| -> i64 {
        match r {
            Row::Section { seq, .. } | Row::Item { seq, .. } => *seq,
            Row::Head { turn, .. } | Row::Edits { turn, .. } => *turn,
            Row::Activity { events, .. } | Row::Text { events, .. } => events.first().copied().unwrap_or(i64::MAX),
            Row::Post { post, .. } => post.seq,
        }
    };
    let row = |p: &Post| Row::Post {
        id: super::turns::post_id(p.seq),
        post: Box::new(p.clone()),
        summary: None,
        open: None,
        gap: Gap::Round,
    };
    let mut out = Vec::with_capacity(rows.len() + posts.len());
    let mut it = posts.iter().filter(|p| p.group).peekable();
    for mut r in rows.drain(..) {
        let at = start(&r);
        let mut after_post = false;
        while let Some(p) = it.next_if(|p| p.seq < at) {
            out.push(row(p));
            after_post = true;
        }
        if after_post {
            lift(&mut r);
        }
        out.push(r);
    }
    out.extend(it.map(row));
    if let Some(first) = out.first_mut() {
        *first.gap_mut() = Gap::None;
    }
    *rows = out;
}

/// In the summary, a result or what a critique found in the lead's conversation shows its title, the opening
/// of what it says (`summary`) and its numbers; its checks, handoffs and risks wait until the person
/// opens it. `checked`:
/// the post's event carries checks.
// @project-doc docs/architecture/20261206-macos_run_page.md#run_group
pub(super) fn summarize_results(rows: &mut [Row], checked: impl Fn(i64) -> bool) {
    for r in rows {
        let Row::Post { post, summary, open, .. } = r else { continue };
        if post.kind != PostKind::Result {
            continue;
        }
        *summary = janus_base::text::excerpt(&post.text, super::turns::SUMMARY_CHARS);
        if summary.is_some() || !post.lines.is_empty() || checked(post.seq) {
            *open = Some(false);
        }
    }
}

/// The row after a post stands apart from it: at least a block's space above it.
fn lift(r: &mut Row) {
    let g = r.gap_mut();
    if matches!(g, Gap::None | Gap::Line | Gap::Half | Gap::Loose) {
        *g = Gap::Block;
    }
}

/// The feed beside the conversation with the lead: each subtask's topic and the posts waiting on the person.
pub(super) fn feed(posts: &[Post]) -> Feed {
    let mut topics: BTreeMap<String, Vec<Post>> = BTreeMap::new();
    for p in posts {
        for t in p.subtask.iter().chain(p.other.iter()) {
            topics.entry(t.clone()).or_default().push(p.clone());
        }
    }
    let mentions = posts.iter().filter(|p| p.group && p.you).map(|p| super::turns::post_id(p.seq)).collect();
    Feed { topics, mentions }
}
