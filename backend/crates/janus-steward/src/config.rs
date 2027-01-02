//! How the steward is set up (`StewardConfig`): its clock, and where the stand-ins of its
//! outside services are in tests; built by the composition root from the settings.

use std::time::Duration;

/// The steward's clock and the places it reaches.
pub struct StewardConfig {
    /// How often the steward looks whether its brief or a look over what came in is due, and
    /// reads the notifications (`steward::agent::work::TICK`).
    pub tick: Duration,
    /// How long after an answer, with nothing more asked, the conversation's agent folds a long
    /// context ahead of need (`steward::agent::work::FOLD_AFTER`).
    pub fold_after: Duration,
    /// Where binding the steward to WeChat starts: Tencent's iLink, a stand-in in tests
    /// (`channels::wechat`).
    pub wechat_url: String,
    /// Where Telegram's Bot API is: its own address, a stand-in in tests (`channels::telegram`).
    pub telegram_url: String,
    /// Where Feishu and Lark are; empty for their own servers, a stand-in on this machine in tests
    /// (`channels::feishu`).
    pub feishu_url: String,
    /// Where the connector presets are reached; empty for their makers' own servers, a
    /// stand-in in tests (`steward::connectors`).
    pub connectors_url: String,
    /// Where the Gmail preset reads mail over IMAP; empty for Gmail's own (`imap.gmail.com`), a
    /// stand-in in tests (`steward::connectors::mail`).
    pub mail_url: String,
    /// The program that reads Calendar, Reminders and Notes; empty for the `janus-apple` beside
    /// the server, a stand-in in tests (`steward::connectors::apple`).
    pub apple_helper: String,
    /// The program that takes the text out of a file the person sent: `janus-file-text`, installed beside
    /// Janus's own; in tests the one `cargo test` builds (`janus_file_text::testkit::helper`).
    pub file_text: std::path::PathBuf,
    /// The secret of Janus's OAuth app on GitHub (`steward::connectors::oauth`), which only a release
    /// is built with (`JANUS_GITHUB_CLIENT_SECRET`); empty in any other build.
    pub github_secret: &'static str,
    /// Where the steward's plans move files to the Trash; empty for the system's, a folder in
    /// tests (`steward::tidy::trash`).
    pub trash_dir: String,
}
