//! The rules on how code and docs name each other: every reference from code to the doc library
//! names a section that exists, every source path a current doc names exists, and a file anchors
//! a section once, at a symbol and not in its header. They read the sources through the helpers
//! of `architecture.rs`.

use super::{rel, root, sources};
use std::fs;
use std::path::PathBuf;

/// The doc library's categories: a path `docs/<category>/<file>.md` names one of its documents.
const DOC_CATEGORIES: &[&str] =
    &["architecture", "domains", "interfaces", "operations", "decisions", "research", "review"];

/// Whether `file` is named as the doc library names its documents: `<YYYYMMDD>-<topic>.md`, or a
/// category's `index.md`.
fn library_file(file: &str) -> bool {
    let dated = |(date, topic): (&str, &str)| {
        date.len() == 8
            && date.bytes().all(|b| b.is_ascii_digit())
            && topic.starts_with(|c: char| c.is_ascii_lowercase())
            && topic.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };
    file == "index.md" || file.strip_suffix(".md").and_then(|f| f.split_once('-')).is_some_and(dated)
}

/// Where `line` names the doc library: each doc anchor (the project-doc mark, then a path under
/// `docs/`), and each plain `docs/<category>/<file>.md` or `docs/index.md`, with its `#section`
/// when it gives one (`see docs/…md#id`). Another path under `docs/` (a test's `docs/a.md`) is
/// not the library's, and is left alone.
fn doc_refs(line: &str) -> Vec<&str> {
    // Spelled in two halves, so this line is not taken for an anchor itself.
    let mark = concat!("@project", "-doc ");
    line.match_indices("docs/")
        .filter_map(|(at, _)| {
            let rest = &line[at..];
            let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || "_-./#".contains(c))).unwrap_or(rest.len());
            let target = rest[..end].trim_end_matches('.');
            let before = &line[..at];
            let anchored = before.ends_with(mark);
            let in_a_word = before.chars().next_back().is_some_and(|c| c.is_alphanumeric() || "_-./".contains(c));
            let doc = target.split('#').next().unwrap_or_default();
            let library = match doc.split('/').collect::<Vec<_>>()[..] {
                ["docs", "index.md"] => true,
                ["docs", category, file] => DOC_CATEGORIES.contains(&category) && library_file(file),
                _ => false,
            };
            (anchored || (library && !in_a_word)).then_some(target)
        })
        .collect()
}

/// Whether `target` (`docs/…md`, perhaps with `#id`) names a document that exists and, with an
/// id, a section the document marks with an `<a id>` tag.
fn names_a_section(target: &str) -> bool {
    let (doc, id) = target.split_once('#').map_or((target, None), |(d, id)| (d, Some(id)));
    fs::read_to_string(root().join(doc)).is_ok_and(|d| id.is_none_or(|id| d.contains(&format!("<a id=\"{id}\"></a>"))))
}

/// The references to the doc library in `text` that name nothing, with their line numbers.
fn broken_doc_refs(text: &str) -> Vec<(usize, String)> {
    let mut broken = Vec::new();
    for (i, line) in text.lines().enumerate() {
        for target in doc_refs(line).into_iter().filter(|t| !names_a_section(t)) {
            broken.push((i + 1, target.to_string()));
        }
    }
    broken
}

/// Build output and installed dependencies a current doc may name though the repository does not
/// hold them (a fresh worktree has none of them).
const BUILD_OUTPUT: &[&str] = &["backend/target", "backend/e2e/browser/node_modules", "frontend/macos/.build"];

/// The source paths `line` of a doc writes in backticks (`backend/…`, `frontend/…`), without the
/// `:line` or `#…` after one. A path with a placeholder (`<id>.md`, `*`, `{a,b}`) names no one
/// file, and build output is not in the repository: both are left out.
fn source_paths(line: &str) -> Vec<&str> {
    let line_number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit() || b == b'-');
    line.split('`')
        .skip(1)
        .step_by(2)
        .filter(|s| s.starts_with("backend/") || s.starts_with("frontend/"))
        .filter(|s| !s.contains(|c: char| c.is_whitespace() || "<>*{}$…|".contains(c)))
        .map(|s| {
            let s = s.split('#').next().unwrap_or_default();
            let s = s.rsplit_once(':').filter(|(_, n)| line_number(n)).map_or(s, |(path, _)| path);
            s.trim_end_matches('/')
        })
        .filter(|path| {
            !BUILD_OUTPUT
                .iter()
                .any(|built| path.strip_prefix(built).is_some_and(|r| r.is_empty() || r.starts_with('/')))
        })
        .collect()
}

