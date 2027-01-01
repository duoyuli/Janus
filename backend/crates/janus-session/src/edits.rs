//! The file changes a tool call reported, as its record keeps them (`tool.call`, `data.diffs`): only the
//! stretches that changed, and where in the file each one is.

use janus_base::sys::RealPath;
use janus_model::run::diff::{Piece, pieces};
use serde_json::{Value, json};
use std::path::Path;

/// The most bytes of each side of one stretch kept, so that one big rewrite does not swell the log.
const MOST: usize = 24_000;
/// A file longer than this is not read to find a change in it (bytes).
const MOST_READ: u64 = 1024 * 1024;

/// The changes `call` reported (`diff` content), in the order it did: each with its `path`, `old` and
/// `new`; `line`, the one it starts at in the file as it is now, when that can be told; and `added` and
/// `removed` when it holds not all of its lines. `cwd` is the session's working directory.
pub(crate) fn edits(call: &Value, cwd: &Path) -> Vec<Value> {
    let mut out = vec![];
    for (i, c) in call["content"].as_array().into_iter().flatten().filter(|c| c["type"] == "diff").enumerate() {
        let (old, new) = (c["oldText"].as_str(), c["newText"].as_str().unwrap_or_default());
        let at = said_line(call, i, &c["path"]).or_else(|| found_line(cwd, &c["path"], new));
        for Piece { old: before, new, line, whole } in pieces(old.unwrap_or_default(), new, MOST) {
            let mut x = json!({ "path": c["path"], "old": old.map(|_| before), "new": new });
            if let Some(at) = at {
                x["line"] = json!(at + line - 1);
            }
            if let Some((added, removed)) = whole {
                (x["added"], x["removed"]) = (json!(added), json!(removed));
            }
            out.push(x);
        }
    }
    out
}

/// The line change `i` starts at as Claude Code says it: it names one place for each change. Pi names a
/// line too, but reports the whole file as the change.
fn said_line(call: &Value, i: usize, path: &Value) -> Option<usize> {
    let at = &call["locations"][i];
    let claude = call["_meta"]["claudeCode"].is_object() && at["path"] == *path;
    at["line"].as_u64().filter(|n| claude && *n > 0).map(|n| n as usize)
}

