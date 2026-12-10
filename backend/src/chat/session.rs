//! What a chat's session is told when it opens anew: what was said so far.

use super::*;
use crate::agent::session::history::Speakers;
use crate::agent::session::history::recent_exchanges;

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
