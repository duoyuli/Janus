//! What a conversation's events say about its session now, beside the conversation itself: the
//! agent's latest plan, the controls it offers (model, effort, mode …) with their current values,
//! its slash commands, its context and token usage, the Git facts it works with, the messages on
//! their way to it and the requests that wait on the person. Read from the same events the
//! conversation shows.

use super::lines::SentBy;
use super::turns::Row;
use super::waiting::{Place, WaitingButton, buttons};
use super::{RunState, Words, data, list, text, truthy};
use janus_agents::plan_mode::{PLAN_SWITCH, offer_plan_mode};
use janus_agents::session_options::{AT_OPENING, is_plan_value};
use janus_agents::usage::Tokens;
use janus_base::lang::Lang;
use janus_base::pill::Tone;
use janus_base::text::{compact, num};
use janus_base::tr;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::event_data::ReopenReason;
use janus_model::session::delivery::Delivery;
use janus_model::session::message::{MsgView, Retraction};
use janus_model::session::now::ContextRead;
use serde::Serialize;
use serde_json::Value;

/// One step of the agent's plan.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    pub content: String,
    /// `pending`, `in_progress` or `completed`, as the agent says; Antigravity's also `skipped` and
    /// `failed`.
    pub status: String,
    /// Nothing more comes of it: done, skipped or failed.
    pub over: bool,
}