/// The line `new` starts at in the file at `path`, which the call just wrote: the file is that text, or
/// holds it in one place. Only a file of the working directory is read, and nothing of it is kept.
fn found_line(cwd: &Path, path: &Value, new: &str) -> Option<usize> {
    let path = cwd.join(path.as_str()?);
    if new.is_empty() {
        // A file that was deleted: what it held started at its first line.
        return path.symlink_metadata().is_err().then_some(1);
    }
    let (path, cwd) = (path.real_path().ok()?, cwd.real_path().ok()?);
    let about = path.metadata().ok()?;
    if !path.starts_with(cwd) || !about.is_file() || about.len() > MOST_READ {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    if text == new {
        return Some(1);
    }
    // At the start of a line, to the end of one.
    let mut places = text.match_indices(new).map(|(at, _)| at).filter(|at| {
        let ends =
            new.ends_with('\n') || text[at + new.len()..].chars().next().is_none_or(|c| matches!(c, '\n' | '\r'));
        ends && (*at == 0 || text.as_bytes()[at - 1] == b'\n')
    });
    let at = places.next()?;
    places.next().is_none().then(|| text[..at].matches('\n').count() + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(path: &str, old: Option<&str>, new: &str) -> Value {
        json!({ "content": [{ "type": "content", "content": { "type": "text", "text": "x" } },
            { "type": "diff", "path": path, "oldText": old, "newText": new }] })
    }

    /// Codex gives only the changed stretch, Pi the whole file: both are placed by the file they wrote,
    /// Claude Code's by the line it names.
    #[test]
    fn a_change_says_where_in_the_file_it_is() {
        let dir = janus_base::testkit::scratch::dir("edits-line");
        let text: String = (1..=40).map(|i| if i == 20 { "new 20\n".into() } else { format!("line {i}\n") }).collect();
        std::fs::write(dir.join("a.txt"), &text).unwrap();
        let (old, new) = ("line 19\nline 20\nline 21\n", "line 19\nnew 20\nline 21\n");
        let codex = edits(&call("a.txt", Some(old), new), &dir);
        assert_eq!(codex, [json!({ "path": "a.txt", "old": old, "new": new, "line": 19 })]);
        let pi = edits(&call("a.txt", Some(&text.replace("new 20", "line 20")), &text), &dir);
        assert_eq!((pi.len(), &pi[0]["line"]), (1, &json!(1)));

        let mut claude = call("/elsewhere/b.txt", Some("a"), "b");
        claude["locations"] = json!([{ "path": "/elsewhere/b.txt", "line": 88 }]);
        assert!(edits(&claude, &dir)[0].get("line").is_none(), "nobody else's line is taken for the change's");
        claude["_meta"] = json!({ "claudeCode": { "toolName": "Edit" } });
        assert_eq!(edits(&claude, &dir)[0]["line"], 88);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A number that may be wrong is left out: text that stands in two places, in the middle of a line, or
    /// no longer; a file outside the working directory, also by a link out of it, is not read.
    #[test]
    fn a_place_that_cannot_be_told_is_not_said() {
        let dir = janus_base::testkit::scratch::dir("edits-none");
        let out = janus_base::testkit::scratch::dir("edits-outside");
        std::fs::write(dir.join("a.txt"), "x = 1\ny\nx = 1\nlong = 12\n").unwrap();
        std::fs::write(out.join("b.txt"), "b\n").unwrap();
        std::fs::write(dir.join("bytes"), [0xff, 0x00, b'b', b'\n']).unwrap();
        let line = |path: &str, new: &str| edits(&call(path, Some("o"), new), &dir)[0].get("line").cloned();
        for (path, new) in [
            ("a.txt", "x = 1"),
            ("a.txt", "long = 1"),
            ("a.txt", "gone"),
            ("bytes", "b\n"),
            ("no.txt", "x"),
            (".", "x"),
        ] {
            assert_eq!(line(path, new), None, "{path} {new}");
        }
        assert_eq!(line("a.txt", "y"), Some(json!(2)));
        assert_eq!(line(out.join("b.txt").to_str().unwrap(), "b\n"), None, "outside");
        janus_base::sys::link(&out, dir.join("link").as_path()).unwrap();
        assert_eq!(line("link/b.txt", "b\n"), None, "a link out of it");
        let _ = (std::fs::remove_dir_all(&dir), std::fs::remove_dir_all(&out));
    }

    /// A change far down a long file is on record, with its line: each side used to be cut at its start.
    #[test]
    fn a_change_far_down_a_long_file_is_kept() {
        let dir = janus_base::testkit::scratch::dir("edits-long");
        let old: String = (1..=5000).map(|i| format!("line {i}\n")).collect();
        let new = old.replace("line 30\n", "line 30\nmore\n").replace("line 4000\n", "");
        std::fs::write(dir.join("a.txt"), &new).unwrap();
        let kept = edits(&call("a.txt", Some(&old), &new), &dir);
        let at: Vec<_> =
            kept.iter().map(|x| (x["line"].as_u64().unwrap(), x["new"].as_str().unwrap().len() < 200)).collect();
        assert_eq!(at, [(28, true), (3998, true)], "{kept:?}");
        // A file written anew is kept from its start, and says how long it is.
        let written = edits(&call("a.txt", None, &new), &dir);
        assert_eq!((written.len(), &written[0]["line"], &written[0]["added"]), (1, &json!(1), &json!(5000)));
        assert!(written[0]["old"].is_null() && written[0]["new"].as_str().unwrap().len() <= MOST);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
