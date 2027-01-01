//! What each call of a `janus` tool is to whoever reads the conversation, by what it was for: a thing it
//! did (`Purpose::acts`), a look or a wait. A thing done is said once: as its own card or line where the
//! log has an event of it (`Stands::Away`), else as one line here (`Stands::Here`); looks, waits and calls
//! that were refused and put right are counted on the turn's line. No tool, argument or reply for the
//! agent is named to the person.

use super::lines::Line;
use super::outcome::Found;
use super::words::Words;
use super::{RunState, data, text};
use janus_base::lang::Lang;
use janus_base::text::{capitalized, first_line, plain};
use janus_base::tr;
use janus_model::calls::{Acting, Purpose, left_undone, looked, numbered, target, title};
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::{LogOwner, RecordKind};
use janus_model::run::event_data::BoardPostKind;
use janus_model::session::number;
use janus_model::shown::{Act, AfterStop, AskedKind, Span, fill, said};
use janus_model::tools::{CallEnd, CalledTool};
use serde_json::Value;
use std::collections::HashSet;

/// The purpose of call `e`, when it is of a `janus` tool.
pub(super) fn purpose_of(e: &Event) -> Option<Purpose> {
    let d = data(e);
    let tool = text(&d["tool"]);
    Some(Purpose::of(CalledTool::janus_call(&tool)?, &d["args"]))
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

/// Whether call `e` answered `request`, so that its line has what was said with it.
pub(super) fn answers(e: &Event, request: &(String, String), w: &Words) -> bool {
    let to = || number::of(&target(&data(e)["args"])).and_then(|n| w.numbered(n));
    purpose_of(e) == Some(Purpose::Say) && ended(e) == Some(CallEnd::Completed) && to().as_ref() == Some(request)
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
    pub(super) fn of(items: &[&Event], over: bool, st: &RunState, w: &Words) -> Said {
        let mut out = Said::default();
        let calls: Vec<(&Event, Purpose)> =
            items.iter().filter_map(|e| Some((*e, purpose_of(e)?))).filter(|(_, p)| p.acts()).collect();
        if over {
            let acting = |(e, purpose): &(&Event, Purpose)| {
                let args = &data(e)["args"];
                let known = named(args, st, w).known.is_some();
                Acting::new(*purpose, purpose.things(args), purpose.words(args), known, ended(e))
            };
            let ends: Vec<Acting> = calls.iter().map(acting).collect();
            out.here.extend(left_undone(&ends).into_iter().map(|i| calls[i].0.seq));
        }
        let done = |e: &Event| ended(e) == Some(CallEnd::Completed);
        let mut sent_before = 0;
        for (i, (e, purpose)) in calls.iter().enumerate() {
            if !done(e) {
                continue;
            }
            let here = match purpose {
                // Handed in again in the same turn, it takes the place of the one before.
                Purpose::Report => !calls[i + 1..].iter().any(|(x, p)| p == purpose && done(x)),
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

/// Whether a call is about the goal run's own board, whose events say what came of it. A chat others were
/// brought into still has its calls about the work it had dispatched.
fn on_board(args: &Value, st: &RunState) -> bool {
    let to = target(args);
    !solo(st) && (st.subtask(&to).is_some() || number::of(&to).is_some())
}

/// What a call names, to be put in a line: the work by its title, a subtask by its id.
struct Named {
    /// None when it is no work this conversation has.
    known: Option<Span>,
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
    // What was asked in this very record is of a subtask: a question stays on it, an approval while it waits.
    let subtask = request.as_ref().and_then(|(_, key)| {
        let asks = st.subtasks.iter().find(|t| t.question.as_ref().is_some_and(|q| q.key == *key)).map(|t| &t.id);
        asks.or_else(|| st.inbox.iter().find(|r| r.key == *key)?.subtask.as_ref()).cloned()
    });
    let id = request.map_or_else(|| to.clone(), |(record, _)| record);
    let (known, owner, delivered) = match w.dispatched.get(&id) {
        Some(given) => (Some(Span::record(&given.title, &id, given.owner)), given.owner, given.delivered),
        None => {
            let subtask = subtask.or_else(|| st.subtask(&id).map(|_| id));
            (subtask.map(|t| Span::subtask(&t)), LogOwner::Run, None)
        }
    };
    let span = known.clone().unwrap_or_else(|| numbered(&to, w.lang));
    Named { known, span, owner, asked, delivered }
}

/// What call `e` reads as when it is not one of the turn's calls to open: a card or a line; none for one
/// that is counted. `own` when it stands by itself, not among the turn's calls.
pub(super) fn line(e: &Event, st: &RunState, w: &Words, own: bool) -> Option<Line> {
    let purpose = purpose_of(e).filter(|p| p.acts())?;
    let args = &data(e)["args"];
    if refused(e) {
        let act = purpose.undone(&purpose.about(args), &purpose.words(args), named(args, st, w).known, w.lang);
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
            let text = purpose.words(args);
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
            Act::stopped(to.span, then, &purpose.words(args), l)
        }
        _ => return None,
    };
    Some(Line::Act(act))
}

/// What a call that was cut off, or refused where the line is not `line`'s, left undone.
fn not_done(purpose: Purpose, args: &Value, st: &RunState, w: &Words) -> String {
    purpose.not_done(&purpose.about(args), named(args, st, w).known, w.lang)
}

/// Call `e` among the turn's calls: what it does while it runs, or did; and its SF Symbol.
pub(super) fn label(e: &Event, running: bool, st: &RunState, w: &Words) -> (String, &'static str) {
    let l = w.lang;
    let d = data(e);
    let tool = text(&d["tool"]);
    let call = CalledTool::janus_call(&tool).unwrap_or_default();
    let args = &d["args"];
    let purpose = Purpose::of(call, args);
    let about = |zh: &str, en: &str| said(&fill(l.pick(zh, en), &[named(args, st, w).span]));
    let plain = |zh: &str, en: &str| l.pick(zh, en).to_string();
    let alone = target(args).is_empty();
    // Cut off with its turn, or refused where the line is not `line`'s.
    if purpose.acts() && !running {
        return (not_done(purpose, args, st, w), purpose.icon());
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
        (Purpose::Look, false) => said(&looked((!alone).then(|| named(args, st, w).span), l)),
        (Purpose::LookIssues, true) => plain("正在看问题", "Looking at the issues"),
        (Purpose::LookIssues, false) => plain("看问题", "Looked at the issues"),
        (Purpose::Wait, true) => plain("正在等协作者进展", "Waiting for the collaborators"),
        (Purpose::Wait, false) => plain("等协作者进展", "Waited for the collaborators"),
        (Purpose::Publish, _) => published(args, running, l),
        (Purpose::Other, _) => other(call, args, running, l),
    };
    (text, purpose.icon())
}

/// The progress or the note a collaborator put on the board (`board.posted`).
pub(super) fn posted(e: &Event, l: Lang) -> Act {
    let d = data(e);
    let verb = match BoardPostKind::of(d) {
        BoardPostKind::Progress => l.pick("写了进展", "Posted progress"),
        BoardPostKind::Note => l.pick("写了备注", "Left a note"),
    };
    let text = if d["text"].is_string() { text(&d["text"]) } else { e.text.clone() };
    Act::new(Purpose::Post.icon(), vec![Span::plain(verb)]).saying(&text, l)
}

/// Event `e` in a few words: a call of Janus's own by what it is for, anything else as the log says it.
pub(super) fn in_a_word(e: &Event, l: Lang) -> String {
    let tool = text(&data(e)["tool"]);
    if purpose_of(e).is_none() {
        return janus_model::record::said::said(e, l);
    }
    let what = known_as(&tool, l);
    match ended(e) {
        None => tr!(l, "正在{what}", "Now {what}"),
        Some(CallEnd::Failed) => tr!(l, "没做成：{what}", "Did not go through: {what}"),
        Some(CallEnd::Completed | CallEnd::Cancelled | CallEnd::Background) => capitalized(&what),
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
