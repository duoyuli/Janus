//! The team's updates on the run page: what the team said and did, as posts in the order it
//! happened, put into the person's conversation with the lead and into each subtask's topic.
//! The group is the lead's conversation with the posts everyone should see put in at their place
//! (`merge`): subtasks dispatched, started and handed over, results, what a critique found, rework, conflicts,
//! what got stuck, what waits on the person, and each delivery. Each subtask's topic holds everything
//! said about it, the back and forth between its collaborator and the lead included. Written here
//! for every client.

use super::asked::AskedFold;
use super::outcome::{Found, Submitted};
use super::review::Review;
use super::turns::{Gap, Row, SUMMARY_CHARS};
use super::words::Words;
use super::{RunState, SubtaskShown, list, text, texts, truthy, visible_text};
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::text::clip;
use janus_base::tr;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::event_data::ReopenReason;
use janus_model::run::issues::{Issue, IssueKind};
use janus_model::session::delivery::PromptChannel;
use janus_model::session::withdrawal::Withdrawal;
use janus_model::shown::{self, Act, Asked, Body, Brought, Labelled, Span};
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
        /// A subtask's result, or what a critique found.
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
        /// A subtask or the lead seems stuck, or a subtask waits for a dependency that failed.
        Stuck = "stuck",
        /// A collaborator's post on the board: progress or a note; or an issue somebody reported.
        Note = "note",
        /// A collaborator asks the lead, or proposes to split its subtask.
        Question = "question",
        /// A message to a collaborator from the person or the lead, or an answer to its question.
        Message = "message",
        /// Something that waits on the person (`key`): a question passed on, an approval, a form.
        Ask = "ask",
        /// A result brought to a branch (`brought`).
        Merged = "merged",
        /// A delivery (`n`).
        Delivery = "delivery",
    }
}

/// A subtask a dispatch put on the board, and what it covers.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PostSubtask {
    pub id: String,
    /// 「负责 ledger/api.py · 依赖 T1」 or 「挑 T2 的错 · 第 1 轮」.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub scope: String,
    /// How one that was done before is done again: 「接着原来的会话」「新开会话 · 换给 Ada」.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub again: String,
    /// Among so many that this one waits behind 「还有 N 个」.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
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
    /// `text` is Markdown, an agent's; anything else is drawn as it is written: the person's own words, a path
    /// or an error in Janus's line. The `lines` under it always are.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub markdown: bool,
    /// A result handed in, in one line, its Markdown marks taken out: how it opens. Empty when it says nothing
    /// beyond its title.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub brief: String,
    /// The lines under it: a handoff, a question's options, an answer's note.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// A dispatch's subtasks.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<PostSubtask>,
    /// The decision an ask is (`RequestCard::key`).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// Something done to work that is there already: the whole of the post, as one line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub act: Option<Act>,
    /// What a question or an ask is, and what became of it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asked: Option<Asked>,
    /// A result handed in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub submitted: Option<Submitted>,
    /// What a critique found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<Found>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brought: Option<Brought>,
    /// How far a dispatch's subtasks are: 「做完 2/5」.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub progress: String,
    /// A delivery's number, from 1.
    #[serde(skip_serializing_if = "is_zero")]
    pub n: usize,
    /// Waits on the person now: an open ask, the delivery whose result is on no branch. Drawn as a mention.
    pub you: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
}

impl Post {
    /// It tells a lead that waits something it did not do itself.
    pub(super) fn is_news(&self) -> bool {
        use PostKind as K;
        !matches!(self.by, Actor::Lead | Actor::User)
            && matches!(self.kind, K::Result | K::Failed | K::Conflict | K::Stuck | K::Note | K::Question | K::Ask)
    }

    fn act(&mut self, act: Act) {
        self.tone = act.tone;
        self.act = Some(act);
    }
}

