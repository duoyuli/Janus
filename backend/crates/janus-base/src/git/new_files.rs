//! Untracked files as diffs against an empty file, the way `git diff --no-index /dev/null <path>`
//! prints them, without a `git` process per file: a subtask that wrote five hundred files spent four
//! seconds starting them. Their object ids come from one `git hash-object`; the rest is the fixed
//! shape of a new file's diff. What that shape does not cover (a symlink, a name `hash-object`
//! cannot read off a line) still goes through `git diff --no-index`. Line endings are those git would
//! store, which with `core.autocrlf` (on in Git for Windows as it is installed) are not the file's.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

/// How much of a file git looks at to tell binary from text (`FIRST_FEW_BYTES`).
const SNIFF: usize = 8000;

/// The diffs of the untracked files `paths` (relative to `cwd`) as new files, in that order.
pub fn new_file_diffs(cwd: &Path, paths: &[&str]) -> String {
    let regular: Vec<&str> = paths
        .iter()
        .copied()
        .filter(|p| !p.contains('\n') && std::fs::symlink_metadata(cwd.join(p)).is_ok_and(|m| m.is_file()))
        .collect();
    let ids = hashes(cwd, &regular, &["--no-filters"]);
    let stored = stored_with_lf(cwd, &regular, &ids);
    let mut out = Vec::new();
    for p in paths {
        let diff = match stored.get(*p) {
            Some(id) => file_diff(cwd, p, id, true),
            None => ids.get(*p).and_then(|id| file_diff(cwd, p, id, false)),
        };
        match diff {
            Some(d) => out.extend(d),
            None => out.extend(super::output(cwd, &[&NO_INDEX[..], &["--", "/dev/null", p]].concat()).into_bytes()),
        }
    }
    crate::sys::decoded(&out)
}

/// `git diff --no-index` as Janus runs it: plain text, no external diff or conversion.
const NO_INDEX: [&str; 5] = ["diff", "--no-index", "--no-color", "--no-ext-diff", "--no-textconv"];

type Ids<'a> = HashMap<&'a str, String>;

/// Those of `paths` git would store with `\n` where the file has `\r\n`, with the id they get then; `raw`
/// are their ids as they are. A file with a program of its own to go through (`filter=lfs`), or another
/// encoding, is left as it is: reading a diff runs no program of the repository's.
fn stored_with_lf<'a>(cwd: &Path, paths: &[&'a str], raw: &Ids<'a>) -> Ids<'a> {
    let text =
        |p: &&&str| std::fs::read(cwd.join(p)).is_ok_and(|b| !is_binary(&b) && b.windows(2).any(|w| w == b"\r\n"));
    let mut crlf: Vec<&str> = paths.iter().filter(text).copied().collect();
    if crlf.is_empty() {
        return Ids::new();
    }
    let mut args = vec!["check-attr", "-z", "filter", "ident", "working-tree-encoding", "--"];
    args.extend(&crlf);
    let Some(attrs) = super::read(cwd, &args) else { return Ids::new() };
    // Path, attribute and value, in turn.
    let fields: Vec<&str> = attrs.split('\0').collect();
    let changed: HashSet<&str> =
        fields.as_chunks::<3>().0.iter().filter(|f| !matches!(f[2], "unspecified" | "unset")).map(|f| f[0]).collect();
    crlf.retain(|p| !changed.contains(p));
    let mut ids = hashes(cwd, &crlf, &[]);
    ids.retain(|p, id| raw.get(p).is_some_and(|r| r != id));
    ids
}

fn is_binary(body: &[u8]) -> bool {
    body[..body.len().min(SNIFF)].contains(&0)
}

/// The blob ids of the files `paths`, by path, as `git hash-object` gives them with `how`; none when git
/// fails.
fn hashes<'a>(cwd: &Path, paths: &[&'a str], how: &[&str]) -> Ids<'a> {
    if paths.is_empty() {
        return Default::default();
    }
    let list = paths.join("\n") + "\n";
    // `core.safecrlf` could refuse what a commit would only warn about.
    let args = [&["-c", "core.safecrlf=false", "hash-object", "--stdin-paths"], how].concat();
    let out = super::read_with_input(cwd, &args, list.into_bytes());
    let Some(out) = out.filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned()) else {
        return Default::default();
    };
    let ids: Vec<&str> = out.lines().collect();
    if ids.len() != paths.len() {
        return Default::default();
    }
    paths.iter().copied().zip(ids.into_iter().map(str::to_owned)).collect()
}