/// The latest plan, if the agent published one.
pub(super) fn plan(evs: &[&Event]) -> Vec<Step> {
    let Some(e) = evs.iter().rev().find(|e| e.kind() == EventKind::MemberPlan) else { return vec![] };
    list(&data(e)["entries"])
        .iter()
        .map(|s| {
            let status = text(&s["status"]);
            Step { content: text(&s["content"]), over: matches!(&*status, "completed" | "skipped" | "failed"), status }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Choice {
    pub value: String,
    pub name: String,
}

/// A control the agent offers for its session, in its own terms.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Control {
    pub id: String,
    pub name: String,
    /// `mode` for an ACP session mode, `config` for a config option: what switching it sends.
    pub via: String,
    pub current: String,
    pub options: Vec<Choice>,
    /// The current choice's name (`GPT-5`), drawn after the control's name.
    pub value: String,
    /// `模型：GPT-5`: its name and the current choice's.
    pub label: String,
}

/// The session's controls as they stand: the last full list, then each switch since. A control
/// with one choice is not offered, and the agent's plan mode only where `plans`: in a chat.
pub(super) fn controls(evs: &[&Event], plans: bool, l: Lang) -> Vec<Control> {
    let Some(i) = evs.iter().rposition(|e| e.kind() == EventKind::SessionControls) else { return vec![] };
    let mut out = if plans { offered(&with_plan_mode(data(evs[i])), l) } else { offered(data(evs[i]), l) };
    // Kept as it opened: nothing to switch.
    out.retain(|c| c.via != AT_OPENING);
    for e in &evs[i + 1..] {
        let s = data(e);
        if e.kind() != EventKind::SessionControl || truthy(&s["failed"]) {
            continue;
        }
        let (id, via) = (text(&s["id"]), text(&s["via"]));
        if let Some(c) = out.iter_mut().find(|c| c.id == id || (c.via == "mode" && via == "mode")) {
            // A switch of the plan mode alone: any other mode is off.
            let off = c.id == PLAN_SWITCH && !is_plan_value(&s["value"]);
            c.current = if off { c.options[0].value.clone() } else { text(&s["value"]) };
        }
    }
    labelled(out, l)
}

/// Session options `d` with the agent's plan mode where the agent has it.
fn with_plan_mode(d: &Value) -> Value {
    let mut options = d.clone();
    offer_plan_mode(&mut options);
    options
}

/// The controls an Agent's session options (`session_options`) offer at their current values,
/// labelled as a session's: what the start page lets the person pick before a chat starts.
pub fn session_controls(options: &Value, l: Lang) -> Vec<Control> {
    labelled(offered(options, l), l)
}

/// The names of control `id` (switched `via`) and of its choice `value` among session options
/// `d` (`session.controls`), when they offer it.
pub(super) fn control_names(d: &Value, id: &str, via: &str, value: &str, l: Lang) -> Option<(String, String)> {
    let c = offered(&with_plan_mode(d), l).into_iter().find(|c| c.id == id || (via == "mode" && c.via == "mode"))?;
    let choice = c.options.iter().find(|o| o.value == value).map_or_else(|| value.to_string(), |o| o.name.clone());
    Some((c.name, choice))
}

/// The model, the effort, the permission mode and the plan mode in session options `d`, each with more than one
/// choice, at their current values. The agent's other options (Claude Code's Ultracode, Codex's
/// Fast) are its own settings, not a session's: they are not offered beside a conversation.
fn offered(d: &Value, l: Lang) -> Vec<Control> {
    let mut out: Vec<Control> = vec![];
    let mut add = |id: String, name: String, via: &str, c: &Value| {
        let options: Vec<Choice> = list(&c["options"])
            .iter()
            .map(|o| {
                let value = text(&o["value"]);
                let name = if truthy(&o["name"]) { text(&o["name"]) } else { value.clone() };
                Choice { value, name }
            })
            .collect();
        if options.len() > 1 {
            out.push(Control {
                id,
                name,
                via: via.into(),
                current: text(&c["current"]),
                options,
                value: String::new(),
                label: String::new(),
            });
        }
    };
    if truthy(&d["model"]) {
        add(text(&d["model"]["id"]), l.pick("模型", "Model").into(), "config", &d["model"]);
    }
    if truthy(&d["effort"]) {
        add(text(&d["effort"]["id"]), l.pick("推理强度", "Reasoning Effort").into(), "config", &d["effort"]);
    }
    for c in list(&d["controls"])
        .iter()
        .filter(|c| c["permission"] != false && (c["type"] == "select" || list(&c["options"]).len() > 1))
    {
        let name = match c["category"].as_str() {
            Some("mode") => l.pick("模式", "Mode").into(),
            Some("plan") => l.pick("计划模式", "Plan Mode").into(),
            _ => text(&c["name"]),
        };
        add(text(&c["id"]), name, c["via"].as_str().unwrap_or("config"), c);
    }
    // Janus's own switch is in the reader's words.
    for o in out.iter_mut().filter(|c| c.id == PLAN_SWITCH).flat_map(|c| &mut c.options) {
        o.name = if is_plan_value(&Value::from(&*o.value)) { l.pick("开", "On") } else { l.pick("关", "Off") }.into();
    }
    out
}

/// Each control's current choice by name, and its label: its name and that (`模型：GPT-5`).
fn labelled(mut out: Vec<Control>, l: Lang) -> Vec<Control> {
    for c in &mut out {
        c.value = c.options.iter().find(|o| o.value == c.current).map_or(c.current.clone(), |o| o.name.clone());
        c.label = tr!(l, "{}：{}", "{}: {}", c.name, c.value);
        // On or off alone does not say of what.
        if c.id == PLAN_SWITCH {
            c.value.clone_from(&c.label);
        }
    }
    out
}

/// A slash command the agent offers.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Command {
    pub name: String,
    pub description: String,
    /// The arguments it takes, shown grey after `/name ` until the person types on.
    pub hint: String,
    /// A skill the agent offers as a command, listed in a group of its own.
    pub skill: bool,
}

/// The slash commands the agent offers now.
pub(super) fn commands(evs: &[&Event]) -> Vec<Command> {
    evs.iter().rev().find(|e| e.kind() == EventKind::SessionCommands).map_or_else(Vec::new, |e| commands_in(data(e)))
}

/// The commands a `session.commands` event's data lists.
pub fn commands_in(d: &Value) -> Vec<Command> {
    list(&d["commands"])
        .iter()
        .map(|c| Command {
            name: text(&c["name"]),
            description: text(&c["description"]),
            hint: text(&c["hint"]),
            skill: c["skill"].as_bool().unwrap_or(false),
        })
        .collect()
}

/// This session's context and its last turn's tokens: a snapshot of one session, never part of
/// the run's token total.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Usage {
    /// Context used and its size, when the agent reports them.
    pub used: Option<i64>,
    pub size: Option<i64>,
    /// Tokens of the last turn.
    pub tokens: Option<i64>,
    pub percent: Option<i64>,
    /// What the meter in the composer's row shows: `26% · 52K / 200K` (the share, then what is
    /// used of how big the window is), or `15.4K tokens` without a size.
    pub meter: String,
    /// `本会话 上下文 26%（52K / 200K） · 上一轮 1,500 tokens`.
    pub labels: String,
    /// The meter's help: the labels, the raw numbers, and that they are not the run's total.
    pub help: String,
    /// The ring's colour: amber once the context is `CONTEXT_FULL` percent full, gray before.
    pub tone: Tone,
}

