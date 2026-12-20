//! Every file built into Janus that is not Rust, as the bytes the service reads. Only the service
//! and the data upgrades depend on this package: a change to a script or a picture rebuilds this
//! package and them, nothing below.

/// The web client's files (`build.rs`): every path that is not the API's or the agents' is one of
/// them, or the client's page itself (`api::web`).
pub mod web {
    include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));
}

/// The default employees, two files each in `employees/`: `<id>.md` with the metadata in a `---`
/// header and the employee's instructions as the body, and `<id>.png`, its picture (256×256). They
/// are built into Janus, in this order: the 产品研发 group, a lead and the specialists (research
/// and market, PRD, engineering, QA) a default team starts with, each named after the Chinese
/// entrepreneur it stands for; then the 对话 group, 老友 to talk something through with in a chat
/// and 招聘顾问, who designs digital employees in one.
// @project-doc docs/domains/20261031-agents_and_employees.md#product_launch_employees
pub const EMPLOYEE_FILES: &[(&str, &str, &[u8])] = &[
    ("zhang-yiming", include_str!("../employees/zhang-yiming.md"), include_bytes!("../employees/zhang-yiming.png")),
    ("li-yanhong", include_str!("../employees/li-yanhong.md"), include_bytes!("../employees/li-yanhong.png")),
    (
        "zhang-xiaolong",
        include_str!("../employees/zhang-xiaolong.md"),
        include_bytes!("../employees/zhang-xiaolong.png"),
    ),
    ("qiu-bojun", include_str!("../employees/qiu-bojun.md"), include_bytes!("../employees/qiu-bojun.png")),
    ("lei-jun", include_str!("../employees/lei-jun.md"), include_bytes!("../employees/lei-jun.png")),
    ("friend", include_str!("../employees/friend.md"), include_bytes!("../employees/friend.png")),
    ("recruiter", include_str!("../employees/recruiter.md"), include_bytes!("../employees/recruiter.png")),
];

/// Janus's launcher for Pi (`janus-pi`, run in place of `pi`) and the scripts it runs, written into
/// Pi's version directory when Pi is installed: name, text, and whether it is run itself.
pub const PI_FILES: &[(&str, &str, bool)] = &[
    ("janus-pi", include_str!("../pi/janus-pi"), true),
    ("janus-pi.mjs", include_str!("../pi/janus-pi.mjs"), false),
    ("janus-pi-ext.mjs", include_str!("../pi/janus-pi-ext.mjs"), false),
    ("janus-pi-gateway.mjs", include_str!("../pi/janus-pi-gateway.mjs"), false),
];

/// The steward's sidecar (pi SDK), installed when the steward is first woken.
pub mod sidecar {
    pub const SCRIPT: &str = include_str!("../sidecar/sidecar.mjs");
    /// How the context is kept within the model's window, imported by the script.
    pub const CONTEXT: &str = include_str!("../sidecar/context.mjs");
    pub const PACKAGE: &str = include_str!("../sidecar/package.json");
    pub const LOCK: &str = include_str!("../sidecar/package-lock.json");
}

/// The frame an Artifact is shown in, its parts served inline.
pub mod artifact_frame {
    pub const SHELL_JS: &str = include_str!("../artifact_frame/shell.js");
    pub const SHELL_CSS: &str = include_str!("../artifact_frame/shell.css");
    pub const BRIDGE_JS: &str = include_str!("../artifact_frame/bridge.js");
}

/// The guide `janus guide` gives an agent, with `{kinds}`, `{leads}` and `{others}` naming the
/// kinds of agent from their profiles.
pub mod cli {
    pub const GUIDE_ZH: &str = include_str!("../cli/guide.zh.md");
    pub const GUIDE_EN: &str = include_str!("../cli/guide.en.md");
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    /// Every employee file in `employees/` is built in: a new one is added to `EMPLOYEE_FILES`.
    #[test]
    fn every_employee_file_is_built_in() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("employees");
        let mut files: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".md"))
            .collect();
        files.sort();
        let mut listed: Vec<String> = super::EMPLOYEE_FILES.iter().map(|(id, _, _)| format!("{id}.md")).collect();
        listed.sort();
        assert_eq!(files, listed, "add each new file to EMPLOYEE_FILES");
    }

    /// Pi's launcher and the scripts it runs say what Janus runs Pi with: without asking for
    /// approval, with the MCP servers and the gateway a custom API goes through.
    #[test]
    fn pi_files_hold_the_launcher_and_its_scripts() {
        let text = |name: &str| super::PI_FILES.iter().find(|(n, _, _)| *n == name).unwrap().1;
        assert!(super::PI_FILES.iter().any(|(n, _, run)| *n == "janus-pi" && *run), "pi-acp runs it as a command");
        assert!(text("janus-pi.mjs").contains("--no-approve"));
        assert!(text("janus-pi-ext.mjs").contains("registerMcpServer"));
        assert!(text("janus-pi-gateway.mjs").contains("registerProvider"));
    }

    /// The context module's own tests (`sidecar/context.test.mjs`), with the Node.js on the path:
    /// they need no package.
    #[test]
    fn the_context_module_passes_its_tests() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("sidecar");
        let out = std::process::Command::new("node")
            .args(["--test", "context.test.mjs"])
            .current_dir(&dir)
            .output()
            .expect("node runs the sidecar's tests: Node.js 22.19 or later on the path");
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
