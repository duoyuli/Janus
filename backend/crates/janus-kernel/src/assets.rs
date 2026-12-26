//! What is built into Janus besides its code, as the parts read it (`Assets`). The service hands
//! it in from `janus-assets` when it builds the kernel, so no part below the service depends on
//! that package: changing a script or a default employee rebuilds only it and the service.

use janus_model::employee::faces::DefaultFace;
use janus_model::employee::seeds::EmployeeSeed;

/// The files built into Janus that a part writes out or serves.
#[derive(Default)]
pub struct Assets {
    /// Today's default digital employees, read from their files.
    pub employees: Vec<EmployeeSeed>,
    /// The default faces, for employees without a picture of their own.
    pub faces: Vec<DefaultFace>,
    /// Pi's launcher and extensions, written into its version directory: (name, content,
    /// executable).
    pub pi: &'static [(&'static str, &'static str, bool)],
    /// The steward's sidecar, installed when first used.
    pub sidecar: Sidecar,
    /// The frame an Artifact's page is shown in.
    pub artifact_frame: ArtifactFrame,
    /// The page of what a delivery leaves unresolved, to fill in (`{{title}}` and so on).
    pub issues_page: &'static str,
    /// What the folders of Janus home are for (`Kernel::write_home_readme`).
    pub home_readme: HomeReadme,
}

/// The README of Janus home, in each language the app is used in.
#[derive(Default)]
pub struct HomeReadme {
    pub zh: &'static str,
    pub en: &'static str,
}

/// The steward's sidecar: its script, the script that keeps its context within the model's
/// window, and the package files that pin what it installs.
#[derive(Default)]
pub struct Sidecar {
    pub script: &'static str,
    pub context: &'static str,
    pub package: &'static str,
    pub lock: &'static str,
}

/// The frame around an Artifact's page: the frame's own script and style, and the script put into
/// each HTML file of the page so it can talk to the frame.
#[derive(Default)]
pub struct ArtifactFrame {
    pub shell_js: &'static str,
    pub shell_css: &'static str,
    pub bridge_js: &'static str,
}
