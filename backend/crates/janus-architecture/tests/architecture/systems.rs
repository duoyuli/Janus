//! macOS and Windows are told apart in one place, `janus_base::sys`; the rest of the service is one for
//! both (docs/architecture/20261116-modules.md#systems).

use super::*;

/// Where the systems may be told apart, with why.
const APART: &[&str] = &[
    "backend/crates/janus-base/src/sys/",
    // What tests ask of the system that Janus itself never does.
    "backend/crates/janus-base/src/testkit/system.rs",
];

/// Files that read the name of the system the program was built for, to name a download as its maker does:
/// they ask for a file, and nothing else in them goes by it.
const NAMED: &[&str] = &[
    // npm's `darwin-arm64`, `win32-x64`.
    "backend/crates/janus-agents/src/runtimes/mod.rs",
    // Google's `darwin_arm64`.
    "backend/crates/janus-agents/src/kinds/antigravity.rs",
];

/// The systems' own parts of the standard library, and the crates over their calls.
const OWN: &[&str] = &[
    "os::unix",
    "os::windows",
    "os::macos",
    "os::fd",
    "rustix",
    "nix::",
    "libc::",
    "windows_sys",
    "windows::",
    "objc2",
];

/// How code is compiled for one system or the other.
const COMPILED: &[&str] = &["unix", "windows", "target_os", "target_family", "target_vendor"];

/// What `text` names of the systems' own, line by line. Tests (`product` leaves them blank) may be left
/// out on a system they have no meaning on, but reach for nothing of its own either.
fn told_apart(text: &str, product: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut product = product.lines();
    for (i, line) in text.lines().enumerate() {
        let shipped = product.next().unwrap_or_default().split("//").next().unwrap_or_default();
        let code = line.split("//").next().unwrap_or_default();
        let own = OWN.iter().any(|o| {
            code.match_indices(o).any(|(at, _)| !code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_'))
        });
        let compiled = shipped.find("cfg").is_some_and(|at| {
            let rest = &shipped[at..];
            let conditional = ["cfg(", "cfg!(", "cfg_attr("].iter().any(|c| rest.starts_with(c));
            let test = rest.starts_with("cfg(all(test,");
            conditional && !test && COMPILED.iter().any(|c| rest.contains(c))
        });
        let asked = shipped.contains("consts::OS") || shipped.contains("consts::FAMILY");
        if own || compiled || asked {
            found.push((i + 1, line.trim().to_string()));
        }
    }
    found
}

#[test]
fn only_sys_tells_systems_apart() {
    let mut elsewhere = Vec::new();
    for path in service_sources() {
        let r = rel(&path);
        if APART.iter().any(|a| r.starts_with(a)) {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (n, line) in told_apart(&text, &production(&path, &text)) {
            if NAMED.contains(&r.as_str()) && line.contains("consts::OS") {
                continue;
            }
            elsewhere.push(format!("{r}:{n}: {line}"));
        }
    }
    assert!(
        elsewhere.is_empty(),
        "say what it is for in janus_base::sys and call that (in a test: janus_base::testkit::system):\n{}",
        elsewhere.join("\n")
    );
}

#[test]
fn telling_systems_apart_is_seen_however_it_is_written() {
    let seen = |code: &str| !told_apart(code, code).is_empty();
    for code in [
        "use std::os::unix::fs::PermissionsExt;",
        "    std::os::windows::fs::symlink_dir(a, b)?;",
        "let e = rustix::io::Errno::AGAIN;",
        "#[cfg(unix)]",
        "#[cfg(not(target_os = \"macos\"))]",
        "if cfg!(windows) {",
        "match std::env::consts::OS {",
    ] {
        assert!(seen(code), "{code}");
    }
    for code in
        ["#[cfg(test)]", "// rustix::io is not used", "let nixos = unix_time();", "if cfg!(test) {", "phoenix::f()"]
    {
        assert!(!seen(code), "{code}");
    }
    // A test may be for one system alone; it goes through `sys` all the same.
    assert!(told_apart("#[cfg(target_os = \"macos\")]", "").is_empty());
    let tests = "#[cfg(all(test, target_os = \"macos\"))]";
    assert!(told_apart(tests, tests).is_empty());
    assert!(!told_apart("use std::os::unix::fs::symlink;", "").is_empty());
}

/// The service moves and removes files by `janus_base::sys`, which waits for one in use on Windows; the
/// standard library's own calls fail there at once.
#[test]
fn files_in_use_are_waited_for() {
    let mut found = Vec::new();
    for path in service_sources() {
        let r = rel(&path);
        if APART.iter().any(|a| r.starts_with(a)) {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (i, line) in production(&path, &text).lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            if ["fs::rename", "fs::remove_file", "fs::remove_dir_all"].iter().any(|own| code.contains(own)) {
                found.push(format!("{r}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(found.is_empty(), "use rename, remove_file and remove_dir_all of janus_base::sys:\n{}", found.join("\n"));
}

/// The crates over the systems' own calls are dependencies of `janus-base` alone. The bench counts
/// instructions by itself: it is built beside the sources of an old version too, whose `janus-base` may
/// count otherwise or not at all.
#[test]
fn only_janus_base_depends_on_the_systems_crates() {
    let own = ["rustix", "nix", "libc", "windows", "windows-sys", "objc2-foundation"];
    let mut found = Vec::new();
    for path in service_manifests() {
        let text = fs::read_to_string(&path).unwrap();
        let names = text.lines().filter_map(|l| l.split(['=', '.']).next()).map(str::trim);
        found.extend(names.filter(|n| own.contains(n)).map(|n| format!("{}: {n}", rel(&path))));
    }
    let base = "backend/crates/janus-base/Cargo.toml: ";
    assert!(found.iter().any(|f| f.starts_with(base)), "the check reads the manifests");
    found.retain(|f| !f.starts_with(base) && f != "backend/crates/janus-bench/Cargo.toml: libc");
    assert!(found.is_empty(), "only janus_base::sys calls a system itself:\n{}", found.join("\n"));
}

/// The workspace's manifest and each package's.
fn service_manifests() -> Vec<PathBuf> {
    let packages = fs::read_dir(root().join("backend/crates")).unwrap().flatten().map(|e| e.path().join("Cargo.toml"));
    std::iter::once(root().join("backend/Cargo.toml")).chain(packages).collect()
}
