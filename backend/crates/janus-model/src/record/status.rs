//! Where a record (a goal run or a Solo) stands, why one failed, who asked for a goal run and
//! where one of its attempts stands: stored and sent as the
//! snake_case strings the database, the events and the app use, each written once in its
//! `wire_enum!`. The allowed moves are stated once, in `can_transition_to`; a call that does not
//! fit is a bug in the caller.

use crate::record::Actor;
use crate::record::events::EventKind;
use crate::record::log::{Ev, ev};
use janus_base::lang::Lang;
use janus_base::text::{Joined, joined_zh, listed};
use janus_base::tr;
use janus_base::wire_enum;
use serde::{Deserialize, Serialize};

wire_enum! {
    /// The lifecycle of one record, a goal run or a Solo, as `runs.status`, `solos.status` and
    /// the app's lists see it.
    ///
    /// `paused` and `cancelled` are not separate values: a paused Run keeps `Running` (running
    /// attempts finish), and cancelling sets `Cancelled`.
    #[derive(Default)]
    pub enum RecordStatus {
        /// Waiting in the dispatch queue for a free slot (`janus_runs::queue`): nothing of it
        /// has started, no worktree, no members snapshot, no session.
        Queued = "queued",
        /// Created, the lead's goal session is starting.
        #[default]
        Starting = "starting",
        Running = "running",
        /// Delivered: what the person asks next goes on in its conversation.
        Delivered = "delivered",
        Cancelled = "cancelled",
        Failed = "failed",
        /// The orchestrator restarted while the Run was unfinished.
        Interrupted = "interrupted",
    }
}

wire_enum! {
    /// What quitting Janus would cut off that the person is asked about first, as `GET /api/meta`
    /// tells the apps (`quitCutsOff`); the later one stands when both are there.
    #[derive(PartialOrd, Ord)]
    pub enum CutOff {
        /// Only consolidations of a project memory the person started.
        Consolidation = "consolidation",
        /// Work: a goal, a chat, a Loop.
        Work = "work",
    }
}

impl RecordStatus {
    /// The statuses of the runs that may ask the person something: the ones the inbox reads, and
    /// the other runs whose asks the steward's conversation is told of. A queued run asks nothing until it has waited long.
    pub const ASKING: [RecordStatus; 6] = [
        RecordStatus::Queued,
        RecordStatus::Starting,
        RecordStatus::Running,
        RecordStatus::Delivered,
        RecordStatus::Interrupted,
        RecordStatus::Failed,
    ];

    /// Work can still start or is in progress: the states in which a run's sessions may still
    /// write, so its data cannot be deleted out from under them.
    pub fn is_active(self) -> bool {
        matches!(self, RecordStatus::Starting | RecordStatus::Running)
    }

    /// Whether a pause the person set still holds once the run is in this status. A pause only
    /// keeps new work from starting, so it ends when the run leaves starting and running
    /// (delivered, failed, cancelled, interrupted), and a run that goes on afterwards (a message
    /// after its delivery, a continue) is not paused. The service's memory (`Own::take_status`),
    /// the run's view (`RunInfo::move_to`) and the restart (`goes_on_after_restart`, which reads
    /// the view) all follow this one rule.
    pub fn holds_pause(self) -> bool {
        self.is_active()
    }

    /// Whether the Run may move from `self` to `to`. Repeating a state is always allowed: the
    /// scheduling loop recomputes the status on every pass.
    pub fn can_transition_to(self, to: RecordStatus) -> bool {
        use RecordStatus::*;
        if self == to {
            return true;
        }
        matches!(
            (self, to),
            // A queued run starts, is cancelled, or cannot start (its project is gone).
            (Queued, Starting | Cancelled | Failed)
                // One that never got set up goes back on the queue: the service stopped while it
                // was being set up, or it could not start and the person continues it.
                | (Starting | Failed, Queued)
                | (Starting, Running | Delivered | Failed | Cancelled | Interrupted)
                | (Running, Delivered | Failed | Cancelled | Interrupted)
                | (Delivered, Running | Failed | Cancelled | Interrupted)
                // Resuming rebuilds the run from its event log; the new driver starts running.
                | (Failed, Running)
                | (Interrupted, Running)
                // A conversation opened again whose session could not open fails as it was.
                | (Interrupted, Failed)
        )
    }
}

wire_enum! {
    /// A person's action claimed by its `commandId`, as the `commands` table records it.
    pub enum CommandState {
        /// Claimed; the action is being carried out.
        Running = "running",
        /// The action took effect.
        Done = "done",
        /// The service stopped while the action was running: whether it took effect is not known.
        Interrupted = "interrupted",
    }
}

