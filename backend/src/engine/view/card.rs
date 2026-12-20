//! What the run card and the members panel say: the run's status in a word or two (the first of the
//! states that applies), and for each member what it is doing, what it is on and how its work went.

use super::review::{Review, ReviewStage};
use super::words::Words;
use super::{RunState, SubtaskShown, goal_title};
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::tr;
use janus_kernel::records::RecordRow;
use janus_kernel::records::RecordsDb;
use janus_model::record::status::RecordStatus;
use janus_model::record::{RecordKind, SoloKind};
use janus_model::session::status::MemberStatus;
use serde::Serialize;
use std::collections::BTreeMap;

/// The run card's status: stopped, failed or interrupted first, then paused, then where the
/// delivery's review stands, then the lead starting, then what waits on the person, else the collaborators
/// at work.
// @project-doc docs/architecture/20261206-macos_screens.md#run_page
pub(super) fn capsule(st: &RunState, review: Option<&Review>, w: &Words) -> Pill {
    let l = w.lang;
    let pill = |text: &str, tone| Pill { text: text.into(), tone };
    match st.run.status {
        Some(RecordStatus::Cancelled) => return pill(l.pick("已停止", "Stopped"), Tone::Gray),
        Some(RecordStatus::Failed) => return pill(l.pick("任务失败", "Run Failed"), Tone::Red),
        Some(RecordStatus::Interrupted) => return pill(l.pick("已中断", "Interrupted"), Tone::Gray),
        _ => {}
    }
    if st.run.paused {
        return pill(l.pick("已暂停", "Paused"), Tone::Gray);
    }
    match review.map(|r| r.stage) {
        // What the delivery left unfinished colours it, and so does a result held off the branch
        // for what was left unfinished before it; the other reminders do not.
        Some(ReviewStage::Awaiting) if review.is_some_and(Review::left_unfinished) => return delivered_unfinished(l),
        Some(ReviewStage::Awaiting) => {
            return pill(l.pick("已交付 · 等你验收", "Delivered · Awaiting acceptance"), Tone::Green);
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
        Some(ReviewStage::Accepted) => return pill(l.pick("已验收", "Accepted"), Tone::Green),
        _ => {}
    }
    if st.run.status == Some(RecordStatus::Starting) {
        return pill(l.pick("负责人上岗中", "Lead getting started"), Tone::Blue);
    }
    if !st.inbox.is_empty() {
        return pending(st.inbox.len(), l);
    }
    pill(l.pick("团队干活中", "Team working"), Tone::Blue)
}

/// A delivery waiting for acceptance that left work unfinished (`Review::left_unfinished`), as the
/// run card and the run's row in the lists say it.
pub fn delivered_unfinished(l: Lang) -> Pill {
    Pill { text: l.pick("已交付 · 有没完成的", "Delivered · Some work unfinished").into(), tone: Tone::Amber }
}

/// `n` things waiting on the person, as the run card and a run's row in the lists say it.
pub fn pending(n: usize, l: Lang) -> Pill {
    Pill { text: tr!(l, "{n} 件待处理", "{n} pending"), tone: Tone::Amber }
}

/// One member's row in the members panel.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemberLine {
    pub id: String,
    /// Its name in the members snapshot.
    pub name: String,
    /// What its tile shows without a picture: its initials, or the first letters of its name.
    pub display_initials: String,
    /// How it runs: its Agent, model, effort and permission mode.
    pub setup: String,
    /// The version of its digital employee it was made from: 「数字员工第 3 版」; none for runs
    /// from before employees had a history.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub lead: bool,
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
    /// A collaborator's record in this run: 「本次 2/3 首次通过 · 验证没通过 1」.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stats: Option<String>,
    /// How far its running subtask is, when it said.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub progress: Option<f64>,
}

