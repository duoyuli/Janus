//! What the person reads about a run's facts, in their language: each open item's title and the
//! line below it, each decision's title, what passed between subtasks, what a delivery asks them to
//! look at, and the answers one click gives. Written here once for every client
//! (docs/decisions/20261126-backend_owns_derived_state.md).

use super::board::{BoardFacts, InputMode, PendingFact, PendingKind, QuickAction};
use super::review::{AcceptButton, Review, ReviewStage, Signal, SignalKind, Unfinished};
use super::{PermissionKind, RunState, text, truthy};
use crate::base::lang::{Lang, tr};
use crate::base::pill::{Pill, Tone};
use crate::base::problem::{Owner, Problem, Target};
use crate::base::text::{clip, show_hidden, span};
use crate::engine::record::events::EventKind;
use crate::engine::record::status::{AfterRestart, RecordFailure};
use crate::engine::session::Withdrawal;
use crate::engine::session::status::MemberStatus;
use crate::engine::session::watch::StallReason;
use crate::store::db::Event;
use serde_json::{Value, json};
use std::collections::HashMap;

/// The language to write in, and the run's members by name.
// @project-doc docs/architecture/20261031-frontend.md#event_derivation
pub struct Words {
    pub lang: Lang,
    names: HashMap<String, String>,
    /// Each member's Agent by name (`agentName`).
    agent_names: HashMap<String, String>,
    /// What each member's tile shows without a picture (`setup_view::initials`).
    initials: HashMap<String, String>,
    /// How each member runs: its Agent, model, effort and permission mode, in one line.
    setups: HashMap<String, String>,
    /// The version of its digital employee each member was made from, in words: 「数字员工第 3 版」.
    /// Members of runs from before employees had a history have none.
    versions: HashMap<String, String>,
    /// The run's members in the snapshot's order, each with whether it leads.
    pub members: Vec<(String, bool)>,
    /// What the run is called in the lists (`row_title`), when the service knows its record.
    pub title: String,
    /// A Loop's session: the Loop's name as it is now (`LoopDef::title`), while the Loop exists.
    pub loop_title: Option<String>,
    /// The time zone the reader's times are written in (`App::time_zone`).
    pub zone: jiff::tz::TimeZone,
}

impl Words {
    /// For a run whose snapshot is `snapshot` (its `members`), read in `zone`.
    pub fn of(lang: Lang, snapshot: &Value, zone: jiff::tz::TimeZone) -> Words {
        let listed = super::list(&snapshot["members"]);
        let names = listed.iter().map(|m| (text(&m["id"]), text(&m["name"]))).collect();
        let agent_names = listed.iter().map(|m| (text(&m["id"]), text(&m["agentName"]))).collect();
        let members = listed.iter().map(|m| (text(&m["id"]), super::truthy(&m["lead"]))).collect();
        let initials = listed
            .iter()
            .map(|m| (text(&m["id"]), crate::employee::initials(&text(&m["initials"]), &text(&m["name"]))))
            .collect();
        let setups = listed.iter().map(|m| (text(&m["id"]), setup_line(m, lang))).collect();
        let versions = listed
            .iter()
            .filter_map(|m| {
                let n = m["employeeVersion"].as_i64()?;
                Some((text(&m["id"]), tr!(lang, "数字员工第 {n} 版", "Digital employee version {n}")))
            })
            .collect();
        Words {
            lang,
            names,
            agent_names,
            initials,
            setups,
            versions,
            members,
            title: String::new(),
            loop_title: None,
            zone,
        }
    }

    /// What member `id`'s tile shows without a picture.
    pub fn initials(&self, id: &str) -> String {
        self.initials.get(id).cloned().unwrap_or_default()
    }

    /// How member `id` runs, in one line.
    pub fn setup(&self, id: &str) -> String {
        self.setups.get(id).cloned().unwrap_or_default()
    }

    /// The version of its digital employee member `id` was made from, in words, when known.
    pub fn version(&self, id: &str) -> Option<String> {
        self.versions.get(id).cloned()
    }

