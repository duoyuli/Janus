//! The cards of what came of a goal run's work: a result handed in (`Submitted`), what a critique found
//! (`Found`), and what was brought to a branch (`brought`).

use super::issues::IssueView;
use super::words::Words;
use super::{RunState, list, text, texts};
use janus_base::pill::{Pill, Tone};
use janus_base::tr;
use janus_model::dispatch::{Merged, MergedBy};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::issues::Issue;
use janus_model::shown::{Brought, Span};
use janus_model::tools::CalledTool;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A result a collaborator handed in.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Submitted {
    /// 「交了 T3 的结果」.
    pub title: String,
    /// 「第 2 次」, for one handed in anew.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub again: String,
    /// In Markdown.
    pub text: String,
    /// What it says is missing from it, a line each.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<String>,
    /// The issues it was sent back for and leaves as they are: 「没有改：I4」.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unchanged: String,
}

impl Submitted {
    /// As `result.submitted` (`e`) has it.
    pub(super) fn of(e: &Event, d: &Value, w: &Words) -> Submitted {
        let l = w.lang;
        let id = e.subtask.clone().unwrap_or_default();
        let unchanged = texts(&d["unchanged"]).join(w.and());
        Submitted {
            title: tr!(l, "交了 {id} 的结果", "Handed in {id}"),
            // Which attempt it is, as the line over that attempt has it: under its author's name, "the 4th time"
            // would count what others did before them.
            again: match e.attempt {
                Some(n) if n > 1 => tr!(l, "尝试 {n}", "Attempt {n}"),
                _ => String::new(),
            },
            text: if d["summary"].is_string() { text(&d["summary"]) } else { e.text.clone() },
            gaps: gaps(d, l),
            unchanged: match unchanged.is_empty() {
                true => String::new(),
                false => tr!(l, "没有改：{unchanged}", "Left as they are: {unchanged}"),
            },
        }
    }
}

/// What a submitted result `d` says is missing from it, each with what it rests on.
pub(super) fn gaps(d: &Value, l: janus_base::lang::Lang) -> Vec<String> {
    list(&d["unresolved"])
        .iter()
        .map(|u| {
            let (what, basis) = (text(&u["what"]), text(&u["basis"]));
            tr!(l, "缺口：{what}（依据：{basis}）", "Gap: {what} (basis: {basis})")
        })
        .collect()
}

/// What a critique came to.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// 「挑出 3 个问题」.
    pub title: String,
    pub tone: Tone,
    /// Each issue it found or wants closed, with where that stands now.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<IssueView>,
    /// 「之前的还在：I2」: those of before it looked at again and still found.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub still: String,
    /// 「确认已经解决：I1、I3」.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub resolved: String,
}

impl Found {
    /// The arguments a critique handed in what it found with, when `e` is that call and it was taken.
    pub(super) fn reported(e: &Event) -> Option<&Value> {
        let d = e.data.as_ref().filter(|d| e.kind() == EventKind::ToolCompleted && d["status"] != "failed")?;
        (CalledTool::janus_call(d["tool"].as_str()?) == Some("report_issues")).then_some(&d["args"])
    }

    /// What critique `id` came to, from the run's list of issues; `skipped` when the person ended it early.
    pub(super) fn of(st: &RunState, id: &str, skipped: bool, w: &Words) -> Found {
        let l = w.lang;
        let all = st.critiques.issues.all();
        let of = |c: &Option<String>| c.as_deref() == Some(id);
        let found: Vec<&Issue> = all.iter().filter(|i| of(&i.critique)).collect();
        let close: Vec<&Issue> = all.iter().filter(|i| i.required.as_ref().is_some_and(|r| r.critique == id)).collect();
        let gone: Vec<&str> = all.iter().filter(|i| of(&i.resolved)).map(|i| i.id.as_str()).collect();
        let still = st.still_there.get(id).map(Vec::as_slice).unwrap_or_default();
        let (n, gaps) = (found.len(), close.len());
        let (title, tone) = match n {
            0 if gaps == 0 && skipped => {
                (l.pick("你提前结束了挑错", "You ended the critique early").into(), Tone::Amber)
            }
            _ => title(n, gaps, still.len(), w),
        };
        Found {
            title,
            tone,
            issues: found.into_iter().chain(close).map(|i| IssueView::of(i, w)).collect(),
            still: still_words(still, w),
            resolved: gone_words(&gone, w),
        }
    }

