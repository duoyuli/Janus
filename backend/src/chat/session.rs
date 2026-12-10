//! A chat in the run machinery (`RunSpec`): what was said so far when its session opens anew,
//! its tools, and at most `max_open_chats` chats open.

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
/// opens anew, the artifacts (and proposing digital employees, when its employee does), and at most
/// `max_open_chats` open.
pub(crate) struct ChatRun;

impl RunSpec for ChatRun {
    fn collaboration(&self, _app: &App, _run: &Run, _events: &[Event]) -> Result<String> {
        Ok(String::new())
    }

    fn history(&self, events: &[Event], lang: Lang) -> String {
        chat_history(events, lang)
    }

    fn caller(&self, _seat: &SessionKey, members: &[Member]) -> Caller {
        if members.first().is_some_and(|m| m.propose_employees) { Caller::Proposer } else { Caller::Chat }
    }

    /// A chat that has just opened or answered is the one used last: one beyond the limit closes.
    fn waits_for_message(&self, app: &App, run: &Run) {
        app.trim_chats(run);
    }
}

impl App {
    /// Keep at most `max_open_chats` chats open: beyond that, the ones used longest ago (opened,
    /// messaged or answered) close, but never `used`, the one used just now, nor one at work or
    /// waiting on the person. When every other one is busy it stays over the limit until one of
    /// them ends its turn and comes here.
    fn trim_chats(&self, used: &Run) {
        let chats: Vec<Arc<Run>> =
            self.runs.lock().unwrap().values().filter(|r| r.kind == RunKind::Chat).cloned().collect();
        let open = chats
            .iter()
            .filter(|r| {
                let st = r.st.lock().unwrap();
                st.lead.sid().is_some()
            })
            .count();
        let over = open.saturating_sub(self.cfg.max_open_chats);
        let mut idle: Vec<(i64, &Arc<Run>)> = chats
            .iter()
            .filter(|r| !std::ptr::eq(r.as_ref(), used) && self.parkable(r))
            .filter_map(|r| Some((r.st.lock().unwrap().lead.idle_since()?, r)))
            .collect();
        idle.sort_by_key(|(since, _)| *since);
        for (_, run) in idle.into_iter().take(over) {
            let _ = self.send_steer(run, "lead", "", Steer::Park(parking::Parked::Chats));
        }
    }
}