    /// Who an id is: the person, Janus, or a member by its name.
    pub fn name(&self, id: &str) -> String {
        match id {
            "user" => self.lang.pick("你", "You").into(),
            "janus" => "Janus".into(),
            _ => self.names.get(id).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| id.into()),
        }
    }

    /// The Agent a member runs on, by name; empty for anyone else.
    pub fn agent_name(&self, id: &str) -> String {
        self.agent_names.get(id).cloned().unwrap_or_default()
    }

    /// The list separator: 「、」 or ", ".
    pub fn and(&self) -> &'static str {
        self.lang.pick("、", ", ")
    }

    /// The clause separator: 「；」 or " · ".
    fn semi(&self) -> &'static str {
        self.lang.pick("；", " · ")
    }

    /// A subtask's status in a word or two, as its pill reads.
    pub fn subtask_status(&self, s: super::SubtaskShown) -> String {
        use super::SubtaskShown::*;
        let l = self.lang;
        match s {
            Pending => l.pick("等上游", "Waiting on upstream"),
            Ready => l.pick("待开工", "Ready"),
            Assigned => l.pick("已派活", "Assigned"),
            Running => l.pick("干活中", "Working"),
            WaitingForInput => l.pick("等你回答", "Waiting for your answer"),
            WaitingForApproval => l.pick("等你审批", "Waiting for your approval"),
            Blocked => l.pick("上游出错", "Upstream failed"),
            SkippedByDecision => l.pick("负责人取消", "Cancelled by lead"),
            Verifying => l.pick("核对中", "Verifying"),
            VerificationFailed => l.pick("验收没通过", "Acceptance failed"),
            Succeeded => l.pick("已完成", "Completed"),
            Failed => l.pick("失败", "Failed"),
            Cancelled => l.pick("已取消", "Cancelled"),
        }
        .into()
    }

    /// A subtask's status pill: its word (`subtask_status`) and colour.
    pub fn subtask_pill(&self, s: super::SubtaskShown) -> Pill {
        use super::SubtaskShown::*;
        let tone = match s {
            Pending | Ready | SkippedByDecision | Cancelled => Tone::Gray,
            Assigned | Running => Tone::Blue,
            WaitingForInput | WaitingForApproval | Blocked => Tone::Amber,
            Verifying => Tone::Violet,
            VerificationFailed | Failed => Tone::Red,
            Succeeded => Tone::Green,
        };
        Pill { text: self.subtask_status(s), tone }
    }

    /// An attempt's status pill.
    pub fn attempt_pill(&self, s: super::AttemptShown) -> Pill {
        use super::AttemptShown::*;
        let l = self.lang;
        let (text, tone) = match s {
            Running => (l.pick("进行中", "In Progress"), Tone::Blue),
            Succeeded => (l.pick("成功", "Succeeded"), Tone::Green),
            Failed => (l.pick("失败", "Failed"), Tone::Red),
        };
        Pill { text: text.into(), tone }
    }

    /// What a member is doing, as its pill on the members panel reads.
    pub fn phase_pill(&self, p: MemberStatus) -> Pill {
        use MemberStatus::*;
        let l = self.lang;
        let (text, tone) = match p {
            Idle => (l.pick("摸鱼中", "Idle"), Tone::Gray),
            Thinking => (l.pick("思考中", "Thinking"), Tone::Blue),
            Coordinating => (l.pick("协调中", "Coordinating"), Tone::Blue),
            ReadingFiles => (l.pick("翻文件", "Reading files"), Tone::Blue),
            Editing => (l.pick("改文件", "Editing files"), Tone::Blue),
            RunningTool => (l.pick("用工具", "Using tools"), Tone::Blue),
            RunningTest => (l.pick("跑测试", "Running tests"), Tone::Blue),
            WaitingForInput => (l.pick("等你输入", "Waiting for your input"), Tone::Amber),
            WaitingForMember => (l.pick("等队友", "Waiting on a teammate"), Tone::Amber),
            WaitingForApproval => (l.pick("等你审批", "Waiting for your approval"), Tone::Amber),
            WaitingForSeat => (l.pick("等空位", "Waiting for a Seat"), Tone::Amber),
            Error => (l.pick("出错了", "Error"), Tone::Red),
        };
        Pill { text: text.into(), tone }
    }

    /// A subtask's status pill on the run as it stands. A subtask that waits to start with nothing
    /// holding it back (a pending one whose dependencies all succeeded, or one ready for its next
    /// attempt) says what it waits for, not 「等上游」 (D6): in a run at work, its turn (the run's
    /// concurrency cap, or its member finishing another subtask), 「排队中」; in a paused run, the
    /// pause, 「已暂停」; in a run interrupted or failed, the person continuing it, 「等你继续」. In a
    /// finished run nothing starts it, so it keeps the scheduler's word.
    pub fn subtask_pill_on(&self, st: &RunState, t: &super::SubtaskView) -> Pill {
        use super::SubtaskShown;
        use crate::engine::record::status::RecordStatus;
        let l = self.lang;
        let succeeded = |d: &String| st.subtasks.iter().any(|u| &u.id == d && u.status == SubtaskShown::Succeeded);
        let waiting = match t.status {
            SubtaskShown::Pending => t.deps.iter().all(succeeded),
            SubtaskShown::Ready => true,
            _ => false,
        };
        let pill = |text: &str| Pill { text: text.into(), tone: Tone::Gray };
        match st.run.status {
            _ if !waiting => self.subtask_pill(t.status),
            Some(RecordStatus::Running) if st.run.paused => pill(l.pick("已暂停", "Paused")),
            Some(RecordStatus::Running) if t.status == SubtaskShown::Pending => pill(l.pick("排队中", "Queued")),
            Some(RecordStatus::Interrupted | RecordStatus::Failed) => {
                pill(l.pick("等你继续", "Waiting for you to resume"))
            }
            _ => self.subtask_pill(t.status),
        }
    }

    /// Each subtask's and attempt's pill on a copy of the state the view sends (`subtask_pill_on`).
    pub fn pills(&self, st: &mut RunState) {
        let pills: Vec<Pill> = st.subtasks.iter().map(|t| self.subtask_pill_on(st, t)).collect();
        for (t, pill) in st.subtasks.iter_mut().zip(pills) {
            t.pill = Some(pill);
            for a in &mut t.attempts {
                a.pill = Some(self.attempt_pill(a.status));
            }
        }
    }

    /// What each failure in the run means for the person: the run's, each subtask's and attempt's,
    /// read from the failure's own words (`problem::agent`, then git or the network).
    pub fn problems(&self, st: &mut RunState) {
        let lead = self.lang.pick("负责人", "The lead");
        if st.run.status == Some(crate::engine::record::status::RecordStatus::Failed) && !st.run.error.is_empty() {
            st.run.problem = Some(self.failure(&st.run.error, lead));
        }
        for t in &mut st.subtasks {
            let name = if t.member.is_empty() { lead.to_string() } else { self.name(&t.member) };
            t.problem = (!t.error.is_empty()).then(|| self.failure(&t.error, &name));
            for a in &mut t.attempts {
                a.problem = a.error.as_deref().filter(|e| !e.is_empty()).map(|e| self.failure(e, &name));
            }
        }
    }

    /// Why Janus paused the run itself (its open item's data, `board::JanusPause`): each session
    /// that broke off again with nothing done (`causes`), what its error comes down to when it is
    /// a known one, their own words in the details, and 「继续」. After a restart (`interrupted`)
    /// the run goes on from where it stopped instead.
    // @project-doc docs/domains/20261031-run_lifecycle.md#retry
    pub fn paused_problem(&self, d: &Value) -> Problem {
        let l = self.lang;
        let causes: Vec<(String, String, String)> = match d["causes"].as_array() {
            Some(causes) => {
                causes.iter().map(|c| (text(&c["member"]), text(&c["subtask"]), text(&c["error"]))).collect()
            }
            None => vec![(text(&d["member"]), text(&d["subtask"]), text(&d["error"]))],
        };
        let then = if truthy(&d["interrupted"]) {
            l.pick("处理好后从中断处继续", "deal with it, then resume the run where it stopped")
        } else {
            l.pick("处理好后点「继续」", "deal with it, then Resume")
        };
        // Who broke off, and what it comes down to when it is a known failure.
        let read: Vec<(String, String, Option<Problem>)> = causes
            .iter()
            .map(|(member, subtask, raw)| {
                let name =
                    if subtask.is_empty() { l.pick("负责人", "The lead").to_string() } else { self.name(member) };
                let who = crate::base::problem::agent::Who { name: &name, agent: None };
                let known = crate::base::problem::agent::failed(raw, who, l);
                let who =
                    if subtask.is_empty() { name } else { tr!(l, "「{name}」（{subtask}）", "{name} ({subtask})") };
                (who, raw.clone(), known)
            })
            .collect();
        let (title, fix, detail) = match read.as_slice() {
            [(who, raw, known)] => {
                let title = if causes[0].1.is_empty() {
                    tr!(
                        l,
                        "负责人重新打开会话后还是断了，Janus 暂停了任务",
                        "The lead's session broke off again after it was reopened; Janus paused the run"
                    )
                } else {
                    tr!(
                        l,
                        "{who}重试时还是断了，Janus 暂停了任务",
                        "{who} broke off again on its retry; Janus paused the run"
                    )
                };
                let fix = match known {
                    Some(p) => format!("{}{}{}", p.title, l.pick("。", ". "), p.fix),
                    None => tr!(
                        l,
                        "重试时什么也没做成就又断了，问题不会自己消失。看详细信息里的错误，{then}。",
                        "It broke off again before doing anything, so the cause will not go away by itself. See the error in the details, {then}."
                    ),
                };
                (title, fix, raw.clone())
            }
            _ => {
                let n = read.len();
                let title = tr!(
                    l,
                    "{n} 个会话重新打开后还是断了，Janus 暂停了任务",
                    "{n} sessions broke off again after they were reopened; Janus paused the run"
                );
                let mut lines: Vec<String> = read
                    .iter()
                    .map(|(who, raw, known)| match known {
                        Some(p) => format!("{who}{}{}{}{}", l.pick("：", ": "), p.title, l.pick("。", ". "), p.fix),
                        None => format!("{who}{}{}", l.pick("：", ": "), clip(raw, 120)),
                    })
                    .collect();
                lines.push(tr!(l, "每个都{then}。", "For each, {then}."));
                let detail = read.iter().map(|(who, raw, _)| format!("{who}: {raw}")).collect::<Vec<_>>().join("\n");
                (title, lines.join("\n"), detail)
            }
        };
        let first = read.iter().find_map(|(_, _, k)| k.as_ref());
        let mut p = Problem::new(first.map_or(Owner::Unknown, |p| p.owner), title, fix).detail(&detail);
        p.actions = first.map(|k| k.actions.clone()).unwrap_or_default();
        p.actions.retain(|a| a.to != Target::Resume);
        p.actions
            .insert(0, crate::base::problem::Action { label: l.pick("继续", "Resume").into(), to: Target::Resume });
        p
    }

    fn failure(&self, raw: &str, who: &str) -> Problem {
        let who = crate::base::problem::agent::Who { name: who, agent: None };
        crate::base::problem::agent::failed(raw, who, self.lang).unwrap_or_else(|| Problem::failure(raw, self.lang))
    }

    /// What a finished consolidation of the team memory did, on its page.
    pub fn consolidated(&self, saved: i64, forgotten: i64, summary: &str) -> String {
        tr!(
            self.lang,
            "整理完了：改了 {saved} 条，删了 {forgotten} 条。{summary}",
            "Consolidated: {saved} changed, {forgotten} removed. {summary}"
        )
        .trim_end()
        .to_string()
    }

    /// Under the run card: the token usage reference the run was given (its snapshot's
    /// `tokenReference`), shown beside its usage; nothing without one.
    pub fn token_note(&self, reference: Option<i64>) -> Option<String> {
        let reference = reference.filter(|&n| n > 0)?;
        let n = crate::base::text::num(reference);
        Some(tr!(self.lang, "Token 用量参考值：{n}", "Token usage reference: {n}"))
    }

    /// Above the run card of a run that stopped short: a restart interrupted it (`interrupted`),
    /// or it failed; either way it goes on from where it stopped.
    pub fn resume_note(&self, interrupted: bool) -> String {
        let l = self.lang;
        let what = if interrupted {
            l.pick(
                "Janus 服务重启，任务中断了。做完的保留，没做完的接着做。",
                "The Janus service restarted and interrupted this run. Finished subtasks stay; the rest pick up where they stopped.",
            )
        } else {
            l.pick("可以从失败处继续。", "You can resume from the failure.")
        };
        tr!(
            l,
            "{what} 也可以点右侧的 Agent，补充信息后再继续。",
            "{what} Or open an Agent on the right, add details, then continue."
        )
    }

    /// The board's facts in words.
    pub fn board(&self, f: &mut BoardFacts, st: &RunState) {
        for o in &mut f.pending {
            self.pending_fact(o, st);
        }
    }

    /// An open item's kind in a word or two.
    pub fn label(&self, kind: PendingKind) -> String {
        let l = self.lang;
        match kind {
            PendingKind::Approval => l.pick("等你审批", "Waiting for your approval"),
            PendingKind::Input => l.pick("等你输入", "Waiting for your input"),
            PendingKind::Question => l.pick("等你拍板", "Your Call"),
            PendingKind::Session => l.pick("等你回话", "Waiting for You"),
            PendingKind::LeadStall => l.pick("负责人没有动静", "Lead Quiet"),
            PendingKind::RunPaused => l.pick("已暂停", "Paused"),
            PendingKind::QueueWait => l.pick("还在排队", "Still Queued"),
            PendingKind::SeatWait => l.pick("等空位", "Waiting for a Seat"),
            PendingKind::LoopTouched => l.pick("值班改了文件", "Loop Changed Files"),
            PendingKind::LoopFailed => l.pick("值班没能开工", "The Loop could not wake"),
            PendingKind::Conflict => l.pick("同时改了一个文件", "Concurrent File Edits"),
            PendingKind::Overstep => l.pick("越界", "Out-of-Scope Edit"),
            PendingKind::Trace => l.pick("结果和工作目录对不上", "Result Differs from Working Directory"),
            PendingKind::Stall => l.pick("可能卡住了", "May Be Stuck"),
            PendingKind::LeadQuestion => l.pick("问负责人", "Question for the Lead"),
            PendingKind::Failed => l.pick("失败", "Failed"),
            PendingKind::Blocked => l.pick("等上游", "Waiting on upstream"),
            PendingKind::SplitRequest => l.pick("请求拆分", "Split Requested"),
        }
        .into()
    }

    /// An open item's title, the line below it, its badge and its one-click answers.
    pub fn pending_fact(&self, o: &mut PendingFact, st: &RunState) {
        let l = self.lang;
        let lead = l.pick("负责人在处理，你不用管", "The lead is on it; nothing for you to do").to_string();
        let who = self.name(&o.who);
        let subtask = o.subtasks.first().cloned().unwrap_or_default();
        o.label = self.label(o.kind);
        o.sub = lead.clone();
        match o.kind {
            PendingKind::Question if !o.subtasks.is_empty() => {
                o.title = tr!(l, "「{}」问你一个问题", "{} has a question for you", who);
                o.actions = self.answers(o, &subtask, false);
            }
            PendingKind::Question => {
                o.title = tr!(
                    l,
                    "负责人等你拍板：{}",
                    "The lead needs your call: {}",
                    crate::base::text::clip(&o.question, 40)
                );
                o.actions = self.answers(o, "", true);
            }
            PendingKind::Approval => {
                o.title = tr!(l, "「{}」等你拍板", "{} needs your call", who);
                o.actions = self.approval_actions(o, &subtask);
            }
            PendingKind::Input if o.mode == Some(InputMode::Url) => {
                o.title = tr!(l, "「{}」需要你打开一个链接", "{} needs you to open a link", who);
            }
            PendingKind::Input => o.title = tr!(l, "「{}」需要你填一张表", "{} needs you to fill in a form", who),
            PendingKind::Session => {
                o.title = tr!(l, "「{}」这一轮结束，等你回话", "{} finished its turn and is waiting for you", who)
            }
            PendingKind::LoopTouched => {
                o.title = l.pick("值班在自己的副本里改了文件", "The Loop changed files in its own copy").into();
                o.sub = o.lines.iter().take(5).cloned().collect::<Vec<_>>().join(self.and());
            }
            PendingKind::LoopFailed => {
                o.title = l.pick("值班没能开工", "The Loop could not wake").into();
                o.sub = l
                    .pick(
                        "下次开工会再试；也可以在值班页叫它现在开工",
                        "It retries at the next wake; you can also wake it now from the Loop page",
                    )
                    .into();
            }
            PendingKind::LeadStall => {
                let d = &o.data;
                if d["reason"].as_str().and_then(StallReason::parse) == Some(StallReason::Loop) {
                    o.title = l.pick("负责人在重复同样的调用", "The lead keeps making the same calls").into();
                    let (tool, n) = (clip(&text(&d["tool"]), 80), d["repeats"].as_i64().unwrap_or(0));
                    o.text = tr!(l, "{tool}，连续 {n} 次", "{tool}, {n} times in a row");
                } else {
                    o.title = match d["idleMs"].as_i64() {
                        Some(ms) => tr!(l, "负责人 {}没有动静", "The lead has been quiet for {}", span(ms, l)),
                        None => l.pick("负责人没有动静", "The lead has been quiet").into(),
                    };
                }
                o.sub = l
                    .pick(
                        "可以在负责人的会话里发消息、打断并接管，或者继续等",
                        "Send a message in the lead’s session, interrupt and take over, or keep waiting",
                    )
                    .into();
            }
            PendingKind::RunPaused => {
                let p = self.paused_problem(&o.data);
                o.title = p.title;
                o.text = p.fix;
                o.sub = if truthy(&o.data["interrupted"]) {
                    l.pick(
                        "处理好后在任务页从中断处继续，没做完的回到原来的会话接着做",
                        "Once that is dealt with, resume the run from its page; unfinished work goes back into its sessions",
                    )
                } else {
                    l.pick(
                        "处理好后在任务页点「继续」，没做完的回到原来的会话接着做",
                        "Once that is dealt with, Resume on the run's page; unfinished work goes back into its sessions",
                    )
                }
                .into();
            }
            PendingKind::QueueWait => {
                let d = &o.data;
                let waited = span(d["waitedMs"].as_i64().unwrap_or(0), l);
                o.title = tr!(l, "排队 {waited}还没开始", "Queued for {waited}, not started yet");
                let (running, slots, ahead) = (
                    d["running"].as_i64().unwrap_or(0),
                    d["maxRunning"].as_i64().unwrap_or(0),
                    d["ahead"].as_i64().unwrap_or(0),
                );
                o.text = tr!(
                    l,
                    "在做的任务 {running} 个，最多同时做 {slots} 个；排在它前面的 {ahead} 个",
                    "{running} runs at work, {slots} at most at once; {ahead} queued ahead of it"
                );
                o.sub = l
                    .pick(
                        "可以在任务页「马上开工」跳过排队，或者继续等",
                        "Start it now from its page to skip the queue, or keep waiting",
                    )
                    .into();
            }
            PendingKind::SeatWait => {
                let d = &o.data;
                let waited = span(d["waitedMs"].as_i64().unwrap_or(0), l);
                let name = if o.subtasks.is_empty() {
                    self.name("lead")
                } else {
                    tr!(l, "{who}（{subtask}）", "{who} ({subtask})")
                };
                o.title = tr!(l, "{name}等 Agent 空位 {waited}", "{name} has waited {waited} for an agent seat");
                let seats = d["seats"].as_i64().unwrap_or(0);
                o.text = tr!(l, "同时开着的 Agent 进程最多 {seats} 个，都占着", "All {seats} agent seats are taken");
                o.sub = l
                    .pick(
                        "别的会话结束或闲下来后自动接上；也可以停掉不用的对话或任务",
                        "It goes on once another session ends or goes idle; you can also stop chats or runs you don't need",
                    )
                    .into();
            }
            PendingKind::Conflict | PendingKind::Overstep => {
                let owned = o.kind == PendingKind::Overstep;
                o.title = match (o.by_lead, owned) {
                    (true, true) => tr!(l, "负责人改了 {} 负责的文件", "The lead edited files owned by {}", subtask),
                    (true, false) => {
                        tr!(l, "负责人和 {} 改了同一个文件", "The lead and {} edited the same file", subtask)
                    }
                    (false, true) => tr!(l, "{} 改了 {} 负责的文件", "{} edited files owned by {}", subtask, o.other),
                    (false, false) => {
                        tr!(l, "{} 和 {} 改了同一个文件", "{} and {} edited the same file", subtask, o.other)
                    }
                };
                o.text = o.lines.join(self.and());
            }
            PendingKind::SplitRequest => o.title = tr!(l, "{} 请求拆分子任务", "{} requested a subtask split", subtask),
            PendingKind::Trace => {
                o.title = tr!(
                    l,
                    "{} 的结果和工作目录对不上",
                    "The result for {} differs from the working directory",
                    subtask
                );
                o.text = o.lines.join("\n");
            }
            PendingKind::Stall => o.title = tr!(l, "{} 可能卡住了", "{} may be stuck", subtask),
            PendingKind::LeadQuestion => o.title = tr!(l, "{} 问负责人", "{} asked the lead", subtask),
            PendingKind::Failed => {
                o.title = tr!(l, "{} 失败，等负责人决定", "{} failed. Waiting for the lead to decide.", subtask);
                if o.text.is_empty() {
                    o.text = o.lines.join(self.semi());
                }
                o.sub =
                    l.pick("负责人可以重做、接受结果或取消", "The lead can retry, accept the result, or cancel").into();
            }
            PendingKind::Blocked => {
                let id = o.subtasks.last().cloned().unwrap_or_default();
                o.title = tr!(l, "{} 等待 {}", "{} is waiting for {}", id, o.other);
                o.text = tr!(
                    l,
                    "依赖的 {} 没有完成，{} 还不能开始。",
                    "{1} cannot start until its dependency {0} is complete.",
                    o.other,
                    id
                );
            }
        }
        // The person's requests name the subtask they are about below the title.
        if matches!(o.kind, PendingKind::Question | PendingKind::Approval | PendingKind::Input | PendingKind::Session) {
            o.sub = if o.subtask_title.is_empty() && st.subtask(&subtask).is_none() {
                String::new()
            } else {
                format!("{subtask} · {}", o.subtask_title)
            };
        }
    }

    /// An approval's options as answers, in the agent's order. The suggested one is the first
    /// "allow once", or the first "deny" when the agent says refusing is its default (AIR's
    /// `defaultToNo`); an "always" option never is. The first "deny" is also the plain refusal.
    /// While the request holds characters that do not show, "always allow" cannot be picked.
    fn approval_actions(&self, o: &PendingFact, subtask: &str) -> Vec<QuickAction> {
        let l = self.lang;
        let (deny_first, hidden) = o.approval.as_ref().map_or((false, false), |a| (a.deny_first, a.hidden));
        let suggested = if deny_first { PermissionKind::RejectOnce } else { PermissionKind::AllowOnce };
        let options = self.permission_options(&o.options);
        let first = options.iter().position(|p| p.kind == Some(suggested));
        let deny = options.iter().position(|p| p.kind == Some(PermissionKind::RejectOnce));
        options
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let body = json!({
                    "type": "approve", "key": o.decision, "subtask": subtask, "member": o.who,
                    "allow": p.kind.is_some_and(PermissionKind::allows),
                    "option": if p.id.is_empty() { Value::Null } else { json!(p.id) }, "label": p.name,
                });
                let disabled = hidden && p.kind == Some(PermissionKind::AllowAlways);
                let help = if disabled {
                    l.pick(
                        "请求里有看不见的字符，不能一直允许",
                        "The request holds characters that do not show, so it cannot be allowed for good",
                    )
                    .into()
                } else {
                    p.help
                };
                QuickAction {
                    label: p.label,
                    help,
                    prominent: Some(i) == first,
                    disabled,
                    deny: Some(i) == deny,
                    body,
                    kind: p.kind,
                }
            })
            .collect()
    }

    /// A question's options as answers; the recommended one stands out.
    fn answers(&self, o: &PendingFact, subtask: &str, lead: bool) -> Vec<QuickAction> {
        super::texts(&o.options)
            .into_iter()
            .map(|a| {
                let recommended = a == o.recommend;
                let help =
                    if lead && recommended { self.lang.pick("负责人建议", "Lead’s recommendation") } else { "" };
                let body = json!({ "type": "answer", "key": o.decision, "subtask": subtask, "answer": a, "note": "" });
                QuickAction {
                    label: a,
                    help: help.into(),
                    prominent: recommended,
                    disabled: false,
                    deny: false,
                    body,
                    kind: None,
                }
            })
            .collect()
    }

    /// An approval's options in the same words whatever the agent wrote: allow once, always allow,
    /// deny, always deny; the agent's own words and what "always" does are kept as the help.
    pub fn permission_options(&self, options: &Value) -> Vec<PermissionOption> {
        let l = self.lang;
        let fallback = json!([{ "optionId": "", "name": "", "kind": "allow_once" }, { "optionId": "", "name": "", "kind": "reject_once" }]);
        let list = if super::list(options).is_empty() { super::list(&fallback) } else { super::list(options) };
        list.iter()
            .map(|o| {
                let kind = PermissionKind::of(o);
                let name = if super::truthy(&o["name"]) { text(&o["name"]) } else { text(&o["optionId"]) };
                let label = kind.map(|k| k.word(l).to_owned()).unwrap_or_else(|| name.clone());
                let note = kind.and_then(|k| k.always_note(l));
                let own = (!name.is_empty() && name != label)
                    .then(|| tr!(l, "Agent 的原话：{}", "Agent’s wording: {}", name));
                let help = note.map(str::to_owned).into_iter().chain(own).collect::<Vec<_>>().join(l.pick("。", ". "));
                PermissionOption {
                    id: text(&o["optionId"]),
                    name: if name.is_empty() { label.clone() } else { name },
                    kind,
                    label,
                    help,
                }
            })
            .collect()
    }

    /// A delivery's review in words: what it left unfinished, and each thing to look at.
    pub fn review(&self, r: &mut Review) {
        let l = self.lang;
        r.unfinished.text = unfinished(&r.unfinished, l);
        for s in &mut r.signals {
            self.signal(s);
        }
        let (label, help) = match r.stage {
            ReviewStage::Blocked if r.conflict => (
                l.pick("让负责人再解决", "Let the Lead Resolve It Again"),
                l.pick(
                    "把冲突交给负责人，它在任务的副本里解决后再次交付",
                    "Hand the conflict to the lead; it resolves it in the run's copy and delivers again",
                ),
            ),
            ReviewStage::Blocked => (
                l.pick("处理好了，合并并验收", "Cleared, Merge and Accept"),
                l.pick(
                    "你那边挡路的东西处理掉之后，验收时把结果合并到你的分支",
                    "Once what is in the way on your side is cleared, accepting merges the result into your branch",
                ),
            ),
            _ if r.held => (
                l.pick("放进分支并验收", "Put on Branch and Accept"),
                l.pick(
                    "这次交付有没完成的，结果还在任务的副本里：验收时放进你的分支",
                    "This delivery left work unfinished and its result is still in the run's copy: accepting puts it on your branch",
                ),
            ),
            _ if r.signals.is_empty() => (l.pick("验收", "Accept"), ""),
            _ => (l.pick("看过了，验收", "Reviewed, Accept"), ""),
        };
        r.accept = AcceptButton { label: label.into(), help: help.into() };
    }

    /// What a delivery asks the person to look at, in words.
    fn signal(&self, s: &mut Signal) {
        let l = self.lang;
        let subtask = s.subtask.clone().unwrap_or_default();
        match s.kind {
            SignalKind::Decision | SignalKind::Risk => {}
            SignalKind::FailedChecks => {
                s.text = tr!(l, "{} 有 {} 条验收标准没通过", "{}: {} criteria not met", subtask, s.count)
            }
            SignalKind::TraceGaps => {
                s.text = tr!(
                    l,
                    "{} 的结果和工作目录对不上 {} 处",
                    "{} differs from the working directory: {}",
                    subtask,
                    s.count
                );
                s.detail = s.lines.join(self.semi());
            }
            SignalKind::Unverified => {
                s.text = tr!(
                    l,
                    "{} 改了文件，没有独立验证",
                    "{} changed files with no independent verification",
                    s.subtasks.join(self.and())
                );
                s.detail = l
                    .pick("负责人要在总结里写明怎么核对的", "The lead's summary has to say how it checked them")
                    .into();
            }
            SignalKind::TraceNotes => s.text = format!("{subtask}{}{}", l.pick("：", ": "), s.lines.join(self.semi())),
            SignalKind::LeadEdits => {
                s.text = tr!(
                    l,
                    "负责人自己改了 {} 个文件，没有子任务验收和独立验证",
                    "Files the lead changed itself: {}, with no subtask acceptance or independent verification",
                    s.count
                );
                s.detail = s.lines.join(self.and());
            }
        }
    }
}