    /// What a critique answered for the issues of before, from the arguments `args` it handed in: those still
    /// there (`still`), or those gone.
    pub(super) fn earlier(args: &Value, still: bool) -> Vec<String> {
        list(&args["earlier"]).iter().filter(|x| x["still"] == still).map(|x| text(&x["issue"])).collect()
    }

    /// The same, from the arguments it was handed in with: the list has it once the critique's turn is
    /// over.
    pub(super) fn handed_in(args: &Value, w: &Words) -> Found {
        let l = w.lang;
        let item = |x: &Value| IssueView {
            id: String::new(),
            text: text(&x["what"]),
            detail: tr!(l, "依据：{}", "Basis: {}", text(&x["basis"])),
            pill: Pill { text: l.pick("刚交上来", "Just handed in").into(), tone: Tone::Amber },
        };
        let issues: Vec<IssueView> = list(&args["found"]).iter().map(item).collect();
        let still = Found::earlier(args, true);
        let gone = Found::earlier(args, false);
        let (title, tone) = title(issues.len(), list(&args["gaps"]).len(), still.len(), w);
        Found { title, tone, issues, still: still_words(&still, w), resolved: gone_words(&gone, w) }
    }
}

fn still_words(ids: &[String], w: &Words) -> String {
    if ids.is_empty() {
        return String::new();
    }
    let ids = ids.join(w.and());
    tr!(w.lang, "之前的还在：{ids}", "Still there from before: {ids}")
}

fn gone_words<S: AsRef<str>>(ids: &[S], w: &Words) -> String {
    if ids.is_empty() {
        return String::new();
    }
    let ids = ids.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(w.and());
    tr!(w.lang, "确认已经解决：{ids}", "Confirmed resolved: {ids}")
}

/// What it came to in a line; `still` of before are there yet, which is not all well.
fn title(n: usize, gaps: usize, still: usize, w: &Words) -> (String, Tone) {
    let l = w.lang;
    match (n, gaps) {
        (0, 0) if still > 0 => (l.pick("没有发现新问题", "Found nothing new").into(), Tone::Amber),
        (0, 0) => (l.pick("没有发现新问题", "Found nothing new").into(), Tone::Green),
        (0, _) => (tr!(l, "{gaps} 个已知缺口要补上", "Gaps to close: {gaps}"), Tone::Amber),
        (_, 0) => (tr!(l, "挑出 {n} 个问题", "Issues found: {n}"), Tone::Amber),
        _ => (
            tr!(l, "挑出 {n} 个问题，{gaps} 个已知缺口要补上", "Issues found: {n} · Gaps to close: {gaps}"),
            Tone::Amber,
        ),
    }
}

/// The card of what `e` (`run.merged`, or a chat's `work.merged` of `work`) brought to a branch; none
/// when it names no branch. `in_folder`: the work changed the folder itself.
pub(super) fn brought(e: &Event, d: &Value, work: Vec<Span>, in_folder: bool, w: &Words) -> Option<Brought> {
    let mut there = Merged::deserialize(d).ok().filter(|m| !m.branch.is_empty())?;
    // From before it said who: Janus did it at a delivery, the lead when it was asked to.
    if there.by.is_none() && work.is_empty() {
        there.by = Some(if e.actor() == Actor::Lead { MergedBy::Lead } else { MergedBy::Janus });
    }
    let l = w.lang;
    let who = match there.by {
        Some(MergedBy::Janus) => "Janus".to_string(),
        Some(MergedBy::Lead) => l.pick("负责人", "the lead").into(),
        Some(MergedBy::Chat) => w.name(Actor::Lead.as_str()),
        Some(MergedBy::Loop) => l.pick("值班", "the Loop").into(),
        Some(MergedBy::Person) => l.pick("你", "you").into(),
        None => String::new(),
    };
    Some(Brought::of(&there, &who, work, in_folder, l))
}
