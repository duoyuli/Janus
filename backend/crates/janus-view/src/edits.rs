//! The file changes an event carries as they read (`DiffView`): a call's, with the numbers their lines have
//! in the file where its record says where each is (`janus_session`'s `edits`), and those an approval asks
//! about.

use super::{DiffView, text};
use janus_base::text::show_hidden;
use janus_model::run::diff;
use serde_json::Value;
use std::collections::HashMap;

/// The changes `items`, in the order the agent reported them. `asked`: an approval's, in the words of ACP
/// (`oldText`, `newText`).
pub(super) fn views(items: &[&Value], asked: bool) -> Vec<DiffView> {
    let (old, new) = if asked { ("oldText", "newText") } else { ("old", "new") };
    // How many lines longer the changes above have made each file: a line that went counts from before them.
    let mut longer: HashMap<String, i64> = HashMap::new();
    items
        .iter()
        .map(|x| {
            let mut path = text(&x["path"]);
            let grown = longer.entry(path.clone()).or_default();
            let from = x["line"].as_u64().map(|n| n as usize).map(|n| ((n as i64 - *grown).max(1) as usize, n));
            let (mut lines, mut counts) = diff::edit(&text(&x[old]), &text(&x[new]), from);
            let shown = lines.iter().filter(|m| m.mark != " ").count();
            // The record does not hold all of it: how much it was stands beside it.
            if let (Some(added), Some(removed)) = (x["added"].as_u64(), x["removed"].as_u64()) {
                counts = (added as usize, removed as usize);
            }
            let (added, removed) = counts;
            *grown += added as i64 - removed as i64;
            // What the person approves reads as what it is: characters that do not show are spelled out
            // (`cards`, `text::show_hidden`).
            if asked {
                path = show_hidden(&path);
                for m in &mut lines {
                    m.text = show_hidden(&m.text);
                }
            }
            DiffView { path, added, removed, lines, rest: (added + removed).saturating_sub(shown) }
        })
        .collect()
}