/// What a delivery left unfinished (`Unfinished`) in words: 「1 个子任务失败、1 个验证没通过」;
/// empty when there is nothing.
pub fn unfinished(u: &Unfinished, l: Lang) -> String {
    [
        (u.failed, tr!(l, "{} 个子任务失败", "Subtasks failed: {}", u.failed)),
        (u.not_run, tr!(l, "{} 个子任务没执行", "Subtasks not run: {}", u.not_run)),
        (u.verifications, tr!(l, "{} 个验证没通过", "Verifications not passed: {}", u.verifications)),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(_, t)| t)
    .collect::<Vec<_>>()
    .join(l.pick("、", " · "))
}

/// One of an approval's options, as the person reads it.
pub struct PermissionOption {
    /// The agent's `optionId`.
    pub id: String,
    /// The agent's own words for it.
    pub name: String,
    /// None for a kind ACP does not name.
    pub kind: Option<PermissionKind>,
    pub label: String,
    pub help: String,
}

/// How the member snapshot `m` runs: its Agent, its model (the Agent's default when it names none),
/// its effort, and its permission mode (or that its Agent has none).
fn setup_line(m: &Value, lang: Lang) -> String {
    let model = text(&m["model"]);
    let model = if model.is_empty() { lang.pick("默认模型", "Default Model").to_string() } else { model };
    let permission = text(&m["permission"]);
    let permission = if permission.is_empty() {
        lang.pick("Agent 没有权限模式", "The Agent has no permission mode").to_string()
    } else {
        permission
    };
    [text(&m["agentName"]), model, text(&m["effort"]), permission]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// What an event says in `l`, for the kinds whose words are worked out from their data rather
/// than kept in the log: a request to approve or to fill in, an attempt or a run that failed or a
/// restart interrupted. Any other event says its own text.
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
        // Janus's own pause: who broke off again; the person's own reads as written.
        EventKind::RunPaused if e.actor() == crate::engine::record::Actor::Janus => {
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
        EventKind::RunInterrupted => match AfterRestart::of(d) {
            Some(after @ AfterRestart::JanusPaused) => after.text(l, &AfterRestart::causes(d, l)),
            Some(after) => after.text(l, &text(&d["error"])),
            None => e.text.clone(),
        },
        EventKind::DecisionWithdrawn => match d["reason"].as_str().and_then(Withdrawal::parse) {
            Some(why) => why.text(l).to_string(),
            None => e.text.clone(),
        },
        _ => e.text.clone(),
    }
}