/// The source paths in the doc `text` that do not exist, with their line numbers.
fn missing_sources(text: &str) -> Vec<(usize, String)> {
    let mut missing = Vec::new();
    for (i, line) in text.lines().enumerate() {
        for path in source_paths(line).into_iter().filter(|p| !root().join(p).exists()) {
            missing.push((i + 1, path.to_string()));
        }
    }
    missing
}

/// The code, scripts and workflows that may name the doc library.
fn code_files() -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = vec![root().join("justfile")];
    for dir in ["backend", "frontend", ".github"] {
        files.extend(sources(dir, &["rs", "swift", "ts", "tsx", "py", "sh", "js", "mjs", "yml", "yaml", "toml"]));
    }
    files
}

/// Every place code, scripts and workflows name the doc library, as a doc anchor or in plain text
/// (`see docs/…md#id`), names a document that exists and, with an id, a section it marks with an
/// `<a id>` tag: a document or section renamed, moved or deleted takes its references along (the
/// project-doc skill's anchor rules, kept by the test instead).
#[test]
fn every_doc_reference_names_a_section() {
    let mut broken = Vec::new();
    for path in code_files() {
        let text = fs::read_to_string(&path).unwrap_or_default();
        broken.extend(broken_doc_refs(&text).into_iter().map(|(n, target)| format!("{}:{n}: {target}", rel(&path))));
    }
    assert!(
        broken.is_empty(),
        "point the reference at a document and section that exist, or move it with its section:\n{}",
        broken.join("\n")
    );
}

/// The current docs (the root index and the architecture, domains, interfaces and operations
/// categories) name only source paths that exist: a file moved or renamed takes the docs that name
/// it along. ADRs, research and review reports are snapshots of their day and keep the paths of
/// their time.
#[test]
fn current_docs_name_source_paths_that_exist() {
    let mut docs = vec![root().join("docs/index.md")];
    for category in ["architecture", "domains", "interfaces", "operations"] {
        docs.extend(sources(&format!("docs/{category}"), &["md"]));
    }
    let mut missing = Vec::new();
    for doc in docs {
        let text = fs::read_to_string(&doc).unwrap_or_default();
        missing.extend(missing_sources(&text).into_iter().map(|(n, path)| format!("{}:{n}: {path}", rel(&doc))));
    }
    assert!(missing.is_empty(), "write the path the code is at now:\n{}", missing.join("\n"));
}

/// The two checks above catch a reference to nothing, and leave alone what is not theirs: a test's
/// own `docs/a.md`, a path with a placeholder, build output. The paths are spelled in pieces so
/// the checks do not read this test's own lines as references.
#[test]
fn a_reference_to_nothing_is_caught() {
    let code = [
        concat!("// @project", "-doc docs/", "architecture/20261116-modules.md#no_such_section"),
        concat!("// see docs/", "domains/20261031-no_such_doc.md#rules."),
        concat!("// a test writes docs/", "a.md and docs/", "old/notes.md"),
        concat!("// (docs/", "architecture/20261116-modules.md#enforced_rules)"),
    ];
    let broken = broken_doc_refs(&code.join("\n"));
    let found: Vec<(usize, &str)> = broken.iter().map(|(n, t)| (*n, t.rsplit('#').next().unwrap())).collect();
    assert_eq!(found, [(1, "no_such_section"), (2, "rules")]);

    let doc = "Built from `backend/src/main.rs:12`, kept in `backend/src/no_such_file.rs`, served from \
               `frontend/macos/.build/debug/Janus`, one file per `backend/crates/janus-assets/employees/<id>.md`.\n\
               Ignored: `backend/e2e/browser/node_modules/`, `backend/e2e/browser/node_modules/.bin/playwright`; \
               not build output: `backend/e2e/browser/node_modules_list.txt`, `backend/targets.ts`.";
    assert_eq!(
        missing_sources(doc),
        [
            (1, "backend/src/no_such_file.rs".to_string()),
            (2, "backend/e2e/browser/node_modules_list.txt".to_string()),
            (2, "backend/targets.ts".to_string()),
        ]
    );
}

