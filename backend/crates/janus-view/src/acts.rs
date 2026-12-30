//! What each call of a `janus` tool is to whoever reads the conversation, by what it was for: a thing it
//! did (`Purpose::acts`), a look or a wait. A thing done is said once: as its own card or line where the
//! log has an event of it (`Stands::Away`), else as one line here (`Stands::Here`); looks, waits and calls
//! that were refused and put right are counted on the turn's line. No tool, argument or reply for the
//! agent is named to the person.

use super::lines::Line;
use super::outcome::Found;
use super::words::Words;
use super::{RunState, data, list, text, texts};
use janus_base::lang::Lang;
use janus_base::text::{first_line, plain};
use janus_base::tr;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::{LogOwner, RecordKind};
use janus_model::session::number;
use janus_model::shown::{Act, AfterStop, AskedKind, Span, said};
use janus_model::tools::{CallEnd, CalledTool};
use serde_json::Value;
use std::collections::HashSet;

/// What a call was for. Tools of an earlier Janus are here for the calls on record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Purpose {
    HandOut,
    /// Says something to work that is there, or answers what it asked.
    Say,
    Stop,
    Ask,
    Amend,
    /// Adds an issue, or says why one stays.
    Issues,
    Settle,
    Submit,
    Post,
    Report,
    Merge,
    Look,
    LookIssues,
    Wait,
    Publish,
    Other,
}

impl Purpose {
    fn of(call: &str, args: &Value) -> Purpose {
        let given = |k: &str| !list(&args[k]).is_empty();
        match call {
            "orchestrate" => Purpose::HandOut,
            "dispatch" if text(&args["id"]).is_empty() => Purpose::HandOut,
            "dispatch" | "send" | "reply" | "retry" => Purpose::Say,
            "stop" | "cancel" => Purpose::Stop,
            "ask" | "ask_user" => Purpose::Ask,
            "amend" => Purpose::Amend,
            "issues" if given("raise") || given("decline") => Purpose::Issues,
            "issues" => Purpose::LookIssues,
            "settle_questions" => Purpose::Settle,
            "submit" => Purpose::Submit,
            "board_post" => Purpose::Post,
            "report_issues" => Purpose::Report,
            "merge" => Purpose::Merge,
            "status" | "board" | "dispatched" => Purpose::Look,
            "wait" => Purpose::Wait,
            "publish_artifact" => Purpose::Publish,
            _ => Purpose::Other,
        }
    }

    /// The purpose of call `e`, when it is of a `janus` tool.
    pub(super) fn of_call(e: &Event) -> Option<Purpose> {
        let d = data(e);
        let tool = text(&d["tool"]);
        Some(Purpose::of(CalledTool::janus_call(&tool)?, &d["args"]))
    }

    /// It did something, for the person to know of.
    fn acts(self) -> bool {
        !matches!(self, Purpose::Look | Purpose::LookIssues | Purpose::Wait | Purpose::Publish | Purpose::Other)
    }

    /// It only waited for others, or looked at how things stand.
    pub(super) fn quiet(self) -> bool {
        matches!(self, Purpose::Look | Purpose::LookIssues | Purpose::Wait)
    }
}

/// How a `janus` call ended.
fn ended(e: &Event) -> Option<CallEnd> {
    matches!(e.kind(), EventKind::ToolCompleted | EventKind::ToolCall)
        .then(|| data(e)["status"].as_str().and_then(CallEnd::parse).unwrap_or(CallEnd::Completed))
}

/// Whether call `e` was refused.
pub(super) fn refused(e: &Event) -> bool {
    ended(e) == Some(CallEnd::Failed)
}

/// Where the calls of one turn are said, other than among its calls.
#[derive(Debug, Default)]
pub(super) struct Said {
    /// In a line of their own.
    pub here: HashSet<i64>,
    /// By their own events.
    pub away: HashSet<i64>,
}

