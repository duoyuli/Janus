//! Untracked files as diffs against an empty file, the way `git diff --no-index /dev/null <path>`
//! prints them, without a `git` process per file: a task that wrote five hundred files spent four
//! seconds starting them. Their object ids come from one `git hash-object`; the rest is the fixed
//! shape of a new file's diff. What that shape does not cover (a symlink, a name `hash-object`
//! cannot read off a line) still goes through `git diff --no-index`.
// @project-doc docs/domains/20261031-goal_mode.md#traces

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Stdio;

/// How much of a file git looks at to tell binary from text (`FIRST_FEW_BYTES`).
const SNIFF: usize = 8000;

/// The diffs of the untracked files `paths` (relative to `cwd`) as new files, in that order.
pub fn new_file_diffs(cwd: &Path, paths: &[&str]) -> String {
    let regular: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|p| !p.contains('\n') && std::fs::symlink_metadata(cwd.join(p)).is_ok_and(|m| m.is_file()))
        .collect();
    let ids = hashes(cwd, &regular);
    let mut out = Vec::new();
    for p in paths {
        match ids.get(*p).and_then(|id| file_diff(cwd, p, id)) {
            Some(d) => out.extend(d),
            None => out.extend(
                super::output(cwd, &[&["-c", "core.quotePath=false"], &NO_INDEX[..], &["--", "/dev/null", p]].concat())
                    .into_bytes(),
            ),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `git diff --no-index` as Janus runs it: plain text, no external diff or conversion.
const NO_INDEX: [&str; 5] = ["diff", "--no-index", "--no-color", "--no-ext-diff", "--no-textconv"];

/// The blob ids of the files `paths`, as git stores them, by path; none when git fails.
fn hashes<'a>(cwd: &Path, paths: &[&'a str]) -> std::collections::HashMap<&'a str, String> {
    if paths.is_empty() {
        return Default::default();
    }
    let run = || -> Option<String> {
        let mut child = super::read_only(cwd, &["hash-object", "--no-filters", "--stdin-paths"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut stdin = child.stdin.take()?;
        let list = paths.join("\n") + "\n";
        // Written from its own thread: git answers line by line, and a long list would fill the
        // pipe it answers on while this one waited to finish writing.
        let writer = std::thread::spawn(move || stdin.write_all(list.as_bytes()));
        let out = child.wait_with_output().ok()?;
        writer.join().ok()?.ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let Some(out) = run() else { return Default::default() };
    let ids: Vec<&str> = out.lines().collect();
    if ids.len() != paths.len() {
        return Default::default();
    }
    paths.iter().copied().zip(ids.into_iter().map(str::to_owned)).collect()
}

/// One regular file's diff as a new file with blob `id`; `None` when it cannot be read.
fn file_diff(cwd: &Path, path: &str, id: &str) -> Option<Vec<u8>> {
    let full = cwd.join(path);
    let body = std::fs::read(&full).ok()?;
    let exec = std::fs::metadata(&full).ok()?.permissions().mode() & 0o111 != 0;
    let (a, b) = (quoted(&format!("a/{path}")), quoted(&format!("b/{path}")));
    let mut out = Vec::with_capacity(body.len() + body.len() / 8 + 200);
    let short = &id[..id.len().min(7)];
    write!(
        out,
        "diff --git {a} {b}\nnew file mode {}\nindex 0000000..{short}\n",
        if exec { "100755" } else { "100644" }
    )
    .ok()?;
    if body.is_empty() {
        return Some(out);
    }
    if body[..body.len().min(SNIFF)].contains(&0) {
        writeln!(out, "Binary files /dev/null and {b} differ").ok()?;
        return Some(out);
    }
    // A name with a space ends its `+++` line with a tab, so the name's end is plain to see.
    let tab = if b.contains(' ') && !b.starts_with('"') { "\t" } else { "" };
    let whole = body.ends_with(b"\n");
    let lines: Vec<&[u8]> = body.strip_suffix(b"\n").unwrap_or(&body).split(|c| *c == b'\n').collect();
    let n = lines.len();
    let range = if n == 1 { "+1".to_string() } else { format!("+1,{n}") };
    write!(out, "--- /dev/null\n+++ {b}{tab}\n@@ -0,0 {range} @@\n").ok()?;
    for line in lines {
        out.push(b'+');
        out.extend_from_slice(line);
        out.push(b'\n');
    }
    if !whole {
        out.extend_from_slice(b"\\ No newline at end of file\n");
    }
    Some(out)
}

/// A name as git writes it in a diff's header: in double quotes with C escapes when it holds a
/// quote, a backslash or a control character; as it is otherwise (`core.quotePath=false` leaves
/// non-ASCII letters alone).
fn quoted(name: &str) -> String {
    if !name.bytes().any(|c| c == b'"' || c == b'\\' || c < 0x20 || c == 0x7f) {
        return name.to_string();
    }
    let mut out = String::from("\"");
    for c in name.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x07' => out.push_str("\\a"),
            '\x08' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\x0b' => out.push_str("\\v"),
            '\x0c' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\{:03o}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind of new file comes out byte for byte as `git diff --no-index /dev/null` prints it:
    /// text with and without a last newline, empty, binary, executable, a name with spaces, quotes,
    /// a tab or Chinese letters, and a symlink (which goes through git itself).
    #[test]
    fn new_files_read_as_git_prints_them() {
        let dir = std::env::temp_dir().join(format!("janus-new-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git =
            |args: &[&str]| assert!(super::super::command(&dir).args(args).status().unwrap().success(), "git {args:?}");
        git(&["init", "-q"]);
        let files: &[(&str, &[u8])] = &[
            ("研究.md", "# 笔记\n内容\n".as_bytes()),
            ("nonl.txt", b"no newline"),
            ("empty.txt", b""),
            ("b.bin", b"bin\0ary\n"),
            ("with space.txt", b"x\n"),
            ("q\"t.txt", b"q\"uote\n"),
            ("t\tb.txt", b"tab\n"),
            ("lines.txt", b"1\n2\n3\n\n5\n"),
        ];
        for (name, body) in files {
            std::fs::write(dir.join(name), body).unwrap();
        }
        std::fs::write(dir.join("run.sh"), "#!/bin/sh\necho\n").unwrap();
        std::fs::set_permissions(dir.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink("nonl.txt", dir.join("link")).unwrap();
        let names: Vec<&str> = files.iter().map(|(n, _)| *n).chain(["run.sh", "link"]).collect();
        let theirs: String = names
            .iter()
            .map(|p| {
                super::super::output(
                    &dir,
                    &[&["-c", "core.quotePath=false"], &NO_INDEX[..], &["--", "/dev/null", p]].concat(),
                )
            })
            .collect();
        assert_eq!(new_file_diffs(&dir, &names), theirs);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
