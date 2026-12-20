//! Where a chat works and who it is with, as its record keeps them (`solos.snapshot.chat`). Only
//! words and their shape, as `run` is for goal runs: the views below chats read it.

use janus_base::wire_enum;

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

/// Who a chat another part starts is with: a digital employee, or an Agent itself (with the
/// settings the person last chatted with it in).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatWho {
    Employee(String),
    Agent(String),
}

/// A chat another part starts (`janus_ports::SoloStarts::start_chat`): its id, chosen before it
/// starts so a draft starts it once; who it is with; the project it works in (empty for a
/// directory of its own); its first message.
pub struct ChatOpening {
    pub id: String,
    pub with: ChatWho,
    pub project: String,
    pub text: String,
    pub images: Vec<serde_json::Value>,
}

/// What a project folder is called where nobody named it: its own name, or the whole path for one
/// without.
pub fn project_name(path: &std::path::Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned())
}
