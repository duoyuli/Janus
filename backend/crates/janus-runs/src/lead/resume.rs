//! The lead going back into its goal after a restart or after its session broke off: where its
//! subtasks stand and what broke it off, in its collaboration text (a new session) or its next prompt (its own
//! session loaded again).

use crate::Runs;
use crate::orchestrator::*;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::run::status::SubtaskStatus;
use janus_session::history::Speakers;
use janus_session::history::recent_exchanges;

impl Runs {
    /// What the lead did in run `run` after event `seq`.
    pub fn lead_work_since(&self, run: &Run, seq: i64) -> LeadWork {
        let evs = janus_base::config::logged(self.k.db.events(&run.hub.id, seq), "reading what the lead did")
            .unwrap_or_default();
        let kinds = || evs.iter().filter(|e| e.actor() == Actor::Lead).map(|e| e.kind());
        if kinds().any(EventKind::is_agent_action) {
            LeadWork::Acted
        } else if kinds().any(EventKind::is_agent_progress) {
            LeadWork::Thought
        } else {
            LeadWork::Nothing
        }
    }
}

/// What the lead did in a reopened session before it broke off again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeadWork {
    /// Nothing: its model never answered.
    Nothing,
    /// It only thought or wrote a plan.
    Thought,
    /// It spoke, called a tool or put subtasks on the board.
    Acted,
}

/// Reopens in a row in which the lead only thought before breaking off again: the last of them
/// counts as one without progress.
pub const THOUGHT_ONLY_REOPENS: u32 = 3;

/// The lead's reopens after its session broke off, in a row since it last acted. A model that
/// thinks and then fails the same way every time is not reopened forever; one that acts is.
// @project-doc docs/domains/20261031-goal_mode.md#failures_in_goal_mode
#[derive(Default)]
pub struct ReopenStreak {
    thought_only: u32,
}

impl ReopenStreak {
    /// Whether the reopened session got anywhere before it broke off (`work`): it acted, or it
    /// only thought fewer than `THOUGHT_ONLY_REOPENS` times in a row.
    pub fn worked(&mut self, work: LeadWork) -> bool {
        match work {
            LeadWork::Acted => {
                self.thought_only = 0;
                true
            }
            LeadWork::Thought => {
                self.thought_only += 1;
                self.thought_only < THOUGHT_ONLY_REOPENS
            }
            LeadWork::Nothing => false,
        }
    }

    /// The person continued the paused run: counting starts again.
    pub fn reset(&mut self) {
        self.thought_only = 0;
    }
}

