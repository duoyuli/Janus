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
//! and a reply without it only keeps Janus waiting.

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
    /// Codex's `paused`; `user_paused`, `infra_paused`, … and `budget_limited` in the logs of the runs Grok led
    /// while it could.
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
pub const SETTLE: Duration = Duration::from_secs(90);
/// How many times in a row Janus asks a lead that gets nowhere in between.
pub const ASKS: u8 = 3;
/// The word a lead confirms with that the goal is done: at the start of its reply, or on a line of
/// its own.
pub(crate) const DONE: &str = "GOAL_DONE";

/// What Janus asks a lead whose turn is over.
pub fn ask(lang: janus_base::lang::Lang) -> String {
    let how = how_to_confirm(lang);
    janus_base::tr!(
        lang,
        "[Janus] 你的这一轮已经结束，但目标仍然标记为进行中，会话也已经安静了一段时间。\n{how}",
        "[Janus] Your turn has ended, but the goal is still marked active and the session has been quiet for a while.\n{how}"
    )
}

/// What Janus asks a lead whose turn has not come back, while nothing is left at work on its board.
pub fn nudge(lang: janus_base::lang::Lang) -> String {
    let how = how_to_confirm(lang);
    janus_base::tr!(
        lang,
        "[Janus] 你已经有一段时间没有动静，看板上也没有在做或等着做的子任务，目标仍然标记为进行中。\n{how}",
        "[Janus] You have been quiet for a while, nothing on the board is at work or waiting to start, and the goal is still marked active.\n{how}"
    )
}

fn how_to_confirm(lang: janus_base::lang::Lang) -> String {
    janus_base::tr!(
        lang,
        "要核对就先核对完，再写下面的回复；写了 {DONE} 就结束这一轮，不再调用工具。\n\
         如果目标已经全部完成并且你核对过结果：上一条回复已经是交付报告时，只回复 {DONE}；否则第一行只写 {DONE}，接着按负责人说明里交付的格式写最终回复（它就是交付报告）。\n\
         如果还没有完成，说明还差什么，然后继续推进。",
        "Do any checking first, then write the reply below; once you have written {DONE}, end your turn and call no more tools.\n\
         If the goal is fully done and you have checked the result: when your last reply already is the delivery report, reply with {DONE} alone; otherwise write only {DONE} on the first line, then your final reply in the delivery format of your brief (it becomes the delivery report).\n\
         If it is not done yet, say what is missing, then carry on."
    )
}

/// The report a lead gives when `said` confirms that its goal is done: what follows the marker, or,
/// with nothing after it, what came before it in the same breath. Empty when it is the marker alone.
pub fn confirmed(said: &str) -> Option<&str> {
    let said = said.trim();
    if let Some(rest) = said.strip_prefix(DONE) {
        return Some(rest.trim());
    }
    let mut at = 0;
    for line in said.split_inclusive('\n') {
        if line.trim() == DONE {
            let (before, after) = (said[..at].trim(), said[at + line.len()..].trim());
            return Some(if after.is_empty() { before } else { after });
        }
        at += line.len();
    }
    None
}

/// What the person reads of `said`: all of it but the marker, which is Janus's own. Nothing for one that is the
/// marker alone; `None` when there is none in it.
pub fn unmarked(said: &str) -> Option<String> {
    confirmed(said)?;
    let said = said.trim();
    let said = said.strip_prefix(DONE).map_or(said, str::trim_start);
    let (mut before, mut after) = (vec![], None::<Vec<&str>>);
    for line in said.lines() {
        match &mut after {
            _ if line.trim() == DONE => _ = after.get_or_insert_default(),
            Some(after) => after.push(line),
            None => before.push(line),
        }
    }
    let parts = [before.join("\n"), after.unwrap_or_default().join("\n")];
    Some(parts.iter().map(|p| p.trim()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n"))
}

/// `unmarked` of what is still being written: the marker alone, as far as it got, is nothing yet.
pub fn unmarked_so_far(said: &str) -> Option<String> {
    let so_far = said.trim();
    let begins = !so_far.is_empty() && DONE.starts_with(so_far);
    if begins { Some(String::new()) } else { unmarked(said) }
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
    fn a_marker_at_the_start_or_on_a_line_of_its_own_confirms() {
        assert_eq!(confirmed("GOAL_DONE\n已完成：divide 已加上。"), Some("已完成：divide 已加上。"));
        assert_eq!(confirmed("  GOAL_DONE"), Some(""));
        assert_eq!(confirmed("我核对过了。\n\nGOAL_DONE\n\n## 结论\n加好了。"), Some("## 结论\n加好了。"));
        assert_eq!(confirmed("## 结论\n加好了。\n\nGOAL_DONE\n"), Some("## 结论\n加好了。"));
        assert!(confirmed("还差测试没跑，GOAL_DONE 之后再说").is_none());
        assert!(confirmed("还差测试没跑。\n做完再回 GOAL_DONE").is_none());
        assert!(confirmed("继续推进").is_none());
        let shown = |said: &str| unmarked(said);
        assert_eq!(shown("GOAL_DONE\n\n## 结论\n\n加好了。").as_deref(), Some("## 结论\n\n加好了。"));
        assert_eq!(shown("我核对过了。\n\nGOAL_DONE\n\n加好了。\n").as_deref(), Some("我核对过了。\n\n加好了。"));
        assert_eq!(shown("加好了。\nGOAL_DONE").as_deref(), Some("加好了。"));
        assert_eq!((shown(" GOAL_DONE ").as_deref(), shown("做完再回 GOAL_DONE")), (Some(""), None));
        assert_eq!((unmarked_so_far("GOAL_D").as_deref(), unmarked_so_far("Go on")), (Some(""), None));
        for lang in [janus_base::lang::Lang::Zh, janus_base::lang::Lang::En] {
            assert!(ask(lang).contains(DONE) && nudge(lang).contains(DONE));
        }
    }
}
