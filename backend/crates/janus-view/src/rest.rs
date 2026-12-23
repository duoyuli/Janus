//! Where the lead stands once its turn is over: it waits for its collaborators, Janus goes on by
//! itself (a critique, the delivery, the lead's next turn), or nothing goes on until the person
//! acts. Only the last asks for them, and it says where the run stopped and what they can do. The
//! rule is read off the run's state after each event, so everything that asks the person (the run
//! page, the inbox, the sidebar, notifications, the steward) goes by it, for old logs too.

use super::sessions::member_key;
use super::state::{Request, RequestKind, RunState};
use super::{SubtaskShown, Words, turn_over};
use janus_base::tr;
use janus_model::pending::LeadStop;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::{Actor, RecordKind};
use janus_model::session::status::{MemberStatus, StatusNote};
use serde_json::{Value, json};

/// The most subtasks named in one line; the rest are counted.
const NAMED: usize = 6;

/// What happens next while the lead is out of its turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum LeadRest {
    /// These subtasks are at work or start by themselves; Janus wakes the lead or delivers after.
    Collaborators(Vec<String>),
    /// No subtask is left, and the lead's report is Janus's to have critiqued and deliver.
    Report,
    /// Nothing goes on before the person acts.
    Person(LeadStop),
}

impl LeadRest {
    /// What the lead is doing meanwhile, as its row and its pill say it.
    pub(super) fn phase(&self) -> MemberStatus {
        match self {
            LeadRest::Collaborators(_) => MemberStatus::WaitingForMember,
            LeadRest::Report => MemberStatus::Coordinating,
            LeadRest::Person(_) => MemberStatus::WaitingForInput,
        }
    }
}

impl RunState {
    /// Where the lead of a goal run at work stands; none while it is in a turn, and none once the
    /// run is delivered or over (the delivery's review, or the run's own entry, says it then).
    // @project-doc docs/domains/20261031-goal_mode.md#lead_rest
    pub(super) fn lead_rest(&self) -> Option<LeadRest> {
        let turn = self.lead_turn();
        if self.run.kind != RecordKind::Goal || !self.run.status.is_some_and(|s| s.is_active()) || !turn.idle {
            return None;
        }
        if turn.person {
            return Some(LeadRest::Person(LeadStop::Held));
        }
        let left = self.left_to_do();
        // A pause of the person's lets what is at work finish and starts nothing more; one of
        // Janus's asks with an item of its own (`PendingKind::RunPaused`).
        let paused = self.run.paused && !self.run.paused_by_janus;
        Some(if left.is_empty() {
            // Its goal ended, or a later round is on: Janus delivers it without being told.
            match self.lead_reported || self.result().is_some() {
                true => LeadRest::Report,
                false => LeadRest::Person(LeadStop::Idle),
            }
        } else if paused && !self.subtasks.iter().any(|t| t.status.is_busy()) {
            LeadRest::Person(LeadStop::Paused)
        } else {
            LeadRest::Collaborators(left)
        })
    }

    /// The subtasks at work or still to start by themselves, in board order: not one whose
    /// dependency failed, nor one whose member left the team.
    fn left_to_do(&self) -> Vec<String> {
        self.subtasks
            .iter()
            .filter(|t| !t.status.is_ended() && t.status != SubtaskShown::Blocked && !self.left.contains(&t.member))
            .map(|t| t.id.clone())
            .collect()
    }

    /// Why the run needs the person to go on, when its lead stopped for them.
    pub(super) fn lead_stop(&self) -> Option<LeadStop> {
        match self.lead_rest() {
            Some(LeadRest::Person(stop)) => Some(stop),
            _ => None,
        }
    }

    /// The lead's item on the person's list follows where it stands after `e`, and `e` ending its
    /// turn is remembered with what the lead waited for then.
    pub(super) fn follow_lead(&mut self, e: &Event, d: &Value) {
        let rest = self.lead_rest();
        let asks = matches!(rest, Some(LeadRest::Person(_)));
        let listed = self.inbox.iter().any(Request::is_leads_turn);
        if listed && !asks {
            self.inbox.retain(|r| !r.is_leads_turn());
        } else if asks && !listed {
            self.inbox.push(Request {
                kind: RequestKind::Session,
                key: String::new(),
                seq: e.seq,
                ts: e.ts,
                subtask: None,
                member: Some(Actor::Lead.as_str().into()),
                d: json!({}),
                session: Some(member_key(Actor::Lead.as_str())),
            });
        }
        if e.kind() == EventKind::MemberStatus
            && e.actor() == Actor::Lead
            && turn_over(d)
            && let Some(rest) = rest
        {
            self.lead_rests.insert(e.seq, rest);
        }
    }
}