impl Said {
    /// Of the calls among a turn's `items`; `over` once it goes on no more, when what was refused and
    /// not put right is left for the person to know.
    pub(super) fn of(items: &[&Event], over: bool, st: &RunState) -> Said {
        let mut out = Said::default();
        let calls: Vec<(&Event, Purpose)> =
            items.iter().filter_map(|e| Some((*e, Purpose::of_call(e)?))).filter(|(_, p)| p.acts()).collect();
        let done = |e: &Event| ended(e) == Some(CallEnd::Completed);
        let mut sent_before = 0;
        for (i, (e, purpose)) in calls.iter().enumerate() {
            let later = |f: &dyn Fn(&Event) -> bool| calls[i + 1..].iter().any(|(x, p)| p == purpose && f(x));
            if refused(e) {
                if over && !later(&done) {
                    out.here.insert(e.seq);
                }
                continue;
            }
            if !done(e) {
                continue;
            }
            let here = match purpose {
                // Handed in again in the same turn, it takes the place of the one before.
                Purpose::Report => !later(&done),
                // A Loop of an earlier Janus started work with no event of its own.
                Purpose::HandOut => {
                    let sent = |x: &&&Event| {
                        matches!(x.kind(), EventKind::WorkDispatched | EventKind::OrchestrationAccepted)
                            && (sent_before..e.seq).contains(&x.seq)
                    };
                    let away = !solo(st) || items.iter().filter(sent).count() > 0;
                    sent_before = e.seq;
                    !away
                }
                Purpose::Say | Purpose::Stop => !on_board(&data(e)["args"], st),
                Purpose::Settle => solo(st),
                _ => false,
            };
            if here {
                out.here.insert(e.seq)
            } else {
                out.away.insert(e.seq)
            };
        }
        out
    }
}

fn solo(st: &RunState) -> bool {
    st.run.kind != RecordKind::Goal
}

/// Whom a call is about: `to` or `id`, or the subtask an earlier Janus's tools named.
fn target(args: &Value) -> String {
    let named = ["to", "id", "subtask"].into_iter().map(|k| text(&args[k])).find(|v| !v.is_empty());
    named.or_else(|| texts(&args["subtasks"]).into_iter().next()).unwrap_or_default().trim().to_string()
}

/// Whether a call is about the goal run's own board, whose events say what came of it. A chat others were
/// brought into still has its calls about the work it had dispatched.
fn on_board(args: &Value, st: &RunState) -> bool {
    let to = target(args);
    !solo(st) && (st.subtask(&to).is_some() || number::of(&to).is_some())
}

/// What a call names, to be put in a line: the work by its title, a subtask by its id.
struct Named {
    span: Span,
    owner: LogOwner,
    /// It is a question or an approval of that work.
    asked: Option<AskedKind>,
    delivered: Option<i64>,
}

fn named(args: &Value, st: &RunState, w: &Words) -> Named {
    let to = target(args);
    let request = number::of(&to).and_then(|n| w.numbered(n));
    let asked =
        number::of(&to).map(|_| request.as_ref().and_then(|r| w.asked.get(r)).map_or(AskedKind::Question, |a| a.kind));
    let id = request.map_or(to, |(record, _)| record);
    if let Some(given) = w.dispatched.get(&id) {
        let span = Span::record(&given.title, &id, given.owner);
        return Named { span, owner: given.owner, asked, delivered: given.delivered };
    }
    let span = match st.subtask(&id) {
        Some(_) => Span::subtask(&id),
        None => Span::plain(w.lang.pick("那件活", "that work")),
    };
    Named { span, owner: LogOwner::Run, asked, delivered: None }
}

/// The title a call that hands work out gives it.
fn title(args: &Value) -> String {
    let title = if text(&args["title"]).is_empty() { text(&args["goal"]) } else { text(&args["title"]) };
    if title.trim().is_empty() { String::new() } else { plain(&first_line(&title)) }
}

