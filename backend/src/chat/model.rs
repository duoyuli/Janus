//! Where a chat works and who it is with, as its record keeps them (`solos.snapshot.chat`). Only
//! words and their shape, as `agent::run::model` is for goal runs: the views below chats read it.

use crate::base::wire::wire_enum;

wire_enum! {
    /// Who a chat is with: a digital employee, or an Agent itself, with no employee's instructions.
    pub enum ChatWith {
        Employee = "employee",
        Agent = "agent",
    }
}

wire_enum! {
    /// Where a chat works: a directory of its own that Janus makes and deletes with it, or a
    /// project folder of the person's, which it edits in place and which stays when it is deleted.
    pub enum ChatDir {
        Own = "own",
        Project = "project",
    }
}

/// A chat's two choices, kept in its snapshot (`solos.snapshot.chat`).
// @project-doc docs/domains/20261120-chats.md#chat_model
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChatPlace {
    pub with: ChatWith,
    pub dir: ChatDir,
}

impl ChatPlace {
    /// The chat a record's snapshot names; `None` for any other kind of record.
    pub fn of(snapshot: &serde_json::Value) -> Option<ChatPlace> {
        serde_json::from_value(snapshot["chat"].clone()).ok()
    }
}
