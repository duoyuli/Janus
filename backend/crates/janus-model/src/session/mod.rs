//! What a session gives the rest of Janus that is only data: how its delivery is told
//! (`delivery`), how an agent makes room in its context (`compaction`), who hears a run's question before the person (`first_asked`), how a goal settles
//! (`goal_settle`), a message the person sent it (`message`), what a question is called (`number`), the
//! statuses of its parts (`status`), what it is doing now (`now`), why a question it asked was withdrawn (`withdrawal`), a live
//! frame of its output (`Live`), 「关于你」 as it starts with it (`AboutYou`), and whose session
//! something belongs to (`SessionKey`).

pub mod compaction;
pub mod delivery;
pub mod first_asked;
pub mod goal_settle;
pub mod message;
pub mod now;
pub mod number;
pub mod permission;
pub mod plan_answer;
pub mod status;
pub mod withdrawal;

use serde_json::Value;

/// A preview of one session's output not yet on record: the run's event stream carries it beside
/// its events (`janus_session::live`).
#[derive(Clone, Debug)]
pub struct Live {
    pub run: String,
    pub data: Value,
}

/// 「关于你」 as one session starts with it: the section of its system layer (after Janus's
/// collaboration text and the shared context, before what was said and the standing
/// instructions), and what it was made of, for the record.
#[derive(Clone, Debug, PartialEq)]
pub struct AboutYou {
    /// The section, its heading saying whose it is and what comes first.
    pub text: String,
    /// The commit of the person's page it was read at; empty when the page was never committed.
    pub commit: String,
    /// How many items it holds, and how many did not fit.
    pub items: usize,
    pub left_out: usize,
}

/// Whose session something belongs to: the run's main session (its lead, a chat's, a Loop's or a
/// consolidation's agent) or one subtask's. The two never share a namespace, so a subtask may be
/// called anything the board allows, `lead` included. The MCP URLs say which (`…/lead`,
/// `…/subtask/<id>`), so such a subtask still gets a subtask's tools and its own token.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum SessionKey {
    Lead,
    Subtask(String),
}

impl SessionKey {
    pub fn subtask(id: &str) -> SessionKey {
        SessionKey::Subtask(id.to_string())
    }

    /// The session's name inside the run, as events and the board show it: `lead`, or the
    /// subtask's id. Only for showing and recording; code that decides by session matches on the
    /// key, because a subtask may be called `lead`.
    pub fn who(&self) -> &str {
        match self {
            SessionKey::Lead => "lead",
            SessionKey::Subtask(id) => id,
        }
    }

    /// Its part of an MCP URL, after the token.
    pub fn path(&self) -> String {
        match self {
            SessionKey::Lead => "lead".into(),
            SessionKey::Subtask(id) => format!("subtask/{id}"),
        }
    }
}