/// What call `e` reads as when it is not one of the turn's calls to open: a card or a line; none for one
/// that is counted. `own` when it stands by itself, not among the turn's calls.
pub(super) fn line(e: &Event, st: &RunState, w: &Words, own: bool) -> Option<Line> {
    let purpose = Purpose::of_call(e).filter(|p| p.acts())?;
    let args = &data(e)["args"];
    if refused(e) {
        let act = Act::failed(not_done(purpose, args, st, w));
        return Some(Line::Act(if own { act } else { Act { tone: None, ..act } }));
    }
    if ended(e) != Some(CallEnd::Completed) || !own {
        return None;
    }
    let l = w.lang;
    let act = match purpose {
        Purpose::Report => {
            let critique = e.subtask.as_deref().unwrap_or_default();
            let listed = Found::of(st, critique, false, w);
            // On the list once the critique is over.
            let over = st.subtask(critique).is_some_and(|t| t.status.is_ended());
            return Some(Line::Found(if over { listed } else { Found::handed_in(args, w) }));
        }
        Purpose::HandOut => {
            Act::new("arrow.up.right", vec![Span::plain(tr!(l, "派出「{}」", "Handed out “{}”", title(args)))])
        }
        Purpose::Say => {
            let to = named(args, st, w);
            let text = ["text", "goal", "description"].map(|k| text(&args[k])).into_iter().find(|t| !t.is_empty());
            let text = text.unwrap_or_default();
            match to.asked {
                Some(kind) => Act::answered(to.span, kind == AskedKind::Approval, &text, l),
                None => Act::told(to.span, &text, l),
            }
        }
        Purpose::Stop => {
            let to = named(args, st, w);
            let then = match to.owner {
                LogOwner::Solo => AfterStop::GoesOn,
                LogOwner::Run if to.delivered.is_some_and(|at| at < e.ts) => AfterStop::Delivered,
                LogOwner::Run => AfterStop::Over,
            };
            Act::stopped(to.span, then, &text(&args["reason"]), l)
        }
        Purpose::Settle => Act::settled(list(&args["keys"]).len().max(1), l),
        _ => return None,
    };
    Some(Line::Act(act))
}

/// What a refused call left undone.
fn not_done(purpose: Purpose, args: &Value, st: &RunState, w: &Words) -> String {
    let l = w.lang;
    let about = |zh: &str, en: &str| said(&janus_model::shown::fill(l.pick(zh, en), &[named(args, st, w).span]));
    let plain = |zh: &str, en: &str| l.pick(zh, en).to_string();
    match purpose {
        Purpose::HandOut if list(&args["subtasks"]).is_empty() && !title(args).is_empty() => {
            tr!(l, "没有派出「{}」", "Did not hand out “{}”", title(args))
        }
        Purpose::HandOut => plain("没有派出这几件事", "Did not hand these out"),
        Purpose::Say if number::of(&target(args)).is_some() => about("没有回答「{}」", "Did not answer “{}”"),
        Purpose::Say => about("没有告诉「{}」", "Did not tell “{}”"),
        Purpose::Stop => about("没有停下「{}」", "Did not stop “{}”"),
        Purpose::Ask => plain("没有问出去", "Did not get to ask"),
        Purpose::Amend => about("没有改「{}」的结论", "Did not revise “{}”"),
        Purpose::Issues => plain("没有记下问题", "Did not record the issues"),
        Purpose::Settle => plain("没有收回提问", "Did not take back the questions"),
        Purpose::Submit => plain("没有交出结果", "Did not hand in the result"),
        Purpose::Post => plain("没有写下进展", "Did not post"),
        Purpose::Report => plain("没有交出挑错的结论", "Did not hand in what it found"),
        Purpose::Merge => plain("没有合并", "Did not merge"),
        Purpose::Look | Purpose::LookIssues | Purpose::Wait | Purpose::Publish | Purpose::Other => {
            plain("有一步没做成", "A step did not go through")
        }
    }
}

