//! When a lead's goal does not settle by itself. A lead runs `/goal`, and Janus follows its
//! session until the agent reports the goal no longer active. Some agents never do: Claude Code
//! clears a goal only when its own check confirms the condition, and that check may not run (a
//! custom endpoint without the small model it uses). The lead then says it is done and stops,
//! while its goal stays "active" and the run never delivers. So once the lead's turn has
//! returned and its session has been quiet for a while with no tool running, Janus asks it
//! directly; a lead that confirms gets its goal cleared through `_session/goal`, and the run
//! goes on to delivery. A lead that is not done goes on working; after a few asks the watchdog
//! is left to tell the person.
//! A marker in the reply rather than a tool: this is a patch for an agent's own check not running,
//! and a reply without it only keeps Janus waiting (docs/decisions/20261126-lead_report_in_prose.md).

use janus_base::text::clip;
use std::time::Duration;

/// Where a session's `/goal` stands as its agent words it (`goal.status`'s `data.status`, kept as
/// the agent said it): only `active` keeps the session followed between prompts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalState<'a> {
    Active,
    Complete,
    /// Cleared, or no goal (`null`).
    Cleared,
    /// Codex's `paused`; Grok's `user_paused`, `infra_paused`, … and `budget_limited`.
    Paused(&'a str),
    /// A word this build does not know.
    Other(&'a str),
}

impl<'a> GoalState<'a> {
    pub fn of(status: Option<&'a str>) -> GoalState<'a> {
        match status {
            Some("active") => GoalState::Active,
            Some("complete") => GoalState::Complete,
            None | Some("cleared") => GoalState::Cleared,
            Some(s) if s.contains("paused") || s == "budget_limited" => GoalState::Paused(s),
            Some(other) => GoalState::Other(other),
        }
    }

    /// What a `goal.status` event says in `l`.
    pub fn text(self, l: janus_base::lang::Lang) -> String {
        match self {
            GoalState::Active => l.pick("目标进行中", "Working on the goal").into(),
            GoalState::Cleared => l.pick("目标已清除", "Goal cleared").into(),
            GoalState::Complete => l.pick("目标已完成", "Goal done").into(),
            GoalState::Paused(s) => janus_base::tr!(l, "目标已暂停（{s}）", "Goal paused ({s})"),
            GoalState::Other(s) => janus_base::tr!(l, "目标状态：{s}", "Goal: {s}"),
        }
    }
}

/// How long a lead's session must be quiet, after its turn returned, before Janus asks.
// @project-doc docs/domains/20261031-goal_mode.md#goal_settle
pub const SETTLE: Duration = Duration::from_secs(90);
/// How many times Janus asks in one stretch of following.
pub const ASKS: u8 = 3;
/// The word a lead starts its reply with to confirm the goal is done.
pub(crate) const DONE: &str = "GOAL_DONE";

pub fn ask(lang: janus_base::lang::Lang) -> String {
    janus_base::tr!(
        lang,
        "[Janus] 你的这一轮已经结束，但目标仍然标记为进行中，会话也已经安静了一段时间。\n\
         如果目标已经全部完成并且你核对过结果：上一条回复已经是交付报告时，只回复 {DONE}；否则第一行只写 {DONE}，接着按负责人说明里交付的格式写最终回复（它就是交付报告）。\n\
         如果还没有完成，说明还差什么，然后继续推进。",
        "[Janus] Your turn has ended, but the goal is still marked active and the session has been quiet for a while.\n\
         If the goal is fully done and you have checked the result: when your last reply already is the delivery report, reply with {DONE} alone; otherwise write only {DONE} on the first line, then your final reply in the delivery format of your brief (it becomes the delivery report).\n\
         If it is not done yet, say what is missing, then carry on."
    )
}

/// The prompt after a `/goal` whose turn returns before the work (`Goal::after_turn`).
pub fn carry_on(lang: janus_base::lang::Lang) -> String {
    janus_base::tr!(lang, "[Janus] 按目标继续推进，直到完成。", "[Janus] Carry on with the goal until it is done.")
}

/// The lead's reply to `ask`, when it confirms: the summary without the marker.
pub fn confirmed(reply: &str) -> Option<String> {
    let t = reply.trim_start();
    let rest = t.strip_prefix(DONE)?;
    Some(rest.trim().to_string())
}

/// Whether a prompt to the lead is a `/goal` command, which starts a goal.
pub fn starts_goal(prompt: &str) -> bool {
    goal_set(prompt).is_some()
}

/// The goal a `/goal` command to the lead sets.
pub fn goal_set(prompt: &str) -> Option<&str> {
    prompt.trim_start().strip_prefix("/goal ").map(str::trim)
}

/// The agent turned `/goal` down instead of starting on it: the reply to a `/goal` prompt is one
/// of the agent's own refusals. Neither runtime gives an error code or a stop reason for it, only
/// the CLI's words, so they are matched; any other turn's reply may quote them freely (TA-25).
// @project-doc docs/domains/20261031-goal_mode.md#goal_refused
pub fn goal_refused(prompt: &str, text: &str) -> Option<String> {
    if !starts_goal(prompt) {
        return None;
    }
    [
        "only available in trusted workspaces",
        "can't run while hooks are restricted",
        "Goal condition is limited to",
        "requires goal text of at most",
    ]
    .iter()
    .find(|m| text.contains(**m))
    .map(|_| clip(text.trim(), 200))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_reply_that_starts_with_the_marker_confirms() {
        assert_eq!(confirmed("GOAL_DONE\n已完成：divide 已加上。").as_deref(), Some("已完成：divide 已加上。"));
        assert_eq!(confirmed("  GOAL_DONE").as_deref(), Some(""));
        assert!(confirmed("还差测试没跑，GOAL_DONE 之后再说").is_none());
        assert!(confirmed("继续推进").is_none());
        assert!(ask(janus_base::lang::Lang::Zh).contains(DONE) && ask(janus_base::lang::Lang::En).contains(DONE));
    }
}