/// The share of the context window from which the meter warns that it is nearly full.
const CONTEXT_FULL: i64 = 80;

/// `now`: what its agent said since of an open session, which is not on record before its turn ends.
pub(super) fn usage(evs: &[&Event], now: Option<ContextRead>, l: Lang) -> Option<Usage> {
    let (mut used, mut size, mut tokens) = (None, None, None);
    for e in evs.iter().filter(|e| e.kind() == EventKind::SessionUsage) {
        let d = data(e);
        // An agent that reports 0 before it has read anything says nothing yet.
        if let Some(u) = d["used"].as_i64().filter(|&u| u > 0) {
            used = Some(u);
        }
        if let Some(s) = d["size"].as_i64() {
            size = Some(s);
        }
        let rows = Tokens::rows(d);
        if !rows.is_empty() {
            let before = tokens.filter(|_| d["sameTurn"] == true).unwrap_or(0);
            tokens = Some(before + rows.iter().filter_map(|(_, t)| t.total).sum::<i64>());
        }
    }
    if let Some(now) = now {
        (used, size) = (now.used.or(used), now.size.or(size));
    }
    if used.is_none() && tokens.is_none() {
        return None;
    }
    let percent = match (used, size) {
        (Some(u), Some(s)) if s > 0 => Some((u * 100 / s).min(100)),
        _ => None,
    };
    let context = used.map(|u| match (percent, size) {
        (Some(p), Some(s)) => {
            tr!(l, "本会话 上下文 {p}%（{} / {}）", "Session context: {p}% ({} / {})", compact(u), compact(s))
        }
        _ => tr!(l, "本会话 上下文 {}", "Session context: {}", num(u)),
    });
    let turn = tokens.map(|t| tr!(l, "上一轮 {} tokens", "Last turn: {} tokens", num(t)));
    let labels = [context, turn].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let meter = match (percent, used, size) {
        (Some(p), Some(u), Some(s)) => format!("{p}% · {} / {}", compact(u), compact(s)),
        _ => format!("{} tokens", compact(tokens.or(used).unwrap_or(0))),
    };
    // The labels already give the window when there is a share; without one, its numbers follow.
    let mut help: Vec<String> = vec![labels.clone()];
    if percent.is_none() {
        help.extend(used.map(|u| tr!(l, "上下文已用 {}", "Context used: {}", compact(u))));
        help.extend(size.map(|s| tr!(l, "共 {}", "Total: {}", compact(s))));
    }
    let help = help.join(" · ")
        + l.pick("\n本会话的数字不计入任务累计用量", "\nSession context is excluded from cumulative run usage");
    let tone = if percent.is_some_and(|p| p >= CONTEXT_FULL) { Tone::Amber } else { Tone::Gray };
    Some(Usage { used, size, tokens, percent, meter, labels, help, tone })
}