impl Words {
    /// What the lead's own status `e` says in its conversation: what it waited for when that turn
    /// ended, where Janus's note alone would say it waits for the person or that the goal is done.
    pub(super) fn lead_said(&self, e: &Event, st: &RunState) -> String {
        let note = e.data.as_ref().and_then(|d| d["note"].as_str()).and_then(StatusNote::parse);
        match (st.lead_rests.get(&e.seq), note) {
            (Some(rest @ LeadRest::Collaborators(_)), _)
            | (Some(rest @ LeadRest::Report), Some(StatusNote::TurnOver)) => self.lead_rests(rest),
            _ => janus_model::record::said::said(e, self.lang),
        }
    }

    /// What the lead waits for now, in a line; empty when that is the person, whose item says it.
    pub(super) fn lead_rests(&self, rest: &LeadRest) -> String {
        match rest {
            LeadRest::Collaborators(left) => tr!(
                self.lang,
                "这一轮已结束，在等协作者：{}",
                "This turn is over; waiting for collaborators: {}",
                self.some_of(left)
            ),
            LeadRest::Report => StatusNote::ReportReady.text(self.lang, 0),
            LeadRest::Person(_) => String::new(),
        }
    }

    /// Why the lead stopped for the person, where the run stands and what they can do: a badge, a
    /// title and a text.
    pub(super) fn lead_stopped(&self, stop: LeadStop, st: &RunState) -> (String, String, String) {
        let l = self.lang;
        let go_on = l.pick("等你继续", "Waiting for you to resume");
        match stop {
            LeadStop::Held => (
                l.pick("等你回话", "Waiting for You").into(),
                l.pick("你接管了负责人，它在等你的消息", "You took over the lead, and it waits for your message").into(),
                l.pick(
                    "发消息告诉它接下来做什么，或者在它的对话里点「交还托管」，让它自己接着做。",
                    "Send it a message saying what to do next, or click Hand Back in its conversation to let it go on by itself.",
                )
                .into(),
            ),
            LeadStop::Paused => {
                let left = st.left_to_do();
                let (n, which) = (left.len(), self.some_of(&left));
                (
                    go_on.into(),
                    tr!(
                        l,
                        "任务暂停着，还有 {n} 个子任务没做：{which}",
                        "The run is paused with subtasks left to do ({n}): {which}"
                    ),
                    l.pick(
                        "你暂停了这个任务，正在做的已经做完。在任务页点「继续」，剩下的会接着做。",
                        "You paused this run, and what was at work is done. Click Resume on the run's page to go on with the rest.",
                    )
                    .into(),
                )
            }
            LeadStop::Idle => (
                go_on.into(),
                l.pick("负责人停下来了，现在没有人在做事", "The lead stopped, and nobody is at work now").into(),
                format!(
                    "{}{}",
                    self.board_so_far(st),
                    l.pick(
                        "在对话里告诉负责人接下来做什么，它会接着做。",
                        " Tell the lead in its conversation what to do next, and it goes on.",
                    )
                ),
            ),
        }
    }

    /// Where the board stands with nobody at work, as a sentence: how many subtasks ended which way.
    fn board_so_far(&self, st: &RunState) -> String {
        let l = self.lang;
        if st.subtasks.is_empty() {
            return l.pick("还没有派出子任务。", "No subtask has been handed out yet.").into();
        }
        let count = |of: &dyn Fn(SubtaskShown) -> bool| st.subtasks.iter().filter(|t| of(t.status)).count();
        let groups = [
            (count(&|s| s == SubtaskShown::Succeeded), l.pick("完成", "done")),
            (count(&|s| s == SubtaskShown::Failed), l.pick("失败", "failed")),
            (
                count(&|s| matches!(s, SubtaskShown::Cancelled | SubtaskShown::SkippedByDecision)),
                l.pick("取消", "cancelled"),
            ),
            (count(&|s| !s.is_ended()), l.pick("不能开始", "unable to start")),
        ];
        let counts: Vec<String> =
            groups.iter().filter(|(n, _)| *n > 0).map(|(n, what)| tr!(l, "{what} {n} 个", "{n} {what}")).collect();
        let counts = counts.join(l.pick("，", ", "));
        tr!(l, "子任务{counts}，结果还没有交付。", "Subtasks: {counts}; the result is not delivered yet.")
    }

    /// `ids` in a row, the first few by name and the rest as a number.
    fn some_of(&self, ids: &[String]) -> String {
        let named = ids[..ids.len().min(NAMED)].join(self.and());
        match ids.len().saturating_sub(NAMED) {
            0 => named,
            _ => tr!(self.lang, "{named} 等 {} 个", "{named} and others ({} in all)", ids.len()),
        }
    }
}