pub(super) fn is_zero(n: &usize) -> bool {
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
    EventKind::ApprovalGranted,
    EventKind::ApprovalDenied,
    EventKind::DecisionWithdrawn,
    EventKind::ResultSubmitted,
    EventKind::RunMerged,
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
    pub(super) fn posts(&self, st: &RunState, asked: &AskedFold, review: Option<&Review>, w: &Words) -> Vec<Post> {
        let mut out: Vec<Post> = vec![];
        let mut so_far = SoFar::default();
        let delivered = st.deliveries.len();
        // Where the post of each call that gave out work stands.
        let mut calls: HashMap<String, usize> = HashMap::new();
        for e in &self.events {
            let d = e.data.as_ref().unwrap_or(&Value::Null);
            let id = || e.subtask.clone().unwrap_or_default();
            match e.kind() {
                EventKind::ContextHandoff => {
                    let from = text(&d["from"]);
                    if !id().is_empty() && !from.is_empty() {
                        so_far.handed.entry(id()).or_default().push(from);
                    }
                    continue;
                }
                EventKind::ResultSubmitted => {
                    so_far.submitted.insert(id(), Submitted::of(e, d, w));
                    continue;
                }
                _ => {}
            }
            let Some(mut p) = post(e, d, st, asked, &mut so_far, w) else { continue };
            p.you = match p.kind {
                PostKind::Ask => st.waiting().any(|r| r.key == p.key && !r.key.is_empty()),
                PostKind::Delivery => p.n == delivered && review.is_some_and(|r| r.merge_waits),
                _ => false,
            };
            if let Some(s) = &p.submitted {
                p.brief = brief(&s.text);
            }
            // What one call gave out, new or again, is one card in the group.
            let call = text(&d["call"]);
            let again = matches!(e.kind(), EventKind::SubtaskReopened).then(|| again(d, w));
            if !call.is_empty() && (again.is_some() || p.kind == PostKind::Dispatch) {
                let subtasks = match again {
                    Some(again) => {
                        p.group = false;
                        vec![PostSubtask { id: id(), scope: String::new(), again, folded: false }]
                    }
                    None => std::mem::take(&mut p.subtasks),
                };
                let at = *calls.entry(call).or_insert(out.len());
                if at == out.len() {
                    let whole =
                        Post { kind: PostKind::Dispatch, by: Actor::Lead, subtask: None, act: None, ..p.clone() };
                    out.push(Post { group: true, tone: None, ..whole });
                }
                out[at].subtasks.extend(subtasks);
                if p.kind != PostKind::Dispatch {
                    out.push(p);
                } else if out[at].lines.is_empty() {
                    out[at].lines = p.lines;
                }
                continue;
            }
            out.push(p);
        }
        for p in out.iter_mut().filter(|p| p.kind == PostKind::Dispatch) {
            dispatched(p, st, w.lang);
        }
        joined(out, &so_far.at_once, w)
    }
}

/// What the posts before it say that one needs.
#[derive(Default)]
struct SoFar {
    /// Who does each subtask at that point: it may be given to another later.
    doing: HashMap<String, Actor>,
    /// The handoffs a subtask's next attempt starts with, by subtask.
    handed: HashMap<String, Vec<String>>,
    /// The result each subtask last handed in.
    submitted: HashMap<String, Submitted>,
    /// The conclusion each subtask stands at.
    concluded: HashMap<String, String>,
    /// What the lead does to several in one go, by the post's seq.
    at_once: HashMap<i64, AtOnce>,
}

impl SoFar {
    /// Who did subtask `t`, `id`, up to that point.
    fn by(&self, id: &str, t: &super::SubtaskView) -> Actor {
        self.doing.get(id).cloned().unwrap_or_else(|| Actor::of(&t.member))
    }
}

/// Something the lead does to one or to several in one go, an event each.
#[derive(PartialEq)]
enum AtOnce {
    Cancelled { why: String },
    TookBack(Withdrawal),
}

