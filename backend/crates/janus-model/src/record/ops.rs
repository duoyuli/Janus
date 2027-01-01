//! What the person may do to a whole record (a goal run or a Solo): pause or go on, stop, start a
//! queued run now, continue where it stopped, put a temporary chat in a project, bring
//! others into it, delete; and how a refusal reads. Each kind
//! states which it allows now, and why not: a goal run in `crate::run::ops`, a Solo in
//! `crate::solo::ops`; whoever holds a record asks the rule of the kind it is (`super::facts`). The
//! same answer carries the action out and goes to the clients,
//! which show each action's answer from the record's view (`RecordView::actions`) instead of
//! judging its state themselves. Here is only what both kinds share.

use super::status::RecordStatus;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use serde::Serialize;
use std::collections::BTreeMap;

wire_enum! {
    /// An action on the whole record, by the `type` its request names (`delete` is
    /// `DELETE /api/runs/{id}`).
    pub enum RecordOp {
        Pause = "pause",
        Resume = "resume",
        Cancel = "cancel",
        Start = "start",
        ResumeRun = "resumeRun",
        Delete = "delete",
        /// Put a temporary chat in a project.
        Project = "project",
        /// Bring others into a chat, which goes on as a goal run, or change a goal run's team.
        Crew = "crew",
    }
}

/// One reason an action cannot be done now, in the words of the kind whose rule gave it.
pub trait Reason: std::fmt::Debug + Send + Sync + 'static {
    /// The record's state refuses it (409), not the request (400).
    fn conflict(&self) -> bool;
    fn text(&self, lang: Lang) -> String;
    /// What the person can do about it, when that is not what its kind of refusal says of itself.
    fn fix(&self, _lang: Lang) -> &'static str {
        ""
    }
}

/// Why an action cannot be done now, as the service refuses it (the error a rule's refusal
/// travels in) and the clients read it.
#[derive(Debug)]
pub struct Why(Box<dyn Reason>);

impl Why {
    pub fn conflict(&self) -> bool {
        self.0.conflict()
    }

    pub fn text(&self, lang: Lang) -> String {
        self.0.text(lang)
    }

    pub fn fix(&self, lang: Lang) -> &'static str {
        self.0.fix(lang)
    }
}

impl<R: Reason> From<R> for Why {
    fn from(reason: R) -> Why {
        Why(Box::new(reason))
    }
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text(Lang::Zh))
    }
}

impl std::error::Error for Why {}

/// The reasons a goal run and a Solo both give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Common {
    /// Not live, and stopped short (interrupted, failed).
    Stopped,
    /// Not live, and not stopped short: nobody waits for the action.
    NotGoing,
    /// Stopping, pausing or going on needs it at work.
    NotActive(RecordOp, RecordStatus),
    /// It is at work: there is nothing to continue.
    Live,
    /// The view is at a replayed position.
    Replaying,
}

impl Common {
    /// Nothing is in the service to take the action of one that is not live and ended `status`,
    /// and nobody waits for it.
    pub fn not_going(status: RecordStatus) -> Common {
        if matches!(status, RecordStatus::Interrupted | RecordStatus::Failed) {
            Common::Stopped
        } else {
            Common::NotGoing
        }
    }
}

impl Reason for Common {
    fn conflict(&self) -> bool {
        matches!(self, Common::Stopped | Common::NotGoing | Common::Live)
    }

    fn text(&self, lang: Lang) -> String {
        let l = lang;
        match self {
            Common::Stopped => l
                .pick(
                    "这个任务已经中断：先点「从中断处继续」，或者给某个 Agent 发消息",
                    "This run was interrupted: choose Resume first, or send an Agent a message",
                )
                .into(),
            Common::NotGoing => l
                .pick(
                    "这个任务已经不在进行，没有人在等这个操作：要补充什么，直接给某个 Agent 发消息",
                    "This run is no longer at work and nothing waits for this: to add something, send an Agent a message",
                )
                .into(),
            Common::NotActive(op, status) => {
                let (zh, en) = match op {
                    RecordOp::Pause => ("暂停", "paused"),
                    RecordOp::Resume => ("继续", "resumed"),
                    _ => ("停止", "stopped"),
                };
                tr!(l, "任务现在是「{status}」，不能{zh}", "This run is {status} and cannot be {en}")
            }
            Common::Live => l
                .pick("这个任务正在进行，不需要从中断处继续", "This run is at work; there is nothing to resume")
                .into(),
            Common::Replaying => {
                l.pick("这是回放的位置，回到实时再操作", "This is a replayed position; go back to live to act").into()
            }
        }
    }
}

/// One action's answer as the clients read it.
#[derive(Clone, Debug, Serialize)]
pub struct OpAnswer {
    pub ok: bool,
    /// Why not, in the client's language.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl OpAnswer {
    /// What the rule answered, why not in `lang`.
    pub fn of(r: Result<(), Why>, lang: Lang) -> OpAnswer {
        OpAnswer { ok: r.is_ok(), why: r.err().map(|w| w.text(lang)) }
    }
}

/// Every action's answer by `RecordOp`, as `allowed` (the rule of the record's kind) gives it; at
/// a replayed position none can be done.
pub fn answers(
    allowed: impl Fn(RecordOp) -> Result<(), Why>,
    replaying: bool,
    lang: Lang,
) -> BTreeMap<&'static str, OpAnswer> {
    RecordOp::ALL
        .iter()
        .map(|&op| {
            let r = if replaying { Err(Common::Replaying.into()) } else { allowed(op) };
            (op.as_str(), OpAnswer::of(r, lang))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_says_which_action_it_refuses_and_reads_in_chinese_by_default() {
        let paused = Common::NotActive(RecordOp::Pause, RecordStatus::Failed);
        assert!(paused.text(Lang::En).ends_with("and cannot be paused"), "{}", paused.text(Lang::En));
        assert!(Common::NotActive(RecordOp::Cancel, RecordStatus::Failed).text(Lang::Zh).ends_with("不能停止"));
        let why = Why::from(Common::Replaying);
        assert_eq!(why.to_string(), Common::Replaying.text(Lang::Zh));
    }

    #[test]
    fn a_replayed_position_allows_nothing_and_says_why_in_the_clients_language() {
        let a = answers(|_| Ok(()), true, Lang::En);
        assert!(a.values().all(|x| !x.ok));
        assert!(a["pause"].why.as_deref().unwrap().contains("replayed"));
        let a = answers(|op| if op == RecordOp::Pause { Err(Common::Stopped.into()) } else { Ok(()) }, false, Lang::Zh);
        assert!(a["resumeRun"].ok);
        assert_eq!(a["pause"].why.as_deref(), Some(Common::Stopped.text(Lang::Zh).as_str()));
    }
}