/// An approval request as the agent put it (`approval.requested`): the call's title, and what
/// the agent says of the request itself in AIR's `_meta.jetbrains.air.permission` (a title, a
/// description, and whether refusing is the answer it suggests). Everything an agent wrote that
/// the person reads has its hidden characters spelled out (`text::show_hidden`).
#[derive(Clone, Debug)]
pub struct Approval {
    /// AIR's title, or else the call's.
    pub title: String,
    pub description: String,
    pub deny_first: bool,
    /// The command, a path or an edit holds a character that does not show (`text::has_hidden`).
    pub hidden: bool,
}

impl Approval {
    pub fn of(d: &Value) -> Approval {
        let air = &d["meta"]["jetbrains"]["air"]["permission"];
        let title = if super::truthy(&air["title"]) { text(&air["title"]) } else { text(&d["title"]) };
        let mut seen = vec![text(&d["command"]), text(&d["title"]), title.clone(), d["rawInput"].to_string()];
        for c in super::list(&d["content"]).iter().filter(|c| c["type"] == "diff") {
            seen.extend([text(&c["path"]), text(&c["oldText"]), text(&c["newText"])]);
        }
        Approval {
            title: show_hidden(&title),
            description: show_hidden(&text(&air["description"])),
            deny_first: air["defaultToNo"] == true,
            hidden: seen.iter().any(|s| crate::base::text::has_hidden(s)),
        }
    }