/// How a subtask is done again (`subtask.reopened`): in which session, and by whom when that changes.
fn again(d: &Value, w: &Words) -> String {
    let l = w.lang;
    let session = match d["session"].as_str() {
        Some("continue") => l.pick("接着原来的会话", "Same session"),
        Some(_) => l.pick("新开会话", "New session"),
        None => "",
    };
    let who = match d["reason"].as_str().and_then(ReopenReason::parse) {
        Some(ReopenReason::Reassigned) => tr!(l, "换给 {}", "Now {}", w.name(&text(&d["member"]))),
        _ => String::new(),
    };
    [session.to_string(), who].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

/// How many subtasks a card shows before the rest wait behind a line, and how many it then shows.
const MANY: usize = 8;
const FIRST: usize = 6;

/// The title of dispatch `p`, how far it is, and which of its subtasks wait behind a line: never one that
/// failed or waits for the person.
fn dispatched(p: &mut Post, st: &RunState, l: Lang) {
    let new = p.subtasks.iter().filter(|t| t.again.is_empty()).count();
    let again = p.subtasks.len() - new;
    if p.title.is_empty() {
        p.title = match (new, again) {
            (_, 0) => tr!(l, "派了 {new} 件事", "Dispatched {new}"),
            (0, _) => tr!(l, "重做 {again} 件事", "Has {again} done again"),
            _ => tr!(l, "派了 {new} 件事，重做 {again} 件", "Dispatched {new}, {again} done again"),
        };
    }
    let status = |id: &str| st.subtask(id).map(|t| t.status);
    let all = p.subtasks.len();
    if all > 1 {
        let done = p.subtasks.iter().filter(|t| status(&t.id) == Some(SubtaskShown::Succeeded)).count();
        p.progress = tr!(l, "做完 {done}/{all}", "{done} of {all} done");
    }
    if all > MANY {
        for t in &mut p.subtasks[FIRST..] {
            let waits = st.waiting().any(|r| r.subtask.as_deref() == Some(t.id.as_str()));
            t.folded = !waits && !matches!(status(&t.id), Some(SubtaskShown::Failed | SubtaskShown::Blocked));
        }
    }
}

/// `posts` with what the lead did in one go to several as one line in the group: subtasks cancelled for
/// one reason, questions taken back. Each cancelled one keeps its own line in its topic.
fn joined(posts: Vec<Post>, at_once: &HashMap<i64, AtOnce>, w: &Words) -> Vec<Post> {
    let mut out: Vec<Post> = vec![];
    let mut posts = posts.into_iter().peekable();
    while let Some(mut first) = posts.next() {
        let Some(what) = at_once.get(&first.seq) else {
            out.push(first);
            continue;
        };
        let mut more = vec![];
        while let Some(p) = posts.next_if(|p| at_once.get(&p.seq) == Some(what)) {
            more.push(p);
        }
        match what {
            _ if more.is_empty() => {}
            AtOnce::TookBack(why) => {
                first.act(Act::settled(more.len() + 1, *why, w.lang));
                more.clear();
            }
            AtOnce::Cancelled { why } => {
                let all = std::iter::once(&first).chain(&more).filter_map(|p| p.subtask.clone()).collect();
                let mut whole = Post { subtask: None, ..first.clone() };
                whole.act(cancelled(all, why, w));
                out.push(whole);
                first.group = false;
                more.iter_mut().for_each(|p| p.group = false);
            }
        }
        out.push(first);
        out.append(&mut more);
    }
    out
}

/// Subtasks `ids` cancelled, with why.
fn cancelled(ids: Vec<String>, why: &str, w: &Words) -> Act {
    let l = w.lang;
    let mut spans = vec![Span::plain(l.pick("取消 ", "Cancelled "))];
    spans.extend(shown::listed(ids.iter().map(|id| Span::subtask(id)).collect(), l));
    let why = if why.is_empty() { l.pick("没有写原因", "no reason given") } else { why };
    Act::new("xmark.circle", spans).saying(why, l)
}

/// The post one event makes, if any.
fn post(e: &Event, d: &Value, st: &RunState, asked: &AskedFold, so_far: &mut SoFar, w: &Words) -> Option<Post> {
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
        markdown: false,
        brief: String::new(),
        lines: vec![],
        subtasks: vec![],
        key: String::new(),
        act: None,
        asked: None,
        submitted: None,
        found: None,
        brought: None,
        progress: String::new(),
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
                    PostSubtask { scope: scope(st, &tid, w), id: tid, again: String::new(), folded: false }
                })
                .collect();
            if e.kind() == EventKind::CritiqueOpened {
                p.title = l.pick("安排挑错", "Asks for a critique").into();
            }
            let changed = texts(&d["changed"]);
            if !changed.is_empty() {
                let changed = changed.join(w.and());
                p.lines.push(tr!(l, "这之前改过：{changed}", "Changed before it: {changed}"));
            }
        }
        EventKind::AttemptStarted => {
            let t = st.subtask(&id)?;
            p.kind = PostKind::Start;
            // An attempt recorded without who it went to: whoever has the subtask.
            p.by = e.to().unwrap_or_else(|| Actor::of(&t.member));
            so_far.doing.insert(id.clone(), p.by.clone());
            p.group = true;
            let who = name(p.by.as_str());
            let n = e.attempt.unwrap_or(1);
            let from = so_far.handed.remove(&id).unwrap_or_default();
            // How often they were at it themselves: another may have tried before them.
            p.text = match st.own_attempts(&id, n) {
                1 if n > 1 => tr!(l, "{who} 接手 {id}", "{who} takes over {id}"),
                1 => tr!(l, "{who} 开始 {id}", "{who} starts {id}"),
                2 => tr!(l, "{who} 第 2 次做 {id}", "{who} starts {id} again"),
                own => tr!(l, "{who} 第 {own} 次做 {id}", "{who} starts {id} again, {own} times now"),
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
            p.text = tr!(l, "尝试 {n} 没做成：{}", "Attempt {n} did not finish: {}", clip(&text(&d["error"]), 200));
            p.tone = Some(Tone::Amber);
            subtask.as_ref()?;
        }
        EventKind::SubtaskSucceeded if d["critique"].is_object() => {
            p.kind = PostKind::Result;
            p.by = so_far.by(&id, st.subtask(&id)?);
            p.group = true;
            let found = Found::of(st, &id, d["skipped"] == true, w);
            p.tone = Some(found.tone);
            p.found = Some(found);
        }
        EventKind::SubtaskSucceeded => {
            let t = st.subtask(&id)?;
            p.kind = PostKind::Result;
            p.by = so_far.by(&id, t);
            p.group = true;
            // Called off before it began again: the result is the one it had, said already.
            if d["kept"] == true {
                p.by = Actor::Janus;
                let title = l.pick("没有要改的了，保留原来的结果", "Nothing left to fix; the result stays as it was");
                (p.title, p.tone) = (title.into(), Some(Tone::Green));
                return Some(p);
            }
            let handed_in = so_far.submitted.remove(&id).unwrap_or_else(|| Submitted::of(e, d, w));
            // What the subtask came to is the event's.
            let text = text(&d["summary"]);
            so_far.concluded.insert(id.clone(), text.clone());
            p.submitted = Some(Submitted { text, ..handed_in });
            p.tone = Some(Tone::Green);
            for g in texts(&d["traceGaps"]) {
                p.lines.push(tr!(l, "对不上：{g}", "Mismatch: {g}"));
            }
            p.lines.extend(texts(&d["traceNotes"]));
        }
        EventKind::SubtaskFailed => {
            p.kind = PostKind::Failed;
            p.by = Actor::Janus;
            p.group = true;
            p.tone = Some(Tone::Red);
            p.text = tr!(l, "{id} 失败了：{}", "{id} failed: {}", clip(&text(&d["error"]), 200));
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
                // Which subtask it is stands after the title, a click from it.
                p.title = match text(&d["critique"]) {
                    c if c.is_empty() => l.pick("把问题发回去改", "Sends the issues back to be fixed").into(),
                    c => tr!(l, "把 {c} 要求改的发回去改", "Sends back what {c} wants fixed"),
                };
                p.text = issue_lines(st, &texts(&d["issues"]), l);
                p.markdown = true;
            } else if matches!(reason, Some(ReopenReason::LeadRetry | ReopenReason::Reassigned)) {
                p.kind = PostKind::Rework;
                p.by = Actor::Lead;
                p.group = true;
                p.tone = Some(Tone::Amber);
                let said =
                    [text(&d["note"]), text(&d["description"])].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
                let line = match reason {
                    Some(ReopenReason::Reassigned) => {
                        let to = w.name(&text(&d["member"]));
                        tr!(l, "把「{{}}」交给 {to}", "Gave “{{}}” to {to}")
                    }
                    _ => l.pick("返工「{}」", "Rework of “{}”").into(),
                };
                p.act(Act::new("arrow.counterclockwise", shown::fill(&line, &[Span::subtask(&id)])).saying(&said, l));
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
            p.subtask = d["subtask"].as_str().filter(|t| st.subtask(t).is_some()).map(str::to_owned);
            let issue = text(&d["id"]);
            let line = match d["kind"].as_str().and_then(IssueKind::parse) {
                Some(IssueKind::Gap) => l.pick("写明一个缺口「{}」", "Noted a known gap “{}”"),
                Some(IssueKind::Fault) | None => l.pick("报告了问题「{}」", "Reported issue “{}”"),
            };
            let said =
                st.critiques.issues.get(&issue).map(|i| tr!(l, "{}\n\n依据：{}", "{}\n\nBasis: {}", i.what, i.basis));
            let act = Act::new("exclamationmark.bubble", shown::fill(line, &[Span::issue(&issue)]));
            p.act(act.saying(&said.unwrap_or_default(), l));
        }
        EventKind::IssueDeclined => {
            p.kind = PostKind::Lead;
            p.group = true;
            let issue = text(&d["id"]);
            p.subtask =
                st.critiques.issues.get(&issue).and_then(|i| i.subtask.clone()).filter(|t| st.subtask(t).is_some());
            p.act(Act::declined(Span::issue(&issue), &text(&d["reason"]), l));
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
            p.markdown = true;
        }
        EventKind::SubtaskSkippedByDecision => {
            subtask.as_ref()?;
            p.kind = PostKind::Lead;
            p.by = if e.actor() == Actor::Lead { Actor::Lead } else { Actor::Janus };
            p.group = true;
            let why = text(&d["reason"]);
            p.act(cancelled(vec![id], &why, w));
            so_far.at_once.insert(e.seq, AtOnce::Cancelled { why });
        }
        EventKind::ResultAmended => {
            subtask.as_ref()?;
            p.kind = PostKind::Lead;
            p.by = Actor::Lead;
            p.group = true;
            let now = if d["text"].is_string() { text(&d["text"]) } else { e.text.clone() };
            let line = l.pick("改了「{}」的结论", "Revised the conclusion of “{}”");
            let act = Act::new("pencil", shown::fill(line, &[Span::subtask(&id)])).saying(&now, l);
            p.act(match so_far.concluded.insert(id, now.clone()) {
                Some(was) => act.body(Body::Change {
                    parts: vec![
                        Labelled { label: l.pick("原来", "Before").into(), text: was },
                        Labelled { label: l.pick("改成", "Now").into(), text: now },
                    ],
                }),
                None => act,
            });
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
            p.group = true;
            p.act(super::acts::posted(e, l));
        }
        // Passed on, the card of who has it now says all of it.
        EventKind::QuestionAsked if asked.escalated(e.seq) => return None,
        EventKind::QuestionAsked => {
            subtask.as_ref()?;
            p.kind = PostKind::Question;
            p.group = true;
            p.key = text(&d["key"]);
            p.asked = asked.at(e.seq, st, w);
        }
        EventKind::SubtaskSplitRequested => {
            subtask.as_ref()?;
            p.kind = PostKind::Question;
            let n = list(&d["subtasks"]).len();
            p.title = tr!(l, "提议拆成 {n} 件", "Proposes splitting into {n}");
            p.text = d["reason"].as_str().map(str::to_owned).unwrap_or_else(|| e.text.clone());
            p.markdown = true;
        }
        // The card of what was asked says who settled it; what the lead answers is its own doing too.
        EventKind::QuestionAnswered | EventKind::ApprovalGranted | EventKind::ApprovalDenied => {
            subtask.as_ref().filter(|_| e.actor() == Actor::Lead)?;
            p.kind = PostKind::Message;
            p.group = true;
            let (said, note) = asked.chosen(&text(&d["key"]), l)?;
            let said = if note.is_empty() { said } else { format!("{said}\n\n{note}") };
            let approval = e.kind() != EventKind::QuestionAnswered;
            p.act(Act::answered(Span::subtask(&id), approval, &said, l));
        }
        EventKind::DecisionWithdrawn => {
            let why = d["reason"].as_str().and_then(Withdrawal::parse)?;
            p.kind = PostKind::Lead;
            p.by = Actor::Lead;
            p.group = true;
            p.act(Act::settled(1, why, l));
            so_far.at_once.insert(e.seq, AtOnce::TookBack(why));
        }
        // A message to a collaborator with its own id: the person's or the lead's, once; Janus's
        // notices to it stay in its conversation.
        EventKind::UserMessage => {
            subtask.as_ref()?;
            if d["id"].is_null() || !matches!(e.actor(), Actor::User | Actor::Lead) {
                return None;
            }
            p.kind = PostKind::Message;
            p.group = true;
            let msg = st.msgs.iter().find(|m| d["id"] == m.id.as_str());
            let said = visible_text(msg.map_or(&e.text, |m| m.shown()));
            if msg.is_some_and(|m| m.retracted.is_some()) {
                p.lines = vec![l.pick("已撤回", "Taken back").into()];
            }
            match e.actor() {
                Actor::Lead => p.act(Act::told(Span::subtask(&id), &said, l)),
                _ => p.text = said,
            }
        }
        EventKind::QuestionEscalated => {
            p.kind = PostKind::Ask;
            p.by = Actor::Lead;
            p.group = true;
            p.key = text(&d["key"]);
            p.asked = asked.at(e.seq, st, w);
        }
        EventKind::ApprovalRequested | EventKind::InputRequested => {
            // The lead's own requests are in its conversation already.
            subtask.as_ref()?;
            p.kind = PostKind::Ask;
            p.group = e.actor() != Actor::Lead;
            p.key = text(&d["key"]);
            p.asked = asked.at(e.seq, st, w);
        }
        EventKind::RunMerged => {
            p.kind = PostKind::Merged;
            p.subtask = None;
            p.group = true;
            p.brought = Some(super::outcome::brought(e, d, vec![], !st.run.direct.is_empty(), w)?);
            p.tone = Some(Tone::Green);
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

/// The issues `ids` name, as whoever found them wrote them, a list of one line each: what an issue rests on goes
/// in brackets, as with a result's gaps (`outcome::gaps`), since Markdown runs plain lines together.
fn issue_lines(st: &RunState, ids: &[String], l: Lang) -> String {
    let line = |i: &Issue| {
        let Issue { id, what, basis, required, .. } = i;
        let fixed =
            required.as_ref().map(|r| tr!(l, "；怎样算改好：{}", "; fixed when: {}", r.how)).unwrap_or_default();
        tr!(l, "- {id}：{what}（依据：{basis}{fixed}）", "- {id}: {what} (basis: {basis}{fixed})")
    };
    ids.iter().filter_map(|id| st.critiques.issues.get(id)).map(line).collect::<Vec<_>>().join("\n")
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

/// What a stall report says about `who`.
fn stalled(who: &str, d: &Value, w: &Words) -> String {
    let l = w.lang;
    if d["reason"].as_str().and_then(StallReason::parse) == Some(StallReason::Loop) {
        let tool = super::acts::known_as(&text(&d["tool"]), l);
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

/// The events the lead's conversation, or the one of a chat or a Loop, leaves out because the posts say the same:
/// the board's pushes into its turn, what it asks the person, and what the lead did on a subtask of its own (a critique, when nobody else can do it) that has a post:
/// the result or the findings it handed in, once the subtask is over, and its progress.
pub(super) fn said_by_posts<'a>(shown: impl Iterator<Item = &'a Event>, posts: &[Post]) -> Vec<i64> {
    let handed_in = |e: &Event, id: &str| {
        let over = |p: &Post| (p.submitted.is_some() || p.found.is_some()) && p.subtask.as_deref() == Some(id);
        let hands_in = e.kind() == EventKind::ResultSubmitted || Found::reported(e).is_some();
        hands_in && posts.iter().any(|p| p.group && p.seq > e.seq && over(p))
    };
    let posted = |e: &Event| posts.iter().any(|p| p.group && p.seq == e.seq);
    let told = |e: &&Event| match e.subtask.as_deref() {
        None if e.kind() == EventKind::SessionPrompt => {
            e.data.as_ref().and_then(PromptChannel::of) == Some(PromptChannel::Board)
        }
        None => posted(e),
        Some(id) => e.actor() == Actor::Lead && (handed_in(e, id) || posted(e)),
    };
    shown.filter(told).map(|e| e.seq).collect()
}

/// The rows of the lead's conversation with the team's posts put in at their place: before the
/// first row that starts after them. A post stands apart like a turn, and so does the row after it.
/// `said`: the events the posts say already (`said_by_posts`).
pub(super) fn merge(rows: &mut Vec<Row>, posts: &[Post], said: &[i64]) {
    if posts.iter().all(|p| !p.group) {
        return;
    }
    rows.retain(|r| !matches!(r, Row::Item { seq, .. } if said.contains(seq)));
    let start = |r: &Row| -> i64 {
        match r {
            Row::Section { seq, .. } | Row::Item { seq, .. } => *seq,
            Row::Head { turn, .. } | Row::Edits { turn, .. } | Row::Older { turn, .. } => *turn,
            Row::Activity { events, .. } | Row::Text { events, .. } => events.first().copied().unwrap_or(i64::MAX),
            Row::Post { post, .. } => post.seq,
        }
    };
    let row = |p: &Post| Row::Post {
        id: super::turns::post_id(p.seq),
        post: Box::new(Post { act: p.act.clone().map(|a| in_the_group(a, &p.by)), ..p.clone() }),
        open: None,
        gap: Gap::Round,
    };
    let mut out = Vec::with_capacity(rows.len() + posts.len());
    let mut it = posts.iter().filter(|p| p.group).peekable();
    for mut r in rows.drain(..) {
        let at = start(&r);
        // A turn that did nothing yet has its line from the start itself (`turns::rows`): below the word of it.
        let starts = |p: &Post| p.kind == PostKind::Start && p.seq == at && matches!(r, Row::Head { .. });
        let mut after_post = false;
        while let Some(p) = it.next_if(|p| p.seq < at || starts(p)) {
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

/// `act` as the group has it: after the name of who did it, so no sentence begins there. The lead's own stands
/// without one.
fn in_the_group(mut act: Act, by: &Actor) -> Act {
    if let Some(first) = act.spans.first_mut().filter(|s| *by != Actor::Lead && s.open.is_none()) {
        first.text = janus_base::text::uncapitalized(&first.text);
    }
    act
}

/// The opening of what a result says, on one line without its Markdown marks.
fn brief(said: &str) -> String {
    let opening = janus_base::text::excerpt(said, SUMMARY_CHARS);
    let line = opening.as_deref().unwrap_or(said).lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let mut words = line;
    while let Some(rest) = ["- ", "* ", "> "].iter().find_map(|mark| words.strip_prefix(mark)) {
        words = rest.trim_start();
    }
    clip(&janus_base::text::plain(words), SUMMARY_CHARS)
}

/// In the summary, a result in the lead's conversation shows as one line
/// (`Post::brief`) when there is more to it; the rest waits until the person opens it.
pub(super) fn summarize_results(rows: &mut [Row]) {
    for r in rows {
        let Row::Post { post, open, .. } = r else { continue };
        let Some(s) = &post.submitted else { continue };
        let more = !s.gaps.is_empty() || !s.unchanged.is_empty() || !post.lines.is_empty();
        if more || janus_base::text::excerpt(&s.text, SUMMARY_CHARS).is_some() {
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