/// Each of the run's members in the snapshot's order; `failed_checks` counts each subtask's
/// failed verifications.
pub(super) fn members(st: &RunState, failed_checks: &BTreeMap<String, usize>, w: &Words) -> Vec<MemberLine> {
    let l = w.lang;
    let finished = st.run.is_finished();
    w.members
        .iter()
        .map(|(id, lead)| {
            let a = st.members.get(id);
            let mine: Vec<_> = st.subtasks.iter().filter(|t| &t.member == id).collect();
            let cur = mine.iter().find(|t| t.status.is_busy());
            let next = mine.iter().find(|t| t.status.is_waiting_to_start());
            let said = if finished { MemberStatus::Idle } else { a.map(|a| a.phase).unwrap_or_default() };
            let phase = if !lead && cur.is_none() && said != MemberStatus::Error { MemberStatus::Idle } else { said };
            let note = a.map(|a| a.note_in(l)).unwrap_or_default();
            let line = if *lead {
                if !st.inbox.is_empty() {
                    let n = st.inbox.len();
                    tr!(l, "{n} 件待处理，其他子任务照常推进", "{n} pending · other subtasks keep going")
                } else if let Some(c) = cur {
                    format!("{} {}", c.id, c.title)
                } else if !note.is_empty() {
                    note.to_string()
                } else if st.run.status == Some(RecordStatus::Delivered) {
                    l.pick("已完成最终验收", "Final acceptance complete").into()
                } else {
                    l.pick("按依赖调度子任务", "Scheduling subtasks by dependency").into()
                }
            } else if let Some(c) = cur {
                let mut line = format!("{} {}", c.id, c.title);
                match c.status {
                    SubtaskShown::WaitingForInput => line += l.pick(" · 等你回答", " · Waiting for your answer"),
                    SubtaskShown::WaitingForApproval => line += l.pick(" · 等你审批", " · Waiting for your approval"),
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
            let beat = a.map(|a| a.beat).filter(|b| phase != MemberStatus::Idle && *b > 0);
            let stats = (!lead).then(|| {
                let ended: Vec<_> = mine
                    .iter()
                    .filter(|t| matches!(t.status, SubtaskShown::Succeeded | SubtaskShown::Failed))
                    .collect();
                let vf = |t: &str| failed_checks.get(t).copied().unwrap_or(0);
                let first = ended
                    .iter()
                    .filter(|t| t.status == SubtaskShown::Succeeded && t.attempts.len() == 1 && vf(&t.id) == 0)
                    .count();
                let vfail = ended.iter().filter(|t| vf(&t.id) > 0).count();
                let n = ended.len();
                let fails = if vfail > 0 {
                    tr!(l, " · 验证没通过 {vfail}", " · Verification failures: {vfail}")
                } else {
                    String::new()
                };
                (n > 0)
                    .then(|| tr!(l, "本次 {first}/{n} 首次通过{fails}", "Passed on first attempt: {first}/{n}{fails}"))
            });
            let progress = cur
                .filter(|c| c.status == SubtaskShown::Running)
                .and_then(|_| a.and_then(|a| a.progress))
                .filter(|p| *p > 0.0);
            MemberLine {
                id: id.clone(),
                name: w.name(id),
                display_initials: w.initials(id),
                setup: w.setup(id),
                version: w.version(id),
                lead: *lead,
                phase,
                pill: w.phase_pill(phase),
                line,
                beat,
                stats: stats.flatten(),
                progress,
            }
        })
        .collect()
}

/// What a run is called in the lists: its goal's first line; a chat by its first message, before
/// there is one by who it is with.
pub fn row_title(row: &RecordRow, lang: Lang) -> String {
    if row.kind == RecordKind::Solo(SoloKind::Chat) && row.goal.trim().is_empty() {
        let snapshot = crate::engine::session::RecordSnapshot::of(&row.snapshot).unwrap_or_default();
        let name = snapshot.members().first().map(|m| m.name.as_str()).unwrap_or_default();
        return tr!(lang, "和 {name} 的新对话", "New chat with {name}");
    }
    goal_title(&row.goal)
}

impl crate::app::App {
    /// The runs at work in folder `cwd` itself, each with what the lists call it: a goal of a
    /// team outside Git, a chat open in a project. (A goal in a Git repository works
    /// in its own copy, not in the folder.)
    pub(crate) fn at_work_in(
        &self,
        cwd: &std::path::Path,
        lang: janus_base::lang::Lang,
    ) -> anyhow::Result<Vec<(RecordKind, String)>> {
        let rows = self.k.db.active_in(&cwd.to_string_lossy())?;
        Ok(rows.iter().map(|r| (r.kind, row_title(r, lang))).collect())
    }
}

/// A run's state as its row in the lists shows it: a chat is in session or ended; a queued run
/// says where it is in the queue; a run at work that is `paused` (the service's memory,
/// `App::row_label`) says so, as its run card does (D1).
pub fn row_label(row: &RecordRow, paused: bool, lang: Lang) -> Pill {
    let l = lang;
    let pill = |text: &str, tone| Pill { text: text.into(), tone };
    if row.kind == RecordKind::Solo(SoloKind::Chat) {
        return if row.status.is_active() {
            pill(l.pick("会话中", "In session"), Tone::Blue)
        } else {
            pill(l.pick("已结束", "Ended"), Tone::Gray)
        };
    }
    if paused && row.status.holds_pause() {
        return pill(l.pick("已暂停", "Paused"), Tone::Gray);
    }
    match row.status {
        RecordStatus::Queued => match row.queue_position {
            Some(n) => Pill { text: tr!(l, "排队中 · 第 {n} 位", "Queued · #{n}"), tone: Tone::Gray },
            None => pill(l.pick("排队中", "Queued"), Tone::Gray),
        },
        RecordStatus::Starting => pill(l.pick("负责人上岗中", "Lead getting started"), Tone::Blue),
        RecordStatus::Running => pill(l.pick("干活中", "Working"), Tone::Blue),
        RecordStatus::Delivered => pill(l.pick("已交付", "Delivered"), Tone::Green),
        RecordStatus::Accepted => pill(l.pick("已验收", "Accepted"), Tone::Green),
        RecordStatus::Failed => pill(l.pick("失败", "Failed"), Tone::Red),
        RecordStatus::Cancelled => pill(l.pick("已停止", "Stopped"), Tone::Gray),
        RecordStatus::Interrupted => pill(l.pick("已中断", "Interrupted"), Tone::Gray),
    }
}
