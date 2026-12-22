//! What an event says in the person's language when the log keeps no words for it: the run's
//! lists, the inbox, the lead's board and the steward's messages read it the same way.

use crate::json::text;
use crate::pending::Approval;
use crate::record::Actor;
use crate::record::crew::CrewChanged;
use crate::record::events::EventKind;
use crate::record::log::Event;
use crate::record::quota::{Moved, RanOut, Settled};
use crate::record::status::{AfterRestart, RecordFailure};
use crate::session::withdrawal::Withdrawal;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use serde::Deserialize;
use serde_json::Value;

/// What an event says in `l`, for the kinds whose words are worked out from their data rather
/// than kept in the log: a request to approve or to fill in, an attempt or a run that failed or a
/// restart interrupted, a run or a chat the person renamed, an Agent out of quota. Any other event says its own text.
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
            tr!(l, "拉人进来，{lead} 当负责人", "Others brought in; {lead} leads")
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
        EventKind::RunInterrupted => match AfterRestart::of(d) {
            Some(after @ AfterRestart::JanusPaused) => after.text(l, &AfterRestart::causes(d, l)),
            Some(after) => after.text(l, &text(&d["error"])),
            None => e.text.clone(),
        },
        EventKind::QuotaRanOut => RanOut::deserialize(d).map_or_else(|_| e.text.clone(), |q| q.text(l)),
        EventKind::QuotaSettled => Settled::deserialize(d).map_or_else(|_| e.text.clone(), |q| q.text(l)),
        EventKind::SessionMoved => Moved::deserialize(d).map_or_else(|_| e.text.clone(), |m| m.text(l)),
        EventKind::DecisionWithdrawn => match d["reason"].as_str().and_then(Withdrawal::parse) {
            Some(why) => why.text(l).to_string(),
            None => e.text.clone(),
        },
        _ => e.text.clone(),
    }
}
