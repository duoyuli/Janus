//! The repository's rules that a reader could check by eye, checked by `cargo test` instead so CI
//! keeps them. Each rule reads the source as text; a rule that needs an exception names it in its
//! test, with the reason. The doc below lists every rule, one line per test.
// @project-doc docs/architecture/20261116-modules.md#enforced_rules

use std::fs;
use std::path::{Path, PathBuf};

/// The repository root: this crate lives in `backend/`.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

/// Every file under `dir` (relative to the root) whose extension is one of `exts`, skipping
/// build output and installed dependencies.
fn sources(dir: &str, exts: &[&str]) -> Vec<PathBuf> {
    fn walk(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !matches!(name.as_str(), "target" | ".build" | "node_modules" | "dist" | "__pycache__") {
                    walk(&path, exts, out);
                }
            } else if path.extension().is_some_and(|e| exts.contains(&e.to_string_lossy().as_ref())) {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(&root().join(dir), exts, &mut out);
    out.sort();
    out
}

fn rel(path: &Path) -> String {
    path.strip_prefix(root()).unwrap_or(path).display().to_string()
}

/// A Rust file's service code: none for a file of tests (`tests.rs`, `<area>_tests.rs`, `testkit.rs`,
/// the files under a `tests/` or `flow_tests/` directory), the code before the first `#[cfg(test)]`
/// otherwise.
/// Tests may do what the service may not (run `git` directly to set up a repository).
fn production<'a>(path: &Path, text: &'a str) -> &'a str {
    let r = rel(path);
    let test_file = ["/tests.rs", "_tests.rs", "/testkit.rs", "/tests/", "/flow_tests/"].iter().any(|t| r.contains(t));
    if test_file { "" } else { text.find("#[cfg(test)]").map_or(text, |at| &text[..at]) }
}

/// Rule 4 of the merge checklist: no source file over 2000 lines, in any language.
#[test]
fn no_source_file_is_over_2000_lines() {
    let mut long = Vec::new();
    for dir in ["backend", "frontend", ".github"] {
        for path in sources(dir, &["rs", "swift", "ts", "tsx", "py", "js", "sh"]) {
            let lines = fs::read_to_string(&path).unwrap_or_default().lines().count();
            if lines > 2000 {
                long.push(format!("{} has {lines} lines", rel(&path)));
            }
        }
    }
    assert!(long.is_empty(), "split these by responsibility first (AGENTS.md rule 4):\n{}", long.join("\n"));
}

/// Rule 2: a lint is fixed, not silenced. An `allow` or `expect` that is truly needed says why
/// on the line above.
#[test]
fn no_lint_is_silenced_without_a_reason() {
    let mut silenced = Vec::new();
    for path in sources("backend", &["rs"]) {
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let t = line.trim_start();
            let attr = ["#[allow(", "#![allow(", "#[expect(", "#![expect("].iter().any(|a| t.starts_with(a));
            let reason = i > 0 && lines[i - 1].trim_start().starts_with("//");
            if attr && !reason {
                silenced.push(format!("{}:{}: {t}", rel(&path), i + 1));
            }
        }
    }
    assert!(silenced.is_empty(), "fix the lint or say why above it (AGENTS.md rule 2):\n{}", silenced.join("\n"));
}

/// Rule 7: unused code is deleted, not kept alive with `let _ = name;`. Discarding a value a call
/// returns (`let _ = tx.send(..)`) is a different thing and stays allowed.
#[test]
fn no_binding_is_kept_alive_with_a_placeholder() {
    let mut kept = Vec::new();
    for path in sources("backend", &["rs"]) {
        for (i, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
            let t = line.trim();
            if let Some(name) = t.strip_prefix("let _ = ").and_then(|r| r.strip_suffix(';'))
                && !name.is_empty()
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '&')
            {
                kept.push(format!("{}:{}: {t}", rel(&path), i + 1));
            }
        }
    }
    assert!(kept.is_empty(), "delete what is not used (AGENTS.md rule 7):\n{}", kept.join("\n"));
}

