//! The rules on how code and docs name each other: every reference from code to the doc library
//! names a section that exists, every source path a current doc names exists, and a file anchors
//! a section once. They read the sources through the helpers of `architecture.rs`.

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

/// Build output a current doc may name though the repository does not hold it.
const BUILD_OUTPUT: &[&str] = &["backend/target", "frontend/web/dist", "frontend/macos/.build"];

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
        .filter(|path| !BUILD_OUTPUT.iter().any(|built| path.starts_with(built)))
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
               `frontend/web/dist/index.html`, one file per `backend/src/assets/employees/<id>.md`.";
    assert_eq!(missing_sources(doc), [(1, "backend/src/no_such_file.rs".to_string())]);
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
