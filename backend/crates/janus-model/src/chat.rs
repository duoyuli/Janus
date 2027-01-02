//! A chat to start, and what a folder is called.

use crate::dispatch::Passed;
use crate::who::One;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::tr;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// A chat to start (`janus_ports::SoloStarts::start_chat`), for the person or the steward: who it
/// is with; the project it works in, by id (empty for a temporary one, in a directory of its own);
/// its first message, if there is one, which goes to it as soon as its session is open.
#[derive(Clone, Debug, Default)]
pub struct NewChat {
    /// Chosen before it starts, so a draft starts it once; empty for one made now.
    pub id: String,
    pub who: One,
    pub project: String,
    pub text: String,
    pub images: Vec<Value>,
    /// What `text` passes on for the person, when the steward starts it from words of theirs.
    pub passed: Option<Passed>,
    /// The session controls picked for this chat, by control id (the model and the effort by
    /// theirs): its session opens with them, the digital employee keeps its own.
    pub controls: Map<String, Value>,
    /// The Agents used this once in place of ones out of quota, by the id of the one they replace.
    pub swap: BTreeMap<String, String>,
}

/// What a folder is called where nobody named it: its own name, or the whole path for one
/// without.
pub fn project_name(path: &std::path::Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.written())
}

/// What a chat's copy of the person's repository has that their branch does not (`chat.changes` `data`):
/// how many files, and their diff.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatChanges {
    /// How many files are not on the branch: none once all of it is.
    pub files: usize,
    /// The branch it goes to; `None` when the person had none checked out.
    #[serde(default)]
    pub branch: Option<String>,
    /// The diff's name, where it is and what tells it from another; empty for no files.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub hash: String,
    /// The branch's commit it was told against.
    #[serde(default)]
    pub tip: String,
}

impl ChatChanges {
    /// What the person reads of it; `None` when all of it is on the branch.
    pub fn words(&self, l: Lang) -> Option<String> {
        still_in_copy(self.files, self.branch.as_deref(), l)
    }
}

/// That `n` files of a copy are not on `branch` yet, or not in the person's folder when they had none checked
/// out; `None` when there are none.
pub(crate) fn still_in_copy(n: usize, branch: Option<&str>, l: Lang) -> Option<String> {
    let there = branch.unwrap_or(l.pick("你的文件夹", "your folder"));
    Some(match (l, n) {
        (_, 0) => return None,
        (Lang::En, 1) => format!("1 file is still in the copy, not on {there}"),
        _ => tr!(l, "{n} 个文件还在副本里，没进 {there}", "{n} files are still in the copy, not on {there}"),
    })
}
