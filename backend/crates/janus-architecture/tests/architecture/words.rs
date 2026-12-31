//! What names a Mac or a part of macOS is written inside `here!`, which says it on Windows as Windows does, or
//! stands in a text that only a Mac shows.

use super::{production, rel, root, service_sources};
use janus_base::lang::says;
use janus_base::sys::Os;
use std::collections::BTreeMap;
use std::fs;

/// Files with texts only a Mac shows, how many of their literals name it, and why Windows never says them. One more
/// is looked at before it is counted here.
const ON_A_MAC_ALONE: &[(&str, usize, &str)] = &[
    ("backend/crates/janus-access/src/other_devices.rs", 2, "the firewall of macOS, asked only there"),
    (
        "backend/crates/janus-agents/src/computer_use/view.rs",
        8,
        "the permissions of macOS, and the text for each system side by side",
    ),
    ("backend/crates/janus-agents/src/host_env.rs", 1, "the folder's own name"),
    (
        "backend/crates/janus-agents/src/kinds/antigravity.rs",
        2,
        "what the catalog says of its sign-ins, which `catalog::to_json` says for the system",
    ),
    (
        "backend/crates/janus-agents/src/kinds/claude.rs",
        3,
        "the sign-in the keychain holds, looked for only where there is one",
    ),
    ("backend/crates/janus-agents/src/lib.rs", 1, "a log line about the keychain"),
    ("backend/crates/janus-base/src/lang.rs", 5, "the words themselves"),
    ("backend/crates/janus-base/src/sys/unix.rs", 10, "the Mac's side of `sys`"),
    (
        "backend/crates/janus-migrations/src/steps/steward_words.rs",
        4,
        "what the steward's conversation has from before, on either system, to be taken away",
    ),
    (
        "backend/crates/janus-setup/src/view/mod.rs",
        1,
        "the English of the catalog's label on a Mac, beside that on Windows",
    ),
    ("backend/crates/janus-steward/src/connectors/apple.rs", 2, "Apple's apps"),
    ("backend/crates/janus-steward/src/connectors/collect.rs", 1, "Apple's apps"),
    ("backend/crates/janus-steward/src/connectors/flow.rs", 17, "Apple's apps"),
    ("backend/crates/janus-steward/src/connectors/mod.rs", 9, "Apple's apps, and that only a Mac has them"),
    ("backend/crates/janus-steward/src/connectors/view.rs", 18, "Apple's apps"),
    (
        "backend/crates/janus-steward/src/sources/mod.rs",
        5,
        "Apple's apps and Notification Center, and that only a Mac has them",
    ),
    ("backend/crates/janus-steward/src/sources/notifications.rs", 2, "Notification Center"),
    ("backend/crates/janus-steward/src/tidy/trash.rs", 1, "the folder a test has for a Trash"),
];

/// What Windows has no such thing as.
fn names_a_mac(text: &str) -> bool {
    let word = |w: &str| {
        text.match_indices(w).any(|(at, _)| {
            let beside = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
            !beside(text[..at].chars().next_back()) && !beside(text[at + w.len()..].chars().next())
        })
    };
    ["macOS", "访达", "钥匙串", "系统设置", "System Settings", "废纸篓"].iter().any(|w| text.contains(w))
        || text.to_lowercase().contains("keychain")
        || ["Mac", "Finder", "Trash"].into_iter().any(word)
}

/// A string literal of Rust code: its line, its text as the program has it, and whether `here!` says it.
struct Literal {
    line: usize,
    text: String,
    here: bool,
}

fn literals(code: &str) -> Vec<Literal> {
    let bytes = code.as_bytes();
    let (mut found, mut open, mut i, mut line) = (Vec::new(), Vec::new(), 0, 1);
    while i < bytes.len() {
        let rest = &code[i..];
        // How far this token goes, and the text of a string.
        let (len, text) = if rest.starts_with("//") {
            (rest.find('\n').unwrap_or(rest.len()), None)
        } else if let Some(raw) = raw_string(code, i) {
            raw
        } else if rest.starts_with('"') {
            string(rest)
        } else if let Some(len) = character(rest) {
            (len, None)
        } else {
            match bytes[i] {
                b'(' | b'[' | b'{' => open.push(code[..i].ends_with("here!")),
                b')' | b']' | b'}' => _ = open.pop(),
                _ => {}
            }
            (rest.chars().next().map_or(1, char::len_utf8), None)
        };
        if let Some(text) = text {
            found.push(Literal { line, text, here: open.last() == Some(&true) });
        }
        line += rest[..len].matches('\n').count();
        i += len;
    }
    found
}

