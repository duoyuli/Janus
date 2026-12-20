//! The rules between the packages: each depends only on the packages below it, a leaf only the
//! service depends on, and in the service only the composition root names a leaf; the other parts
//! ask it through a port (docs/architecture/20261116-modules.md#packages,
//! docs/decisions/20261219-ports_between_packages.md).

use super::{production, rel, root, sources};
use std::fs;
use std::path::Path;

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
    (
        "janus-holding",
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
        "janus-steward",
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
        "janus",
        &[
            "janus-agents",
            "janus-assets",
            "janus-base",
            "janus-code-mode",
            "janus-devices",
            "janus-holding",
            "janus-kernel",
            "janus-library",
            "janus-migrations",
            "janus-model",
            "janus-ports",
            "janus-runs",
            "janus-session",
            "janus-setup",
            "janus-solos",
            "janus-steward",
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
const LEAVES: &[&str] = &[
    "janus-devices",
    "janus-holding",
    "janus-migrations",
    "janus-runs",
    "janus-setup",
    "janus-solos",
    "janus-steward",
    "janus-view",
];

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
/// builds it and serves its pages (ADR 20261219-ports_between_packages). Goal runs, the Solos,
/// where they meet (the lists and the inbox) and the steward ask it through
/// `janus_ports::RecordViews`, so it can stay a leaf when they are packages.
const VIEW_NAMED_BY: &[&str] = &["backend/src/app/", "backend/src/api/"];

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

/// Where in `janus` goal runs (`janus_runs`) may be named, and why: the composition root, which
/// builds them and serves their routes (ADR 20261219-ports_between_packages, decision 5). The
/// steward asks them through `janus_ports::GoalRuns`.
const RUNS_NAMED_BY: &[&str] = &["backend/src/start.rs", "backend/src/app/", "backend/src/api/"];

#[test]
fn goal_runs_are_asked_through_their_port() {
    let found = named_outside("janus_runs::", RUNS_NAMED_BY);
    assert!(found.is_empty(), "ask goal runs through janus_ports::GoalRuns:\n{}", found.join("\n"));
}

/// Where in `janus` the Solos (`janus_solos`) may be named, and why: the composition root, which
/// builds them and serves their routes (ADR 20261219-ports_between_packages, decision 5). The
/// steward asks them through `janus_ports::SoloStarts` and `janus_ports::TeamMemory`.
const SOLOS_NAMED_BY: &[&str] = &["backend/src/app/", "backend/src/api/"];

#[test]
fn the_solos_are_asked_through_their_ports() {
    let found = named_outside("janus_solos::", SOLOS_NAMED_BY);
    assert!(found.is_empty(), "ask the Solos through janus_ports::SoloStarts or TeamMemory:\n{}", found.join("\n"));
}

/// Where in `janus` where goal runs and Solos meet (`janus_holding`) may be named, and why: the
/// composition root, which builds it and serves its routes, and `start.rs`, which starts its
/// sweep of the inbox's marks. The steward asks it through `janus_ports::Records`.
const HOLDING_NAMED_BY: &[&str] = &["backend/src/start.rs", "backend/src/app/", "backend/src/api/"];

#[test]
fn where_runs_and_solos_meet_is_asked_through_its_port() {
    let found = named_outside("janus_holding::", HOLDING_NAMED_BY);
    assert!(found.is_empty(), "ask it through janus_ports::Records:\n{}", found.join("\n"));
}

/// The steward asks the parts beside it through their ports (`GoalRuns`, `SoloStarts`, `Records`,
/// `RecordViews`, `TeamMemory`, held in `StewardPorts`): its package depends on `janus-ports` and on
/// no other feature, so it cannot name one (ADR 20261219-ports_between_packages).
#[test]
fn the_steward_asks_the_other_parts_through_ports() {
    let deps = janus_dependencies(&root().join("backend/crates/janus-steward/Cargo.toml"));
    let named: Vec<&String> = deps.iter().filter(|d| LEAVES.contains(&d.as_str())).collect();
    assert!(deps.iter().any(|d| d == "janus-ports"), "the steward asks through janus-ports: {deps:?}");
    assert!(named.is_empty(), "the steward asks these through janus_ports: {named:?}");
}
