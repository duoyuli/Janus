//! Chats the steward starts, in a project or in none (a temporary one, in a directory of its own),
//! with one person; and what each turn of one it started said, while the person has not taken it
//! over.

use super::*;
use janus_kernel::records::RecordsDb;
use janus_model::chat::NewChat;
use janus_model::record::Actor;
use janus_model::record::log::Event;

impl Steward {
    /// Start the chat draft `d` became, as the steward's, under id `run`: its first message the
    /// goal as a team's lead would read it, with the pictures of the person's message `said`.
    // @project-doc docs/domains/20261206-steward_projects.md#chats
    pub(crate) fn start_dispatch_chat(self: &Arc<Self>, d: &Dispatch, run: &str, said: Option<&Message>) -> Result<()> {
        let who = d.to.who.one().context("对话只能和一个人")?;
        let images = said.map(|m| self.steward_images_of(m)).unwrap_or_default();
        let text = goal_text(d, &self.k.clock(), self.k.language());
        let start =
            NewChat { id: run.to_string(), who, project: d.to.project.clone(), text, images, ..NewChat::default() };
        self.ports.solos.start_chat(start, janus_model::record::status::RunOrigin::Steward)?;
        Ok(())
    }

    /// Whether the person spoke in chat `d` became themselves: more of their messages there than
    /// the steward put in. From then on, it is theirs, and its turns stay out of the conversation.
    pub(super) fn chat_taken_over(&self, d: &Dispatch, run: &str) -> Result<bool> {
        let said = self
            .k
            .db
            .events_of_kinds(run, &[EventKind::UserMessage])?
            .into_iter()
            .filter(|e| e.actor() == Actor::User && e.subtask.is_none())
            .count();
        Ok(said as i64 > d.chat_sends)
    }

    /// What the agent of chat `run` said last before event `upto` (its last words after its last
    /// tool call), since the message that began the turn; none when it said nothing.
    pub(super) fn chat_last_words(&self, run: &str, upto: i64) -> Result<Option<String>> {
        let said: Vec<Event> = self
            .k
            .db
            .events_of_kinds(run, &[EventKind::UserMessage, EventKind::MemberMessage])?
            .into_iter()
            .filter(|e| e.seq < upto && e.subtask.is_none())
            .collect();
        let last = said.last().filter(|e| e.kind() == EventKind::MemberMessage);
        Ok(last.and_then(|e| e.data.as_ref()).and_then(|d| d["text"].as_str()).map(|t| t.trim().to_string()))
    }
}