/// Where each subtask on the board stands as a run continues after a restart, as the lead reads
/// it: what is done, what was at work and carries on in its own session, what the lead had sent
/// back and with what note, and the last thing the lead told the ones still open. A result from an
/// earlier attempt is marked as such, so it is not taken for the current state.
// @project-doc docs/domains/20261031-run_lifecycle.md#recovery
pub fn board_on_resume(run: &Run, events: &[Event]) -> String {
    let lang = run.hub.lang;
    let st = run.hub.st.lock().unwrap();
    if st.subtasks.is_empty() {
        return lang.pick("还没有给协作者派过子任务。", "No subtasks were assigned to collaborators.").into();
    }
    let lines: Vec<String> = st
        .subtasks
        .iter()
        .map(|t| {
            let id = t.def.id.as_str();
            let mine = |e: &&Event| e.subtask.as_deref() == Some(id);
            let mut parts: Vec<String> = vec![];
            match t.status() {
                SubtaskStatus::Succeeded => {
                    let summary = t.result.as_ref().map(|r| clip(&r.summary, 200)).unwrap_or_default();
                    parts.push(match t.verdict() {
                        Some(vd) => {
                            let vd = vd.as_str();
                            tr!(lang, "已完成，判定 {vd}：{summary}", "done, verdict {vd}: {summary}")
                        }
                        None => tr!(lang, "已完成：{summary}", "done: {summary}"),
                    });
                }
                SubtaskStatus::Pending => {
                    // Why it runs again: the lead's retry or a re-verification, unless it already
                    // succeeded since.
                    let reopened = events
                        .iter()
                        .filter(mine)
                        .rfind(|e| matches!(e.kind(), EventKind::SubtaskReopened | EventKind::SubtaskSucceeded))
                        .filter(|e| e.kind() == EventKind::SubtaskReopened)
                        .and_then(|e| e.data.as_ref());
                    match reopened.and_then(Reopen::of_event) {
                        Some(Reopen::Retry { session, from, note, .. }) => {
                            let session = session.as_str();
                            let mut why = tr!(
                                lang,
                                "你用 janus.retry 把它发回返工（session={session}）",
                                "you sent it back with janus.retry (session={session})"
                            );
                            if let Some(v) = from {
                                why.push_str(&tr!(lang, "，依据 {v} 的意见", " on {v}'s findings"));
                            }
                            if let Some(n) = note {
                                why.push_str(&your_note(&n, lang));
                            }
                            parts.push(why);
                        }
                        Some(Reopen::Given { note, .. }) => {
                            let mut why =
                                tr!(lang, "你用 janus.retry 把它交给了 {}", "you gave it to {} with janus.retry", t.member);
                            if let Some(n) = note {
                                why.push_str(&your_note(&n, lang));
                            }
                            parts.push(why);
                        }
                        Some(Reopen::Reverify { target }) => {
                            parts.push(tr!(lang, "在 {target} 返工后重新验证", "checks {target} again after its rework"))
                        }
                        None => {}
                    }
                    parts.push(if run.unassigned(t) {
                        run.stands(t).into()
                    } else if let Some(reload) = &t.reload {
                        match &reload.broke {
                            BrokeOff::Restart => lang.pick(
                                "Janus 停下时它正在工作，会打开自己原来的会话接着做（Agent 加载不了时新开会话）",
                                "it was at work when Janus stopped and reopens its own session to carry on (a new session if its agent cannot load it)",
                            ).into(),
                            BrokeOff::Failure(err) => {
                                let err = clip(err, 160);
                                tr!(
                                    lang,
                                    "它上一次尝试中断了（{err}），会回到自己原来的会话接着做（加载不了或快满时新开会话）",
                                    "its last attempt broke off ({err}) and goes back into its own session to carry on (a new session if that cannot be loaded or is nearly full)"
                                )
                            }
                        }
                    } else if t.attempts == 0 {
                        lang.pick("还没开始", "not started yet").into()
                    } else {
                        lang.pick("会重新开始", "starts again").into()
                    });
                    if let Some(r) = &t.result {
                        let summary = clip(&r.summary, 160);
                        parts.push(match t.last_verdict() {
                            Some(v) => {
                                let v = v.as_str();
                                tr!(lang, "之前一次尝试的结果（判定 {v}）：{summary}", "result of an earlier attempt (verdict {v}): {summary}")
                            }
                            None => tr!(lang, "之前一次尝试的结果：{summary}", "result of an earlier attempt: {summary}"),
                        });
                    }
                }
                SubtaskStatus::Blocked => {
                    let by = t.blocked_by().unwrap_or(lang.pick("某个依赖", "a dependency"));
                    parts.push(tr!(lang, "被 {by} 挡住", "blocked by {by}"))
                }
                SubtaskStatus::Failed => parts.push(lang.pick("失败", "failed").into()),
                SubtaskStatus::SkippedByDecision => parts.push(lang.pick("被你取消", "cancelled by you").into()),
                other => parts.push(other.label_in(lang).into()),
            }
            if !t.status().terminal()
                && let Some(told) = events
                    .iter()
                    .filter(mine)
                    .rfind(|e| e.kind() == EventKind::UserMessage && e.actor() == Actor::Lead)
            {
                let told = clip(told.text.trim(), 200);
                parts.push(tr!(lang, "你最后对它说：{told}", "your last message to it: {told}"));
            }
            format!("- {id} ({}): {} · {}", t.member, t.def.title, parts.join(" · "))
        })
        .collect();
    lines.join("\n")
}

fn your_note(note: &str, lang: Lang) -> String {
    let n = clip(note, 300);
    tr!(lang, "；你的说明：{n}", "; your note: {n}")
}

/// What a lead in a new session after a restart or a failure is told, in its collaboration text: its old session is gone,
/// so where the board stands and what it and the person last said.
pub fn resume_collaboration(board: &str, broke: &BrokeOff, events: &[Event], lang: Lang) -> String {
    let recent = recent_exchanges(events, Speakers::You, lang);
    let recent = if recent.is_empty() { lang.pick("（无）", "(none)").to_string() } else { recent };
    let (why, when) = broke_off(broke, lang);
    tr!(
        lang,
        "

从中断处继续：{why}。这是一个新会话，之前做过、读过的都不在里面；已经做的改动还在工作目录里。从现状接着推进，不要重做已经完成的工作。

{when}看板上的子任务：
{board}

你和用户最近的对话（按时间先后）：
{recent}

这期间看板上需要你处理的消息（协作者的提问、用户的回答等），下一次 wait 或看板推送会带来。",
        "

Resuming after an interruption: {why}. This is a new session without what you did and read before; the changes made so far are still in the working directory. Carry on from where things stand; do not redo finished work.

Subtasks on the board {when}:
{board}

Your recent conversation with the user, oldest first:
{recent}

Board messages from meanwhile that need you (collaborators' questions, the user's answers) come with your next wait or board push."
    )
}

