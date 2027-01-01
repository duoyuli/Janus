//! What the run card and the members panel say: the run's status in a word or two (the first of the
//! states that applies), and for each member what it is doing, what it is on and how its work went.

use super::review::{Review, ReviewStage};
use super::words::Words;
use super::{RunState, SubtaskShown};
use janus_base::pill::{Pill, Tone};
use janus_base::tr;
use janus_model::employee::hue::Hue;
use janus_model::record::status::RecordStatus;
use janus_model::session::status::MemberStatus;
use janus_session::label::{delivered_unfinished, pending};
use serde::Serialize;

/// The run card's status: out of quota with nobody to go on, stopped, failed or interrupted first, then paused, then where the
/// delivery's review stands, then the lead starting, then what waits on the person, else the collaborators
/// at work.
pub(super) fn capsule(st: &RunState, review: Option<&Review>, w: &Words) -> Pill {
    let l = w.lang;
    let pill = |text: &str, tone| Pill { text: text.into(), tone };
    match st.run.status {
        // What it waits for says more than that it stopped or failed; a delivery is there to look at.
        Some(status) if st.out_of_quota() && status != RecordStatus::Delivered => {
            return pill(l.pick("额度用完", "Out of quota"), Tone::Amber);
        }
        Some(RecordStatus::Cancelled) => return pill(l.pick("已停止", "Stopped"), Tone::Gray),
        Some(RecordStatus::Failed) => return pill(l.pick("任务失败", "Run Failed"), Tone::Red),
        Some(RecordStatus::Interrupted) if st.run.stopped_paused => {
            return pill(l.pick("已暂停", "Paused"), Tone::Gray);
        }
        Some(RecordStatus::Interrupted) => return pill(l.pick("已中断", "Interrupted"), Tone::Gray),
        _ => {}
    }
    if st.run.paused {
        return pill(l.pick("已暂停", "Paused"), Tone::Gray);
    }
    match review.map(|r| r.stage) {
        // What the delivery left unfinished colours it, and so does a result held off the branch
        // for what was left unfinished before it; the other reminders do not.
        Some(ReviewStage::Delivered) if review.is_some_and(Review::left_unfinished) => return delivered_unfinished(l),
        Some(ReviewStage::Delivered) => return pill(l.pick("已交付", "Delivered"), Tone::Green),
        Some(ReviewStage::Blocked) if !st.run.direct.is_empty() => {
            return pill(l.pick("没提交", "Not committed"), Tone::Amber);
        }
        Some(ReviewStage::Blocked) => {
            return pill(l.pick("结果没进你的分支", "The result is not on your branch"), Tone::Amber);
        }
        Some(ReviewStage::Resolving) => {
            return pill(l.pick("负责人在处理合并", "Lead handling the merge"), Tone::Blue);
        }
        Some(ReviewStage::LeadWorking) => {
            return pill(l.pick("负责人在处理你的消息", "Lead working on your message"), Tone::Blue);
        }
        Some(ReviewStage::Held) => return pill(l.pick("你打断了负责人", "You interrupted the lead"), Tone::Amber),
        _ => {}
    }
    if st.run.status == Some(RecordStatus::Starting) {
        return pill(l.pick("负责人上岗中", "Lead getting started"), Tone::Blue);
    }
    let waiting = st.waiting().count() + st.quota.len();
    if waiting > 0 {
        return pending(waiting, l);
    }
    pill(l.pick("团队干活中", "Team working"), Tone::Blue)
}

/// One member's row in the members panel.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberLine {
    pub id: String,
    /// Its name in the members snapshot.
    pub name: String,
    /// The color it goes by in this record.
    pub hue: Hue,
    /// How it runs: its Agent, model, effort and permission mode.
    pub setup: String,
    /// The version of its digital employee it was made from: 「数字员工第 3 版」; none for runs
    /// from before employees had a history.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub lead: bool,
    /// It left the team: here for what it did.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
    /// What it is doing: a collaborator with no subtask in progress is idle, whatever its last
    /// status said; nobody works in a finished run.
    pub phase: MemberStatus,
    /// `phase` in the reader's words and colour.
    pub pill: Pill,
    /// What it is on, or what it waits for next.
    pub line: String,
    /// Its newest event while it works (ms), for 「最近活动」.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beat: Option<i64>,
    /// A collaborator's record in this run: 「本次 2/3 一次做成」.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<String>,
    /// How far its running subtask is, when it said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<f64>,
}