/// One regular file's diff as a new file with blob `id`, its `\r\n` as `\n` with `lf`; `None` when it cannot
/// be read.
fn file_diff(cwd: &Path, path: &str, id: &str, lf: bool) -> Option<Vec<u8>> {
    let full = cwd.join(path);
    let mut body = std::fs::read(&full).ok()?;
    if lf {
        body = super::with_lf(&body);
    }
    let exec = crate::sys::is_executable(&std::fs::metadata(&full).ok()?);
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
    if is_binary(&body) {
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
pub fn quoted(name: &str) -> String {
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

/// The name git wrote as `text`: `quoted` read back, octal escapes included (what git writes for
/// letters outside ASCII under its default `core.quotePath`). As it is when it is not quoted.
pub fn unquoted(text: &str) -> String {
    let inner = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    inner.and_then(unescaped).unwrap_or_else(|| text.to_string())
}

/// `text` with its C escapes read; `None` when one of them is none git writes.
fn unescaped(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        if b != b'\\' {
            out.push(b);
            continue;
        }
        out.push(match bytes.next()? {
            c @ (b'"' | b'\\') => c,
            b'a' => 0x07,
            b'b' => 0x08,
            b't' => b'\t',
            b'n' => b'\n',
            b'v' => 0x0b,
            b'f' => 0x0c,
            b'r' => b'\r',
            first @ b'0'..=b'3' => {
                let mut digit = || bytes.next().filter(|d| (b'0'..=b'7').contains(d)).map(|d| d - b'0');
                (first - b'0') << 6 | digit()? << 3 | digit()?
            }
            _ => return None,
        });
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quoted name reads back as it was, as does one git escaped letter by letter; text that is
    /// not a quoted name stays.
    #[test]
    fn a_quoted_name_reads_back() {
        for name in ["预算.py", "a b.txt", "q\"t\\.txt", "new\nline\t\r.txt", "\x07\x08\x0b\x0c\x01\x7f", "\"whole\""]
        {
            assert_eq!(unquoted(&quoted(name)), name);
        }
        assert_eq!(unquoted(r#""\351\242\204\347\256\227.py""#), "预算.py");
        for text in ["\"", "\"half", r#""\q""#, r#""\35""#, r#""\351""#] {
            assert_eq!(unquoted(text), text);
        }
    }

    /// Every kind of new file comes out byte for byte as `git diff --no-index /dev/null` prints it:
    /// text with and without a last newline, empty, binary, executable, a name with spaces, quotes,
    /// a backslash, Chinese letters or control characters, and a symlink (which goes through git
    /// itself).
    #[test]
    fn new_files_read_as_git_prints_them() {
        use crate::process::Start;
        use crate::testkit::system::odd;
        let dir = crate::testkit::scratch::dir("new-files");
        let git = |args: &[&str]| {
            assert!(super::super::command(&dir).args(args).start_status().unwrap().success(), "git {args:?}")
        };
        git(&["init", "-q"]);
        let files: &[(&str, &[u8])] = &[
            ("研究.md", "# 笔记\n内容\n".as_bytes()),
            ("nonl.txt", b"no newline"),
            ("empty.txt", b""),
            ("b.bin", b"bin\0ary\n"),
            ("with space.txt", b"x\n"),
            ("q\"t.txt", b"q\"uote\n"),
            ("t\tb.txt", b"tab\n"),
            ("back\\slash.txt", b"b\n"),
            ("new\nline.txt", b"n\n"),
            ("cr\r.txt", b"r\n"),
            ("bell\x07bs\x08vt\x0bff\x0c.txt", b"c\n"),
            ("soh\x01del\x7f.txt", b"o\n"),
            ("lines.txt", b"1\n2\n3\n\n5\n"),
        ];
        for (name, body) in files {
            std::fs::write(dir.join(odd(name)), body).unwrap();
        }
        std::fs::write(dir.join("run.sh"), "#!/bin/sh\necho\n").unwrap();
        crate::sys::make_executable(&dir.join("run.sh")).unwrap();
        crate::sys::link("nonl.txt", dir.join("link")).unwrap();
        let odd_names: Vec<String> = files.iter().map(|(n, _)| odd(n)).collect();
        let names: Vec<&str> = odd_names.iter().map(String::as_str).chain(["run.sh", "link"]).collect();
        let theirs: String = names
            .iter()
            .map(|p| super::super::output(&dir, &[&NO_INDEX[..], &["--", "/dev/null", p]].concat()))
            .collect();
        assert_eq!(new_file_diffs(&dir, &names), theirs);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Where git changes line endings (`core.autocrlf`, or the repository's attributes), a new file reads as
    /// git would store it, as `git diff --no-index` prints it; one not to be changed, or with a program of
    /// its own to go through, as it is.
    #[test]
    fn new_files_read_with_the_line_endings_git_stores() {
        let dir = crate::testkit::scratch::dir("new-files-crlf");
        let git = |args: &[&str]| crate::testkit::git(&dir, args);
        git(&["init", "-q"]);
        for (name, body) in [
            ("预 算.md", &b"a\r\nb\r\n"[..]),
            ("mixed.txt", b"a\nb\r\n\r\nlast"),
            ("lf.txt", b"a\nb\n"),
            ("cr.txt", b"a\rb\n"),
            ("b.bin", b"a\0\r\n"),
            ("kept.bat", b"a\r\n"),
            ("big.psd", b"a\r\n"),
        ] {
            std::fs::write(dir.join(name), body).unwrap();
        }
        std::fs::write(dir.join(".gitattributes"), "*.bat -text\n*.psd filter=made-up\n").unwrap();
        let names = ["预 算.md", "mixed.txt", "lf.txt", "cr.txt", "b.bin", "kept.bat"];
        let theirs = || -> String {
            let one = |p| super::super::output(&dir, &[&NO_INDEX[..], &["--", "/dev/null", p]].concat());
            names.map(one).concat()
        };
        for (setting, ends) in [("false", 5), ("true", 1), ("input", 1)] {
            git(&["config", "core.autocrlf", setting]);
            let ours = new_file_diffs(&dir, &names);
            assert_eq!(ours, theirs(), "autocrlf={setting}");
            assert_eq!(ours.matches("\r\n").count(), ends, "autocrlf={setting}: {ours:?}");
            assert!(new_file_diffs(&dir, &["big.psd"]).ends_with("+a\r\n"), "autocrlf={setting}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
