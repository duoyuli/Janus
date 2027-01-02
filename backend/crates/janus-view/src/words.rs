//! What the person reads about a run's facts, in their language: each open item's title and the
//! line below it, each decision's title, what passed between subtasks, what a delivery asks them to
//! look at, and the answers one click gives. Written here once for every client.

use super::board::BoardFacts;
use super::lines::Speaker;
use super::review::Review;
use super::timeline::Person;
use super::{PermissionKind, RunState, text, truthy};
use janus_agents::kinds::AgentKind;
use janus_base::lang::Lang;
use janus_base::pill::{Pill, Tone};
use janus_base::problem::{Owner, Problem, Target};
use janus_base::text::{clip, joined_zh, span};
use janus_base::tr;
use janus_base::zh;
use janus_library::employee::Face;
use janus_library::employee::looks::Looks;
use janus_model::employee::hue::Hue;
use janus_model::pending::{InputMode, PendingFact, PendingKind, QuickAction, QuotaChoice};
use janus_model::record::status::CannotLead;
use janus_model::record::{LogOwner, RecordKind, SoloKind};
use janus_model::run::critique::Critique;
use janus_model::run::issues::Issue;
use janus_model::run::unfinished::words_for_gaps;
use janus_model::session::first_asked::FirstAsked;
use janus_model::session::first_asked::Returned;
use janus_model::session::now::Now;
use janus_model::session::number;
use janus_model::session::permission;
use janus_model::session::status::MemberStatus;
use janus_model::shown::Asked;
use janus_model::shown::AskedKind;
use janus_session::watch::StallReason;
use serde_json::{Value, json};
use std::collections::HashMap;

/// The language to write in, and the run's members by name.
pub struct Words {
    pub lang: Lang,
    names: HashMap<String, String>,
    /// Each member's Agent by name (`agentName`).
    agent_names: HashMap<String, String>,
    /// Each member's tile.
    people: HashMap<String, Person>,
    /// How the digital employees the record names look now (`look`).
    pub looks: Looks,
    /// What each member's Agent is (`AgentKind`).
    kinds: HashMap<String, String>,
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
    /// A Loop's session: why the Loop has stopped, in one line, while it has (`SoloStarts::loops_stopped`).
    pub loop_stopped: Option<String>,
    /// How those who wait for an Agent's quota can go on, by the wait's key (`Views::quota_choices`):
    /// the Agents as they are now, not as the log left them.
    pub quota: HashMap<String, QuotaNow>,
    /// Its digital employee dispatches what needs changing and changes nothing itself
    /// (`RecordRow::dispatches`).
    pub dispatches: bool,
    /// Each record this chat dispatched, by its id.
    pub dispatched: HashMap<String, Given>,
    /// The record whose page it is.
    pub id: String,
    /// The number each request has on this page (`NumbersDb`), by the record that asks and its key.
    pub numbers: HashMap<(String, String), i64>,
    /// The requests of the records it dispatched, by the same.
    pub asked: HashMap<(String, String), Asked>,
    /// The chat or the Loop that dispatched it.
    pub sender: Option<Speaker>,
    /// What whoever works on it is called, on its own page: what is said there is said to them.
    pub works: Option<String>,
    /// The chat or the Loop that dispatched it is deleted.
    pub sender_deleted: bool,
    /// A chat another one dispatched, which hears what comes of it until the person writes here.
    pub reports: bool,
    /// The subagents of it at work now (`Subagents::at_work`); `None` at a past position, where one that had not
    /// ended was at work.
    pub subagents: Option<HashMap<String, janus_session::subagents::Now>>,
    /// Its open sessions as they are now, which its log does not say (`Records::now`).
    pub now: Vec<Now>,
    /// The time zone the reader's times are written in (`Kernel::time_zone`).
    pub zone: jiff::tz::TimeZone,
}

/// What `raw` means, that Agent `name` failed with, when it is a known failure.
pub(super) fn known_failure(raw: &str, name: &str, l: Lang) -> Option<Problem> {
    janus_base::problem::agent::failed(raw, janus_base::problem::agent::Who { name, agent: None }, l)
}