/// The Git facts a session works with, in one line: the repository, the branch accepting merges
/// back into and the commit; where Janus keeps its copy is not the person's concern. None for a
/// run in a folder Janus commits nothing in.
fn git_note(repo: &str, branch: &str, head: &str, l: Lang) -> Option<String> {
    if repo.is_empty() {
        return None;
    }
    let mut parts = vec![
        tr!(l, "Git 仓库 {repo}", "Git repository {repo}"),
        if branch.is_empty() { "detached HEAD".into() } else { tr!(l, "分支 {branch}", "branch {branch}") },
    ];
    if !head.is_empty() {
        let short = janus_base::text::short_sha(head);
        parts.push(tr!(l, "提交 {short}", "commit {short}"));
    }
    Some(parts.join(" · "))
}

/// What an event that starts a section says about where and how its session works: for an attempt
/// (`attempt.started`), which session it is in when not a plain new one and why it runs again,
/// and its Git facts; for the run (`run.created`), where the lead works.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SectionNote {
    /// ` · 接上原会话 · 按 V1 的意见返工`: what an attempt's header adds after its Agent.
    pub note: String,
    pub git: Option<String>,
}

pub(super) fn section_note(e: &Event, l: Lang) -> Option<SectionNote> {
    let d = data(e);
    match e.kind() {
        EventKind::AttemptStarted => {
            let g = &d["git"];
            Some(SectionNote {
                note: attempt_note(d, e.subtask.as_deref(), l),
                git: git_note(&text(&g["repo"]), &text(&g["branch"]), &text(&g["head"]), l),
            })
        }
        EventKind::RunCreated => {
            let at = if d["direct"].is_object() { &d["direct"] } else { &d["worktree"] };
            let git = git_note(&text(&at["repo"]), &text(&at["branch"]), &text(&d["baseRef"]), l);
            Some(SectionNote { note: String::new(), git })
        }
        _ => None,
    }
}

/// The Git facts of a subtask's latest attempt.
pub(super) fn subtask_git(evs: &[&Event], subtask: &str, l: Lang) -> Option<String> {
    let e =
        evs.iter().rev().find(|e| e.kind() == EventKind::AttemptStarted && e.subtask.as_deref() == Some(subtask))?;
    let g = &data(e)["git"];
    git_note(&text(&g["repo"]), &text(&g["branch"]), &text(&g["head"]), l)
}

/// What an attempt's header adds about how it started: which session it is in when not a plain
/// new one, and why it runs again. A rework or a re-check continues the subtask's own conversation,
/// so the header says so instead of looking like a new session.
fn attempt_note(d: &Value, subtask: Option<&str>, l: Lang) -> String {
    let mut parts: Vec<String> = vec![];
    if truthy(&d["resumed"]) {
        parts.push(l.pick("接上了原会话", "Picked up the previous session").into());
    }
    let c = &d["continuation"];
    if truthy(&c["loaded"]) {
        let from = text(&c["from"]);
        parts.push(if Some(from.as_str()) == subtask {
            l.pick("接上原会话", "Picks up its own session").into()
        } else {
            tr!(l, "接上 {from} 的会话", "Picks up {from}'s session")
        });
    } else if !c.is_null() {
        parts.push(
            match c["fallback"].as_str().unwrap_or("") {
                "context_over_75pct" => {
                    l.pick("新开会话（原会话上下文超过 75%）", "New session (previous one was over 75% of its context)")
                }
                "unsupported" => {
                    l.pick("新开会话（Agent 不支持回到会话）", "New session (the agent cannot go back into sessions)")
                }
                "gone" => {
                    l.pick("新开会话（Agent 找不到原会话了）", "New session (the agent no longer has the previous one)")
                }
                "moved" => l.pick(
                    "新开会话（换了文件夹，原会话带不过去）",
                    "New session (the folder changed, and the previous one cannot be taken along)",
                ),
                "no_session" => {
                    l.pick("新开会话（这个子任务之前没有会话）", "New session (this subtask had no session before)")
                }
                "other_agent" => l.pick(
                    "新开会话（换过 Agent 或离开过队伍，原会话接不上）",
                    "New session (on another agent, or away from the team since)",
                ),
                _ => l.pick("新开会话（原会话加载失败）", "New session (the previous one failed to load)"),
            }
            .into(),
        );
    }
    let r = &d["reopen"];
    match r["reason"].as_str().and_then(ReopenReason::parse) {
        Some(ReopenReason::Issues) => {
            let issues = super::texts(&r["issues"]).join(l.list_sep());
            parts.push(tr!(l, "改问题 {issues}", "Fixing {issues}"));
        }
        Some(ReopenReason::Reassigned) => parts.push(l.pick("从别人手里接过来", "Taken over from someone else").into()),
        _ => {}
    }
    parts.iter().map(|p| format!(" · {p}")).collect()
}

