//! The repository's rules that a reader could check by eye, checked by `cargo test` instead so CI
//! keeps them. Each rule reads the source as text; a rule that needs an exception names it in its
//! test, with the reason. The doc lists every rule, one line per test
//! (docs/architecture/20261116-modules.md#enforced_rules).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

// The rules between code and the doc library, in a file of their own so this one stays under
// the 2000 lines a source file may have.
#[path = "architecture/doc_library.rs"]
mod doc_library;

// How the packages ask for their dependencies.
#[path = "architecture/dependencies.rs"]
mod dependencies;

/// The repository root: this package lives in `backend/crates/janus-architecture/`.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap().to_path_buf()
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

/// The service's Rust files: those of `janus` (`backend/src`) and the `src/` of each package under
/// `backend/crates/`. The rules on service code in general read these; the ones on `janus`'s modules
/// read `backend/src`.
fn service_sources() -> Vec<PathBuf> {
    service_files(&["rs"])
}

/// The service's files whose extension is one of `exts`: under `backend/src` and the `src/` of each
/// package under `backend/crates/`.
fn service_files(exts: &[&str]) -> Vec<PathBuf> {
    let mut out = sources("backend/src", exts);
    let mut packages: Vec<PathBuf> =
        fs::read_dir(root().join("backend/crates")).into_iter().flatten().flatten().map(|e| e.path()).collect();
    packages.sort();
    for package in packages {
        out.extend(sources(&rel(&package.join("src")), exts));
    }
    out
}

fn rel(path: &Path) -> String {
    path.strip_prefix(root()).unwrap_or(path).display().to_string()
}

/// A Rust file's service code: none for a file of tests (`tests.rs`, `<area>_tests.rs`, `testkit.rs`,
/// the files under a `testkit/`, `tests/` or `flow_tests/` directory); otherwise the file with each item under
/// `#[cfg(test)]` (a `use`, a `mod tests { … }`, a test helper) blanked, its lines kept so line
/// numbers still match.
/// Tests may do what the service may not (run `git` directly to set up a repository).
// @project-doc docs/architecture/20261116-modules.md#enforced_rules
fn production(path: &Path, text: &str) -> String {
    let r = rel(path);
    let test_file =
        ["/tests.rs", "_tests.rs", "/testkit.rs", "/testkit/", "/tests/", "/flow_tests/"].iter().any(|t| r.contains(t));
    if test_file { String::new() } else { without_tests(text) }
}

/// `text` with each item under `#[cfg(test)]` blanked: up to its `;`, or through its braces.
fn without_tests(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some(rest) = line.trim_start().strip_prefix("#[cfg(test)]") else {
            out.push(line);
            continue;
        };
        let (mut depth, mut opened) = (0i64, false);
        let mut item = Some(rest);
        while let Some(part) = item {
            out.push("");
            let code = part.split("//").next().unwrap_or_default();
            depth += code.matches('{').count() as i64 - code.matches('}').count() as i64;
            opened |= code.contains('{');
            if (opened && depth <= 0) || (!opened && code.trim_end().ends_with(';')) {
                break;
            }
            item = lines.next();
        }
    }
    out.join("\n")
}