    /// Its title, or a plain one when the agent gave none.
    pub(super) fn title(&self, l: Lang) -> String {
        if self.title.is_empty() { l.pick("执行操作", "Perform an operation").into() } else { self.title.clone() }
    }
}

impl PermissionKind {
    /// The option in the same words whatever the agent wrote.
    fn word(self, l: Lang) -> &'static str {
        match self {
            PermissionKind::AllowOnce => l.pick("允许一次", "Allow Once"),
            PermissionKind::AllowAlways => l.pick("始终允许", "Always Allow"),
            PermissionKind::RejectOnce => l.pick("拒绝", "Deny"),
            PermissionKind::RejectAlways => l.pick("始终拒绝", "Always Deny"),
        }
    }

    /// What the option does past this once: an "always" option's effect on what the agent asks
    /// next; none for the others.
    pub fn always_note(self, l: Lang) -> Option<&'static str> {
        match self {
            PermissionKind::AllowAlways => {
                Some(l.pick("之后同类操作不再询问", "Future operations of this kind will be allowed automatically"))
            }
            PermissionKind::RejectAlways => {
                Some(l.pick("之后同类操作直接拒绝", "Future operations of this kind will be denied automatically"))
            }
            PermissionKind::AllowOnce | PermissionKind::RejectOnce => None,
        }
    }
}