fn raw_string(code: &str, at: usize) -> Option<(usize, Option<String>)> {
    let named = code[..at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let after = code[at..].strip_prefix('r').filter(|_| !named || code[..at].ends_with('b'))?;
    let hashes = after.len() - after.trim_start_matches('#').len();
    let body = after[hashes..].strip_prefix('"')?;
    let end = body.find(&format!("\"{}", "#".repeat(hashes)))?;
    Some((1 + hashes + 1 + end + 1 + hashes, Some(body[..end].to_string())))
}

fn string(rest: &str) -> (usize, Option<String>) {
    let (mut text, mut chars) = (String::new(), rest.char_indices().skip(1).peekable());
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return (at + 1, Some(text)),
            '\\' => match chars.next() {
                // The line goes on after its indent.
                Some((_, '\n')) => while chars.next_if(|(_, c)| c.is_whitespace()).is_some() {},
                Some((_, 'n')) => text.push('\n'),
                Some((_, c)) => text.push(c),
                None => {}
            },
            c => text.push(c),
        }
    }
    (rest.len(), Some(text))
}

/// The length of a character literal, whose quote is no lifetime's.
fn character(rest: &str) -> Option<usize> {
    let body = rest.strip_prefix('\'')?;
    let mut chars = body.char_indices();
    match chars.next()?.1 {
        '\\' => {
            chars.next();
            chars.find(|(_, c)| *c == '\'').map(|(at, _)| at + 2)
        }
        _ => chars.next().filter(|(_, c)| *c == '\'').map(|(at, _)| at + 2),
    }
}

#[test]
fn a_literal_is_read_as_the_compiler_reads_it() {
    let read = |code: &str| literals(code).into_iter().map(|l| (l.line, l.text, l.here)).collect::<Vec<_>>();
    let code = r##"// "no"
let a: &'static str = here!(l, "这台 Mac \
         上", other("x"), '"');
tr!(l, r#"a "b""#, "\"c\"");"##;
    let said = [(2, "这台 Mac 上", true), (3, "x", false), (4, "a \"b\"", false), (4, "\"c\"", false)];
    assert_eq!(read(code), said.map(|(line, text, here)| (line, text.to_string(), here)));
    assert!(
        names_a_mac("这台 Mac 上")
            && names_a_mac("in the Finder")
            && !names_a_mac("Machine")
            && !names_a_mac("TrashOp")
    );
}

/// Every text that names a Mac is said through `here!`, and what `here!` makes of it for Windows names none; on a Mac
/// it stays as it is written.
// @project-doc docs/architecture/20261116-modules.md#enforced_rules
#[test]
fn a_macs_words_are_said_through_here() {
    let (mut found, mut alone) = (Vec::new(), BTreeMap::new());
    for path in service_sources() {
        let file = rel(&path);
        let text = fs::read_to_string(&path).unwrap();
        for Literal { line, text, here } in literals(&production(&path, &text)) {
            if here {
                assert_eq!(says(Os::Macos, &text), text);
                if names_a_mac(&says(Os::Windows, &text)) {
                    found.push(format!("{file}:{line}: Windows still says a Mac's words: {text}"));
                }
                // One in the braces would be reworded with the text, a name the person gave as well.
                if text
                    .match_indices('{')
                    .any(|(at, _)| text[at + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '_'))
                {
                    found.push(format!(
                        "{file}:{line}: give `here!` its values after the texts, not in the braces: {text}"
                    ));
                }
            } else if names_a_mac(&text) {
                alone.entry(file.clone()).or_insert_with(Vec::new).push(format!("{file}:{line}: {text}"));
            }
        }
    }
    let counted: Vec<&str> = alone.keys().map(String::as_str).collect();
    for (file, texts) in &alone {
        let allowed = ON_A_MAC_ALONE.iter().find(|(f, ..)| f == file).map_or(0, |(_, n, _)| *n);
        if texts.len() != allowed {
            found.push(format!("{} literals name a Mac, {allowed} are known:\n  {}", texts.len(), texts.join("\n  ")));
        }
    }
    for (file, ..) in ON_A_MAC_ALONE.iter().filter(|(f, ..)| !counted.contains(f)) {
        found.push(format!("{file} names no Mac any more: take it off ON_A_MAC_ALONE"));
    }
    assert!(
        found.is_empty(),
        "write them with `here!`, or count them in ON_A_MAC_ALONE when only a Mac shows them:\n{}",
        found.join("\n")
    );
}

/// The texts kept as files: the guide of the `janus` command is said as `here!` says, the others name no Mac.
#[test]
fn the_texts_kept_as_files_name_no_mac_on_windows() {
    for path in super::sources("backend/crates/janus-assets", &["md", "html"]) {
        let (file, text) = (rel(&path), fs::read_to_string(&path).unwrap());
        let shown = if file.contains("/cli/guide.") { says(Os::Windows, &text) } else { text };
        let named: Vec<_> = shown.lines().filter(|l| names_a_mac(l)).collect();
        assert!(named.is_empty(), "{file}: {named:#?}");
    }
    assert!(root().join("backend/crates/janus-assets/cli/guide.zh.md").exists());
}