/// A record a chat dispatched, as the chat's lines name it.
#[derive(Clone, Debug)]
pub struct Given {
    pub title: String,
    pub owner: LogOwner,
    /// Who works on it.
    pub people: Vec<Face>,
    /// The Agent its one person or its lead is on, as Settings lists it.
    pub agent: String,
    /// When it first delivered, for a team's.
    pub delivered: Option<i64>,
}

/// An Agent out of quota as things are now: the Agents its members can go on on, the one to suggest,
/// and until when it said it has none (`QuotaAsk`).
#[derive(Clone, Debug)]
pub struct QuotaNow {
    pub choices: Vec<QuotaChoice>,
    pub suggested: String,
    pub resets: String,
}

/// A collaborator that asked the lead, wherever its status is written.
pub(super) fn lead_answers(l: Lang) -> &'static str {
    l.pick("等负责人回答", "Waiting for the lead's answer")
}

/// A question the chat that dispatched the run has: whose it is to answer, and that the person may.
pub(super) fn first_has_it(first: &FirstAsked, l: Lang) -> String {
    let name = first.called_first(l);
    match l {
        Lang::Zh => joined_zh(&["先交给", &name, "回答了，你也可以直接答"]),
        Lang::En => format!("{name} has it first; you can answer it yourself too"),
    }
}

/// Who an approval waits for: whoever handed the work out while they have it (`Request::first`), else the
/// person.
pub(super) fn approver(first: Option<&FirstAsked>, l: Lang) -> String {
    match first {
        None => l.pick("等你审批", "Needs approval").into(),
        Some(first) => super::asked::waits_for(first.called(l), AskedKind::Approval, l),
    }
}

