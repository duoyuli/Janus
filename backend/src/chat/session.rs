//! A chat in the run machinery (`RunSpec`): what was said so far when its session opens anew, and
//! its tools.

use super::*;

/// What Janus adds to a chat's system layer: nothing of its own, since a chat's agent works only by
/// the digital employee's instructions (the standing ones that follow), and not by Janus's
/// collaboration rules, which are for a team's sessions. Only a chat that goes on in a new session (its old one could
/// not be loaded) gets what was said so far, so it knows where it left off.
// @project-doc docs/domains/20261120-chats.md#chat_session
pub(crate) fn chat_history(events: &[Event], lang: Lang) -> String {
    let recent = recent_exchanges(events, Speakers::You, lang);
    if recent.is_empty() {
        return String::new();
    }
    tr!(
        lang,
        "和用户的这段对话在新会话中继续。照下面的记录，从上次停下的地方接着说。\n\n最近的对话：\n{recent}",
        "This conversation with the user continues in a new session. Use the history below to pick up where you left off.\n\nRecent conversation:\n{recent}"
    )
}

/// A chat in the run machinery: no collaboration text, what was said so far when its session
/// opens anew, and the artifacts (and proposing digital employees, when its employee does).
pub(crate) struct ChatRun;

impl RunSpec for ChatRun {
    fn collaboration(&self, _app: &App, _run: &Run, _events: &[Event]) -> Result<String> {
        Ok(String::new())
    }

    fn history(&self, events: &[Event], lang: Lang) -> String {
        chat_history(events, lang)
    }

    /// The artifacts, and proposing digital employees when its employee does. A chat belongs to
    /// no team, so it has no team memory.
    fn tools(&self, _seat: &SessionKey, members: &[Member]) -> Tools {
        let proposes = members.first().is_some_and(|m| m.propose_employees);
        Tools { own: proposes.then_some(Toolset::Proposer), memory: None, artifacts: true }
    }
}