/// Call `e` among the turn's calls: what it does while it runs, or did; and its SF Symbol.
pub(super) fn label(e: &Event, running: bool, st: &RunState, w: &Words) -> (String, &'static str) {
    let l = w.lang;
    let d = data(e);
    let tool = text(&d["tool"]);
    let call = CalledTool::janus_call(&tool).unwrap_or_default();
    let args = &d["args"];
    let purpose = Purpose::of(call, args);
    let about = |zh: &str, en: &str| said(&janus_model::shown::fill(l.pick(zh, en), &[named(args, st, w).span]));
    let plain = |zh: &str, en: &str| l.pick(zh, en).to_string();
    let alone = target(args).is_empty();
    // Cut off with its turn, or refused where the line is not `line`'s.
    if purpose.acts() && !running {
        return (not_done(purpose, args, st, w), icon(purpose));
    }
    let text = match (purpose, running) {
        (Purpose::HandOut, _) if title(args).is_empty() => plain("正在派活", "Handing out work"),
        (Purpose::HandOut, _) => tr!(l, "正在派出「{}」", "Handing out “{}”", title(args)),
        (Purpose::Say, _) if number::of(&target(args)).is_some() => about("正在回答「{}」", "Answering “{}”"),
        (Purpose::Say, _) => about("正在告诉「{}」", "Telling “{}”"),
        (Purpose::Stop, _) => about("正在停下「{}」", "Stopping “{}”"),
        (Purpose::Ask, _) => plain("正在提问", "Asking"),
        (Purpose::Amend, _) => about("正在改「{}」的结论", "Revising “{}”"),
        (Purpose::Issues, _) => plain("正在记问题", "Recording issues"),
        (Purpose::Settle, _) => plain("正在收回提问", "Taking back questions"),
        (Purpose::Submit, _) => plain("正在交结果", "Handing in the result"),
        (Purpose::Post, _) => plain("正在写进展", "Posting progress"),
        (Purpose::Report, _) => plain("正在交挑错的结论", "Handing in what it found"),
        (Purpose::Merge, _) => plain("正在合并", "Merging"),
        (Purpose::Look, true) if alone => plain("正在看进展", "Checking progress"),
        (Purpose::Look, true) => about("正在看「{}」", "Looking at “{}”"),
        (Purpose::Look, false) if alone => plain("看进展", "Checked progress"),
        (Purpose::Look, false) => about("看「{}」", "Looked at “{}”"),
        (Purpose::LookIssues, true) => plain("正在看问题", "Looking at the issues"),
        (Purpose::LookIssues, false) => plain("看问题", "Looked at the issues"),
        (Purpose::Wait, true) => plain("正在等协作者进展", "Waiting for the collaborators"),
        (Purpose::Wait, false) => plain("等协作者进展", "Waited for the collaborators"),
        (Purpose::Publish, _) => published(args, running, l),
        (Purpose::Other, _) => other(call, args, running, l),
    };
    (text, icon(purpose))
}

/// Progress, or anything else a collaborator put on the board.
pub(super) fn posted(text: &str, l: Lang) -> Act {
    Act::new(icon(Purpose::Post), vec![Span::plain(l.pick("写下进展", "Posted"))]).saying(text, l)
}

/// Event `e` in a few words: a call of Janus's own by what it is for, anything else as the log says it.
pub(super) fn in_a_word(e: &Event, l: Lang) -> String {
    let tool = text(&data(e)["tool"]);
    if Purpose::of_call(e).is_none() {
        return janus_model::record::said::said(e, l);
    }
    let what = known_as(&tool, l);
    match ended(e) {
        None => tr!(l, "正在{what}", "Now {what}"),
        Some(CallEnd::Failed) => tr!(l, "没做成：{what}", "Did not go through: {what}"),
        Some(CallEnd::Completed | CallEnd::Cancelled) => {
            let mut letters = what.chars();
            letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default()
        }
    }
}