wire_enum! {
    /// Why a run or a Solo failed (`run.failed`'s `reason`), so each reader words it in their
    /// language.
    pub enum RecordFailure {
        /// It left the queue and could not start.
        NotStarted = "not_started",
        /// The lead's goal stopped on an error.
        Failed = "failed",
        /// A conversation's session ended (a chat, a Loop's session): the next message reopens it. A team's
        /// lead's after its delivery reads the same, the run staying delivered (`LeadNext::Person`).
        SessionEnded = "session_ended",
        /// A conversation's session could not be gone back into, for now: it is still there, and the next
        /// message tries again.
        NotReopened = "not_reopened",
    }
}

impl RecordFailure {
    /// The record failing for this reason with `error` (`run.failed`): the reason is kept apart,
    /// so each reader words it in their own language (`text`); the event's text is the log's.
    pub fn event(self, error: &str) -> Ev {
        ev(EventKind::RunFailed, Actor::Janus, self.text(Lang::Zh, error))
            .data(serde_json::json!({ "error": error, "reason": self }))
    }

    /// The reason of a `run.failed` event's data; a failure that names none is the plain one.
    pub fn of(d: &serde_json::Value) -> RecordFailure {
        d["reason"].as_str().and_then(RecordFailure::parse).unwrap_or(RecordFailure::Failed)
    }

    /// The failure in `lang`, with the error that caused it.
    pub fn text(self, lang: Lang, error: &str) -> String {
        match (self, lang) {
            (RecordFailure::NotStarted, Lang::Zh) => format!("任务没能开始：{error}"),
            (RecordFailure::NotStarted, Lang::En) => format!("The run could not start: {error}"),
            (RecordFailure::Failed, Lang::Zh) => format!("任务失败：{error}"),
            (RecordFailure::Failed, Lang::En) => format!("The run failed: {error}"),
            (RecordFailure::SessionEnded, Lang::Zh) => format!("对话的会话结束了：{error}。再发一条消息会重新打开会话"),
            (RecordFailure::SessionEnded, Lang::En) => {
                format!("The conversation's session ended: {error}. Sending another message opens it again")
            }
            (RecordFailure::NotReopened, Lang::Zh) => {
                format!("这次没能回到原来的会话：{error}。会话还在，再发一条消息会再试")
            }
            (RecordFailure::NotReopened, Lang::En) => format!(
                "Could not go back into the session this time: {error}. It is still there; sending another message tries again"
            ),
        }
    }
}

wire_enum! {
    /// What a restart leaves an unfinished run to (`run.interrupted`'s `data.after`), and a turn after its
    /// delivery (`lead.failed`'s: `Person`, or `LeadCannot`).
    pub enum AfterRestart {
        /// A goal: it continues by itself once the service listens.
        GoesOn = "goes_on",
        /// The person paused it before the restart: it waits for them.
        Paused = "paused",
        /// Janus paused it before the restart, because sessions it reopened broke off again with
        /// nothing done (`data.causes`): it waits for the person to deal with that.
        JanusPaused = "janus_paused",
        /// It continued by itself after the last restart and no agent did anything before this
        /// one: it waits for the person.
        NoProgress = "no_progress",
        /// Its lead is on an Agent that leads nothing any more (`data.cannotLead`): it does not go on.
        LeadCannot = "lead_cannot",
        /// A chat, a Loop's session, a consolidation, or a run that could not be continued: the
        /// next message or wake opens it, or the person continues it.
        Person = "person",
    }
}

/// Why a goal run does not go on though it could: its lead runs on a kind of Agent that leads nothing
/// any more. Kept with the event that says so, as it was then.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CannotLead {
    /// What the lead's Agent is, by name.
    pub kind: String,
    /// The kinds that can lead instead, by name.
    pub instead: Vec<String>,
}

impl CannotLead {
    /// `text` in a few words, where the run's page says the rest.
    pub fn briefly(&self, lang: Lang) -> String {
        let kind = &self.kind;
        tr!(lang, "{kind} 不能再担任负责人，这个任务只能看", "{kind} can no longer lead, so this run is read-only")
    }

    pub fn text(&self, lang: Lang) -> String {
        let (kind, instead) = (&self.kind, listed(&self.instead, lang, Joined::Or));
        let why = joined_zh(&["这个任务的负责人用的是", kind, "，", kind, "不能再担任负责人"]);
        let how = joined_zh(&["要接着做，用", &instead, "当负责人重新发起"]);
        tr!(
            lang,
            "{why}，所以不能接着做。已有的改动和记录都在；{how}",
            "This run's lead is on {kind}, which can no longer lead, so the run can't go on. Its changes and history are kept; to carry on, start a new run led by {instead}"
        )
    }
}

