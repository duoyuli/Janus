//! The rule on how the packages ask for their dependencies: a version range, never one exact
//! version. `Cargo.lock` fixes the version each build uses (CI and `just` build with `--locked`), so
//! an `=` adds no protection and only keeps a dependency on an old release when a new one comes
//! (docs/operations/20261101-ci_release.md#dependency_updates).

use super::{rel, sources};
use std::fs;

/// Dependencies that must stay on one exact version, each with the reason written in a comment on
/// the line above it in its `Cargo.toml`. None now.
const EXACT_ON_PURPOSE: &[&str] = &[];

/// Each dependency in a `Cargo.toml` that asks for one exact version (`"=1.2.3"`), as its name and
/// its line's index. A dependency written as a table of its own (`[dependencies.foo]`) is named by
/// the table.
fn exact_requirements(manifest: &str) -> Vec<(String, usize)> {
    let mut table = String::new();
    let mut out = Vec::new();
    for (i, line) in manifest.lines().enumerate() {
        let code = line.split('#').next().unwrap_or_default().trim();
        if let Some(header) = code.strip_prefix('[') {
            table = header.trim_matches(|c| c == '[' || c == ']').to_string();
            continue;
        }
        let Some((key, value)) = code.split_once('=') else { continue };
        if !table.split('.').any(|part| part.ends_with("dependencies")) || !value.contains("\"=") {
            continue;
        }
        let key = key.trim();
        let name = if key == "version" { table.rsplit('.').next().unwrap_or_default() } else { key };
        out.push((name.to_string(), i));
    }
    out
}

#[test]
fn an_exact_requirement_is_found_in_every_form() {
    let manifest = "\
[workspace.dependencies]
image = { version = \"=0.25.10\", default-features = false }
serde = \"1\"
[dependencies]
aes = \"=0.9.4\" # trailing comment
tokio = { version = \">=1.40\", features = [\"rt\"] }
[target.'cfg(target_os = \"macos\")'.dependencies.objc2-foundation]
version = \"=0.3.2\"
[package]
version = \"=0.1.0\"
";
    let found: Vec<String> = exact_requirements(manifest).into_iter().map(|(name, _)| name).collect();
    assert_eq!(found, ["image", "aes", "objc2-foundation"]);
}

#[test]
fn dependencies_are_not_pinned_to_one_version() {
    let mut pinned = Vec::new();
    for path in sources("backend", &["toml"]).into_iter().filter(|p| p.ends_with("Cargo.toml")) {
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (name, i) in exact_requirements(&text) {
            let reason = i > 0 && lines[i - 1].trim_start().starts_with('#');
            if !(EXACT_ON_PURPOSE.contains(&name.as_str()) && reason) {
                pinned.push(format!("{}:{}: {}", rel(&path), i + 1, lines[i].trim()));
            }
        }
    }
    assert!(
        pinned.is_empty(),
        "ask for a range (\"1.2.3\"), not one version: Cargo.lock fixes the version, and an = keeps \
         the dependency from being upgraded; a dependency that must stay on one version goes into \
         EXACT_ON_PURPOSE with the reason in a comment above it:\n{}",
        pinned.join("\n")
    );
}