/// The doc anchors in `text` that point at a section an anchor above them in the same text already
/// points at, with their line numbers.
fn repeated_anchors(text: &str) -> Vec<(usize, String)> {
    // Spelled in two halves, so this line is not taken for an anchor itself.
    let mark = concat!("@project", "-doc ");
    let mut seen = std::collections::HashSet::new();
    let mut repeated = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let Some((_, rest)) = line.split_once(mark) else { continue };
        let target = rest.split_whitespace().next().unwrap_or_default();
        if !seen.insert(target) {
            repeated.push((i + 1, target.to_string()));
        }
    }
    repeated
}

/// A file points at a section once, at the entry of the rule, however many of its symbols carry
/// the rule out: an anchor on every helper weighs less each, and goes stale with each one moved.
/// Symbols that carry out different rules of one section point at its subsections instead (the
/// project-doc skill's anchor rules, kept by the test).
#[test]
fn a_file_anchors_a_section_once() {
    let mut repeated = Vec::new();
    for path in code_files() {
        let text = fs::read_to_string(&path).unwrap_or_default();
        repeated.extend(repeated_anchors(&text).into_iter().map(|(n, target)| format!("{}:{n}: {target}", rel(&path))));
    }
    assert!(
        repeated.is_empty(),
        "keep the anchor at the rule's entry and drop the rest, or point each symbol at the subsection it carries out:\n{}",
        repeated.join("\n")
    );
}

/// The check above catches a second anchor to one section in a file, and leaves alone anchors to
/// other sections of the same document.
#[test]
fn a_second_anchor_to_a_section_is_caught() {
    let code = [
        concat!("// @project", "-doc docs/", "domains/20261206-run_workdir.md#workdir_merge"),
        "fn merge_at_delivery() {}",
        concat!("// @project", "-doc docs/", "domains/20261206-run_workdir.md#workdir_handback"),
        "fn hand_back() {}",
        concat!("// @project", "-doc docs/", "domains/20261206-run_workdir.md#workdir_merge"),
        "fn merge_target() {}",
    ];
    let found: Vec<(usize, String)> = repeated_anchors(&code.join("\n"));
    assert_eq!(found, [(5, concat!("docs/", "domains/20261206-run_workdir.md#workdir_merge").to_string())]);
}

/// What a line of a source file is, for telling a file's header from its declarations.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    Blank,
    /// Belongs to the file, not to the declaration after it: an import (`use`, `import`, each line
    /// of one that spans several), a Rust inner doc or attribute (`//!`, `#![…]`), a shebang.
    File,
    /// Goes with the declaration after it, when nothing else comes between: a comment, an attribute.
    Leading,
    Code,
}

/// What each line of `lines`, a source file in the language of `ext`, is.
fn line_kinds(lines: &[&str], ext: &str) -> Vec<Line> {
    // An import goes on to the next line until it ends: a Rust `use` at its `;`, a TypeScript or
    // JavaScript `import` at the quoted module it is from; a Swift `import` is one line.
    let unfinished = |s: &str| match ext {
        "rs" => !s.ends_with(';'),
        "swift" => false,
        _ => !s.contains(['"', '\'']),
    };
    let (mut in_import, mut in_block) = (false, false);
    lines
        .iter()
        .map(|line| {
            let s = line.trim();
            if in_block {
                in_block = !s.contains("*/");
                return Line::Leading;
            }
            if in_import {
                in_import = unfinished(s);
                return Line::File;
            }
            let import = match ext {
                "rs" => ["use ", "pub use ", "pub(crate) use ", "pub(super) use ", "extern crate "]
                    .iter()
                    .any(|p| s.starts_with(p)),
                "swift" => s.starts_with("import ") || s.starts_with("@testable import "),
                _ => s.starts_with("import ") || s.starts_with("import{"),
            };
            if s.is_empty() {
                Line::Blank
            } else if import {
                in_import = unfinished(s);
                Line::File
            } else if s.starts_with("//!") || s.starts_with("#![") || s.starts_with("#!/") {
                Line::File
            } else if s.starts_with("//") || s.starts_with('*') {
                Line::Leading
            } else if s.starts_with("/*") {
                in_block = !s.contains("*/");
                Line::Leading
            } else if s.starts_with("#[") || s.starts_with('@') {
                Line::Leading
            } else {
                Line::Code
            }
        })
        .collect()
}