impl AfterRestart {
    /// What a `run.interrupted` or `lead.failed` event's data says a restart left the run to; none for a
    /// session that failed by itself.
    pub fn of(d: &serde_json::Value) -> Option<AfterRestart> {
        d["after"].as_str().and_then(AfterRestart::parse)
    }

    /// Whether `run.interrupted` with data `d` found the run paused by the person: it stays the
    /// pause they made, and asks nothing of them.
    pub fn keeps_pause(d: &serde_json::Value) -> bool {
        AfterRestart::of(d) == Some(AfterRestart::Paused)
    }

    /// The sessions Janus had paused the run for, from a `run.interrupted` event's data
    /// (`causes`), in `lang`: 「T1：…；负责人：…」.
    pub fn causes(d: &serde_json::Value, lang: Lang) -> String {
        let s = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
        d["causes"]
            .as_array()
            .map(|causes| {
                causes
                    .iter()
                    .map(|c| {
                        let who = match s(&c["subtask"]) {
                            t if t.is_empty() => lang.pick("负责人", "the lead").to_string(),
                            t => t,
                        };
                        let error = janus_base::text::clip(&s(&c["error"]), 80);
                        format!("{who}{}{error}", lang.pick("：", ": "))
                    })
                    .collect::<Vec<_>>()
                    .join(lang.pick("；", "; "))
            })
            .unwrap_or_default()
    }

    /// `text` of a `run.interrupted` or `lead.failed` event with data `d`, with what it says of why; none for
    /// a session that failed by itself.
    pub fn said(d: &serde_json::Value, lang: Lang) -> Option<String> {
        let after = AfterRestart::of(d)?;
        let why = match after {
            AfterRestart::JanusPaused => AfterRestart::causes(d, lang),
            AfterRestart::LeadCannot => {
                CannotLead::deserialize(&d["cannotLead"]).map(|c| c.text(lang)).unwrap_or_default()
            }
            _ => d["error"].as_str().unwrap_or_default().to_string(),
        };
        Some(after.text(lang, &why))
    }

    /// Why the run stopped, in `lang`: what the restart left it to, or that it could not go on
    /// by itself (`error`, when there is one). For `JanusPaused`, `error` is why Janus had paused
    /// it (`causes`), for `LeadCannot` who cannot lead it (`CannotLead::text`).
    pub fn text(self, lang: Lang, error: &str) -> String {
        if !error.is_empty() && !matches!(self, AfterRestart::JanusPaused | AfterRestart::LeadCannot) {
            return match lang {
                Lang::Zh => format!("服务重启后没能自动继续：{error}。可以从中断处继续"),
                Lang::En => format!(
                    "It could not go on by itself after Janus restarted: {error}. It can resume where it stopped"
                ),
            };
        }
        let (zh, en): (String, String) = match self {
            AfterRestart::GoesOn => {
                ("服务启动后自动从中断处继续".into(), "It goes on where it stopped once Janus is up".into())
            }
            AfterRestart::Paused => (
                "重启前你暂停了任务，等你从中断处继续".into(),
                "You paused it before the restart; it waits for you to resume it".into(),
            ),
            AfterRestart::JanusPaused => (
                format!("重启前 Janus 暂停了任务，会话重新打开后还是断了（{error}），处理好后从中断处继续"),
                format!(
                    "Before that, Janus had paused the run because sessions broke off again after they were reopened ({error}); deal with that, then resume it where it stopped"
                ),
            ),
            AfterRestart::NoProgress => (
                "上次重启后自动继续，还没有任何进展又中断了，等你决定是否继续".into(),
                "It went on by itself after the last restart and stopped again before any progress; it waits for you to decide".into(),
            ),
            AfterRestart::LeadCannot => (error.into(), error.into()),
            AfterRestart::Person => (
                "可以从中断处继续，或者直接给某个 Agent 发消息".into(),
                "It can resume where it stopped, or you can message one of its agents".into(),
            ),
        };
        match lang {
            Lang::Zh => format!("编排器重启，进行中的 Agent 会话已关闭。{zh}"),
            Lang::En => format!("Janus restarted and closed the agent sessions at work. {en}"),
        }
    }
}

wire_enum! {
    /// Who asked for a goal run (`runs.origin`) or started a Solo (`solos.origin`): the person,
    /// a Loop that dispatched a goal (then `runs.loop_id` names the Loop), the steward,
    /// handing off what the person asked of it to a project or a chat (then
    /// `steward_dispatches.run_id` names the run or the chat), or a chat whose digital employee
    /// dispatches (then `chat_id` names the chat).
    #[derive(Default)]
    pub enum RunOrigin {
        #[default]
        User = "user",
        Loop = "loop",
        Steward = "steward",
        Chat = "chat",
    }
}

