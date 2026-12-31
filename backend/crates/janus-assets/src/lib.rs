//! Every file built into Janus that is not Rust, as the bytes the service reads. Only the service
//! depends on this package, and hands the parts what they read (`janus_kernel::assets`): a change to
//! a script or a picture rebuilds this package and it, nothing below.

/// The default employees, two files each in `employees/`: `<id>.md` with the metadata in a `---`
/// header and the employee's instructions as the body, and `<id>.png`, its picture (256×256). They
/// are built into Janus, in this order: the 产品研发 group, a lead and the specialists (research
/// and market, PRD, engineering, QA) a default project starts with, each named after the Chinese
/// entrepreneur it stands for; then the 对话 group, who always stay: 老友 to talk something through with in a chat, 招聘顾问, who
/// designs digital employees in one, and 项目主控, who has work done by others.
///
/// Only a first start creates them (`Library::sync_seeds`): one added here, or under another id,
/// also needs a migration, or whoever has Janus already never gets it.
pub const EMPLOYEE_FILES: &[(&str, &str, &[u8])] = &[
    ("zhang-yiming", include_str!("../employees/zhang-yiming.md"), include_bytes!("../employees/zhang-yiming.png")),
    ("li-yanhong", include_str!("../employees/li-yanhong.md"), include_bytes!("../employees/li-yanhong.png")),
    ("ma-huateng", include_str!("../employees/ma-huateng.md"), include_bytes!("../employees/ma-huateng.png")),
    ("qiu-bojun", include_str!("../employees/qiu-bojun.md"), include_bytes!("../employees/qiu-bojun.png")),
    ("lei-jun", include_str!("../employees/lei-jun.md"), include_bytes!("../employees/lei-jun.png")),
    ("friend", include_str!("../employees/friend.md"), include_bytes!("../employees/friend.png")),
    ("recruiter", include_str!("../employees/recruiter.md"), include_bytes!("../employees/recruiter.png")),
    ("project-hub", include_str!("../employees/project-hub.md"), include_bytes!("../employees/project-hub.png")),
];

/// The default faces, `faces/01.png` and on (256×256): what a digital employee without a picture of
/// its own is given, in this order, and what the person can choose from. Made up, nobody real.
pub const FACES: &[&[u8]] = &[
    include_bytes!("../faces/01.png"),
    include_bytes!("../faces/02.png"),
    include_bytes!("../faces/03.png"),
    include_bytes!("../faces/04.png"),
    include_bytes!("../faces/05.png"),
    include_bytes!("../faces/06.png"),
    include_bytes!("../faces/07.png"),
    include_bytes!("../faces/08.png"),
    include_bytes!("../faces/09.png"),
    include_bytes!("../faces/10.png"),
    include_bytes!("../faces/11.png"),
    include_bytes!("../faces/12.png"),
    include_bytes!("../faces/13.png"),
    include_bytes!("../faces/14.png"),
    include_bytes!("../faces/15.png"),
    include_bytes!("../faces/16.png"),
    include_bytes!("../faces/17.png"),
    include_bytes!("../faces/18.png"),
    include_bytes!("../faces/19.png"),
    include_bytes!("../faces/20.png"),
    include_bytes!("../faces/21.png"),
    include_bytes!("../faces/22.png"),
    include_bytes!("../faces/23.png"),
    include_bytes!("../faces/24.png"),
    include_bytes!("../faces/25.png"),
    include_bytes!("../faces/26.png"),
    include_bytes!("../faces/27.png"),
    include_bytes!("../faces/28.png"),
];

/// Janus's launcher for Pi (`janus-pi`, run in place of `pi`) and the scripts it runs, written into
/// Pi's version directory when Pi is installed: name, text, and whether it is run itself.
pub const PI_FILES: &[(&str, &str, bool)] = &[
    ("janus-pi", include_str!("../pi/janus-pi"), true),
    ("janus-pi.cmd", include_str!("../pi/janus-pi.cmd"), false),
    ("janus-pi.mjs", include_str!("../pi/janus-pi.mjs"), false),
    ("janus-pi-ext.mjs", include_str!("../pi/janus-pi-ext.mjs"), false),
    ("janus-pi-gateway.mjs", include_str!("../pi/janus-pi-gateway.mjs"), false),
    ("janus-pi-report.mjs", include_str!("../pi/janus-pi-report.mjs"), false),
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

/// The page Janus publishes of what a delivery leaves unresolved, with `{{title}}` and so on to fill
/// in.
pub const ISSUES_PAGE: &str = include_str!("../issues_page/index.html");

/// `README.md` of Janus home, for the person who opens the folder: what each folder is for, whether
/// it may go, what to back up. In plain words, with no developer commands.
pub const HOME_README_ZH: &str = include_str!("../home/README.zh.md");
pub const HOME_README_EN: &str = include_str!("../home/README.en.md");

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
        assert!(text("janus-pi.mjs").contains("./janus-pi-report.mjs") && !text("janus-pi-report.mjs").is_empty());
    }

    /// Run the tests in `files`, under `dir` of this package, with the Node.js on the path.
    // This package stands below `janus-base`, and its tests start no other process beside this one.
    #[expect(clippy::disallowed_methods)]
    fn node_tests(dir: &str, files: &[&str]) {
        let out = std::process::Command::new("node")
            .arg("--test")
            .args(files)
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(dir))
            .output()
            .expect("node runs the scripts' tests: Node.js 22.19 or later on the path");
        assert!(
            out.status.success(),
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// The sidecar's own tests (`sidecar/*.test.mjs`): they need no package.
    #[test]
    fn the_sidecar_passes_its_tests() {
        node_tests("sidecar", &["context.test.mjs", "sidecar.test.mjs"]);
    }

    /// The Pi launcher's own tests (`pi/janus-pi.test.mjs`): they need no package.
    #[test]
    fn the_pi_launcher_passes_its_tests() {
        node_tests("pi", &["janus-pi.test.mjs"]);
    }
}