/// Tool `tool` where only its name is known: one of Janus's own by what it is for.
pub(super) fn known_as(tool: &str, l: Lang) -> String {
    let Some(call) = CalledTool::janus_call(tool) else { return tool.into() };
    match Purpose::of(call, &Value::Null) {
        Purpose::HandOut => l.pick("派活", "handing out work"),
        Purpose::Say => l.pick("告诉别人", "telling others"),
        Purpose::Stop => l.pick("停下别人的活", "stopping work"),
        Purpose::Ask => l.pick("提问", "asking"),
        Purpose::Amend => l.pick("改结论", "revising a conclusion"),
        Purpose::Issues | Purpose::LookIssues => l.pick("看问题", "looking at the issues"),
        Purpose::Settle => l.pick("收回提问", "taking back questions"),
        Purpose::Submit => l.pick("交结果", "handing in the result"),
        Purpose::Post => l.pick("写进展", "posting progress"),
        Purpose::Report => l.pick("交挑错的结论", "handing in what it found"),
        Purpose::Merge => l.pick("合并", "merging"),
        Purpose::Look => l.pick("看进展", "checking progress"),
        Purpose::Wait => l.pick("等协作者进展", "waiting for the collaborators"),
        Purpose::Publish => l.pick("发布 Artifact", "publishing an artifact"),
        Purpose::Other => l.pick("用 Janus 的一项功能", "using a feature of Janus"),
    }
    .into()
}

fn published(args: &Value, running: bool, l: Lang) -> String {
    let title = text(&args["title"]);
    match (running, title.is_empty()) {
        (true, _) => l.pick("正在发布 Artifact", "Publishing an artifact").into(),
        (false, true) => l.pick("发布 Artifact", "Published an artifact").into(),
        (false, false) => tr!(l, "发布「{title}」", "Published “{title}”"),
    }
}

/// The tools beside working together: the project memory, artifacts, proposals.
fn other(call: &str, args: &Value, running: bool, l: Lang) -> String {
    let said = |k: &str| plain(&first_line(&text(&args[k])));
    let has = |k: &str| !text(&args[k]).is_empty();
    let line = match call {
        "recall" if has("query") => tr!(l, "查项目记忆：{}", "Searched the project memory: {}", said("query")),
        "recall" => l.pick("查项目记忆", "Searched the project memory").into(),
        "remember" if has("title") => tr!(l, "记下：{}", "Noted: {}", said("title")),
        "remember" => l.pick("写项目记忆", "Wrote to the project memory").into(),
        "forget" => l.pick("清理项目记忆", "Cleared a project memory").into(),
        "read_artifact" => l.pick("读 Artifact", "Read an artifact").into(),
        "propose_employees" => l.pick("提议数字员工", "Proposed digital employees").into(),
        "propose_tidy" => l.pick("提议整理文件", "Proposed how to tidy files").into(),
        "next_wake" => l.pick("约下次开工的时间", "Set when to wake next").into(),
        _ => l.pick("用了 Janus 的一项功能", "Used a feature of Janus").to_string(),
    };
    if running { tr!(l, "正在进行：{line}", "In progress: {line}") } else { line }
}

fn icon(purpose: Purpose) -> &'static str {
    match purpose {
        Purpose::HandOut => "arrow.up.right",
        Purpose::Say => "arrowshape.turn.up.right",
        Purpose::Stop => "stop.circle",
        Purpose::Ask => "questionmark.bubble",
        Purpose::Amend => "pencil",
        Purpose::Issues | Purpose::LookIssues | Purpose::Report => "exclamationmark.bubble",
        Purpose::Settle => "arrow.uturn.backward",
        Purpose::Submit => "tray.and.arrow.up",
        Purpose::Post => "text.bubble",
        Purpose::Merge => "arrow.triangle.merge",
        Purpose::Look => "eye",
        Purpose::Wait => "hourglass",
        Purpose::Publish => "doc.richtext",
        Purpose::Other => "sparkle",
    }
}
