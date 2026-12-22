//! A chat to start, and what a folder is called.

use crate::who::One;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// A chat to start (`janus_ports::SoloStarts::start_chat`), for the person or the steward: who it
/// is with; the project it works in, by id (empty for a temporary one, in a directory of its own);
/// its first message, if there is one, which goes to it as soon as its session is open.
// @project-doc docs/domains/20261120-chats.md#chat_model
#[derive(Clone, Debug, Default)]
pub struct NewChat {
    /// Chosen before it starts, so a draft starts it once; empty for one made now.
    pub id: String,
    pub who: One,
    pub project: String,
    pub text: String,
    pub images: Vec<Value>,
    /// The session controls picked for this chat, by control id (the model and the effort by
    /// theirs): its session opens with them, the digital employee keeps its own.
    pub controls: Map<String, Value>,
    /// The Agents used this once in place of ones out of quota, by the id of the one they replace.
    pub swap: BTreeMap<String, String>,
}

/// What a folder is called where nobody named it: its own name, or the whole path for one
/// without.
pub fn project_name(path: &std::path::Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned())
}