impl Words {
    /// For a run whose snapshot is `snapshot` (its `members`), read in `zone`.
    pub fn of(lang: Lang, snapshot: &Value, zone: jiff::tz::TimeZone) -> Words {
        let listed = super::list(&snapshot["members"]);
        let names = listed.iter().map(|m| (text(&m["id"]), text(&m["name"]))).collect();
        let agent_names = listed.iter().map(|m| (text(&m["id"]), text(&m["agentName"]))).collect();
        let members = listed.iter().map(|m| (text(&m["id"]), super::truthy(&m["lead"]))).collect();
        let people = listed
            .iter()
            .map(|m| (text(&m["id"]), Person { hue: Hue::Grey, avatar: String::new(), employee: text(&m["employee"]) }))
            .collect();
        let kinds = listed.iter().map(|m| (text(&m["id"]), text(&m["kind"]))).collect();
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
            people,
            looks: Looks::default(),
            kinds,
            setups,
            versions,
            members,
            title: String::new(),
            loop_title: None,
            loop_stopped: None,
            now: vec![],
            quota: HashMap::new(),
            dispatches: false,
            dispatched: HashMap::new(),
            id: String::new(),
            numbers: HashMap::new(),
            asked: HashMap::new(),
            sender: None,
            works: None,
            sender_deleted: false,
            reports: false,
            subagents: None,
            zone,
        }
    }

    /// Everyone in `snapshot` as they look now, told apart from each other (`Looks::of_members`), and
    /// how everyone else in `looks` does.
    pub fn look(&mut self, snapshot: &Value, looks: Looks) {
        let hues = looks.of_members(&snapshot["members"]);
        for person in self.people.values_mut() {
            person.hue = hues.get(&person.employee).copied().unwrap_or(Hue::Grey);
            person.avatar = looks.avatar(&person.employee);
        }
        self.looks = looks;
    }

    /// Member `id`'s tile; everyone is grey and without a picture until `look` says.
    pub fn person(&self, id: &str) -> Person {
        self.people.get(id).cloned().unwrap_or_default()
    }

    /// Member `id` by its tile, over what it says.
    pub fn face(&self, id: &str) -> Face {
        let Person { hue, avatar, employee } = self.person(id);
        let agent_kind = AgentKind::parse(&self.kind(id)).filter(|_| employee.is_empty());
        Face { id: employee, name: self.name(id), hue, avatar, agent_kind }
    }

    /// What member `id`'s Agent is.
    pub fn kind(&self, id: &str) -> String {
        self.kinds.get(id).cloned().unwrap_or_default()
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

    /// What request `key` of this record is called here: 「#4」; empty when it has no number.
    pub(super) fn number(&self, key: &str) -> String {
        self.numbers.get(&(self.id.clone(), key.to_string())).map(|n| number::named(*n)).unwrap_or_default()
    }

    /// The request that is number `n` here: the record that asks, and its key.
    pub(super) fn numbered(&self, n: i64) -> Option<(String, String)> {
        self.numbers.iter().find(|(_, x)| **x == n).map(|(r, _)| r.clone())
    }

    /// The list separator: 「、」 or ", ".
    pub fn and(&self) -> &'static str {
        self.lang.pick("、", ", ")
    }

    /// The clause separator: 「；」 or " · ".
    fn semi(&self) -> &'static str {
        self.lang.pick("；", " · ")
    }

    /// What a critique looks at, and which round it is: 「挑 T1 的错 · 第 2 轮」.
    pub fn critique_of(&self, c: &Critique) -> String {
        let (l, n) = (self.lang, c.round);
        match &c.target {
            Some(t) => tr!(l, "挑 {t} 的错 · 第 {n} 轮", "Critiques {t} · round {n}"),
            None => tr!(l, "挑整个成果的错 · 第 {n} 轮", "Critiques the whole result · round {n}"),
        }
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
            WaitingForApproval => l.pick("等你审批", "Needs approval"),
            Blocked => l.pick("上游出错", "Upstream failed"),
            SkippedByDecision => l.pick("负责人取消", "Cancelled by lead"),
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
            Failed => Tone::Red,
            Succeeded => Tone::Green,
        };
        Pill { text: self.subtask_status(s), tone }
    }

    /// An attempt's status pill.
    pub fn attempt_pill(&self, a: &super::AttemptView) -> Pill {
        use super::AttemptShown::*;
        let l = self.lang;
        let (text, tone) = match a.status {
            // Its session was stopped under it.
            Running if a.end.is_some() => (l.pick("已停下", "Stopped"), Tone::Gray),
            Running => (l.pick("进行中", "In Progress"), Tone::Blue),
            Succeeded => (l.pick("成功", "Succeeded"), Tone::Green),
            Failed => (l.pick("失败", "Failed"), Tone::Red),
        };
        Pill { text: text.into(), tone }
    }

    /// Which attempt a subtask is on, once it has been tried more than once.
    pub fn attempt_label(&self, attempts: usize) -> Option<String> {
        (attempts > 1).then(|| tr!(self.lang, "第 {attempts} 次尝试", "Attempt {attempts}"))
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
            WaitingForInput => (l.pick("等你输入", "Needs input"), Tone::Amber),
            WaitingForMember => (l.pick("等队友", "Waiting on a teammate"), Tone::Gray),
            WaitingForApproval => (l.pick("等你审批", "Needs approval"), Tone::Amber),
            WaitingForSeat => (l.pick("等空位", "Waiting for a Seat"), Tone::Gray),
            Error => (l.pick("出错了", "Error"), Tone::Red),
        };
        Pill { text: text.into(), tone }
    }

    /// A subtask's status pill on the run as it stands. A subtask that waits to start with nothing
    /// holding it back (a pending one whose dependencies all succeeded, or one ready for its next
    /// attempt) says what it waits for, not 「等上游」 (D6): in a run at work, its turn (the run's
    /// concurrency cap, or its member finishing another subtask), 「排队中」; in a paused run, also
    /// once a restart interrupted it, the pause, 「已暂停」; in a run interrupted or failed, the person continuing it, 「等你继续」. In a
    /// finished run nothing starts it, so it keeps the scheduler's word. One whose member's Agent (or
    /// the lead's) is out of quota waits for that, 「等额度」; one whose member left the team, for
    /// someone to do it, 「等人接手」. One whose collaborator asked the lead waits for the lead
    /// (`RunState::waits_on_lead`), until the question is passed on to the person; so does one whose request
    /// somebody has before the person (`RunState::first_asked`).
    pub fn subtask_pill_on(&self, st: &RunState, t: &super::SubtaskView) -> Pill {
        use super::SubtaskShown;
        use janus_model::record::status::RecordStatus;
        let l = self.lang;
        let ready = |d: &String| {
            let done = |u: &super::SubtaskView| !u.critiqued || st.critiques.over(d);
            st.subtasks.iter().any(|u| &u.id == d && u.status == SubtaskShown::Succeeded && done(u))
        };
        let waiting = match t.status {
            SubtaskShown::Pending => t.deps.iter().all(ready),
            SubtaskShown::Ready => true,
            _ => false,
        };
        let pill = |text: &str| Pill { text: text.into(), tone: Tone::Gray };
        if let Some((first, kind)) = st.first_asked(t) {
            return pill(&super::asked::waits_for(first.called(l), kind, l));
        }
        match st.run.status {
            _ if t.status.is_waiting_to_start() && st.left.contains(&t.member) => {
                Pill { text: l.pick("等人接手", "Unassigned").into(), tone: Tone::Amber }
            }
            _ if t.critique.is_some() && t.status == SubtaskShown::Running => {
                Pill { text: l.pick("挑错中", "Critiquing").into(), tone: Tone::Violet }
            }
            _ if st.waits_on_lead(t) => pill(lead_answers(l)),
            _ if !waiting => self.subtask_pill(t.status),
            Some(RecordStatus::Running) if st.run.paused => pill(l.pick("已暂停", "Paused")),
            Some(RecordStatus::Interrupted) if st.run.stopped_paused => pill(l.pick("已暂停", "Paused")),
            _ if st.waits_for_quota(&t.member) => {
                Pill { text: l.pick("等额度", "Waiting for quota").into(), tone: Tone::Amber }
            }
            Some(RecordStatus::Running) if t.status == SubtaskShown::Pending => pill(l.pick("排队中", "Queued")),
            Some(RecordStatus::Interrupted | RecordStatus::Failed) => {
                pill(l.pick("等你继续", "Waiting for you to resume"))
            }
            _ => self.subtask_pill(t.status),
        }
    }

    /// Each subtask's and attempt's pill on a copy of the state the view sends (`subtask_pill_on`),
    /// and which attempt a subtask tried more than once is on.
    pub fn pills(&self, st: &mut RunState) {
        let pills: Vec<Pill> = st.subtasks.iter().map(|t| self.subtask_pill_on(st, t)).collect();
        for (t, pill) in st.subtasks.iter_mut().zip(pills) {
            t.pill = Some(pill);
            t.attempt_label = self.attempt_label(t.attempts.len());
            for a in &mut t.attempts {
                a.pill = Some(self.attempt_pill(a));
            }
        }
    }

    /// What each failure in the run means for the person: the run's, each subtask's and attempt's,
    /// read from the failure's own words (`problem::agent`, then git or the network).
    pub fn problems(&self, st: &mut RunState) {
        use janus_model::record::status::RecordStatus;
        let failed = st.run.status == Some(RecordStatus::Failed);
        // One person's session is opened again just by looking at it: why its last turn failed stays until a turn
        // gets through (`RunState::on_member_status`), as for a turn of the lead's after its delivery.
        let open = match st.run.kind {
            RecordKind::Goal => st.run.status == Some(RecordStatus::Delivered),
            RecordKind::Solo(_) => st.run.status != Some(RecordStatus::Cancelled),
        };
        if (failed || open) && st.run.broke_off() {
            // One person's session ends with it: what they write next, or the Loop's next wake, opens it again.
            let context = match st.run.kind {
                _ if !failed => Some(self.lang.pick("上一轮没有成功", "The Last Turn Failed")),
                RecordKind::Goal => None,
                RecordKind::Solo(_) if st.run.still_there => Some(
                    self.lang
                        .pick("没能回到原来的会话，它还在", "Could not go back into the session; it is still there"),
                ),
                RecordKind::Solo(SoloKind::Loop) if self.loop_stopped.is_none() => {
                    Some(self.lang.pick("会话已结束，下次开工时再接上", "Session ended; it picks up at the next wake"))
                }
                RecordKind::Solo(_) => Some(self.lang.pick("会话已结束", "Session Ended")),
            };
            let failure = if st.run.cut_off { self.cut_off() } else { self.failure(&st.run.error, "") };
            st.run.problem = Some(Problem { context: context.map(Into::into), ..failure });
        }
        for t in &mut st.subtasks {
            t.problem = (!t.error.is_empty()).then(|| self.failure(&t.error, &t.member));
            for a in &mut t.attempts {
                a.problem = a.error.as_deref().filter(|e| !e.is_empty()).map(|e| self.failure(e, &t.member));
            }
        }
    }

    /// Why this record of `kind` does not go on: a goal run's lead runs on a kind of Agent that leads nothing
    /// any more.
    pub fn cannot_lead(&self, kind: RecordKind) -> Option<CannotLead> {
        if kind != RecordKind::Goal {
            return None;
        }
        let (lead, _) = self.members.iter().find(|(_, leads)| *leads)?;
        AgentKind::parse(self.kinds.get(lead)?)?.cannot_lead()
    }

    /// A turn after the delivery that a restart cut off: nothing went wrong with the Agent, and the next message
    /// goes on with it, unless its lead can lead no more.
    pub fn cut_off(&self) -> Problem {
        let l = self.lang;
        if let Some(off) = self.cannot_lead(RecordKind::Goal) {
            let what = l.pick("Janus 重启了，这一轮没做完", "Janus restarted before this turn was over");
            return Problem::new(Owner::User, what, off.text(l));
        }
        Problem::new(
            Owner::User,
            l.pick("Janus 重启了，这一轮没做完", "Janus restarted before this turn was over"),
            l.pick(
                "再发一条消息，负责人就接着做；之前交付的结果不变。",
                "Send another message and the lead goes on; what was delivered before stands.",
            ),
        )
    }

    /// Why Janus paused the run itself (its open item's data, `board::JanusPause`): each session
    /// that broke off again with nothing done (`causes`), what its error comes down to when it is
    /// a known one, their own words in the details, and 「继续」. After a restart (`interrupted`)
    /// the run goes on from where it stopped instead.
    pub fn paused_problem(&self, d: &Value) -> Problem {
        let l = self.lang;
        // Dealing with what broke off brings nothing back when its lead can lead no more.
        if truthy(&d["interrupted"])
            && let Some(off) = self.cannot_lead(RecordKind::Goal)
        {
            return Problem::new(Owner::User, l.pick("任务停下了", "The run stopped"), off.text(l));
        }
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
                let known = self.known(raw, if subtask.is_empty() { "" } else { member });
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
                    match l {
                        Lang::Zh => joined_zh(&[who, "重试时还是断了，Janus 暂停了任务"]),
                        Lang::En => format!("{who} broke off again on its retry; Janus paused the run"),
                    }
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
        p.actions.insert(0, janus_base::problem::Action { label: l.pick("继续", "Resume").into(), to: Target::Resume });
        p
    }

    /// What `raw` means, that the Agent of `member` failed with; the lead's when empty.
    pub(super) fn failure(&self, raw: &str, member: &str) -> Problem {
        self.known(raw, member).unwrap_or_else(|| Problem::failure(raw, self.lang))
    }

    /// `failure` when it is a known one. It names the Agent as Settings lists it, not the member on it.
    fn known(&self, raw: &str, member: &str) -> Option<Problem> {
        let agent = if member.is_empty() { self.leads_agent() } else { self.agent_name(member) };
        let name = match (agent.is_empty(), member.is_empty()) {
            (false, _) => agent,
            (true, true) => self.lang.pick("负责人", "The lead").into(),
            (true, false) => self.name(member),
        };
        known_failure(raw, &name, self.lang)
    }

    /// The Agent the lead is on; in a chat, its one member.
    pub(super) fn leads_agent(&self) -> String {
        self.members.iter().find(|(_, lead)| *lead).map(|(id, _)| self.agent_name(id)).unwrap_or_default()
    }

    /// What a finished consolidation of the project memory did, on its page.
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
        let n = janus_base::text::num(reference);
        Some(tr!(self.lang, "Token 用量参考值：{n}", "Token usage reference: {n}"))
    }

    /// Of a run that `waits` in the dispatch queue: what for; of one stopped there: that nobody had begun.
    pub fn queue_note(&self, waits: bool) -> String {
        let l = self.lang;
        if waits {
            l.pick(
                "同时做的任务已经到上限，前面的做完或暂停后，这个会自动开始。",
                "As many tasks as allowed are running. This one starts by itself once one ahead finishes or is paused.",
            )
        } else {
            l.pick("排队时就停下了，没有人开始做。", "It was stopped while it waited. Nobody had started.")
        }
        .into()
    }

    /// Above the run card of a run that stopped short: a restart interrupted it (`interrupted`),
    /// while the person had it `paused` or not, or it failed; either way it goes on from where it
    /// stopped.
    pub fn resume_note(&self, interrupted: bool, paused: bool) -> String {
        let l = self.lang;
        let what = if paused {
            l.pick(
                "你暂停了这个任务，之后 Janus 服务重启过。做完的保留，没做完的接着做。",
                "You paused this run, and the Janus service restarted since. Finished subtasks stay; the rest pick up where they stopped.",
            )
        } else if interrupted {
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
            PendingKind::Approval => l.pick("等你审批", "Needs approval"),
            PendingKind::Input => l.pick("等你输入", "Needs input"),
            PendingKind::Question => l.pick("等你拍板", "Your Call"),
            PendingKind::Session => l.pick("等你回话", "Waiting for You"),
            PendingKind::Quota => l.pick("额度用完了", "Out of Quota"),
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

    /// That whoever the person talks to in record `st` asks them `question`: a team's lead, or the one digital
    /// employee of a conversation, by name.
    pub(super) fn your_call(&self, st: &RunState, question: &str) -> String {
        let l = self.lang;
        if st.run.kind == RecordKind::Goal {
            return tr!(l, "负责人等你拍板：{question}", "The lead needs your call: {question}");
        }
        let name = self.name("lead");
        tr!(l, "{}：{question}", "{} needs your call: {question}", l.pick(&joined_zh(&[&name, "等你拍板"]), &name))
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
                o.title = self.your_call(st, &janus_base::text::clip(&o.question, 160));
                o.actions = self.answers(o, "", true);
            }
            PendingKind::Approval if o.approval.as_ref().is_some_and(|a| a.plan.is_some()) => {
                let who = super::subagents::titled(&who, &o.data["subagent"], l);
                o.title = tr!(l, "{who}写好了计划，等你定", "{who} has a plan for you to review");
                o.actions = self.approval_actions(o, &subtask);
            }
            PendingKind::Approval => {
                let who = super::subagents::titled(&who, &o.data["subagent"], l);
                o.title = tr!(l, "{who}等你拍板", "{who} needs your call");
                o.actions = self.approval_actions(o, &subtask);
            }
            PendingKind::Input if o.mode == Some(InputMode::Url) => {
                let who = super::subagents::titled(&who, &o.data["subagent"], l);
                o.title = tr!(l, "{who}需要你打开一个链接", "{who} needs you to open a link");
            }
            PendingKind::Input => {
                let who = super::subagents::titled(&who, &o.data["subagent"], l);
                o.title = tr!(l, "{who}需要你填一张表", "{who} needs you to fill in a form");
            }
            PendingKind::Session if let Some(stop) = o.lead_stop => {
                (o.label, o.title, o.text) = self.lead_stopped(stop, st);
            }
            PendingKind::Session => {
                o.title = tr!(l, "「{}」这一轮结束，等你回话", "{} finished its turn and is waiting for you", who)
            }
            PendingKind::Quota => self.quota_ask(o, st),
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
                    let (tool, n) =
                        (clip(&super::acts::known_as(&text(&d["tool"]), l), 80), d["repeats"].as_i64().unwrap_or(0));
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
                        "Send a message in the lead’s session, stop and take over, or keep waiting",
                    )
                    .into();
            }
            PendingKind::RunPaused => {
                let p = self.paused_problem(&o.data);
                o.title = p.title;
                o.text = p.fix;
                o.sub = if truthy(&o.data["interrupted"]) && self.cannot_lead(RecordKind::Goal).is_some() {
                    l.pick("换一个负责人重新发起", "Start a new run with another lead")
                } else if truthy(&o.data["interrupted"]) {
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
                o.title = match l {
                    Lang::Zh => joined_zh(&[&name, &zh!("等 Agent 空位 {waited}")]),
                    Lang::En => format!("{name} has waited {waited} for an agent seat"),
                };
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
                o.sub = l.pick("负责人可以重做或取消", "The lead can retry or cancel").into();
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
            // Whose it is before the person, or why it came back from them.
            let who = match &o.first {
                Some(first) => first_has_it(first, l),
                None => Returned::told(&o.returned, l),
            };
            if !who.is_empty() {
                o.sub = if o.sub.is_empty() { who } else { format!("{} · {who}", o.sub) };
            }
        }
    }

    /// An Agent out of quota: who stopped and who goes on, the Agents they can go on on, and the two
    /// likeliest answers.
    fn quota_ask(&self, o: &mut PendingFact, st: &RunState) {
        let l = self.lang;
        let Some(q) = &mut o.quota else { return };
        let name = q.agent.name.clone();
        o.title = tr!(l, "{name} 的额度用完了", "{name} is out of quota");
        let names = q.members.join(self.and());
        q.line = if st.run.kind != RecordKind::Goal {
            match l {
                Lang::Zh => joined_zh(&[&names, "停在这里，说过的话和改好的文件都在。"]),
                Lang::En => format!("{names} stopped here; what was said and the files changed stay."),
            }
        } else if o.members.iter().any(|m| m == "lead") {
            tr!(
                l,
                "负责人用的也是它，所以整个任务停在这里，改好的文件都在。",
                "The lead is on it too, so the whole run stopped here; the files changed stay."
            )
        } else {
            match l {
                Lang::Zh => joined_zh(&[&names, "停在这里，改好的文件都在。其他人不受影响，照常干活。"]),
                Lang::En => format!("{names} stopped here; the files changed stay. Everyone else keeps working."),
            }
        };
        q.note = l
            .pick(
                "充了值、换了密钥，或者额度已经恢复。从停下的地方接着做。",
                "You topped up, changed the key, or the quota is back. Work goes on from where it stopped.",
            )
            .into();
        q.go_on = tr!(l, "还用 {name} 接着做", "Stay with {name} and Go On");
        if let Some(now) = self.quota.get(&o.decision).cloned() {
            (q.choices, q.suggested, q.resets) = (now.choices, now.suggested, now.resets);
        }
        o.text = q.line.clone();
        o.sub = l
            .pick(
                "换一个 Agent 接着做，或者处理好以后还用它",
                "Go on on another Agent, or on this one once you have dealt with it",
            )
            .into();
        let answer = |label: String, help: &str, to: Option<&str>| {
            let mut body = json!({ "type": "quota", "key": o.decision });
            if let Some(to) = to {
                body["to"] = json!(to);
            }
            QuickAction {
                label,
                help: help.into(),
                prominent: to.is_some(),
                disabled: false,
                deny: false,
                body,
                kind: None,
                plan: None,
            }
        };
        let suggested = q.choices.iter().find(|c| c.agent == q.suggested);
        let swap = suggested.map(|c| answer(c.go_on.clone(), &c.line, Some(&c.agent)));
        let back = answer(tr!(l, "我处理好了，还用 {name}", "Dealt with it; stay on {name}"), &q.note, None);
        o.actions = swap.into_iter().chain([back]).collect();
    }

    /// An approval's options as answers, in the agent's order. The suggested one is the first
    /// "allow once", or the first "deny" when the agent says refusing is its default (AIR's
    /// `defaultToNo`); an "always" option never is. The first "deny" is also the plain refusal.
    /// While the request holds characters that do not show, "always allow" cannot be picked.
    fn approval_actions(&self, o: &PendingFact, subtask: &str) -> Vec<QuickAction> {
        let l = self.lang;
        let (deny_first, hidden) = o.approval.as_ref().map_or((false, false), |a| (a.deny_first, a.hidden));
        let suggested = if deny_first { PermissionKind::RejectOnce } else { PermissionKind::AllowOnce };
        let options = permission::offered(&o.options, l);
        let first = options.iter().position(|p| p.kind == Some(suggested));
        let deny = options.iter().position(|p| p.kind == Some(PermissionKind::RejectOnce));
        options
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let body = json!({
                    "type": "approve", "key": o.decision, "subtask": subtask, "member": o.who,
                    "allow": p.allows(),
                    "option": if p.id.is_empty() { Value::Null } else { json!(p.id) }, "label": p.name,
                });
                let disabled = p.disabled(hidden);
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
                    plan: p.plan,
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
                    plan: None,
                }
            })
            .collect()
    }

    fn issue_line(&self, i: &Issue) -> String {
        let (id, what, detail) = (&i.id, &i.what, super::issues::detail(i, self));
        tr!(self.lang, "{id} {what}（{detail}）", "{id} {what} ({detail})")
    }

    /// The known gaps a delivery tells of, a line each, for the text to copy.
    pub(super) fn known_gaps(&self, r: &Review) -> Vec<String> {
        r.issues.iter().filter(|i| i.known_gap()).map(|i| self.issue_line(i)).collect()
    }

    /// Each thing a delivery leaves unresolved, a line each, for the text to copy: the open issues,
    /// then what was not done.
    pub(super) fn unresolved(&self, r: &Review) -> Vec<String> {
        let l = self.lang;
        let issues = r.issues.iter().filter(|i| !i.known_gap()).map(|i| self.issue_line(i));
        let not_done = r.not_done.iter().map(|n| match (n.words(l), &n.reason) {
            (what, Some(why)) => tr!(l, "{what}（负责人的理由：{why}）", "{what} (the lead's reason: {why})"),
            (what, None) => what,
        });
        issues.chain(not_done).collect()
    }

    /// A delivery's review in words: how much it left unresolved and how many gaps it tells of, how it was critiqued, and
    /// the person's words it was merged by.
    pub fn review(&self, r: &mut Review) {
        let l = self.lang;
        r.unfinished.text = r.unfinished.words(l);
        // What the lead cancelled is listed too, and holds nothing.
        let cancelled = r.not_done.iter().filter(|n| !n.holds()).count();
        let cancelled = (cancelled > 0)
            .then(|| tr!(l, "{cancelled} 个子任务负责人取消了", "Subtasks the lead cancelled: {cancelled}"));
        let left = Some(r.unfinished.text.clone()).filter(|t| !t.is_empty());
        let left = left.map(|t| match r.settled {
            true => tr!(
                l,
                "{t}（你要求合并，不再算没完成）",
                "{t} (you asked for the merge, so it no longer counts as unfinished)"
            ),
            false => t,
        });
        let gaps = Some(words_for_gaps(r.known_gaps(), l)).filter(|t| !t.is_empty());
        r.unresolved = left.into_iter().chain(cancelled).chain(gaps).collect::<Vec<_>>().join(l.pick("、", " · "));
        if let Some(c) = &r.critique {
            let same_kind = c.same_kind.then(|| {
                l.pick(
                    "挑错的和做的是同一种 Agent",
                    "Those who critiqued it run on the same kind of Agent as those who did the work",
                )
            });
            let said = c.missing.map(|m| m.words(l)).into_iter().chain(same_kind);
            r.critique_note = said.collect::<Vec<_>>().join(l.pick("；", "; "));
        }
        if !r.asked.is_empty() {
            let said = janus_base::text::clip(&r.asked, 120);
            r.asked = tr!(l, "依据你说的：「{said}」", "Because you said: “{said}”");
        }
    }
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
