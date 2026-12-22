//! A chat as the parts beside the Solos start one, and what a folder is called.

use crate::who::One;

/// A chat another part starts (`janus_ports::SoloStarts::start_chat`): its id, chosen before it
/// starts so a draft starts it once; who it is with (an Agent itself with the settings the person
/// last chatted with it in); the project it works in, by id (empty for a temporary one, in a
/// directory of its own); its first message.
pub struct ChatOpening {
    pub id: String,
    pub who: One,
    pub project: String,
    pub text: String,
    pub images: Vec<serde_json::Value>,
}

/// What a folder is called where nobody named it: its own name, or the whole path for one
/// without.
pub fn project_name(path: &std::path::Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned())
}