/// Each of the run's members in the snapshot's order.
pub(super) fn members(st: &RunState, w: &Words) -> Vec<MemberLine> {
    let l = w.lang;
    let finished = st.run.is_finished();
    w.members
        .iter()
        .map(|(id, lead)| {
            let a = st.members.get(id);
            let rest = if *lead { st.lead_rest() } else { None };
            let mine: Vec<_> = st.subtasks.iter().filter(|t| &t.member == id).collect();
            let cur = mine.iter().find(|t| t.status.is_busy());
            let next = mine.iter().find(|t| t.status.is_waiting_to_start());
            // The call it is in says more than its log: what it is called by now, while nothing it asked is open.
            let open = w.now.iter().filter(|n| n.member == *id).max_by_key(|n| n.heard);
            let call = open.and_then(|n| n.call.as_ref()).filter(|_| st.asks(id).is_none());
            let said = match &rest {
                _ if finished => MemberStatus::Idle,
                Some(rest) => rest.phase(),
                None => call.map(|c| c.phase).or(a.map(|a| a.phase)).unwrap_or_default(),
            };
            let left = st.left.contains(id);
            let phase = if !lead && cur.is_none() && said != MemberStatus::Error { MemberStatus::Idle } else { said };
            // Somebody has what it asked before the person: a teammate, as for a question to the lead.
            let asked = cur
                .filter(|_| !lead)
                .and_then(|c| st.first_asked(c))
                .map(|(first, kind)| super::asked::waits_for(first.called(l), kind, l));
            let phase = if asked.is_some() { MemberStatus::WaitingForMember } else { phase };
            // Once the run is over nobody is at what they last said they were; the lead may still answer the
            // person after a delivery.
            let talks = *lead && st.run.is_done() && !st.lead_turn().idle;
            let note = match call {
                Some(call) => call.title.clone(),
                None => a.filter(|_| !finished || talks).map(|a| a.note_in(l)).unwrap_or_default(),
            };
            let no_quota = !finished && cur.is_none() && st.quota.iter().any(|w| w.members.contains(id));
            let line = if left {
                l.pick("离开了队伍", "Left the team").into()
            } else if no_quota {
                l.pick("停在这里，等额度", "Stopped here, waiting for quota").into()
            } else if *lead {
                let n = st.waiting().count();
                if n > 0 {
                    tr!(l, "{n} 件待处理，其他子任务照常推进", "{n} pending · other subtasks keep going")
                } else if let Some(c) = cur {
                    format!("{} {}", c.id, c.title)
                } else if let Some(rest) = &rest {
                    w.lead_rests(rest)
                } else if !note.is_empty() {
                    note.to_string()
                } else if finished {
                    match st.run.status {
                        Some(RecordStatus::Cancelled) => l.pick("已停止", "Stopped"),
                        Some(RecordStatus::Failed) => l.pick("没有做成", "Did not finish"),
                        Some(RecordStatus::Interrupted) if st.run.stopped_paused => l.pick("已暂停", "Paused"),
                        Some(RecordStatus::Interrupted) => l.pick("已中断", "Interrupted"),
                        _ => l.pick("已交付", "Delivered"),
                    }
                    .into()
                } else {
                    l.pick("按依赖调度子任务", "Scheduling subtasks by dependency").into()
                }
            } else if let Some(c) = cur {
                let mut line = format!("{} {}", c.id, c.title);
                match c.status {
                    _ if asked.is_some() => line += &format!(" · {}", asked.as_deref().unwrap_or_default()),
                    _ if st.waits_on_lead(c) => line += &format!(" · {}", super::words::lead_answers(l)),
                    SubtaskShown::WaitingForInput => line += l.pick(" · 等你回答", " · Waiting for your answer"),
                    SubtaskShown::WaitingForApproval => line += l.pick(" · 等你审批", " · Needs approval"),
                    _ if !note.is_empty() => line += &format!(" · {note}"),
                    _ => {}
                }
                if c.session.is_some_and(|s| s.person) {
                    line += l.pick(" · 人工接管中", " · Under manual control");
                }
                line
            } else if let Some(n) = next {
                let id = &n.id;
                if n.status == SubtaskShown::Blocked {
                    let by = &n.blocked_by;
                    tr!(l, "{id} 等待 {by} 修复", "{id} is waiting for {by} to be fixed")
                } else {
                    let open: Vec<&str> = n
                        .deps
                        .iter()
                        .filter(|d| st.subtask(d).is_none_or(|t| t.status != SubtaskShown::Succeeded))
                        .map(String::as_str)
                        .collect();
                    let on =
                        if open.is_empty() { l.pick("调度", "Scheduling").to_string() } else { open.join(w.and()) };
                    tr!(l, "下一步 {id} · 等待 {on}", "Next: {id} · Waiting for {on}")
                }
            } else if !mine.is_empty() {
                l.pick("派给它的子任务都做完了", "All its subtasks are done").into()
            } else if !st.subtasks.is_empty() {
                l.pick("负责人没有给它派子任务", "The lead has assigned no subtasks").into()
            } else {
                l.pick("待命", "Standing by").into()
            };
            let phase = if no_quota { MemberStatus::Idle } else { phase };
            let beat =
                a.map(|a| a.beat.max(open.map_or(0, |n| n.heard))).filter(|b| phase != MemberStatus::Idle && *b > 0);
            let stats = (!lead).then(|| {
                let ended: Vec<_> = mine
                    .iter()
                    .filter(|t| t.critique.is_none())
                    .filter(|t| matches!(t.status, SubtaskShown::Succeeded | SubtaskShown::Failed))
                    .collect();
                let first =
                    ended.iter().filter(|t| t.status == SubtaskShown::Succeeded && t.attempts.len() == 1).count();
                let n = ended.len();
                (n > 0).then(|| tr!(l, "本次 {first}/{n} 一次做成", "Done in one attempt: {first}/{n}"))
            });
            let progress = cur
                .filter(|c| c.status == SubtaskShown::Running)
                .and_then(|_| a.and_then(|a| a.progress))
                .filter(|p| *p > 0.0);
            MemberLine {
                id: id.clone(),
                name: w.name(id),
                hue: w.person(id).hue,
                setup: w.setup(id),
                version: w.version(id),
                lead: *lead,
                left,
                phase,
                pill: if left {
                    Pill { text: l.pick("已离开", "Left").into(), tone: Tone::Gray }
                } else if no_quota {
                    janus_agents::quota::pill(l)
                } else if let Some(asked) = asked {
                    Pill { text: asked, tone: Tone::Gray }
                } else {
                    w.phase_pill(phase)
                },
                line,
                beat,
                stats: stats.flatten(),
                progress,
            }
        })
        .collect()
}