/// A conversation's key (`subtask:<id>`, `member:<id>`) is written in `run_view/sessions.rs` alone, and
/// never taken apart again: code that knows the subtask or the member keeps it as such (rule 10).
#[test]
fn conversation_keys_are_made_in_one_place() {
    let mut found = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        if rel(&path) == "backend/src/run_view/sessions.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains("\"subtask:") || line.contains("\"member:") {
                found.push(format!("{}:{}: {}", rel(&path), i + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "use sessions::subtask_key / member_key, or the typed subtask or member:\n{}",
        found.join("\n")
    );
}

/// A route's `?lang=` is read by the `Wording` extractor alone, so that every route takes and
/// refuses the same languages: no query of the HTTP handlers has a `lang` of its own.
#[test]
fn routes_read_the_language_through_wording() {
    let mut found = Vec::new();
    for path in sources("backend/src/http", &["rs"]) {
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.trim_start().starts_with("lang: Option<String>") || line.contains("Lang::parse(") {
                found.push(format!("{}:{}: {}", rel(&path), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "take `Wording(lang): Wording` instead:\n{}", found.join("\n"));
}

/// A route reads its body through `Body` and its query through `Params`, so that a request it
/// cannot read is refused in words like every other refusal, not with axum's English 415 or 422.
#[test]
fn routes_read_bodies_and_queries_through_janus_extractors() {
    let mut found = Vec::new();
    for path in sources("backend/src/http", &["rs"]) {
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if [": Json<", ": Query<", "Option<Json<", "Option<Query<"].iter().any(|p| line.contains(p)) {
                found.push(format!("{}:{}: {}", rel(&path), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "take `Body(b): Body<T>` or `Params(q): Params<T>` instead:\n{}", found.join("\n"));
}

/// A route that reads fields of its body names them in a struct it takes as `Body<T>`, so a body
/// whose fields have the wrong type is refused in words instead of read as empty, and the fields a
/// route takes are written in one place. A route that hands the whole body on takes `Body<Value>`.
#[test]
fn routes_name_the_body_fields_they_read() {
    let mut found = Vec::new();
    for path in sources("backend/src/http", &["rs"]) {
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if ["body[", "body.get("].iter().any(|p| line.contains(p)) {
                found.push(format!("{}:{}: {}", rel(&path), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "read the fields through a `Body<T>` struct instead:\n{}", found.join("\n"));
}

/// The route table of `http_api.md` says the paths outside it are not the API, so it lists every
/// route the service registers, and nothing it does not.
#[test]
fn the_route_table_lists_every_route() {
    let mut routes = std::collections::BTreeSet::new();
    let mut files = sources("backend/src/http", &["rs"]);
    files.push(root().join("backend/src/http.rs"));
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        for part in production(&path, &text).split(".route(").skip(1) {
            if let Some(rest) = part.trim_start().strip_prefix('"') {
                routes.insert(rest.split('"').next().unwrap().to_string());
            }
        }
    }
    let doc = fs::read_to_string(root().join("docs/interfaces/20261031-http_api.md")).unwrap();
    let table = doc.split("<a id=\"routes\"></a>").nth(1).unwrap().split("\n## ").nth(1).unwrap();
    let mut listed = std::collections::BTreeSet::new();
    for row in table.lines().filter(|l| l.starts_with("| ")) {
        let cells: Vec<&str> = row.split(" | ").collect();
        let Some(paths) = cells.get(1) else { continue };
        for path in paths.split('`').skip(1).step_by(2) {
            listed.insert(path.split('?').next().unwrap().to_string());
        }
    }
    let missing: Vec<_> = routes.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&routes).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "http_api.md's route table and the routes differ:\nnot listed: {missing:?}\nnot a route: {stale:?}"
    );
}

/// A write to the database whose failure is thrown away leaves what Janus holds in memory and
/// what it finds after a restart apart, without a word (a run's status, an attempt's end, an
/// event). Its error goes up with `?`, or into Janus's log with `config::logged`. A store write is
/// a call on the database (`.db.`) or on one of the writers over it: an event (`record`, `note`)
/// or a stored object (`put_*`, `save_*`).
#[test]
fn no_database_write_is_thrown_away() {
    let writes = [".db.", ".record(", ".note(", ".put_", ".save_"];
    let mut found = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            let t = line.trim();
            if t.strip_prefix("let _ = ").is_some_and(|r| writes.iter().any(|w| r.contains(w))) {
                found.push(format!("{}:{}: {t}", rel(&path), i + 1));
            }
        }
    }
    assert!(found.is_empty(), "pass the error up with `?`, or through `config::logged`:\n{}", found.join("\n"));
}

/// `config::log` puts `janus: ` before each line of Janus's log, so a line never says it twice
/// and every line says it once.
#[test]
fn the_log_prefix_is_written_once() {
    let mut found = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        if rel(&path) == "backend/src/config.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains("\"janus: ") {
                found.push(format!("{}:{}: {}", rel(&path), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "config::log adds `janus: ` itself:\n{}", found.join("\n"));
}

/// Logs are appended to through `util::open_log`, which makes the folder first: a log whose
/// folder is missing is not silently left unwritten.
#[test]
fn logs_are_opened_in_one_place() {
    let mut found = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        if rel(&path) == "backend/src/util.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains(".append(true)") {
                found.push(format!("{}:{}: {}", rel(&path), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "open a log with crate::util::open_log:\n{}", found.join("\n"));
}

/// `git.rs` is where the service runs `git`: its `command` clears the variables that point
/// elsewhere, never waits for a terminal and keeps out of the agents' `index.lock`.
#[test]
fn only_git_rs_runs_git() {
    only_one_file_runs("git", "backend/src/git.rs", "run git through crate::git");
}

/// npm installs never run a package's install scripts: every install goes through
/// `adapters::npm_install`, which adds `--ignore-scripts`.
#[test]
fn only_adapters_rs_runs_npm() {
    only_one_file_runs("npm", "backend/src/adapters.rs", "install with crate::adapters::npm_install");
}

/// The service code outside `file` that starts `program` itself.
fn only_one_file_runs(program: &str, file: &str, fix: &str) {
    let started = format!("Command::new(\"{program}\")");
    let mut direct = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        if rel(&path) == file {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains(&started) {
                direct.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(direct.is_empty(), "{fix}:\n{}", direct.join("\n"));
}

/// `util.rs` is where bytes become hex digits and where the system's random bytes are read: one
/// encoding for every hash and token, one place that fails when there is no randomness.
#[test]
fn only_util_rs_writes_hex_and_reads_randomness() {
    let mut elsewhere = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        if rel(&path) == "backend/src/util.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains(":02x}") || line.contains("/dev/urandom") {
                elsewhere.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(elsewhere.is_empty(), "use crate::util::hex and crate::util::random_bytes:\n{}", elsewhere.join("\n"));
}

/// `text.rs` writes numbers for people (`num`, `compact`, `money`): a count reads the same on the
/// run card, the bill and the library.
#[test]
fn only_text_rs_writes_numbers_for_people() {
    let mut elsewhere = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        if rel(&path) == "backend/src/text.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains("is_multiple_of(3)") || line.contains("(1e9, \"B\")") {
                elsewhere.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(elsewhere.is_empty(), "use crate::text::{{num, compact, money}}:\n{}", elsewhere.join("\n"));
}

/// An event's kind is `EventKind` everywhere but where it is declared: a kind matched as a string
/// would quietly stop matching when it is renamed or misspelt, as a variant cannot.
#[test]
fn event_kinds_are_matched_as_eventkind() {
    let declared = fs::read_to_string(root().join("backend/src/events.rs")).unwrap();
    let kinds: Vec<String> = declared
        .lines()
        .filter_map(|l| l.split_once(" = \"").and_then(|(_, r)| r.split_once('"')).map(|(k, _)| format!("\"{k}\"")))
        .filter(|k| k.contains('.'))
        .collect();
    assert!(kinds.len() > 50, "read the kinds from events.rs: {kinds:?}");
    let mut strings = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        if rel(&path) == "backend/src/events.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if let Some(k) = kinds.iter().find(|k| line.contains(k.as_str())) {
                strings.push(format!("{}:{}: {k}", rel(&path), i + 1));
            }
        }
    }
    assert!(strings.is_empty(), "match crate::events::EventKind, not its string:\n{}", strings.join("\n"));
}

/// A read of a run's event log that fails is not taken for an empty log: the decisions made from it
/// (where a result is merged, whether a session read outside content, what a stream sends) would
/// quietly go wrong. Its error goes up with `?`, or into Janus's log with `config::logged` where the
/// work goes on without it.
#[test]
fn a_failed_read_of_the_event_log_is_not_taken_for_nothing() {
    // `last_merged` is the run's newest merge event.
    const READS: [&str; 6] =
        [".events(", ".events_of(", ".events_until(", ".events_of_kinds(", ".latest_event(", ".last_merged("];
    const SWALLOW: [&str; 6] = ["ok", "unwrap_or_default", "unwrap_or", "unwrap_or_else", "is_ok_and", "map_or"];
    let mut found = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        let text = fs::read_to_string(&path).unwrap();
        let code = production(&path, &text);
        for read in READS {
            for (at, _) in code.match_indices(read) {
                // The call's closing parenthesis, then what is done with its result.
                let mut depth = 0;
                let rest = &code[at + read.len() - 1..];
                let Some(end) = rest.char_indices().find_map(|(i, c)| {
                    depth += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    (depth == 0).then_some(i)
                }) else {
                    continue;
                };
                let next = rest[end + 1..].trim_start();
                let method = next
                    .strip_prefix('.')
                    .map(|m| m.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or(""));
                if method.is_some_and(|m| SWALLOW.contains(&m)) {
                    let line = code[..at].lines().count();
                    found.push(format!("{}:{line}: {read}..).{}", rel(&path), method.unwrap()));
                }
            }
        }
    }
    assert!(found.is_empty(), "pass the error up with `?`, or through `config::logged`:\n{}", found.join("\n"));
}

/// The person's home is `Config::host_home` (`JANUS_HOST_HOME`, default `HOME`), read once in
/// `config.rs`: a path the person wrote with `~` resolves against it (`util::expand_home` takes it),
/// so tests that point it at a stand-in never reach the real home.
#[test]
fn only_config_rs_reads_home() {
    let mut direct = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        if rel(&path) == "backend/src/config.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains("env::var(\"HOME\")") || line.contains("env::var_os(\"HOME\")") {
                direct.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(direct.is_empty(), "take the person's home from app.cfg.host_home:\n{}", direct.join("\n"));
}

/// A test's files go in `scratch::dir`, which keeps one folder per test process and removes the
/// ones of runs that have ended: a folder made straight in the system's temporary folder stays
/// there for good (thousands did, one per test and run), and one from `tempfile::tempdir` is gone
/// before a failing test's files can be looked at. The upgrade dry run removes its copy.
#[test]
fn tests_take_their_folders_from_scratch() {
    let mut direct = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        if ["backend/src/scratch.rs", "backend/src/migrations.rs"].contains(&rel(&path).as_str()) {
            continue;
        }
        for (i, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
            if line.contains("temp_dir()") || line.contains("tempfile::tempdir") {
                direct.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(direct.is_empty(), "take a test's folder from crate::scratch::dir:\n{}", direct.join("\n"));
}

/// One Node.js floor: the adapters, the steward and the web build run on the same Node, so the
/// check in `adapters::check_node`, `package.json`, the scripts and the current docs name one
/// version. ADRs and reviews are records of their day and keep theirs.
#[test]
fn every_place_names_one_node_floor() {
    let mut files: Vec<PathBuf> = ["README.md", "README.zh-CN.md", "justfile", "frontend/web/package.json"]
        .iter()
        .map(|f| root().join(f))
        .collect();
    files.extend(sources("backend/src", &["rs"]));
    files.extend(sources("backend/e2e", &["py"]));
    files.extend(sources("frontend/macos/scripts", &["sh"]));
    files.extend(
        sources("docs", &["md"])
            .into_iter()
            .filter(|p| !["docs/decisions/", "docs/review/", "docs/research/"].iter().any(|d| rel(p).starts_with(d))),
    );
    let mut floors = std::collections::BTreeMap::<String, Vec<String>>::new();
    for path in files {
        for (i, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
            if !line.to_lowercase().contains("node") {
                continue;
            }
            for (at, _) in line.match_indices("22.") {
                let before = line[..at].chars().next_back();
                if before.is_some_and(|c| c.is_ascii_digit() || c == '.') {
                    continue;
                }
                let minor: String = line[at + 3..].chars().take_while(char::is_ascii_digit).collect();
                if !minor.is_empty() {
                    floors.entry(format!("22.{minor}")).or_default().push(format!("{}:{}", rel(&path), i + 1));
                }
            }
        }
    }
    assert!(floors.contains_key("22.19"), "the floor adapters::check_node holds: {floors:?}");
    assert_eq!(floors.len(), 1, "name the Node.js floor once, as adapters::check_node does: {floors:#?}");
}

/// The foundation: modules that know nothing of `App`, the database or the orchestrator, so each
/// can be read and tested alone and the rest of the service builds on them. A foundation module
/// uses only other foundation modules; something that needs `App` (a setting the person keeps, a
/// route) lives in a module above, as the language setting does in `prefs.rs`.
const FOUNDATION: &[&str] = &[
    "coderun",
    "config",
    "diff",
    "events",
    "evidence",
    "front_matter",
    "git",
    "goal_settle",
    "lang",
    "layout",
    "problem",
    "run_ops",
    "schedule",
    "seats",
    "status",
    "teamwork",
    "text",
    "traces",
    "util",
    "wire",
    "worktrees",
];

/// The top-level modules a piece of Rust names through `crate::`, including the ones inside a
/// grouped `use crate::{a, b::c}`.
fn crate_modules(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("crate::") {
        rest = &rest[at + "crate::".len()..];
        if let Some(group) = rest.strip_prefix('{') {
            let end = group.find('}').unwrap_or(group.len());
            for part in group[..end].split(',') {
                let name: String = part.trim().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                found.push(name);
            }
        } else {
            found.push(rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect());
        }
    }
    found.retain(|n| !n.is_empty());
    found
}

#[test]
fn the_foundation_does_not_reach_above_itself() {
    let mut up = Vec::new();
    for module in FOUNDATION {
        let mut files = sources(&format!("backend/src/{module}"), &["rs"]);
        files.push(root().join(format!("backend/src/{module}.rs")));
        for path in files.into_iter().filter(|p| p.exists()) {
            let text = fs::read_to_string(&path).unwrap();
            for used in crate_modules(production(&path, &text)) {
                if used != *module && !FOUNDATION.contains(&used.as_str()) {
                    up.push(format!("{} uses crate::{used}", rel(&path)));
                }
            }
        }
    }
    up.sort();
    up.dedup();
    assert!(up.is_empty(), "a foundation module uses a module above it:\n{}", up.join("\n"));
}

/// What a migration step may name through `crate::`, and why. Steps hold their own copy of the
/// formats and rules they need (where a page was, how a commit was written, what a config kind
/// was called): a step that called business code would do something else once that code
/// changed, and a data version must keep doing what it did. What is left is mechanism that
/// holds no rule of Janus's data.
const STEPS_MAY_USE: &[(&str, &str)] = &[
    ("util::", "ids, hex digits, the time and owner-only file writes"),
    ("git::", "every git command goes through git.rs (`only_git_rs_runs_git`)"),
    ("layout::remove", "removes a file or folder; which one is written in the step"),
];

/// Business code a step names on purpose: `(file under steps/, path, reason)`.
const STEPS_ON_PURPOSE: &[(&str, &str, &str)] = &[
    ("employees.rs", "agents::EmployeeSeed", "older versions give a default today's text (`seed_once_named`)"),
    ("employees.rs", "agents::SEEDS", "older versions give a default today's text (`seed_once_named`)"),
];

/// The paths a piece of Rust names through `crate::`, without the `crate::`, each item of a
/// grouped `use crate::a::{b, c}` on its own (`a::b`, `a::c`).
fn crate_paths(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("crate::") {
        rest = &rest[at + "crate::".len()..];
        let path: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ':').collect();
        match rest[path.len()..].strip_prefix('{') {
            Some(group) => {
                let end = group.find('}').unwrap_or(group.len());
                for part in group[..end].split(',') {
                    let name: String =
                        part.trim().chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                    if !name.is_empty() {
                        found.push(format!("{path}{name}"));
                    }
                }
            }
            None if !path.is_empty() => found.push(path),
            None => {}
        }
    }
    found
}

#[test]
fn migration_steps_do_not_call_business_code() {
    let mut called = Vec::new();
    for path in sources("backend/src/migrations/steps", &["rs"]) {
        let file = path.file_name().unwrap().to_string_lossy().to_string();
        let text = fs::read_to_string(&path).unwrap();
        for used in crate_paths(production(&path, &text)) {
            let mechanism = STEPS_MAY_USE.iter().any(|(allowed, _)| used.starts_with(allowed));
            let on_purpose = STEPS_ON_PURPOSE.iter().any(|(f, p, _)| *f == file && used == *p);
            if !mechanism && !on_purpose {
                called.push(format!("{} uses crate::{used}", rel(&path)));
            }
        }
    }
    called.sort();
    called.dedup();
    assert!(
        called.is_empty(),
        "copy what a migration step needs into its file (data_model.md, 迁移的写法):\n{}",
        called.join("\n")
    );
}

/// The instructions are one file: `CLAUDE.md` is a link to `AGENTS.md`, and `.claude/skills` a link
/// to `.agents/skills`, so the agents that read one name and the agents that read the other are
/// told the same thing (the convention 「指令只有一份」 in `AGENTS.md`).
#[test]
fn the_instructions_are_one_file() {
    for (link, target) in [("CLAUDE.md", "AGENTS.md"), (".claude/skills", "../.agents/skills")] {
        let read = fs::read_link(root().join(link));
        assert_eq!(read.ok(), Some(PathBuf::from(target)), "{link} is a symbolic link to {target}, not a copy");
    }
}

/// Every doc anchor (the project-doc mark followed by a document under `docs/` and a section id) in code,
/// scripts and workflows names a document that exists and a section it marks with an
/// `<a id>` tag: a section renamed, moved or deleted
/// takes its anchors along (the project-doc skill's anchor rules, kept by the test instead).
#[test]
fn every_doc_anchor_names_a_section() {
    let mut files: Vec<PathBuf> = vec![root().join("justfile")];
    for dir in ["backend", "frontend", ".github"] {
        files.extend(sources(dir, &["rs", "swift", "ts", "tsx", "py", "sh", "js", "yml", "yaml", "toml"]));
    }
    let mut broken = Vec::new();
    for path in files {
        let text = fs::read_to_string(&path).unwrap_or_default();
        for (i, line) in text.lines().enumerate() {
            // Spelled in two halves, so this line is not taken for an anchor itself.
            let mark = concat!("@project", "-doc docs/");
            let Some(at) = line.find(mark) else { continue };
            let target =
                line[at + mark.len() - "docs/".len()..].split(|c: char| c.is_whitespace() || c == ')').next().unwrap();
            let (doc, id) = target.split_once('#').map_or((target, None), |(d, id)| (d, Some(id)));
            let ok = fs::read_to_string(root().join(doc))
                .is_ok_and(|d| id.is_none_or(|id| d.contains(&format!("<a id=\"{id}\"></a>"))));
            if !ok {
                broken.push(format!("{}:{}: {target}", rel(&path), i + 1));
            }
        }
    }
    assert!(
        broken.is_empty(),
        "point the anchor at a section that exists, or move it with its section:\n{}",
        broken.join("\n")
    );
}

/// Rule 5 of the merge checklist: a new network listener widens the trust boundary. The service
/// listens in `main.rs` (its address) and `http/lan.rs` (the phone pairing on the local network);
/// a listener anywhere else comes with an ADR and is added here.
#[test]
fn only_main_and_lan_listen_on_the_network() {
    let allowed = ["backend/src/main.rs", "backend/src/http/lan.rs"];
    let mut found = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        if allowed.contains(&rel(&path).as_str()) {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains("Listener::bind(") {
                found.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(
        found.is_empty(),
        "a new listener widens the trust boundary (rule 5): write the ADR, then list the file here:\n{}",
        found.join("\n")
    );
}

/// Rule 10 of the merge checklist: running state is held by `App`, not by a process-wide global.
/// The statics that may change are listed with their reason; constant data (`LazyLock` of values
/// that never change) is not state.
#[test]
fn running_state_is_held_by_app() {
    let allowed = [
        // The ids made from the clock only go up within the process.
        ("backend/src/util.rs", "LAST"),
        // Janus's own log file, named once when the server starts; lines are logged without an `App`.
        ("backend/src/config.rs", "LOG_FILE"),
        // The tests' folders: one root per test process, each name taken once in it.
        ("backend/src/scratch.rs", "ROOT"),
        ("backend/src/scratch.rs", "TAKEN"),
    ];
    let mutable = ["Mutex<", "RwLock<", "Atomic", "OnceLock<", "OnceCell<", "RefCell<", "Cell<"];
    let mut found = Vec::new();
    for path in sources("backend/src", &["rs"]) {
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            let Some(at) = line.find("static ") else { continue };
            let Some((name, ty)) = line[at + "static ".len()..].split_once(':') else { continue };
            let name = name.trim();
            if mutable.iter().any(|m| ty.contains(m)) && !allowed.contains(&(rel(&path).as_str(), name)) {
                found.push(format!("{}:{}: {name}", rel(&path), i + 1));
            }
        }
    }
    assert!(found.is_empty(), "keep running state on App (rule 10):\n{}", found.join("\n"));
}

/// The convention 「开发和生产分开」: what the installed app says names only what its own screens
/// do. A text naming a `just` command or a `JANUS_` variable is shown only from source: its
/// line chooses it by `fromSource`.
#[test]
fn dev_commands_are_shown_only_from_source() {
    let mut found = Vec::new();
    for path in sources("frontend/macos/Sources", &["swift"]) {
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in text.lines().enumerate() {
            let Some(at) = line.find("L.text(\"") else { continue };
            let said = &line[at..];
            if (said.contains("just ") || said.contains("JANUS_")) && !line.contains("fromSource") {
                found.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(found.is_empty(), "show development commands only when fromSource:\n{}", found.join("\n"));
}

/// What went wrong reaches the person as a problem (`docs/architecture/20261031-ui_conventions.md#errors`):
/// what happened, what to do and the details, from the server's words (`AppStore.fail`,
/// `Problem.of`). An error's bare description on screen says neither what to do nor where.
#[test]
fn errors_are_shown_as_problems() {
    let mut found = Vec::new();
    for path in sources("frontend/macos/Sources", &["swift"]) {
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            // An error's own words: the system's description, or a raw `error` field the server
            // has since worded as a `problem`.
            let raw = ["localizedDescription", "[\"error\"]", "run.error"].iter().any(|w| code.contains(w));
            if (code.contains("show(") || code.contains("Note(text:")) && raw {
                found.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(
        found.is_empty(),
        "show an error with fail(error) or ProblemNote, not its bare words:\n{}",
        found.join("\n")
    );
}

/// Names the code no longer uses, each with the name that took its place (the glossary,
/// `docs/index.md#glossary`). Each is written so that it catches the old thing alone: not `slot`
/// (the dispatch queue has slots), `Task` (Swift and tokio have tasks) or `Connection` (rusqlite
/// and ACP have connections), but the forms only the old names took. `true`: a whole word only.
const RETIRED_NAMES: &[(&str, &str, bool)] = &[
    // A run is a Run in English, and the web client lists runs at `/runs`.
    ("/tasks", "/runs", false),
    ("New Task", "New Run", false),
    // A run's members (`members_for`).
    ("startable_team", "startable_members", false),
    ("bundle_team", "bundle_members", false),
    // A team memory consolidation.
    ("dream", "consolidation", false),
    ("Dream", "Consolidation", false),
    ("DREAM", "CONSOLIDATION", false),
    // A collaborator's clones.
    ("MAX_SLOTS", "MAX_CLONES", false),
    ("\"slots\"", "\"clones\"", false),
    // A chat's project.
    ("chat_folders", "chat_projects", false),
    ("/api/chats/folder", "/api/chats/project", false),
    ("ProjectFolder", "Project", false),
    // The steward's notifications source.
    ("steward_notice_cursors", "steward_notification_cursors", false),
    ("NoticeCursor", "NotificationCursor", false),
    ("collect_notices", "collect_notifications", false),
    // A team's shared context; `brief` is the steward's.
    ("/brief/draft", "/shared-context/draft", false),
    ("BRIEF_LIMIT", "SHARED_CONTEXT_LIMIT", false),
    ("briefStatus", "sharedContextStatus", false),
    ("BriefEditor", "SharedContextEditor", false),
    // The collaboration text Janus injects.
    ("goal_brief", "goal_collaboration", false),
    ("task_brief", "subtask_collaboration", false),
    ("loop_brief", "loop_collaboration", false),
    ("resume_brief", "resume_collaboration", false),
    ("conversation_brief", "conversation_collaboration", false),
    ("workdir_brief", "workdir_collaboration", false),
    ("chat_brief", "chat_history", false),
    // A digital employee.
    ("/api/roles", "/api/employees", false),
    ("/api/role-groups", "/api/employee-groups", false),
    ("ConfigKind::Role", "ConfigKind::Employee", false),
    ("role_id", "employee_id", false),
    ("role_prompt", "employee_prompt", false),
    ("data/roles", "data/employees", false),
    ("lead-role", "lead-employee", false),
    // A team.
    ("/api/workspaces", "/api/teams", false),
    ("/api/runs/workspaces", "/api/runs/teams", false),
    ("ConfigKind::Workspace", "ConfigKind::Team", false),
    ("Workspace", "Team", true),
    ("WorkspaceMember", "TeamMember", false),
    // An Agent, and a run's member where the code said agent.
    ("/api/connections", "/api/agents", false),
    ("/api/setup/connections", "/api/setup/agents", false),
    ("ConfigKind::Connection", "ConfigKind::Agent", false),
    ("ConnectionInput", "AgentInput", false),
    ("ConnectionView", "AgentView", false),
    ("connection_name", "agent_name", false),
    ("\"agent.status\"", "\"member.status\"", false),
    ("AgentStatus", "MemberStatus", false),
    ("waiting_for_agent", "waiting_for_member", false),
    // A subtask.
    ("TaskDef", "SubtaskDef", false),
    ("\"task.", "\"subtask.", false),
    ("EventKind::Task", "EventKind::Subtask", false),
    ("SessionKey::Task", "SessionKey::Subtask", false),
    ("\"task:", "\"subtask:", false),
    // The Mac app's own settings keys.
    ("\"janus.ws\"", "\"janus.team\"", false),
];

/// Whether `line` has `name`; as a whole word (no letter, digit or `_` on either side) when `whole`.
fn names(line: &str, name: &str, whole: bool) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    line.match_indices(name).any(|(at, _)| {
        !whole || (!word(line[..at].chars().next_back()) && !word(line[at + name.len()..].chars().next()))
    })
}

/// A name the glossary retired stays retired: the service, the Mac app and the web client do not
/// bring it back. Migrations are history and keep the names of their time.
#[test]
fn retired_names_stay_retired() {
    let mut found = Vec::new();
    let dirs = [
        ("backend/src", &["rs"][..]),
        ("frontend/macos/Sources", &["swift", "strings"]),
        ("frontend/web/src", &["ts", "tsx"]),
    ];
    for (dir, exts) in dirs {
        for path in sources(dir, exts) {
            if rel(&path).starts_with("backend/src/migrations") {
                continue;
            }
            let text = fs::read_to_string(&path).unwrap();
            for (i, line) in text.lines().enumerate() {
                for (old, new, whole) in RETIRED_NAMES {
                    if names(line, old, *whole) {
                        found.push(format!("{}:{}: `{old}` is now `{new}`", rel(&path), i + 1));
                    }
                }
            }
        }
    }
    assert!(found.is_empty(), "use the glossary's names (docs/index.md#glossary):\n{}", found.join("\n"));
}
