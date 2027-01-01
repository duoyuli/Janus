//! What an event says in the person's language when the log keeps no words for it: the run's
//! lists, the inbox, the lead's board and the steward's messages read it the same way.

use crate::dispatch::{Stopped, Stopper};
use crate::json::{list, text, texts};
use crate::loops::{HandedOver, Retuned};
use crate::pending::Approval;
use crate::record::crew::CrewChanged;
use crate::record::events::EventKind;
use crate::record::log::Event;
use crate::record::quota::{Moved, RanOut, Settled};
use crate::record::replaced::Replaced;
use crate::record::status::{AfterRestart, RecordFailure};
use crate::record::{Actor, LogOwner};
use crate::run::event_data::LeadNext;
use crate::run::issues::IssueKind;
use crate::session::compaction::Compaction;
use crate::session::first_asked::Returned;
use crate::session::goal_settle::GoalState;
use crate::session::status::{Parked, StatusNote};
use crate::session::withdrawal::Withdrawal;
use crate::tools::{CallEnd, CalledTool};
use janus_base::lang::Lang;
use janus_base::text::{clip, joined_zh};
use janus_base::tr;
use serde::Deserialize;
use serde_json::Value;

/// Who stopped what `e` says was stopped, and why; none when the person did there, or for any other event.
pub fn stopped(e: &Event, l: Lang) -> Option<String> {
    let what = what_stopped(e)?;
    Stopper::of(e.data.as_ref()?).map(|by| by.said(what, l))
}

/// What the person stopped there with `e`, whose data is `d`: in a run, a turn they interrupt is theirs to
/// go on with.
fn stopped_by_person(e: &Event, d: &Value, l: Lang) -> &'static str {
    match what_stopped(e) {
        Some(Stopped::Turn) if d["finish"] == true => l.pick(
            "停下这一轮，以当前结果完成子任务",
            "Stopped this turn, and finished the subtask with the result so far",
        ),
        Some(Stopped::Turn) if e.owner == LogOwner::Run => {
            l.pick("打断这一轮，转为人工接管", "Interrupted this turn, and took over by hand")
        }
        what => what.unwrap_or(Stopped::Run).by_person(l),
    }
}

/// What `e` says was stopped, if anything.
fn what_stopped(e: &Event) -> Option<Stopped> {
    match e.kind() {
        EventKind::SessionInterrupted => Some(Stopped::Turn),
        EventKind::RunRoundStopped => Some(Stopped::Round),
        EventKind::RunCancelled => Some(Stopped::Run),
        _ => None,
    }
}

/// Whether the agent forgot the message the person took back (`session.rewind`), and why not.
pub fn rewound(d: &Value, l: Lang) -> String {
    if d["done"] == true {
        return l.pick("Agent 已忘掉撤回的消息", "The Agent forgot the message taken back").into();
    }
    let why = text(&d["reason"]);
    tr!(
        l,
        "Agent 没能忘掉撤回的消息，你的下一条消息会告诉它不再照做：{why}",
        "The Agent could not forget the message taken back; your next message will tell it not to act on it: {why}"
    )
}