/// A message sent to this session that has not reached the agent yet.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pending {
    pub id: String,
    pub text: String,
    /// How it waits: `pending`, `queued`, `next` or `interrupt`.
    pub delivery: Delivery,
    /// The tray's badge for it.
    pub label: String,
    /// The badge's colour.
    pub tone: Tone,
    /// Stored paths of the images sent with it.
    pub images: Vec<String>,
    /// What the person can still do to it; empty once it is on its way in.
    pub acts: Vec<WaitingButton>,
}

/// Whether message `m` belongs to a conversation: to the subtask (or routed to it), or to an agent;
/// a message to a subtask's agent naming no subtask belongs to that subtask's conversation too.
pub(super) fn in_session(st: &RunState, m: &MsgView, subtask: Option<&str>, member: Option<&str>) -> bool {
    match (subtask, member) {
        (Some(t), _) => {
            let subtask_member = st.subtask(t).map(|t| t.member.as_str());
            m.subtask.as_deref().or(m.routed_subtask.as_deref()) == Some(t)
                || (m.subtask.is_none() && m.routed_subtask.is_none() && Some(m.to.as_str()) == subtask_member)
        }
        (None, Some(a)) => m.to == a,
        _ => false,
    }
}

/// The messages to a conversation still on their way, oldest first, with whose they are when not the person's;
/// one the person took back is not on its way any more. What comes of dispatched work is worded for the agent, and
/// shows as a line or a card of its own.
pub(super) fn pending(
    st: &RunState,
    subtask: Option<&str>,
    member: Option<&str>,
    place: Option<Place>,
    w: &Words,
) -> Vec<Pending> {
    let l = w.lang;
    let label = |d: Delivery| -> Option<(&'static str, Tone)> {
        Some(match d {
            Delivery::Pending => (l.pick("发送中…", "Sending…"), Tone::Blue),
            Delivery::Queued => (l.pick("排队 · 这一轮结束后发送", "Queued · Sends after this turn"), Tone::Gray),
            Delivery::Next => (l.pick("留言 · 下次会话带给它", "Note · Delivered at its next session"), Tone::Gray),
            Delivery::Interrupt => {
                (l.pick("正在打断这一轮，马上送达", "Interrupting this turn to deliver the message"), Tone::Blue)
            }
            Delivery::Steer | Delivery::Prompt => return None,
        })
    };
    let mut out: Vec<(i64, Pending)> = st
        .msgs
        .iter()
        .filter(|m| m.delivered_seq.is_none() && m.retracted.is_none() && m.handed.is_none() && !st.left_out(m))
        .filter(|m| in_session(st, m, subtask, member))
        .filter_map(|m| {
            let (how, tone) = label(m.delivery)?;
            let label = match SentBy::of(m, st, w).map(|by| by.line) {
                Some(by) => format!("{by} · {how}"),
                None => how.into(),
            };
            let Retract { id, text, images } = Retract::of(m);
            Some((m.seq, Pending { id, text, delivery: m.delivery, label, tone, images, acts: buttons(m, place, l) }))
        })
        .collect();
    out.sort_by_key(|(seq, _)| *seq);
    out.into_iter().map(|(_, p)| p).collect()
}