/// What broke the lead off, and when the board below was taken.
pub fn broke_off(broke: &BrokeOff, lang: Lang) -> (String, &'static str) {
    match broke {
        BrokeOff::Restart => (
            lang.pick("你推进这个目标时 Janus 重启了", "Janus restarted while you were working on this goal").into(),
            lang.pick("Janus 停下时", "when Janus stopped"),
        ),
        BrokeOff::Failure(err) => {
            let err = clip(err, 300);
            (
                tr!(
                    lang,
                    "你推进这个目标时会话中断了（{err}）",
                    "Your session broke off while you were working on this goal ({err})"
                ),
                lang.pick("现在", "now"),
            )
        }
    }
}

/// What Janus says when the lead's session it goes back into is still the person's: they took it
/// over before Janus restarted, or before the session broke off and was opened again.
pub fn still_held(broke: &BrokeOff) -> &'static str {
    match broke {
        BrokeOff::Restart => "服务重启前你接管了负责人的会话，重启后仍等你的消息",
        BrokeOff::Failure(_) => "负责人的会话断开前你接管着它，重新连上后仍等你的消息",
    }
}

/// What a lead whose own session was loaded again is told first: it remembers its work, so only
/// what broke it off, where the board stands and the messages left for it meanwhile.
pub fn resume_prompt(board: &str, broke: &BrokeOff, notes: &str, lang: Lang) -> String {
    let (why, when) = broke_off(broke, lang);
    let others = match broke {
        BrokeOff::Restart => lang.pick("协作者的会话都已关闭", "the collaborators' sessions were closed"),
        BrokeOff::Failure(_) => lang.pick("协作者一直在工作", "the collaborators kept working"),
    };
    tr!(
        lang,
        "[Janus] {why}。你的会话已经恢复，之前做过、读过的都还在；{others}。从停下的地方接着推进，不要重做已经完成的工作。

{when}看板上的子任务：
{board}{notes}

这期间看板上需要你处理的消息（协作者的提问、用户的回答等），下一次 wait 或看板推送会带来。",
        "[Janus] {why}. Your session was restored, so what you did and read before is still here; {others}. Carry on from where you stopped; do not redo finished work.

Subtasks on the board {when}:
{board}{notes}

Board messages from meanwhile that need you (collaborators' questions, the user's answers) come with your next wait or board push."
    )
}

/// The messages left for a lead whose own session was loaded again (`notes`), on their own: what
/// follows the new goal the person set first in the session they held (`HandingBack::Restored`).
/// Empty when none were left.
pub fn left_meanwhile(broke: &BrokeOff, notes: &str, lang: Lang) -> String {
    if notes.is_empty() {
        return String::new();
    }
    let when = match broke {
        BrokeOff::Restart => lang.pick("Janus 重启期间", "while Janus restarted"),
        BrokeOff::Failure(_) => lang.pick("你的会话中断期间", "while your session was broken off"),
    };
    tr!(lang, "[Janus] {when}留给你的消息：{notes}", "[Janus] Messages left for you {when}:{notes}")
}

/// Where a lead goes back into its goal from: the board as it stands and what broke it off.
pub struct LeadResume {
    pub board: String,
    pub broke: BrokeOff,
}

/// What the lead hears when the person who interrupted it hands the turn back: before the goal is
/// delivered, to go on with it; after, to go on with what the person asked.
pub fn resume_after_hold(run: &Run, delivered: bool) -> String {
    let text = match delivered {
        true => (
            "人工介入结束。请结合上面的对话，继续处理用户的要求。",
            "The person has handed the session back. Taking the conversation above into account, go on with what the user asked.",
        ),
        false => (
            "人工介入结束。请结合上面的对话，继续推进目标直到完成。",
            "The person has handed the session back. Taking the conversation above into account, carry the goal on to completion.",
        ),
    };
    run.hub.lang.pick(text.0, text.1).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reopens that only thought pause the run on the third in a row; acting starts counting
    /// again, and so does the person continuing the run.
    #[test]
    fn only_thinking_gets_somewhere_a_few_times_in_a_row() {
        let mut streak = ReopenStreak::default();
        let worked: Vec<bool> =
            [LeadWork::Thought, LeadWork::Thought, LeadWork::Thought].into_iter().map(|w| streak.worked(w)).collect();
        assert_eq!(worked, [true, true, false]);
        streak.reset();
        let worked: Vec<bool> =
            [LeadWork::Thought, LeadWork::Thought, LeadWork::Acted, LeadWork::Thought, LeadWork::Thought]
                .into_iter()
                .map(|w| streak.worked(w))
                .collect();
        assert_eq!(worked, [true, true, true, true, true], "acting starts counting again");
        assert!(!streak.worked(LeadWork::Thought));
        assert!(!ReopenStreak::default().worked(LeadWork::Nothing), "nothing at all pauses at once");
        assert!(
            (0..10).all(|_| streak.worked(LeadWork::Acted)),
            "a lead that acts is reopened as often as it breaks off"
        );
    }
}
