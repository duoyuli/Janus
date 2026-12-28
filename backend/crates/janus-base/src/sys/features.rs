//! What Janus can do on one system and not on another, so that what is missing is not offered.

use serde::Serialize;

crate::wire_enum! {
    /// The operating systems Janus runs on.
    pub enum Os {
        Macos = "macos",
        Windows = "windows",
    }
}

/// What this system has for Janus to use, as `GET /api/meta` tells the clients: one shows
/// only what is there. The parts read it from the kernel's configuration (`Config::features`), so a test can
/// take one away.
// @project-doc docs/interfaces/20261031-http_api.md#system
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Features {
    /// Calendar, Reminders, Notes and the system's notifications as the steward's sources: Apple's own.
    pub apple_apps: bool,
    /// Codex operating the computer.
    pub computer_use: bool,
    /// The login keychain, where an agent's program may keep its sign-in.
    pub keychain: bool,
    /// Other devices opening the Artifact pages. On Windows their addresses are not found yet, and a listener
    /// for them would only have the firewall ask about Janus the first time it opens.
    // @project-doc docs/operations/20261206-security_network.md#other_devices
    pub other_devices: bool,
    /// A Trash that Janus can move files to: tidying a folder needs it.
    pub trash: bool,
}

impl Features {
    /// What the system this Janus was built for has.
    pub const HERE: Features = match Os::HERE {
        Os::Macos => {
            Features { apple_apps: true, computer_use: true, keychain: true, other_devices: true, trash: true }
        }
        Os::Windows => {
            Features { apple_apps: false, computer_use: true, keychain: false, other_devices: false, trash: true }
        }
    };
}

impl Os {
    pub const HERE: Os = if cfg!(windows) { Os::Windows } else { Os::Macos };
}