#[test]
fn production_code_leaves_out_only_what_is_under_cfg_test() {
    let text = "use a;\n#[cfg(test)]\nuse b;\n#[cfg(test)] mod c;\nfn d() {}\n#[cfg(test)]\n#[derive(Default)]\nstruct E {\n    f: u8, // }\n}\n#[cfg(test)]\nmod tests {\n    fn g() { h(); }\n}\nfn i() {}";
    let kept = without_tests(text);
    assert_eq!(kept.lines().count(), text.lines().count(), "line numbers stay");
    let code: Vec<&str> = kept.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(code, ["use a;", "fn d() {}", "fn i() {}"]);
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

/// A conversation's key (`subtask:<id>`, `member:<id>`) is written in `janus-view`'s `sessions.rs` alone, and
/// never taken apart again: code that knows the subtask or the member keeps it as such (rule 10).
#[test]
fn conversation_keys_are_made_in_one_place() {
    let mut found = Vec::new();
    for path in service_sources() {
        if rel(&path) == "backend/crates/janus-view/src/sessions.rs" {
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

/// The HTTP routes' files: the service's `api/` and each package's `api.rs` (or `api/`). What they
/// share, `janus_kernel::http`, is not one of them.
fn route_sources() -> Vec<PathBuf> {
    let mut files = sources("backend/src/api", &["rs"]);
    for package in fs::read_dir(root().join("backend/crates")).unwrap().flatten() {
        let src = package.path().join("src");
        files.extend(src.join("api.rs").is_file().then(|| src.join("api.rs")));
        if src.join("api").is_dir() {
            files.extend(sources(&rel(&src.join("api")), &["rs"]));
        }
    }
    files.sort();
    files
}

/// A route's `?lang=` is read by the `Wording` extractor alone (`janus_kernel::http`), so that
/// every route takes and refuses the same languages: no query of the HTTP handlers has a `lang` of
/// its own.
#[test]
fn routes_read_the_language_through_wording() {
    let mut found = Vec::new();
    for path in route_sources() {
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
    for path in route_sources() {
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
    for path in route_sources() {
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if ["body[", "body.get("].iter().any(|p| line.contains(p)) {
                found.push(format!("{}:{}: {}", rel(&path), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "read the fields through a `Body<T>` struct instead:\n{}", found.join("\n"));
}

/// The route tables of `http_api_routes.md` say the paths outside them are not the API, so they list
/// every route the service registers, and nothing it does not.
#[test]
fn the_route_table_lists_every_route() {
    // A route is served as written, but one under an id (`/{id}/…`, a record's pages,
    // `record_pages`): that one is served under each prefix its file nests routes under, or, in a
    // package that nests none (`janus_view::api`), under each the service nests record pages under.
    let literals = |code: &str, call: &str| -> Vec<String> {
        code.split(call)
            .skip(1)
            .filter_map(|part| {
                part.trim_start().strip_prefix('"').map(|rest| rest.split('"').next().unwrap().to_string())
            })
            .collect()
    };
    let service = root().join("backend/src/api/mod.rs");
    let service_prefixes = literals(&production(&service, &fs::read_to_string(&service).unwrap()), ".nest(");
    let mut routes = std::collections::BTreeSet::new();
    for path in route_sources() {
        let text = fs::read_to_string(&path).unwrap();
        let code = production(&path, &text);
        let mut prefixes = literals(&code, ".nest(");
        if prefixes.is_empty() && rel(&path).starts_with("backend/crates/") {
            prefixes = service_prefixes.clone();
        }
        for route in literals(&code, ".route(") {
            if route.starts_with("/{") {
                routes.extend(prefixes.iter().map(|p| format!("{p}{route}")));
            } else {
                routes.insert(route);
            }
        }
    }
    let doc = fs::read_to_string(root().join("docs/interfaces/20261213-http_api_routes.md")).unwrap();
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
        "http_api_routes.md's route tables and the routes differ:\nnot listed: {missing:?}\nnot a route: {stale:?}"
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
    for path in service_sources() {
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

/// Every word an enum is stored as: each value of a `wire_enum!`, the words of `Actor` (the
/// person, Janus, the steward, the lead) and a goal run's kind (`RecordKind::Goal`).
fn stored_words() -> Vec<String> {
    let mut words: Vec<String> = ["user", "janus", "steward", "lead", "goal"].map(String::from).to_vec();
    for path in service_sources() {
        let text = fs::read_to_string(&path).unwrap();
        for (at, _) in text.match_indices("wire_enum! {") {
            let mut depth = 0i64;
            for line in text[at..].lines() {
                let code = line.trim();
                if code.starts_with("//") {
                    continue;
                }
                depth += code.matches('{').count() as i64 - code.matches('}').count() as i64;
                if let Some((_, value)) = code.split_once("= \"") {
                    words.push(value.split('"').next().unwrap_or_default().to_string());
                }
                if depth <= 0 {
                    break;
                }
            }
        }
    }
    words.sort();
    words.dedup();
    words
}

/// A query names what an enum stores (a record's status, a Solo's kind, an event's kind, who wrote
/// something) through the enum: bound from `as_str()`, or for a set such as the working runs written
/// by `sql_status` and `sql_statuses` from one rule of the enum (`is_active`), never as a quoted
/// word, so a renamed or added value cannot be missed. Migrations are history and may name the
/// words of their time; two files quote words that are not Janus's: the page's content security
/// policy (`'self'`, `'none'`) and the tables of macOS's notification database.
#[test]
fn queries_name_stored_words_through_their_enum() {
    let words = stored_words();
    assert!(
        ["running", "chat", "memory.recalled", "user_deleted", "user"].iter().all(|w| words.contains(&w.to_string()))
    );
    let not_janus = ["backend/src/api/artifacts.rs", "backend/src/steward/sources/notifications.rs"];
    let mut found = Vec::new();
    for path in service_sources() {
        if rel(&path).starts_with("backend/crates/janus-migrations/") || not_janus.contains(&rel(&path).as_str()) {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            let t = line.trim();
            if !t.starts_with("//") && words.iter().any(|w| t.contains(&format!("'{w}'"))) {
                found.push(format!("{}:{}: {t}", rel(&path), i + 1));
            }
        }
    }
    assert!(
        found.is_empty(),
        "bind the word from its enum (`as_str()`, `sql_status`, `sql_statuses`):\n{}",
        found.join("\n")
    );
}

/// `config::log` puts `janus: ` before each line of Janus's log, so a line never says it twice
/// and every line says it once.
#[test]
fn the_log_prefix_is_written_once() {
    let mut found = Vec::new();
    for path in service_sources() {
        if rel(&path) == "backend/crates/janus-base/src/config.rs" {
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
    for path in service_sources() {
        if rel(&path) == "backend/crates/janus-base/src/util.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains(".append(true)") {
                found.push(format!("{}:{}: {}", rel(&path), i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "open a log with janus_base::util::open_log:\n{}", found.join("\n"));
}

/// `git.rs` is where the service runs `git`: its `command` clears the variables that point
/// elsewhere, never waits for a terminal and keeps out of the agents' `index.lock`.
#[test]
fn only_git_rs_runs_git() {
    only_one_file_runs("git", "backend/crates/janus-base/src/git/mod.rs", "run git through janus_base::git");
}

/// npm installs never run a package's install scripts: every install goes through
/// `runtimes::npm_install`, which adds `--ignore-scripts`.
#[test]
fn only_runtimes_rs_runs_npm() {
    only_one_file_runs(
        "npm",
        "backend/crates/janus-agents/src/runtimes/mod.rs",
        "install with janus_agents::runtimes::npm_install",
    );
}

/// The service code outside `file` that starts `program` itself.
fn only_one_file_runs(program: &str, file: &str, fix: &str) {
    let started = format!("Command::new(\"{program}\")");
    let mut direct = Vec::new();
    for path in service_sources() {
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
    for path in service_sources() {
        if rel(&path) == "backend/crates/janus-base/src/util.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains(":02x}") || line.contains("/dev/urandom") {
                elsewhere.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(
        elsewhere.is_empty(),
        "use janus_base::util::hex and janus_base::util::random_bytes:\n{}",
        elsewhere.join("\n")
    );
}

/// `text.rs` writes numbers for people (`num`, `compact`, `money`): a count reads the same on the
/// run card, the bill and the library.
#[test]
fn only_text_rs_writes_numbers_for_people() {
    let mut elsewhere = Vec::new();
    for path in service_sources() {
        if rel(&path) == "backend/crates/janus-base/src/text.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains("is_multiple_of(3)") || line.contains("(1e9, \"B\")") {
                elsewhere.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(elsewhere.is_empty(), "use janus_base::text::{{num, compact, money}}:\n{}", elsewhere.join("\n"));
}

/// An event's kind is `EventKind` everywhere but where it is declared: a kind matched as a string
/// would quietly stop matching when it is renamed or misspelt, as a variant cannot. Migrations are
/// history and name the kinds of their time.
#[test]
fn event_kinds_are_matched_as_eventkind() {
    let declared = fs::read_to_string(root().join("backend/crates/janus-model/src/record/events.rs")).unwrap();
    let kinds: Vec<String> = declared
        .lines()
        .filter_map(|l| l.split_once(" = \"").and_then(|(_, r)| r.split_once('"')).map(|(k, _)| format!("\"{k}\"")))
        .filter(|k| k.contains('.'))
        .collect();
    assert!(kinds.len() > 50, "read the kinds from events.rs: {kinds:?}");
    let mut strings = Vec::new();
    for path in service_sources() {
        if rel(&path) == "backend/crates/janus-model/src/record/events.rs"
            || rel(&path).starts_with("backend/crates/janus-migrations/")
        {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if let Some(k) = kinds.iter().find(|k| line.contains(k.as_str())) {
                strings.push(format!("{}:{}: {k}", rel(&path), i + 1));
            }
        }
    }
    assert!(
        strings.is_empty(),
        "match janus_model::record::events::EventKind, not its string:\n{}",
        strings.join("\n")
    );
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
    for path in service_sources() {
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
    for path in service_sources() {
        if rel(&path) == "backend/crates/janus-base/src/config.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains("env::var(\"HOME\")") || line.contains("env::var_os(\"HOME\")") {
                direct.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(direct.is_empty(), "take the person's home from app.k.cfg.host_home:\n{}", direct.join("\n"));
}

/// A test's files go in `scratch::dir`, which keeps one folder per test process and removes the
/// ones of runs that have ended: a folder made straight in the system's temporary folder stays
/// there for good (thousands did, one per test and run), and one from `tempfile::tempdir` is gone
/// before a failing test's files can be looked at. The upgrade dry run removes its copy.
#[test]
fn tests_take_their_folders_from_scratch() {
    let mut direct = Vec::new();
    for path in service_sources() {
        if ["backend/crates/janus-base/src/testkit/scratch.rs", "backend/crates/janus-migrations/src/lib.rs"]
            .contains(&rel(&path).as_str())
        {
            continue;
        }
        for (i, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
            if line.contains("temp_dir()") || line.contains("tempfile::tempdir") {
                direct.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(direct.is_empty(), "take a test's folder from janus_base::testkit::scratch::dir:\n{}", direct.join("\n"));
}

/// One Node.js floor: the runtimes, the steward and the web build run on the same Node, so the
/// check in `runtimes::check_node`, `package.json`, the scripts and the current docs name one
/// version. ADRs and reviews are records of their day and keep theirs.
#[test]
fn every_place_names_one_node_floor() {
    let mut files: Vec<PathBuf> = ["README.md", "README.zh-CN.md", "justfile", "frontend/web/package.json"]
        .iter()
        .map(|f| root().join(f))
        .collect();
    files.extend(service_sources());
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
    assert!(floors.contains_key("22.19"), "the floor runtimes::check_node holds: {floors:?}");
    assert_eq!(floors.len(), 1, "name the Node.js floor once, as runtimes::check_node does: {floors:#?}");
}

/// What every Solo shares (`solo`) names none of the kinds above it: a chat, a Loop and a
/// consolidation each tell it what differs through its `KindHooks`. Goal runs and the Solos are
/// packages beside each other (`janus-runs`, `janus-solos`), which cannot name each other
/// (`only_the_service_depends_on_a_leaf`); where the two meet (an action's dispatch, the lists
/// and the inbox, deleting, closing idle sessions) is `engine::holding`, above both (ADR
/// 20261210-solos_and_session_layer). Each serves its own sessions' MCP servers.
const APART: &[(&str, &[&str])] = &[("backend/crates/janus-solos/src/solo", &["chat", "loops", "memory"])];

#[test]
fn a_run_and_a_solo_do_not_name_each_other() {
    let mut crossed = Vec::new();
    for (dir, banned) in APART {
        for path in sources(dir, &["rs"]) {
            let text = fs::read_to_string(&path).unwrap();
            // Comments may name the other side to say where something is.
            let code: String = production(&path, &text)
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            for used in crate_paths(&code) {
                if banned.iter().any(|m| used == *m || used.starts_with(&format!("{m}::"))) {
                    crossed.push(format!("{} uses crate::{used}", rel(&path)));
                }
            }
        }
    }
    crossed.sort();
    crossed.dedup();
    assert!(
        crossed.is_empty(),
        "move what both use below them, or what tells them apart to their KindHooks:\n{}",
        crossed.join("\n")
    );
}

/// A package cut into parts on levels: its source folder, the service object whose methods the
/// parts spread over (`impl App`, `impl Solos`), what a part calls them on, the parts and their
/// levels from the bottom up. A part names only parts on a level below its own, never one on its
/// own level, by a path or through the service object.
struct Layered {
    src: &'static str,
    owner: &'static str,
    receivers: &'static [&'static str],
    /// Every top-level module but the root that puts them together (`COMPOSITION`), and some
    /// modules inside one that stand apart from their parents. Each source file belongs to the
    /// longest part its path starts with. The service object holds every part's state, so every
    /// part names it; that is not counted.
    parts: &'static [&'static str],
    /// One level a row of the module document's table
    /// (docs/architecture/20261116-modules.md#agent_parts).
    levels: &'static [&'static [&'static str]],
}

/// The service's parts.
const SERVICE: Layered = Layered {
    src: "backend/src",
    owner: "App",
    receivers: &["self.", "app.", "App::"],
    parts: &["engine::holding", "steward", "inbox"],
    levels: &[&["engine::holding"], &["inbox"], &["steward"]],
};

/// The Solos' parts: the team memory at the bottom (`Memories`, which holds no `Solos`), what every
/// Solo shares above it, and the kinds above that.
const SOLOS: Layered = Layered {
    src: "backend/crates/janus-solos/src",
    owner: "Solos",
    receivers: &["self.", "solos.", "Solos::"],
    parts: &["solo", "chat", "loops", "memory::consolidation", "memory"],
    levels: &[&["memory"], &["solo"], &["chat", "loops", "memory::consolidation"]],
};

impl Layered {
    /// The part a module path (`loops::words`, without `crate::`) is in, if any.
    fn part_of(&self, path: &str) -> Option<&'static str> {
        self.parts.iter().copied().filter(|p| path == *p || path.starts_with(&format!("{p}::"))).max_by_key(|p| p.len())
    }

    /// The module a source file under `src` is (`loops::words`; a `mod.rs` is its folder's,
    /// `main.rs` and `lib.rs` the crate's).
    fn module_of(&self, path: &Path) -> String {
        let module =
            rel(path).trim_start_matches(self.src).trim_start_matches('/').trim_end_matches(".rs").replace('/', "::");
        if module == "main" || module == "lib" { String::new() } else { module.trim_end_matches("::mod").to_string() }
    }

    /// The level `part` is on, from the bottom.
    fn level(&self, part: &str) -> Option<usize> {
        self.levels.iter().position(|l| l.contains(&part))
    }
}

/// Where each `fn` is defined in `code`: the name after each `fn ` that starts a word.
fn fn_names(code: &str) -> Vec<String> {
    let mut names = Vec::new();
    for (at, _) in code.match_indices("fn ") {
        if code[..at].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let name: String = code[at + 3..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if !name.is_empty() {
            names.push(name);
        }
    }
    names
}

/// The `impl App { … }` blocks in `code` (of `owner`), as byte ranges of their bodies.
fn owner_impls(code: &str, owner: &str) -> Vec<std::ops::Range<usize>> {
    let mut bodies = Vec::new();
    for head in [format!("\nimpl {owner} {{"), format!("\nimpl crate::app::{owner} {{")] {
        for (at, _) in code.match_indices(&head) {
            let start = at + head.len();
            let mut depth = 1usize;
            for (i, c) in code[start..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    bodies.push(start..start + i);
                    break;
                }
            }
        }
    }
    bodies
}

/// The methods `code` calls on the service object `owner` (`App`): on its `receivers` (`app.`,
/// `App::`) anywhere, on `self` inside an `impl App` block (where `self` is the `App`).
fn owner_calls(code: &str, owner: &str, receivers: &[&str]) -> Vec<String> {
    let impls = owner_impls(code, owner);
    let mut calls = Vec::new();
    for &receiver in receivers {
        for (at, _) in code.match_indices(receiver) {
            if code[..at].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            if receiver == "self." && !impls.iter().any(|r| r.contains(&at)) {
                continue;
            }
            let after = &code[at + receiver.len()..];
            let name: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
            let call = &after[name.len()..];
            if !name.is_empty() && (call.starts_with('(') || call.starts_with("::<")) {
                calls.push(name);
            }
        }
    }
    calls
}

/// The paths `code`, in `module`, names relative to itself (`super::…`, `self::…`), as paths from
/// the crate's root.
fn relative_paths(module: &str, code: &str) -> Vec<String> {
    let mut found = Vec::new();
    for word in ["super::", "self::"] {
        for (at, _) in code.match_indices(word) {
            if code[..at].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':') {
                continue;
            }
            let mut base: Vec<&str> = module.split("::").filter(|s| !s.is_empty()).collect();
            let mut rest = &code[at..];
            while let Some(r) = rest.strip_prefix("super::") {
                base.pop();
                rest = r;
            }
            if word == "self::" {
                rest = &rest["self::".len()..];
            }
            let prefix = if base.is_empty() { String::new() } else { format!("{}::", base.join("::")) };
            use_tree(&prefix, rest, &mut found);
        }
    }
    found
}

/// Which part of `l` names which, and the first place it does, for every part's service code: by
/// a path (through `crate::`, `super::` or `self::`) or by calling a method of the service object
/// another part defines. A part calls another through `App` as much as through a path: `App` holds
/// every part's state, so its methods are spread over the parts that own them.
fn part_uses(l: &Layered) -> BTreeMap<&'static str, BTreeMap<&'static str, String>> {
    let files: Vec<(PathBuf, String, String)> = sources(l.src, &["rs"])
        .into_iter()
        .map(|path| {
            let text = fs::read_to_string(&path).unwrap();
            let code: String = production(&path, &text)
                .lines()
                .map(|l| if l.trim_start().starts_with("//") { "" } else { l })
                .collect::<Vec<_>>()
                .join("\n");
            (l.module_of(&path), code, rel(&path))
        })
        .map(|(module, code, rel)| (PathBuf::from(rel), module, code))
        .collect();
    let mut methods: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (path, module, code) in &files {
        for body in owner_impls(code, l.owner) {
            for name in fn_names(&code[body]) {
                methods.insert(name, (module.clone(), path.display().to_string()));
            }
        }
    }
    let mut uses: BTreeMap<&str, BTreeMap<&str, String>> = BTreeMap::new();
    for (path, module, code) in &files {
        let Some(from) = l.part_of(module) else { continue };
        let mut note = |to: Option<&'static str>, how: String| {
            if let Some(to) = to.filter(|to| *to != from) {
                uses.entry(from).or_default().entry(to).or_insert(how);
            }
        };
        for used in crate_paths(code).into_iter().chain(relative_paths(module, code)) {
            note(l.part_of(&used), format!("{} uses {used}", path.display()));
        }
        for name in owner_calls(code, l.owner, l.receivers) {
            if let Some((module, file)) = methods.get(&name) {
                note(l.part_of(module), format!("{} calls {}::{name} ({file})", path.display(), l.owner));
            }
        }
    }
    uses
}

#[test]
fn a_call_of_an_app_method_is_told_from_its_receiver() {
    let code = "\nimpl App {\n    fn a(&self) { self.go(1); app.went::<u8>(); App::new(); conn.execute(x); myself.go(); self.field }\n}\nimpl Db {\n    fn b(&self) { self.go(); }\n}";
    assert_eq!(owner_calls(code, SERVICE.owner, SERVICE.receivers), ["go", "went", "new"]);
    assert_eq!(fn_names("fn a() {}\npub(crate) fn b_c() {}\nlet fnx = 1;"), ["a", "b_c"]);
    let defined: Vec<String> = owner_impls(code, "App").into_iter().flat_map(|b| fn_names(&code[b])).collect();
    assert_eq!(defined, ["a"]);
    let paths = relative_paths("loops::queue", "use super::{lead, model::ops};\nuse self::x;");
    assert_eq!(paths, ["loops::lead", "loops::model::ops", "loops::queue::x"]);
}

/// No part names another that names it back, however far round, by a path or through the service
/// object (`part_uses`): each can be read with what is below it alone, and a change to one never
/// reaches back into what it stands on (ADR 20261210-solos_and_session_layer).
#[test]
fn the_parts_name_each_other_in_one_direction() {
    for l in [SERVICE, SOLOS] {
        no_cycles(&l);
    }
}

fn no_cycles(l: &Layered) {
    let uses = part_uses(l);
    // A depth-first walk: a part met again while it is still on the path closes a cycle.
    fn walk<'a>(
        at: &'a str,
        uses: &BTreeMap<&'a str, BTreeMap<&'a str, String>>,
        path: &mut Vec<&'a str>,
        done: &mut Vec<&'a str>,
        cycles: &mut Vec<String>,
    ) {
        if done.contains(&at) {
            return;
        }
        if let Some(i) = path.iter().position(|p| *p == at) {
            let ring: Vec<String> =
                path[i..].iter().zip(path[i + 1..].iter().chain([&at])).map(|(a, b)| uses[a][b].clone()).collect();
            cycles.push(ring.join("\n  "));
            return;
        }
        path.push(at);
        for next in uses.get(at).map(|m| m.keys().copied().collect::<Vec<_>>()).unwrap_or_default() {
            walk(next, uses, path, done, cycles);
        }
        path.pop();
        done.push(at);
    }
    let (mut done, mut cycles) = (Vec::new(), Vec::new());
    for part in l.parts {
        walk(part, &uses, &mut Vec::new(), &mut done, &mut cycles);
    }
    assert!(cycles.is_empty(), "parts that name each other round a cycle:\n  {}", cycles.join("\n\n  "));
}

/// The top-level modules that put the parts together and serve them, and the flows that drive the
/// whole service: above every part, in no level.
const COMPOSITION: &[&str] = &["app", "api", "cli", "flow_tests"];

/// Every source file of the service is in a part or in the root, so a new module is placed on a
/// level. A folder's `mod.rs` that only declares its modules (`engine/mod.rs`) needs no part.
#[test]
fn every_module_is_in_a_part() {
    let mut missing = Vec::new();
    for path in sources(SERVICE.src, &["rs"]) {
        let module = SERVICE.module_of(&path);
        let top = module.split("::").next().unwrap_or_default();
        if module.is_empty() || top == "assets" || COMPOSITION.contains(&top) || SERVICE.part_of(&module).is_some() {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let declares_only = path.ends_with("mod.rs")
            && text.lines().map(str::trim).all(|l| {
                l.is_empty()
                    || l.starts_with("//")
                    || (l.ends_with(';')
                        && l.trim_start_matches("pub ").trim_start_matches("pub(crate) ").starts_with("mod "))
            });
        if !declares_only {
            missing.push(rel(&path));
        }
    }
    assert!(missing.is_empty(), "put each in a part of SERVICE, on one of its levels: {missing:?}");
}

#[test]
fn each_part_names_only_parts_below_it() {
    let mut up = Vec::new();
    for l in [SERVICE, SOLOS] {
        for part in l.parts {
            assert!(l.level(part).is_some(), "{part} is on no level of {}", l.src);
        }
        for (from, uses) in part_uses(&l) {
            for (to, how) in uses {
                if l.level(to) >= l.level(from) {
                    up.push(format!("{from} -> {to}: {how}"));
                }
            }
        }
    }
    assert!(up.is_empty(), "a part names one on its own level or above:\n{}", up.join("\n"));
}

/// Where in `janus` goal runs (`janus_runs`) may be named, and why: the composition root, which
/// builds them and serves their routes, and where goal runs and Solos meet, which dispatches an
/// action, a `janus` tool and a deletion to them (ADR 20261219-ports_between_packages, decision 5).
/// The Solo kinds and the steward ask them through `janus_ports::GoalRuns`.
const RUNS_NAMED_BY: &[&str] = &[
    "backend/src/main.rs",
    "backend/src/app/",
    "backend/src/api/",
    "backend/src/engine/holding/",
    "backend/src/inbox/",
];

#[test]
fn goal_runs_are_asked_through_their_port() {
    let found = named_outside("janus_runs::", RUNS_NAMED_BY);
    assert!(found.is_empty(), "ask goal runs through janus_ports::GoalRuns:\n{}", found.join("\n"));
}

/// Where in `janus` the Solos (`janus_solos`) may be named, and why: the composition root, which
/// builds them and serves their routes, and where goal runs and Solos meet, which dispatches an
/// action, a `janus` tool and a deletion to them (ADR 20261219-ports_between_packages, decision 5).
/// The steward asks them through `janus_ports::SoloStarts` and `janus_ports::TeamMemory`.
const SOLOS_NAMED_BY: &[&str] = &["backend/src/app/", "backend/src/api/", "backend/src/engine/holding/"];

#[test]
fn the_solos_are_asked_through_their_ports() {
    let found = named_outside("janus_solos::", SOLOS_NAMED_BY);
    assert!(found.is_empty(), "ask the Solos through janus_ports::SoloStarts or TeamMemory:\n{}", found.join("\n"));
}

/// The steward names no other part: it asks them through the ports (`GoalRuns`, `SoloStarts`,
/// `Records`, `RecordViews`, `TeamMemory`), so it can be a package of its own.
#[test]
fn the_steward_asks_the_other_parts_through_ports() {
    let uses = part_uses(&SERVICE);
    let named: Vec<String> =
        uses.get("steward").into_iter().flatten().map(|(to, how)| format!("{to}: {how}")).collect();
    assert!(named.is_empty(), "the steward asks these through janus_ports:\n{}", named.join("\n"));
}

/// What a migration step may name through `crate::`, and why. Steps hold their own copy of the
/// formats and rules they need (where a page was, how a commit was written, what a config kind
/// was called): a step that called business code would do something else once that code
/// changed, and a data version must keep doing what it did. What is left is mechanism that
/// holds no rule of Janus's data.
const STEPS_MAY_USE: &[(&str, &str)] = &[
    ("janus_base::util::", "ids, hex digits, the time and owner-only file writes"),
    ("janus_base::git::", "every git command goes through janus_base::git (`only_git_rs_runs_git`)"),
    ("janus_base::layout::remove", "removes a file or folder; which one is written in the step"),
    ("Given", "what the upgrade hands a step: the home and today's default employees, passed in by the service"),
];

/// Business code a step names on purpose: `(file under steps/, path, reason)`.
const STEPS_ON_PURPOSE: &[(&str, &str, &str)] = &[(
    "employees.rs",
    "janus_model::employee::seeds::EmployeeSeed",
    "older versions give a default today's text (`seed_once_named`)",
)];

/// The paths a piece of Rust names through `crate::`, without the `crate::`, each item of a
/// grouped `use crate::a::{b, c::{d, e}}` on its own (`a::b`, `a::c::d`, `a::c::e`).
fn crate_paths(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("crate::") {
        rest = &rest[at + "crate::".len()..];
        rest = &rest[use_tree("", rest, &mut found)..];
    }
    found
}

fn is_path_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == ':'
}

/// Read one use tree at the start of `text` (a path, then maybe a `{…}` group of trees), pushing
/// each full path after `prefix`; how many bytes it took.
fn use_tree(prefix: &str, text: &str, found: &mut Vec<String>) -> usize {
    let path: String = text.chars().take_while(|c| is_path_char(*c)).collect();
    let Some(group) = text[path.len()..].strip_prefix('{') else {
        if !path.is_empty() {
            found.push(format!("{prefix}{path}"));
        }
        return path.len();
    };
    let prefix = format!("{prefix}{path}");
    let (mut depth, mut start) = (0usize, 0usize);
    for (i, c) in group.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => {
                use_tree(&prefix, group[start..i].trim_start(), found);
                return path.len() + 1 + i + 1;
            }
            '}' => depth -= 1,
            ',' if depth == 0 => {
                use_tree(&prefix, group[start..i].trim_start(), found);
                start = i + 1;
            }
            _ => {}
        }
    }
    path.len() + 1 + group.len()
}

/// The paths a piece of Rust names through `crate::` (without it, as `crate_paths`) and through
/// another package of Janus (`janus_base::util::now_ms`, with the package's name).
fn named_paths(text: &str) -> Vec<String> {
    let mut found = crate_paths(text);
    for (at, _) in text.match_indices("janus_") {
        if text[..at].chars().next_back().is_some_and(is_path_char) {
            continue;
        }
        let package: String = text[at..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if let Some(rest) = text[at + package.len()..].strip_prefix("::") {
            use_tree(&format!("{package}::"), rest, &mut found);
        }
    }
    found
}

#[test]
fn a_grouped_use_names_each_of_its_paths() {
    let paths = crate_paths("use crate::one::{two::{a, b::C}, three::d};\nlet x = crate::four::five::Six;");
    assert_eq!(paths, ["one::two::a", "one::two::b::C", "one::three::d", "four::five::Six"]);
    let named = named_paths("use janus_base::{util::now_ms, git};\nlet x = crate::a::B; my_janus_x::y;");
    assert_eq!(named, ["a::B", "janus_base::util::now_ms", "janus_base::git"]);
}

#[test]
fn migration_steps_do_not_call_business_code() {
    let mut called = Vec::new();
    for path in sources("backend/crates/janus-migrations/src/steps", &["rs"]) {
        let file = path.file_name().unwrap().to_string_lossy().to_string();
        let text = fs::read_to_string(&path).unwrap();
        for used in named_paths(&production(&path, &text)) {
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
        "copy what a migration step needs into its file (data_migrations.md, 迁移的写法):\n{}",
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

/// The packages of the workspace and the packages of Janus each one depends on (in any of its
/// dependency tables), from the bottom up: each depends only on packages below it, and a leaf
/// (`janus-migrations`, the features) on nothing but what it stands on, with only `janus` above it.
/// Cargo refuses a cycle; this table also refuses a package depending on one beside it
/// (docs/architecture/20261116-modules.md#packages).
const PACKAGES: &[(&str, &[&str])] = &[
    ("janus-architecture", &[]),
    ("janus-code-mode", &[]),
    ("janus-assets", &[]),
    ("janus-base", &[]),
    ("janus-model", &["janus-base"]),
    ("janus-store", &["janus-base"]),
    ("janus-kernel", &["janus-base", "janus-model", "janus-store"]),
    ("janus-migrations", &["janus-base", "janus-model", "janus-store"]),
    ("janus-agents", &["janus-base", "janus-kernel", "janus-model", "janus-store"]),
    ("janus-library", &["janus-agents", "janus-base", "janus-code-mode", "janus-kernel", "janus-model", "janus-store"]),
    (
        "janus-session",
        &[
            "janus-agents",
            "janus-base",
            "janus-code-mode",
            "janus-kernel",
            "janus-library",
            "janus-model",
            "janus-store",
        ],
    ),
    ("janus-setup", &["janus-agents", "janus-base", "janus-kernel", "janus-library"]),
    ("janus-devices", &["janus-base", "janus-kernel", "janus-store"]),
    ("janus-ports", &["janus-agents", "janus-base", "janus-kernel", "janus-model", "janus-session"]),
    (
        "janus-runs",
        &[
            "janus-agents",
            "janus-base",
            "janus-kernel",
            "janus-library",
            "janus-model",
            "janus-ports",
            "janus-session",
            "janus-store",
        ],
    ),
    (
        "janus-solos",
        &[
            "janus-agents",
            "janus-base",
            "janus-kernel",
            "janus-library",
            "janus-model",
            "janus-ports",
            "janus-session",
            "janus-store",
        ],
    ),
    (
        "janus-view",
        &["janus-agents", "janus-base", "janus-kernel", "janus-library", "janus-model", "janus-ports", "janus-session"],
    ),
    (
        "janus",
        &[
            "janus-agents",
            "janus-assets",
            "janus-base",
            "janus-code-mode",
            "janus-devices",
            "janus-kernel",
            "janus-library",
            "janus-migrations",
            "janus-model",
            "janus-ports",
            "janus-runs",
            "janus-session",
            "janus-setup",
            "janus-solos",
            "janus-store",
            "janus-view",
        ],
    ),
];

/// The packages of Janus that the manifest at `path` depends on.
fn janus_dependencies(path: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut in_deps = false;
    for line in fs::read_to_string(path).unwrap().lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_deps = line.contains("dependencies") && !line.starts_with("[workspace");
            continue;
        }
        let name: String = line.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        if in_deps && name.starts_with("janus-") && !found.contains(&name) {
            found.push(name);
        }
    }
    found.sort();
    found
}

#[test]
fn packages_depend_only_on_the_packages_below_them() {
    let mut manifests = vec![("janus".to_string(), root().join("backend/Cargo.toml"))];
    for entry in fs::read_dir(root().join("backend/crates")).unwrap().flatten() {
        manifests.push((entry.file_name().to_string_lossy().to_string(), entry.path().join("Cargo.toml")));
    }
    let mut wrong = Vec::new();
    for (package, manifest) in manifests {
        let Some((_, allowed)) = PACKAGES.iter().find(|(p, _)| *p == package) else {
            wrong.push(format!("{package} is not in PACKAGES"));
            continue;
        };
        let mut allowed: Vec<String> = allowed.iter().map(|a| a.to_string()).collect();
        allowed.sort();
        let actual = janus_dependencies(&manifest);
        if actual != allowed {
            wrong.push(format!("{package} depends on {actual:?}; PACKAGES allows {allowed:?}"));
        }
    }
    assert!(wrong.is_empty(), "keep the dependencies pointing down (PACKAGES):\n{}", wrong.join("\n"));
}

/// The leaf packages: only `janus` depends on each, so a change to one rebuilds it and the service
/// alone; and no leaf depends on another (docs/architecture/20261116-modules.md#packages). A part
/// another part asks reads it through a port (`janus_ports`), answered by the leaf where the
/// service puts them together.
const LEAVES: &[&str] =
    &["janus-devices", "janus-migrations", "janus-runs", "janus-setup", "janus-solos", "janus-view"];

#[test]
fn only_the_service_depends_on_a_leaf() {
    let mut wrong = Vec::new();
    for entry in fs::read_dir(root().join("backend/crates")).unwrap().flatten() {
        let package = entry.file_name().to_string_lossy().to_string();
        for dep in janus_dependencies(&entry.path().join("Cargo.toml")) {
            if LEAVES.contains(&dep.as_str()) {
                wrong.push(format!("{package} depends on {dep}"));
            }
        }
    }
    let service = janus_dependencies(&root().join("backend/Cargo.toml"));
    let unused: Vec<&&str> = LEAVES.iter().filter(|leaf| !service.iter().any(|d| d == *leaf)).collect();
    assert!(wrong.is_empty(), "a leaf is the service's alone; ask it through a port:\n{}", wrong.join("\n"));
    assert!(unused.is_empty(), "not a package the service depends on; take it out of LEAVES: {unused:?}");
}

/// Where in `janus` the view (`janus_view`) may be named, and why: the composition root, which
/// builds it and serves its pages, and where goal runs and Solos meet, which puts a record's page
/// together from it (ADR 20261219-ports_between_packages, decision 5). Goal runs, the Solos and the
/// steward ask it through `janus_ports::RecordViews`, so it can stay a leaf when they are packages.
const VIEW_NAMED_BY: &[&str] =
    &["backend/src/app/", "backend/src/api/", "backend/src/engine/holding/", "backend/src/inbox/"];

#[test]
fn the_view_is_asked_through_its_port() {
    let found = named_outside("janus_view::", VIEW_NAMED_BY);
    assert!(found.is_empty(), "ask the view through janus_ports::RecordViews:\n{}", found.join("\n"))
}

/// The lines of `janus`'s service code outside `allowed` (files, or folders ending in `/`) that
/// name `path`.
fn named_outside(path: &str, allowed: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for source in sources("backend/src", &["rs"]) {
        let file = rel(&source);
        if allowed.iter().any(|a| file == *a || (a.ends_with('/') && file.starts_with(a))) {
            continue;
        }
        let text = fs::read_to_string(&source).unwrap();
        for (i, line) in production(&source, &text).lines().enumerate() {
            if line.contains(path) && !line.trim_start().starts_with("//") {
                found.push(format!("{file}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    found
}

/// A package's `testkit` (a scratch folder, a test database, a test agent) is always compiled, so
/// the tests of the packages above can use it without a feature that would build every package
/// twice; only tests use it. Service code that did would carry a test's stand-ins into Janus.
#[test]
fn testkit_is_used_only_by_tests() {
    let mut found = Vec::new();
    for path in service_sources() {
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default().trim();
            let declared = ["pub mod testkit", "mod testkit"].iter().any(|d| code.starts_with(d));
            if code.contains("testkit") && !declared {
                found.push(format!("{}:{}: {code}", rel(&path), i + 1));
            }
        }
    }
    assert!(found.is_empty(), "use a testkit only in tests (under #[cfg(test)]):\n{}", found.join("\n"));
}

/// The files built into Janus reach the parts through the kernel (`Kernel::assets`), which the
/// service fills from `janus-assets` where it puts the app together (`app/mod.rs`); besides it,
/// only what serves the web client (`api/web.rs`) and prints the command line's guide (`cli/`)
/// name the package. A part that named it would be rebuilt whenever a script or a default
/// employee changes (docs/architecture/20261116-modules.md#packages).
#[test]
fn the_built_in_files_reach_the_parts_through_the_kernel() {
    let allowed = ["backend/src/app/mod.rs", "backend/src/api/web.rs", "backend/src/cli/mod.rs"];
    let mut found = Vec::new();
    for path in service_sources() {
        if allowed.contains(&rel(&path).as_str()) {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            if line.contains("janus_assets::") && !line.trim_start().starts_with("//") {
                found.push(format!("{}:{}", rel(&path), i + 1));
            }
        }
    }
    assert!(found.is_empty(), "read the built-in files from `app.k.assets`:\n{}", found.join("\n"));
}

/// Rule 5 of the merge checklist: a new network listener widens the trust boundary. The service
/// listens in `main.rs` (its address) and `janus-devices`' `lan.rs` (phone access on the local
/// network); a listener anywhere else comes with an ADR and is added here.
#[test]
fn only_main_and_lan_listen_on_the_network() {
    let allowed = ["backend/src/main.rs", "backend/crates/janus-devices/src/lan.rs"];
    let mut found = Vec::new();
    for path in service_sources() {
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

/// Rule 10 of the merge checklist: running state is held by the kernel (`janus_kernel::Kernel`) or
/// by `App`, not by a process-wide global.
/// The statics that may change are listed with their reason; constant data (`LazyLock` of values
/// that never change) is not state.
#[test]
fn running_state_is_held_by_the_kernel_or_app() {
    let allowed = [
        // The ids made from the clock only go up within the process.
        ("backend/crates/janus-base/src/util.rs", "LAST"),
        // Janus's own log file, named once when the server starts; lines are logged without an `App`.
        ("backend/crates/janus-base/src/config.rs", "LOG_FILE"),
    ];
    let mutable = ["Mutex<", "RwLock<", "Atomic", "OnceLock<", "OnceCell<", "RefCell<", "Cell<"];
    let mut found = Vec::new();
    for path in service_sources() {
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
    assert!(found.is_empty(), "keep running state on the Kernel or App (rule 10):\n{}", found.join("\n"));
}

/// `App` only puts the parts' state together: a lock, a map or a counter belongs to the part that
/// keeps it, in a type of its own whose insides only that part reaches (`Runs`, `DispatchQueue`,
/// `WorktreeWrites`). A bare one on `App` would let any module take it.
#[test]
fn app_holds_each_parts_state_in_its_own_type() {
    let path = root().join("backend/src/app/mod.rs");
    let text = fs::read_to_string(&path).unwrap();
    let code = production(&path, &text);
    let start = code.find("pub struct App {").expect("App is defined in app/mod.rs");
    let body = &code[start..start + code[start..].find("\n}").unwrap()];
    let bare = ["Mutex<", "RwLock<", "HashMap<", "HashSet<", "BTreeMap<", "Atomic", "Notify", "Cell<"];
    let found: Vec<&str> =
        body.lines().map(str::trim).filter(|l| !l.starts_with("//") && bare.iter().any(|b| l.contains(b))).collect();
    assert!(found.is_empty(), "give this state a type in the part that keeps it:\n{}", found.join("\n"));
}

/// What Janus does differently for each kind of agent is written in that kind's profile and
/// driver (`agents/kinds/`, docs/decisions/20261211-agent_profiles.md): the service elsewhere asks
/// `kind.profile()` or `kind.driver()` and names no kind (`AgentKind::Codex`). `AgentKind::profile`
/// is then the one match over the kinds, and a new kind fails to compile until its profile gives
/// every fact and its driver writes every hook.
#[test]
fn only_the_drivers_name_a_kind_of_agent() {
    let mut found = Vec::new();
    for path in service_sources() {
        let r = rel(&path);
        if r.starts_with("backend/crates/janus-agents/src/kinds/") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            let named = code.match_indices("AgentKind::").any(|(at, w)| {
                let name: String =
                    code[at + w.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                // A kind (`Codex`), not a constant (`ALL`) or a function (`of`).
                name.starts_with(|c: char| c.is_ascii_uppercase()) && name.chars().any(|c| c.is_ascii_lowercase())
            });
            if named {
                found.push(format!("{r}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "ask the kind's profile (kind.profile()) instead of naming the kind:\n{}",
        found.join("\n")
    );
}

/// Which kinds there are, which can lead and which cannot, is said from their profiles
/// (`kinds::names`, `AgentKind::leads`), not written out in what the service says: a new kind, or
/// one that learns to lead, is then named everywhere at once. Migrations are history and keep
/// their words.
#[test]
fn the_service_does_not_list_the_kinds_by_hand() {
    const NAMES: &[&str] = &["Codex", "Claude Code", "Pi", "OpenCode", "Antigravity", "Grok"];
    const JOINS: &[&str] = &["、", ", ", " 和 ", " 或 ", " and ", " or "];
    let mut found = Vec::new();
    for path in service_files(&["rs", "md"]) {
        let r = rel(&path);
        if r.starts_with("backend/crates/janus-agents/src/kinds/") || r.starts_with("backend/crates/janus-migrations/")
        {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let text = if r.ends_with(".rs") { production(&path, &text) } else { text };
        for (i, line) in text.lines().enumerate() {
            let said = if r.ends_with(".rs") { line.split("//").next().unwrap_or_default() } else { line };
            let listed = NAMES
                .iter()
                .any(|a| JOINS.iter().any(|j| NAMES.iter().any(|b| a != b && said.contains(&format!("{a}{j}{b}")))));
            if listed {
                found.push(format!("{r}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "name the kinds from their profiles (kinds::names):\n{}", found.join("\n"));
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

/// What went wrong reaches the person as a problem (`docs/architecture/20261206-macos_ui_conventions.md#errors`):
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

/// Where `name` is called in `code` (comments left out): each byte offset just past `name`, when it
/// is not the end of a longer name (`Window(` is not `NSWindow(`).
fn swift_calls(code: &str, name: &str) -> Vec<usize> {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    code.match_indices(name)
        .filter(|(at, _)| !name.starts_with(|c: char| ident(c)) || !code[..*at].ends_with(ident))
        .map(|(at, _)| at + name.len())
        .collect()
}

/// A Swift file with its `//` comments blanked, its lines kept.
fn swift_code(text: &str) -> String {
    text.lines().map(|l| l.split("//").next().unwrap_or_default()).collect::<Vec<_>>().join("\n")
}

/// The convention that keeps text that sizes to its content from making a window tall
/// (`docs/architecture/20261206-macos_ui_conventions.md#constraints`): every view that roots a
/// window, a sheet or a popover is made in one of a few places, each of which gives it its own
/// smallest size, and `PageLayoutTests` measures each of those at zero width. A window but the
/// main one goes through `AppWindows`, a form sheet through `SheetRouter`, a popover through the
/// `popover(isPresented:width:)` of `Sheet.swift`, a split view's columns through `detailPage` or a
/// width of their own.
#[test]
fn window_roots_are_made_in_one_place() {
    let dir = "frontend/macos/Sources/Janus/";
    const SPLIT: &str =
        "a split view's columns measure at zero width: give each its own smallest size (detailPage, a minWidth)";
    let places: &[(&str, &[&str], &str)] = &[
        ("NSHostingView(", &["UI/Layout.swift"], "open a window with AppWindows"),
        ("NSHostingController(", &["UI/Layout.swift"], "open a window with AppWindows"),
        ("NSWindow(", &["UI/Layout.swift"], "open a window with AppWindows"),
        ("NSPanel(", &["UI/Layout.swift"], "open a window with AppWindows"),
        ("Window(", &["App.swift"], "the app has one main window; others go through AppWindows"),
        ("WindowGroup", &["App.swift"], "the app has one main window; others go through AppWindows"),
        (".sheet(", &["UI/MainView.swift", "App.swift"], "make the sheet a kind of AppSheet, shown by SheetRouter"),
        ("NavigationSplitView", &["UI/MainView.swift"], SPLIT),
        ("HSplitView", &["UI/DiffReview.swift"], SPLIT),
        ("VSplitView", &[], SPLIT),
        (".inspector(", &[], SPLIT),
    ];
    let mut found = Vec::new();
    for path in sources("frontend/macos/Sources", &["swift"]) {
        let r = rel(&path);
        let file = r.strip_prefix(dir).unwrap_or(&r);
        let code = swift_code(&fs::read_to_string(&path).unwrap());
        let line = |at: usize| code[..at].lines().count();
        for (name, allowed, fix) in places {
            for at in swift_calls(&code, name) {
                if !allowed.contains(&file) {
                    found.push(format!("{r}:{}: {fix}", line(at)));
                }
            }
        }
        // A popover says its width; only the helper and the picture shown large (sized by the
        // picture) call SwiftUI's own.
        for at in swift_calls(&code, ".popover(") {
            let mut depth = 1;
            let end = code[at..].char_indices().find_map(|(i, c)| {
                depth += match c {
                    '(' => 1,
                    ')' => -1,
                    _ => 0,
                };
                (depth == 0).then_some(at + i)
            });
            let args = &code[at..end.unwrap_or(code.len())];
            if !args.contains("width:") && !["UI/Sheet.swift", "UI/ZoomImage.swift"].contains(&file) {
                found.push(format!("{r}:{}: give the popover a width: popover(isPresented:width:)", line(at)));
            }
        }
    }
    let windows = fs::read_to_string(root().join(dir).join("App.swift")).unwrap();
    if !windows.contains(".windowRoot(least:") {
        found.push(format!("{dir}App.swift: the main window's root goes through windowRoot(least:)"));
    }
    let main = fs::read_to_string(root().join(dir).join("UI/MainView.swift")).unwrap();
    if !main.contains(".detailPage()") {
        found.push(format!("{dir}UI/MainView.swift: the detail column goes through detailPage()"));
    }
    assert!(
        found.is_empty(),
        "make windows, sheets and popovers where they get their own smallest size:\n{}",
        found.join("\n")
    );
}

/// Each Chinese key of the Mac app's English table (which the web client shares) is written once:
/// a key written twice takes whichever line the system reads last, so two places that say the
/// same Chinese say one English, and a text that needs its own English gets its own Chinese key.
#[test]
fn localized_keys_are_written_once() {
    let path = root().join("frontend/macos/Sources/Janus/en.lproj/Localizable.strings");
    let text = fs::read_to_string(&path).unwrap();
    let mut seen = std::collections::HashMap::new();
    let mut found = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let Some(rest) = line.strip_prefix('"') else { continue };
        let Some(end) = rest.find("\" = \"") else { continue };
        if let Some(first) = seen.insert(&rest[..end], i + 1) {
            found.push(format!("{}:{}: \"{}\" is also on line {first}", rel(&path), i + 1, &rest[..end]));
        }
    }
    assert!(found.is_empty(), "write each key once:\n{}", found.join("\n"));
}

/// Names the code no longer uses, each with the name that took its place (the glossary,
/// `docs/domains/20261213-glossary.md#glossary`). Each is written so that it catches the old thing alone: not `slot`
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
    ("chat_brief", "chat_history", true),
    // A digital employee.
    ("/api/roles", "/api/employees", false),
    ("/api/role-groups", "/api/employee-groups", false),
    ("ConfigKind::Role", "ConfigKind::Employee", false),
    ("role_id", "employee", false),
    ("role_prompt", "employeePrompt", false),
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
    ("connection_name", "agentName", false),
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
    // The Mac app's run page: the workbench and its inspector (a group is digital employees', a
    // board the shared board's), the session view every run draws (a chat is one kind of run),
    // the delivery, the new chat page, and their words on screen.
    ("GroupView", "WorkbenchView", false),
    ("GroupHeader", "WorkbenchHeader", false),
    ("GroupSide", "InspectorPanel", false),
    ("BoardLayout", "WorkbenchLayout", false),
    ("ChatCard", "SessionCard", false),
    ("ChatItem", "SessionItem", false),
    ("ChatRhythm", "SessionRhythm", false),
    ("ChatScroll", "SessionScroll", false),
    ("ChatDensity", "SessionDensity", false),
    ("ChatWindow", "SessionWindow", false),
    ("ChatFollow", "SessionFollow", false),
    ("ChatProbe", "SessionProbe", false),
    ("janus.chatDensity", "janus.sessionDensity", false),
    ("WorkLogBar", "SessionBar", false),
    ("LiveSlot", "LiveRow", false),
    ("RunResult", "ServedDelivery", false),
    ("ResultCard", "DeliveryCard", false),
    ("ChatsView", "NewChatView", false),
    ("工作记录", "会话", false),
    ("审计与回放", "审计日志", false),
    ("稍后处理", "已推迟", false),
    // An Agent's kind (Agent 类型), its check (检查) and its routes; what it starts through is a
    // runtime (运行组件), never an adapter (适配器).
    ("RuntimeSpec", "AgentSpec", false),
    ("testStartedAt", "checkStartedAt", false),
    ("test_started_at", "check_started_at", false),
    ("\"untested\"", "\"unchecked\"", false),
    ("/api/agent-id", "/api/agents/new-id", false),
    ("/api/agent-env/template", "/api/agents/env-template", false),
    ("--key-env", "--api-key-env", false),
    ("--key-stdin", "--api-key-stdin", false),
    ("运行时路径", "命令路径", false),
    ("adapter", "runtime", false),
    ("Adapter", "Runtime", false),
    ("ADAPTER", "RUNTIME", false),
    ("适配器", "运行组件", false),
    // Settings › 用量 says usage, never a bill, a receipt or a statement.
    ("/api/usage/receipt", "/api/usage", false),
    ("PeriodBill", "PeriodUsage", false),
    ("BillGroup", "UsageGroup", false),
    ("subtask_bill", "subtask_usage", false),
    ("UsageBill", "UsageSummary", false),
    ("UsageReceipt", "UsageSummaryCard", false),
    ("用量账单", "用量", false),
    ("复制账单", "复制用量", false),
    // Settings › 手机访问 (Phone Access).
    ("/api/lan-access", "/api/phone-access", false),
    ("lan_access", "phone_access", true),
    ("LanAccess", "PhoneAccess", false),
    ("lanAccess", "phoneAccess", false),
    ("MobileAccessView", "PhoneAccessView", false),
    // The library's 推荐 (Recommended).
    ("/api/library/picks", "/api/library/recommended", false),
    ("setup_view::picks", "setup_view::recommended", false),
    ("CatalogShelf", "RecommendedSection", false),
    ("\"janus.catalogOpen\"", "\"janus.recommendedOpen\"", false),
    ("addPick", "addRecommended", false),
    // A resource of the library (资源).
    ("\"library_item\"", "\"resource\"", false),
    ("LibraryItem", "Resource", false),
    ("ItemKind", "ResourceKind", true),
    // A digital employee's fields as the editor names them.
    ("\"hires\"", "\"proposeEmployees\"", false),
    ("displayInit", "displayInitials", true),
    ("display_init", "display_initials", true),
    ("EmployeeField::Desc", "EmployeeField::Duty", false),
    ("EmployeeField::Look", "EmployeeField::Avatar", false),
    ("Caller::Hiring", "Toolset::Proposer", false),
    ("Responsibilities", "Duty", false),
    // One entry of a team memory is a memory, not a note; the page's comments are comments.
    ("NoteRef", "MemoryRef", true),
    ("NoteFacts", "MemoryFacts", true),
    ("note_view", "memory_view", true),
    ("TakenOutNotes", "TakenOutMemories", true),
    ("\"memory.saved\"", "\"memory.remembered\"", false),
    ("MemorySaved", "MemoryRemembered", true),
    ("memorySaved", "memoryRemembered", true),
    ("PageNote", "PageComment", true),
    ("artifact_notes", "artifact_comments", true),
    ("notes_refused", "comments_refused", true),
    ("notes_message", "comments_message", true),
    ("artifacts::notes", "artifacts::comments", false),
    // 开始使用 Janus (Get Started).
    ("OnboardingBar", "GetStartedBar", false),
    ("SetupProgress", "GetStartedProgress", false),
    ("SetupStep", "GetStartedStep", false),
    ("StepId", "GetStartedStep", true),
    ("\"onboarding\"", "\"getStarted\"", false),
    // 代码模式 (Code Mode).
    ("coderun", "code_mode", false),
    ("run-code-helper", "janus-code-mode", false),
    ("code-mode-helper", "janus-code-mode", false),
    ("/api/library/router", "/api/library/code-mode", false),
    ("\"mcp_router\"", "\"code_mode\"", false),
    // Routes under the resource they belong to.
    ("/api/stats/employees", "/api/employees/stats", false),
    ("/api/inspect", "/api/teams/inspect", false),
    ("/api/local-config", "/api/agents/local-config", false),
    // A run's events, states and the values they hold, named as the screens name them.
    ("\"risk.accepted\"", "\"run.accepted\"", false),
    ("RiskAccepted", "RunAccepted", false),
    ("riskAccepted", "runAccepted", false),
    ("\"agent.message\"", "\"member.message\"", false),
    ("\"agent.thought\"", "\"member.thought\"", false),
    ("\"agent.plan\"", "\"member.plan\"", false),
    ("EventKind::AgentMessage", "EventKind::MemberMessage", false),
    ("EventKind::AgentThought", "EventKind::MemberThought", false),
    ("EventKind::AgentPlan", "EventKind::MemberPlan", false),
    ("agentMessage", "memberMessage", false),
    ("agentThought", "memberThought", false),
    ("\"control.taken\"", "\"session.taken_over\"", false),
    ("\"control.released\"", "\"session.handed_back\"", false),
    ("ControlTaken", "SessionTakenOver", false),
    ("ControlReleased", "SessionHandedBack", false),
    ("\"takeover\"", "\"takeOver\"", false),
    ("Steer::Release", "Steer::HandBack", false),
    ("RunAction::Release", "RunAction::HandBack", false),
    ("Return Control", "Hand Back", false),
    ("MemberPhase", "MemberStatus", false),
    ("waiting_approval", "waiting_for_approval", false),
    ("WaitingApproval", "WaitingForApproval", false),
    ("waitingApproval", "waitingForApproval", false),
    ("waiting_input", "waiting_for_input", false),
    ("WaitingInput", "WaitingForInput", false),
    ("RecordStatus::Planning", "RecordStatus::Starting", false),
    ("\"planning\"", "\"starting\"", false),
    ("'planning'", "'starting'", false),
    ("\"inPlace\"", "\"in_place\"", false),
    ("PromptChannel::System", "PromptChannel::Collaboration", false),
    ("Agent Team", "team", false),
    ("OpenKind", "PendingKind", false),
    ("OpenFact", "PendingFact", false),
    ("InboxKind::Open", "InboxKind::Pending", false),
    ("InboxSection", "PendingSection", false),
    ("Needs You", "Pending", false),
    ("inBrief", "inSummary", false),
    ("brief_replies", "summarize_replies", false),
    ("brief_results", "summarize_results", false),
    // A run's record and files: its working directory and snapshot, the changes it keeps, its
    // token usage reference, the lead's conversation log and the collaboration rules' module.
    ("set_run_cwd", "set_run_workdir", false),
    ("listed_config", "listed_snapshot", false),
    ("of_config", "of_snapshot", false),
    ("\"git_diff\"", "\"subtask_changes\"", false),
    ("run_diff", "run_changes", false),
    ("tokenLimit", "tokenReference", false),
    ("run_token_budget", "run_token_reference", false),
    ("RUN_TOKEN_BUDGET", "RUN_TOKEN_REFERENCE", false),
    ("lead-chat.log", "lead-conversation.log", false),
    ("teamwork", "subtasks", false),
    // The steward's WeChat; Tencent's own hosts (`*.weixin.qq.com`) keep their name.
    ("Weixin", "Wechat", false),
    ("WEIXIN", "WECHAT", false),
    ("weixin_", "wechat_", false),
    ("/weixin", "/wechat", false),
    ("\"weixin\"", "\"wechat\"", false),
    ("weixin.json", "wechat.json", false),
    // A goal the steward writes for a team, and the run it starts: a dispatch.
    ("steward_delegations", "steward_dispatches", false),
    ("Delegation", "Dispatch", false),
    ("\"delegate\"", "\"dispatch\"", false),
    ("\"delegated\"", "\"dispatched\"", false),
    ("/steward/drafts/", "/steward/dispatches/", false),
    ("sendStewardDraft", "dispatchStewardDraft", false),
    ("passed_on", "dispatched_run", true),
    // The steward's activity (操作记录); `Layout::steward_log` is its sidecar's log file.
    ("LogKind", "ActivityKind", true),
    ("LogData", "ActivityData", true),
    ("LogEntry", "Activity", true),
    ("StewardLog", "StewardActivity", true),
    ("FROM steward_log", "FROM steward_activity", true),
    ("INTO steward_log", "INTO steward_activity", true),
    ("UPDATE steward_log", "UPDATE steward_activity", true),
    ("/api/steward/log/", "/api/steward/activity/", false),
    // A plan to tidy a folder (收拾方案); organizing (归纳) is what came in.
    ("/api/steward/plans/", "/api/steward/tidy-plans/", false),
    ("现在看一遍", "现在收一遍", false),
    // A source's sign-out and the kind it collects from now on (以后收这类).
    ("/signout", "/sign-out", false),
    ("/allow\"", "/collect-kind\"", false),
    ("allow_skipped", "collect_kind", false),
    ("AllowAsk", "CollectKindAsk", false),
    // The steward's tools for a run it dispatched.
    ("team_status", "run_status", false),
    ("tell_team", "tell_run", false),
    ("stop_team", "stop_run", false),
    ("answer_team", "answer_run", false),
    ("sinceDays", "since_days", false),
    // The teams' messages in the conversation (团队消息).
    ("steward_team_notes", "steward_team_messages", false),
    ("TeamNote", "TeamMessage", false),
    ("team_notes", "team_messages", false),
    // The steward's conversation and its backstage (后台).
    ("steward_context", "steward_conversation", false),
    ("StewardContext", "StewardBackstage", false),
    ("stewardContext", "stewardBackstage", false),
    // The goal runs a sessions source reads (Janus 任务).
    ("JanusRecords::Teams", "JanusRecords::Runs", false),
    // The nightly revisit of the wiki (回看).
    ("Job::Review", "Job::Revisit", true),
    ("ReviewedLog", "RevisitedLog", false),
    ("\"reviewed\"", "\"revisited\"", false),
    // A suggestion the person adopts (采纳).
    ("accept_suggestion", "adopt_suggestion", false),
    // One resource of the library (资源).
    ("/api/library/items", "/api/library/resources", false),
    // A chat, a Loop's session and a consolidation are Solos; a run is a goal (ADR
    // 20261210-solos_and_session_layer).
    ("RunKind", "RecordKind", true),
    ("single_member_run", "new_solo", true),
    ("lead_conversation", "hold_conversation", true),
];

/// Whether `line` has `name`; as a whole word (no letter, digit or `_` on either side) when `whole`.
fn names(line: &str, name: &str, whole: bool) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    line.match_indices(name).any(|(at, _)| {
        !whole || (!word(line[..at].chars().next_back()) && !word(line[at + name.len()..].chars().next()))
    })
}

/// A name the glossary retired stays retired: the service, the Mac app and the web client do not
/// bring it back. Migrations are history and keep the names of their time, and so do the
/// service's tests of upgraded data (`app/tests/`).
#[test]
fn retired_names_stay_retired() {
    let mut found = Vec::new();
    let mut files = service_sources();
    files.extend(sources("frontend/macos/Sources", &["swift", "strings"]));
    files.extend(sources("frontend/web/src", &["ts", "tsx"]));
    for path in files {
        if rel(&path).starts_with("backend/crates/janus-migrations/")
            || rel(&path).starts_with("backend/src/app/tests/")
        {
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
    assert!(
        found.is_empty(),
        "use the glossary's names (docs/domains/20261213-glossary.md#glossary):\n{}",
        found.join("\n")
    );
}