/// The person's newest message to a conversation, taken back or not: nothing of theirs came after it, and
/// their steward has not spoken for them since. What it passes on is not theirs to write anew, and is what the agent
/// goes by from then on. What they took back before the agent read it is as if never sent.
pub fn last_from_person<'a>(st: &'a RunState, subtask: Option<&str>, member: Option<&str>) -> Option<&'a MsgView> {
    st.msgs
        .iter()
        .filter(|m| {
            m.by == Actor::User && m.retracted != Some(Retraction::Unread) && in_session(st, m, subtask, member)
        })
        .max_by_key(|m| m.seq)
        .filter(|m| !m.of_steward)
}

/// The message the person can take back in a conversation: their newest one there, unless they
/// already took it back or it is a slash command (which runs as a turn of its own, and a new goal
/// that stops the turn). Esc in the composer takes it back (`retract`), whether or not the agent
/// has it yet; the view offers it (`SessionView::retract`) and the action checks the same rule.
pub fn retractable<'a>(st: &'a RunState, subtask: Option<&str>, member: Option<&str>) -> Option<&'a MsgView> {
    last_from_person(st, subtask, member).filter(|m| m.retracted.is_none() && !janus_base::text::is_command(&m.text))
}

/// What taking back a conversation's message puts back in its composer: the words as the person
/// wrote them, and the images sent with them (stored paths, read back with
/// `GET /api/runs/{id}/image`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Retract {
    pub id: String,
    pub text: String,
    pub images: Vec<String>,
}

impl Retract {
    pub(super) fn of(m: &MsgView) -> Retract {
        let text = if m.images.is_empty() { m.shown().to_string() } else { super::visible_text(m.shown()) };
        Retract { id: m.id.clone(), text, images: m.images.clone() }
    }
}

/// An approval or a form of this conversation still waiting for the person: its key, and the row
/// of the conversation it is about, which 「在对话里看」 brings into view.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Waiting {
    pub key: String,
    /// The row of the call an approval asks about; else the row of the request itself; none when
    /// neither is a row of the conversation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<i64>,
}

/// This conversation's approvals and forms still waiting for the person, oldest first: they sit
/// above its composer. One that whoever handed the work out has first is theirs to decide yet, and stands
/// only where it was asked. `rows`: the conversation's rows, where each one's row is found.
pub(super) fn requests(evs: &[&Event], st: &RunState, rows: &[Row]) -> Vec<Waiting> {
    evs.iter()
        .filter(|e| matches!(e.kind(), EventKind::ApprovalRequested | EventKind::InputRequested))
        .filter(|e| st.waiting().any(|r| r.key == text(&data(e)["key"])))
        .map(|e| {
            // The request itself shows a plan; the call it came by does not.
            let call = if data(e)["plan"].is_null() { text(&data(e)["toolCallId"]) } else { String::new() };
            // The newest frame of that call before the request: its running line, or its record.
            let made = (!call.is_empty())
                .then(|| {
                    evs.iter().rev().find(|x| {
                        x.seq < e.seq
                            && matches!(x.kind(), EventKind::ToolStarted | EventKind::ToolCall)
                            && x.actor == e.actor
                            && text(&data(x)["callId"]) == call
                    })
                })
                .flatten();
            // A subagent's: where it was handed its work.
            let handed = data(e)["subagent"]["id"].as_str().and_then(|id| st.subagents.shown_at(id));
            let at = handed.or(made.map(|x| x.seq));
            let row = at.and_then(|seq| row_of(rows, seq)).or_else(|| row_of(rows, e.seq));
            Waiting { key: text(&data(e)["key"]), row }
        })
        .collect()
}

/// The row that shows event `seq` as the rows start: its own, or the group of calls it is in; none
/// while that is folded away with its turn (the summary).
fn row_of(rows: &[Row], seq: i64) -> Option<i64> {
    let folded = super::turns::folded_turns(rows, &|_| None);
    rows.iter().filter(|r| super::turns::shows(r, &folded)).find_map(|r| match r {
        Row::Item { id, seq: s, .. } if *s == seq => Some(*id),
        Row::Activity { id, events, .. } if events.contains(&seq) => Some(*id),
        _ => None,
    })
}