/// What an event says in `l`, for the kinds whose words are worked out from their data rather
/// than kept in the log: a request to approve or to fill in, an attempt, a run or a turn after its delivery
/// that failed or a restart interrupted, a run or a chat the person renamed, an Agent out of quota, a Loop's session
/// changed, a call of the `janus` server, a session closed between turns, what Janus says of a
/// session, an Agent that tries a failed model request again, a round of critique, what it found and what became of it. Any other event says its own
/// text.
pub fn said(e: &Event, l: Lang) -> String {
    let null = Value::Null;
    let d = e.data.as_ref().unwrap_or(&null);
    match e.kind() {
        EventKind::ApprovalRequested => {
            let what = clip(&Approval::of(d).title(l), 50);
            tr!(l, "请求批准：{what}", "Asks for approval: {what}")
        }
        EventKind::InputRequested => {
            let what = clip(&text(&d["message"]), 50);
            tr!(l, "请求输入：{what}", "Asks for input: {what}")
        }
        EventKind::AttemptFailed => {
            let (subtask, n) = (e.subtask.clone().unwrap_or_default(), e.attempt.unwrap_or(1));
            tr!(l, "{subtask} 第 {n} 次尝试失败", "{subtask}: attempt {n} failed")
        }
        EventKind::RunFailed => RecordFailure::of(d).text(l, &text(&d["error"])),
        EventKind::LeadFailed if LeadNext::of(d) == Some(LeadNext::Person) => {
            AfterRestart::said(d, l).unwrap_or_else(|| RecordFailure::SessionEnded.text(l, &text(&d["error"])))
        }
        EventKind::SessionInterrupted | EventKind::RunRoundStopped | EventKind::RunCancelled => {
            stopped(e, l).unwrap_or_else(|| stopped_by_person(e, d, l).into())
        }
        EventKind::RunRenamed => {
            let title = text(&d["title"]);
            tr!(l, "改名为「{title}」", "Renamed to “{title}”")
        }
        EventKind::RunInProject => {
            let name = text(&d["project"]["name"]);
            tr!(l, "放进项目「{name}」", "Put in the project “{name}”")
        }
        EventKind::RunCrew => {
            let members = d["members"].as_array().map(Vec::as_slice).unwrap_or_default();
            let lead = members.iter().find(|m| m["lead"] == true).map(|m| text(&m["name"])).unwrap_or_default();
            tr!(l, "拉人进来，{}", "Others brought in; {} leads", l.pick(&joined_zh(&[&lead, "当负责人"]), &lead))
        }
        EventKind::RunCrewChanged => CrewChanged::deserialize(d).map_or_else(|_| e.text.clone(), |c| c.text(l)),
        // Janus's own pause: who broke off again; the person's own reads as written.
        EventKind::RunPaused if e.actor() == Actor::Janus => {
            let raw = clip(&text(&d["error"]), 120);
            match text(&d["subtask"]) {
                s if s.is_empty() => tr!(
                    l,
                    "负责人重新打开会话后还是断了，任务暂停：{raw}",
                    "The lead broke off again after it was reopened; the run is paused: {raw}"
                ),
                s => tr!(
                    l,
                    "{s} 重试时还是断了，任务暂停：{raw}",
                    "{s} broke off again on its retry; the run is paused: {raw}"
                ),
            }
        }
        EventKind::RunInterrupted => AfterRestart::said(d, l).unwrap_or_else(|| e.text.clone()),
        EventKind::QuotaRanOut => RanOut::deserialize(d).map_or_else(|_| e.text.clone(), |q| q.text(l)),
        EventKind::QuotaSettled => Settled::deserialize(d).map_or_else(|_| e.text.clone(), |q| q.text(l)),
        EventKind::SessionReplaced => Replaced::deserialize(d).map_or_else(|_| e.text.clone(), |r| r.text(l)),
        EventKind::SessionRewind => rewound(d, l),
        EventKind::SessionMoved => Moved::deserialize(d).map_or_else(|_| e.text.clone(), |m| m.text(l)),
        // One from before it said why reads as written.
        EventKind::LoopHandedOver => HandedOver::deserialize(d).map_or_else(|_| e.text.clone(), |h| h.text(l)),
        EventKind::LoopRetuned => Retuned::deserialize(d).map_or_else(|_| e.text.clone(), |r| r.text(l)),
        EventKind::DecisionWithdrawn => match d["reason"].as_str().and_then(Withdrawal::parse) {
            Some(why) => why.text(l).to_string(),
            None => e.text.clone(),
        },
        EventKind::SubagentSpawned => {
            let name = clip(&text(&d["name"]), 80);
            tr!(l, "派出子 Agent：{name}", "Started a subagent: {name}")
        }
        EventKind::SubagentEnded => {
            let how = match d["state"].as_str() {
                Some("completed") => ("做完了", "finished"),
                Some("failed") => ("失败了", "failed"),
                Some("cancelled") => ("被停止了", "was stopped"),
                _ => ("断开了", "was cut off"),
            };
            let (name, how) = (clip(&text(&d["name"]), 80), l.pick(how.0, how.1));
            tr!(l, "子 Agent「{name}」{how}", "Subagent “{name}” {how}")
        }
        EventKind::QuestionReturned => Returned::said(d, l).unwrap_or_else(|| e.text.clone()),
        EventKind::MemberStatus => StatusNote::parse(&text(&d["note"]))
            .map_or_else(|| e.text.clone(), |n| n.text(l, d["seats"].as_u64().unwrap_or(0))),
        EventKind::ToolStarted if d["live"] != true => match d["tool"].as_str() {
            Some(tool) if CalledTool::janus_call(tool).is_some() => {
                l.pick("用 Janus 的一项功能，等待返回", "Uses a feature of Janus, waiting for the result").into()
            }
            _ => e.text.clone(),
        },
        EventKind::ToolCompleted => match d["tool"].as_str() {
            Some(tool) if CalledTool::janus_call(tool).is_some() => {
                let failed = d["status"].as_str().and_then(CallEnd::parse) == Some(CallEnd::Failed);
                match failed {
                    true => l.pick("Janus 的一项功能没用成", "A feature of Janus did not go through"),
                    false => l.pick("用了 Janus 的一项功能", "Used a feature of Janus"),
                }
                .into()
            }
            Some(tool) if d["status"].as_str().and_then(CallEnd::parse) == Some(CallEnd::Failed) => {
                tr!(l, "{tool} 失败", "{tool} failed")
            }
            Some(tool) => tr!(l, "{tool} 返回结果", "{tool} returned"),
            None => e.text.clone(),
        },
        // The goal the lead confirmed done, which Janus then ended.
        EventKind::GoalStatus if d["by"] == "janus" => l
            .pick("负责人确认目标已完成，Janus 结束了目标", "The lead confirmed the goal is done, so Janus ended it")
            .into(),
        EventKind::GoalStatus => GoalState::of(d["status"].as_str()).text(l),
        EventKind::SessionParked => match (d["reason"].as_str().and_then(Parked::parse), d["n"].as_u64()) {
            (Some(why), Some(n)) => why.text(l, n),
            _ => e.text.clone(),
        },
        EventKind::TurnBegan => l.pick("Agent 自己接着往下做", "The Agent goes on by itself").into(),
        EventKind::BackgroundStarted => {
            let command = clip(&text(&d["command"]), 80);
            tr!(l, "在后台运行：{command}", "Runs in the background: {command}")
        }
        EventKind::BackgroundEnded => {
            let command = clip(&text(&d["input"]), 80);
            tr!(l, "后台命令结束：{command}", "Background command over: {command}")
        }
        EventKind::SessionCompaction => Compaction::deserialize(d).map_or_else(|_| e.text.clone(), |c| c.text(l)),
        EventKind::SessionRetrying if d["over"] == true => {
            l.pick("不再重试，接着做", "Got through, no longer trying again").into()
        }
        EventKind::SessionRetrying => {
            let why = clip(&text(&d["reason"]), 120);
            tr!(l, "模型请求失败，Agent 正在重试：{why}", "A model request failed; the Agent is trying again: {why}")
        }
        EventKind::CritiqueOpened => {
            let def = &d["subtasks"][0];
            let (id, title) = (text(&def["id"]), text(&def["title"]));
            let changed = texts(&d["changed"]);
            match changed.is_empty() {
                true => tr!(l, "安排{title}（{id}）", "Asks for a critique: {title} ({id})"),
                false => {
                    let changed = changed.join(l.list_sep());
                    tr!(
                        l,
                        "安排{title}（{id}），这之前改过：{changed}",
                        "Asks for a critique: {title} ({id}). Changed before it: {changed}"
                    )
                }
            }
        }
        EventKind::CritiqueSettled => l
            .pick(
                "挑错结束，负责人按改过的成果重写结论",
                "The critique is over; the lead writes its conclusion again for the changed result",
            )
            .into(),
        EventKind::IssueRaised => {
            let (id, what, basis) = (text(&d["id"]), text(&d["what"]), text(&d["basis"]));
            match d["kind"].as_str().and_then(IssueKind::parse) {
                Some(IssueKind::Gap) => {
                    tr!(l, "写明缺口 {id}：{what}（依据：{basis}）", "states gap {id}: {what} (basis: {basis})")
                }
                Some(IssueKind::Fault) | None => {
                    tr!(l, "{id}：{what}（依据：{basis}）", "{id}: {what} (basis: {basis})")
                }
            }
        }
        EventKind::IssueRequired => {
            let (id, how) = (text(&d["id"]), text(&d["how"]));
            tr!(l, "{id} 要补上，怎样算改好：{how}", "{id} is to be closed; fixed when: {how}")
        }
        EventKind::IssueResolved => {
            let id = text(&d["id"]);
            tr!(l, "{id} 已经解决", "{id} is resolved")
        }
        EventKind::IssueDeclined => {
            let (id, reason) = (text(&d["id"]), text(&d["reason"]));
            tr!(l, "{id} 不改：{reason}", "{id} is left as it is: {reason}")
        }
        EventKind::IssueSentBack => {
            let mut to: Vec<String> = list(&d["subtasks"])
                .iter()
                .map(|s| {
                    let (id, issues, follows) = (text(&s["subtask"]), texts(&s["issues"]), texts(&s["follows"]));
                    let (own, after) = (issues.join(l.list_sep()), follows.join(l.list_sep()));
                    match (own.is_empty(), after.is_empty()) {
                        (_, true) => tr!(l, "{own} 发回 {id}", "{own} to {id}"),
                        (true, _) => tr!(l, "{id} 等 {after} 改完再跟着改", "{id} follows once {after} is fixed"),
                        (false, _) => tr!(
                            l,
                            "{own} 发回 {id}，它还要等 {after} 改完跟着改",
                            "{own} to {id}, which also follows once {after} is fixed"
                        ),
                    }
                })
                .collect();
            let lead = texts(&d["lead"]).join(l.list_sep());
            if !lead.is_empty() {
                to.push(tr!(l, "{lead} 交给负责人", "{lead} to the lead"));
            }
            for x in list(&d["unsent"]) {
                let (id, issue) = (text(&x["subtask"]), text(&x["issue"]));
                to.push(tr!(
                    l,
                    "{id} 也要跟着 {issue} 改，没能一起发回，改好后提醒负责人安排",
                    "{id} has to follow {issue} too and could not go back with it: the lead is reminded once it is fixed"
                ));
            }
            let (critique, to) = (text(&d["critique"]), to.join(l.pick("；", "; ")));
            tr!(l, "{critique} 要求改的发回去：{to}", "What {critique} wants fixed goes back: {to}")
        }
        EventKind::IssueReworked => {
            let ids = texts(&d["issues"]).join(l.list_sep());
            tr!(l, "{ids} 已经改过，还没有人再确认", "{ids}: changed since, and not confirmed by anyone yet")
        }
        _ => e.text.clone(),
    }
}