/// The doc anchors in the header of `text`, a source file in the language of `ext`, with their line
/// numbers: an anchor before the file's first declaration that is not in the comments right above
/// it (a blank line, an import or the module's doc comes between, or nothing follows).
fn header_anchors(text: &str, ext: &str) -> Vec<(usize, String)> {
    // Spelled in two halves, so this line is not taken for an anchor itself.
    let mark = concat!("@project", "-doc ");
    let lines: Vec<&str> = text.lines().collect();
    let kinds = line_kinds(&lines, ext);
    let first = kinds.iter().position(|k| *k == Line::Code).unwrap_or(lines.len());
    let mut found = Vec::new();
    for i in 0..first {
        let Some((_, rest)) = lines[i].split_once(mark) else { continue };
        let attached = first < lines.len() && kinds[i + 1..first].iter().all(|k| *k == Line::Leading);
        if !attached {
            found.push((i + 1, rest.split_whitespace().next().unwrap_or_default().to_string()));
        }
    }
    found
}

/// A doc anchor sits by the symbol or block it explains (the entry of a flow, the type that holds
/// the rule, the code closest to it), not in a file's header, where it says nothing of which code
/// it is for. The file's own subject goes in its module doc (the project-doc skill's anchor rules,
/// kept by the test).
#[test]
fn no_doc_anchor_sits_in_a_file_header() {
    let languages = ["rs", "swift", "ts", "tsx", "js", "mjs"];
    let mut found = Vec::new();
    for path in code_files() {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default();
        if !languages.contains(&ext) {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap_or_default();
        found.extend(header_anchors(&text, ext).into_iter().map(|(n, target)| format!("{}:{n}: {target}", rel(&path))));
    }
    assert!(
        found.is_empty(),
        "move the anchor to the symbol it explains, after its doc comment:\n{}",
        found.join("\n")
    );
}

/// The check above catches an anchor in a file's header, before or after its imports and module
/// doc, and leaves alone an anchor in the comments of the first declaration.
#[test]
fn an_anchor_in_a_file_header_is_caught() {
    let anchor = concat!("// @project", "-doc docs/", "domains/20261031-run_lifecycle.md#dispatch_queue");
    let rust = [
        "//! The dispatch queue.",
        anchor,
        "",
        "use std::collections::{",
        "    VecDeque,",
        "};",
        "",
        "/// The queue.",
        anchor,
        "#[derive(Debug)]",
        "pub struct Queue;",
    ];
    assert_eq!(header_anchors(&rust.join("\n"), "rs").iter().map(|(n, _)| *n).collect::<Vec<_>>(), [2]);
    let rust = [anchor, "//! The dispatch queue.", "", "pub struct Queue;"];
    assert_eq!(header_anchors(&rust.join("\n"), "rs").iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1]);
    let rust = ["//! The dispatch queue.", anchor, "use std::fmt;", "", "pub struct Queue;"];
    assert_eq!(header_anchors(&rust.join("\n"), "rs").iter().map(|(n, _)| *n).collect::<Vec<_>>(), [2]);

    let swift = [
        "import SwiftUI",
        "",
        "// The queue's pages.",
        anchor,
        "",
        "/// The queue.",
        anchor,
        "@MainActor",
        "struct QueueView: View {}",
    ];
    assert_eq!(header_anchors(&swift.join("\n"), "swift").iter().map(|(n, _)| *n).collect::<Vec<_>>(), [4]);
    let swift = ["import SwiftUI", "", "/// The queue.", anchor, "struct QueueView: View {}"];
    assert!(header_anchors(&swift.join("\n"), "swift").is_empty());

    let ts = ["import {", "  a,", "} from \"./a\";", anchor, "", "export function queue() {}"];
    assert_eq!(header_anchors(&ts.join("\n"), "ts").iter().map(|(n, _)| *n).collect::<Vec<_>>(), [4]);
    let ts = ["import {", "  a,", "} from \"./a\";", "", "/** The queue. */", anchor, "export function queue() {}"];
    assert!(header_anchors(&ts.join("\n"), "ts").is_empty());
}