wire_enum! {
    /// One ACP attempt, as the `attempts` table records it.
    #[derive(Default)]
    pub enum AttemptStatus {
        #[default]
        Starting = "starting",
        Running = "running",
        Succeeded = "succeeded",
        Failed = "failed",
        Cancelled = "cancelled",
        /// The orchestrator restarted while the attempt was open.
        Interrupted = "interrupted",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_run_is_worded_from_its_reason() {
        let d = serde_json::json!({ "reason": "session_ended", "error": "进程退出" });
        assert_eq!(RecordFailure::of(&d), RecordFailure::SessionEnded);
        assert_eq!(
            RecordFailure::of(&d).text(Lang::Zh, "进程退出"),
            "对话的会话结束了：进程退出。再发一条消息会重新打开会话"
        );
        assert_eq!(RecordFailure::NotStarted.text(Lang::En, "no project"), "The run could not start: no project");
        // One that names no reason, or one Janus does not know, is the plain failure.
        assert_eq!(RecordFailure::of(&serde_json::json!({ "error": "x" })), RecordFailure::Failed);
        assert_eq!(RecordFailure::of(&serde_json::json!({ "reason": "odd" })), RecordFailure::Failed);
    }

    /// Why a restart stopped a run, in either language, as `run.interrupted` and the inbox say it.
    #[test]
    fn an_interrupted_run_is_worded_from_what_the_restart_left_it_to() {
        let paused = AfterRestart::of(&serde_json::json!({ "after": "paused" })).unwrap();
        assert_eq!(
            paused.text(Lang::Zh, ""),
            "编排器重启，进行中的 Agent 会话已关闭。重启前你暂停了任务，等你从中断处继续"
        );
        assert_eq!(
            AfterRestart::Person.text(Lang::Zh, "项目已删除"),
            "服务重启后没能自动继续：项目已删除。可以从中断处继续"
        );
        assert!(AfterRestart::GoesOn.text(Lang::En, "").starts_with("Janus restarted and closed"));
        // Janus's own pause says which sessions broke off, not that the person paused it (D8).
        let d = serde_json::json!({ "after": "janus_paused", "causes": [
            { "member": "m1", "subtask": "T1", "error": "429" }, { "member": "lead", "error": "exit 1" }
        ] });
        let causes = AfterRestart::causes(&d, Lang::Zh);
        assert_eq!(causes, "T1：429；负责人：exit 1");
        let said = AfterRestart::of(&d).unwrap().text(Lang::Zh, &causes);
        assert!(said.contains("重启前 Janus 暂停了任务") && said.contains("T1：429"), "{said}");
        assert_eq!(AfterRestart::of(&serde_json::json!({ "after": "odd" })), None);
    }

    #[test]
    fn every_state_keeps_its_wire_name() {
        for (s, name) in [
            (RecordStatus::Queued, "queued"),
            (RecordStatus::Starting, "starting"),
            (RecordStatus::Running, "running"),
            (RecordStatus::Delivered, "delivered"),
            (RecordStatus::Cancelled, "cancelled"),
            (RecordStatus::Failed, "failed"),
            (RecordStatus::Interrupted, "interrupted"),
        ] {
            assert_eq!(s.as_str(), name);
            assert_eq!(serde_json::to_string(&s).unwrap(), format!("\"{name}\""));
            assert_eq!(serde_json::from_str::<RecordStatus>(&format!("\"{name}\"")).unwrap(), s);
        }
    }

    #[test]
    fn run_states_only_move_where_the_lifecycle_allows() {
        assert!(RecordStatus::Starting.can_transition_to(RecordStatus::Running));
        assert!(RecordStatus::Queued.can_transition_to(RecordStatus::Starting));
        assert!(!RecordStatus::Queued.can_transition_to(RecordStatus::Running), "a queued run goes through starting");
        assert!(!RecordStatus::Queued.is_active(), "nothing of a queued run is working yet");
        assert!(RecordStatus::Running.can_transition_to(RecordStatus::Delivered));
        assert!(RecordStatus::Delivered.can_transition_to(RecordStatus::Running), "a retry reopens delivery");
        assert!(!RecordStatus::Cancelled.can_transition_to(RecordStatus::Running));
        assert!(RecordStatus::Running.can_transition_to(RecordStatus::Running));
        // Only these states still have work that could write to the run.
        assert!(RecordStatus::Starting.is_active() && RecordStatus::Running.is_active());
        assert!(
            ![RecordStatus::Delivered, RecordStatus::Cancelled, RecordStatus::Failed, RecordStatus::Interrupted,]
                .iter()
                .any(|s| s.is_active())
        );
    }
}
