//! Where Janus keeps the user's things, and the few settings it reads. Everything that belongs to
//! this machine's user (database, agent configs, credentials, ACP runtimes, run data, logs) lives
//! in Janus home; the checkout only holds code.
//!
//! A setting comes from its environment variable, else from `<home>/config.toml`, else its default.

use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

/// The release this program is, which `main.rs` was built with and says as it starts. Process-wide as
/// `LOG_FILE` is: it is set once and never changes. Read here at build time instead, every package would
/// be compiled again for each release.
static RELEASE: OnceLock<&'static str> = OnceLock::new();

/// Say which release this program is; a build from source says nothing.
pub fn release_is(version: &'static str) {
    RELEASE.get_or_init(|| version);
}

/// The release: a package build's date version, else the crate version. The app compares it with
/// its own to tell a stale service.
pub fn version() -> &'static str {
    RELEASE.get().copied().unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// Whether this is a package build (the installer's), not one from source.
pub fn packaged() -> bool {
    RELEASE.get().is_some()
}

// @project-doc docs/interfaces/20261031-configuration.md#settings
pub struct Settings {
    /// Janus home: `JANUS_HOME`, default `~/.janus`.
    pub home: PathBuf,
    /// HTTP listen address, also written into the board's MCP URL. A loopback one: a request to
    /// `/mcp/` is let in wherever it comes from, with nothing but its token to tell it by.
    pub addr: String,
    /// Node executable the ACP runtimes run on and are installed with.
    pub node: String,
    /// Maximum collaborator subtask attempts running at the same time in one run (`1..=32`, default `3`).
    pub max_concurrent_attempts: usize,
    /// Goal runs working at the same time across all projects; more wait in the dispatch queue
    /// (`1..=32`, default `8`).
    pub max_running_runs: usize,
    /// Agent processes open at the same time across goal runs, chats and Loops (`1..=64`, default
    /// `12`); never fewer than `max_running_runs + 1` (`seats`).
    pub max_agent_sessions: usize,
    /// Chats whose sessions stay open at the same time (`1..=64`, default `8`); opening one more
    /// closes the one used longest ago (`Solos::trim_chats`).
    pub max_open_chats: usize,
    /// Optional reference for displaying reported token usage.
    pub run_token_reference: Option<i64>,
    /// The one address other devices are to reach the Artifact pages on, instead of every address of
    /// this Mac: `JANUS_OTHER_DEVICES_HOST`. Empty, the default, for every one; what is no address stops
    /// the start, rather than have Janus listen on every one. The tests set it to `::1`: a loopback listener keeps them off the network, and macOS from asking about each build.
    pub other_devices_host: String,
    /// The person's own home folder, which agents' and MCP servers' HOME mirrors but for what is hidden
    /// (`host_env`): `JANUS_HOST_HOME`, default `$HOME`.
    pub host_home: PathBuf,
    /// Where binding the steward to WeChat starts: `JANUS_WECHAT_URL`, default Tencent's iLink
    /// (`https://ilinkai.weixin.qq.com`). Only the tests set it, to a stand-in on the loopback.
    pub wechat_url: String,
    /// Where the steward's Telegram channel is: `JANUS_TELEGRAM_URL`, default Telegram's own
    /// (`https://api.telegram.org`), which is the only other address taken. Only the tests set it, to a stand-in
    /// on the loopback.
    pub telegram_url: String,
    /// Where Feishu and Lark are instead of their own servers: `JANUS_FEISHU_URL`. Empty, the default,
    /// for their own. Only the tests set it, to a stand-in on the loopback.
    pub feishu_url: String,
    /// Where the steward's connector presets are reached instead of their makers' servers:
    /// `JANUS_CONNECTORS_URL`, each preset under it (`<it>/github`). Empty, the default, for the
    /// makers' own. Only the tests set it, to a stand-in on the loopback.
    pub connectors_url: String,
    /// Where the steward's Gmail preset reads mail instead of `imaps://imap.gmail.com:993`:
    /// `JANUS_MAIL_URL` (`imap://127.0.0.1:<port>` takes plain IMAP on the loopback). Empty, the
    /// default, for Gmail's own. Only the tests set it, to a stand-in on the loopback.
    pub mail_url: String,
    /// Where the program that lets Codex operate this computer comes from instead of OpenAI's update
    /// feed: `JANUS_COMPUTER_USE_URL`, the folder the feed and its files are in. Empty, the
    /// default, for OpenAI's own. Only the tests set it; what comes from there is checked alike.
    pub computer_use_url: String,
    /// The program the steward reads Calendar, Reminders and Notes with instead of the
    /// `janus-apple` beside the server in Janus.app: `JANUS_APPLE_HELPER`. Empty, the default, for
    /// that one. The tests set it to a stand-in; a server run from source, to one `swift build` made.
    pub apple_helper: String,
    /// Where the steward's plans move files to the Trash instead of the person's own:
    /// `JANUS_TRASH_DIR`. Empty, the default, for the system's Trash. Only the tests set it, so
    /// nothing they tidy reaches the person's Trash.
    pub trash_dir: String,
    /// Whether the steward's wiki may be kept in sync with, and a project cloned from, a repository
    /// in a folder on this Mac (`file://` or a path), besides https and ssh:
    /// `JANUS_LOCAL_REMOTES=1`. Only the tests set it, to a repository of their own.
    pub local_remotes: bool,
    /// The waits the end-to-end tests shorten (`Timers`).
    pub timers: Timers,
}

/// Waits a test may shorten, each read in milliseconds from its environment variable; unset, the
/// wait is the one written beside its use. Only the end-to-end tests set them, so a scenario does
/// not sit through minutes of real time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timers {
    /// `JANUS_RETRY_AFTER_MS`: how long a failed attempt waits before its subtask is tried again.
    pub retry_after: Option<Duration>,
    /// `JANUS_RUNTIME_CHECK_AFTER_MS`: how long after start the runtimes are first checked for a
    /// newer version.
    pub runtime_check_after: Option<Duration>,
    /// `JANUS_STEWARD_TICK_MS`: how often the steward looks whether its brief or a look over
    /// what came in is due, and reads the notifications.
    pub steward_tick: Option<Duration>,
    /// `JANUS_STEWARD_FOLD_AFTER_MS`: how long after an answer the steward's conversation folds a
    /// long context while nobody waits.
    pub steward_fold_after: Option<Duration>,
    /// `JANUS_WAIT_NOTICE_AFTER_MS`: how long a goal run waits on the queue, or one of its
    /// sessions for an agent seat, before the person is told.
    pub wait_notice_after: Option<Duration>,
    /// `JANUS_STALL_AFTER_MS`: how long a session shows no sign of work before the watchdog
    /// reports it.
    pub stall_after: Option<Duration>,
}

/// A wait in milliseconds: a positive whole number, anything else is unset.
fn parse_millis(env: Option<&str>) -> Option<Duration> {
    parse_positive(env, None).map(|ms| Duration::from_millis(ms as u64))
}

pub const DEFAULT_MAX_CONCURRENT_ATTEMPTS: usize = 3;
pub const DEFAULT_MAX_RUNNING_RUNS: usize = 8;
pub const DEFAULT_MAX_AGENT_SESSIONS: usize = 12;
pub const DEFAULT_MAX_OPEN_CHATS: usize = 8;

/// A whole number from the environment, else `config.toml` (a number or a text of one).
fn parse_number(env: Option<&str>, toml_val: Option<&toml::Value>) -> Option<i64> {
    env.filter(|v| !v.trim().is_empty())
        .and_then(|v| v.trim().parse::<i64>().ok())
        .or_else(|| toml_val.and_then(|v| v.as_integer().or_else(|| v.as_str()?.trim().parse().ok())))
}

/// A count from 1 to `max` from the environment, else `config.toml`, else `default`.
fn parse_count(env: Option<&str>, toml_val: Option<&toml::Value>, default: usize, max: i64) -> usize {
    parse_number(env, toml_val).map(|n| n.clamp(1, max) as usize).unwrap_or(default)
}

/// A positive number from the environment, else `config.toml`; anything else is unset.
fn parse_positive(env: Option<&str>, toml_val: Option<&toml::Value>) -> Option<i64> {
    parse_number(env, toml_val).filter(|n| *n > 0)
}

/// Where Janus home is in the person's home folder unless `JANUS_HOME` says otherwise.
pub const DEFAULT_HOME: &str = ".janus";

/// The settings as the environment and `config.toml` give them now. Read once where Janus
/// starts (`main`, which hands them to `App` as its `Config`) and once where the `janus` command
/// looks for the running Janus.
pub fn read() -> Settings {
    let home = std::env::var("JANUS_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(std::env::var(crate::sys::HOME_VAR).unwrap_or_default()).join(DEFAULT_HOME));
    let file: toml::Table = std::fs::read_to_string(crate::layout::Layout::new(&home).config_file())
        .ok()
        .and_then(|t| t.parse().ok())
        .unwrap_or_default();
    let pick = |env: &str, key: &str, default: &str| {
        std::env::var(env)
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| file.get(key).and_then(|v| v.as_str()).map(str::to_owned))
            .unwrap_or_else(|| default.to_string())
    };
    let count = |env: &str, key: &str, default: usize, max: i64| {
        parse_count(std::env::var(env).ok().as_deref(), file.get(key), default, max)
    };
    let attempts = DEFAULT_MAX_CONCURRENT_ATTEMPTS;
    Settings {
        addr: pick("JANUS_ADDR", "addr", "127.0.0.1:7878"),
        node: pick("JANUS_NODE", "node", "node"),
        max_concurrent_attempts: count("JANUS_MAX_CONCURRENT_ATTEMPTS", "max_concurrent_attempts", attempts, 32),
        max_running_runs: count("JANUS_MAX_RUNNING_RUNS", "max_running_runs", DEFAULT_MAX_RUNNING_RUNS, 32),
        max_agent_sessions: count("JANUS_MAX_AGENT_SESSIONS", "max_agent_sessions", DEFAULT_MAX_AGENT_SESSIONS, 64),
        max_open_chats: count("JANUS_MAX_OPEN_CHATS", "max_open_chats", DEFAULT_MAX_OPEN_CHATS, 64),
        run_token_reference: parse_positive(
            std::env::var("JANUS_RUN_TOKEN_REFERENCE").ok().as_deref(),
            file.get("run_token_reference"),
        ),
        home,
        other_devices_host: pick("JANUS_OTHER_DEVICES_HOST", "other_devices_host", ""),
        host_home: std::env::var("JANUS_HOST_HOME")
            .ok()
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var(crate::sys::HOME_VAR).unwrap_or_default())),
        wechat_url: pick("JANUS_WECHAT_URL", "wechat_url", "https://ilinkai.weixin.qq.com"),
        telegram_url: pick("JANUS_TELEGRAM_URL", "telegram_url", "https://api.telegram.org"),
        feishu_url: pick("JANUS_FEISHU_URL", "feishu_url", ""),
        connectors_url: pick("JANUS_CONNECTORS_URL", "connectors_url", ""),
        mail_url: pick("JANUS_MAIL_URL", "mail_url", ""),
        computer_use_url: pick("JANUS_COMPUTER_USE_URL", "computer_use_url", ""),
        apple_helper: pick("JANUS_APPLE_HELPER", "apple_helper", ""),
        trash_dir: pick("JANUS_TRASH_DIR", "trash_dir", ""),
        local_remotes: pick("JANUS_LOCAL_REMOTES", "local_remotes", "") == "1",
        timers: {
            let millis = |env: &str| parse_millis(std::env::var(env).ok().as_deref());
            Timers {
                retry_after: millis("JANUS_RETRY_AFTER_MS"),
                runtime_check_after: millis("JANUS_RUNTIME_CHECK_AFTER_MS"),
                steward_tick: millis("JANUS_STEWARD_TICK_MS"),
                steward_fold_after: millis("JANUS_STEWARD_FOLD_AFTER_MS"),
                wait_notice_after: millis("JANUS_WAIT_NOTICE_AFTER_MS"),
                stall_after: millis("JANUS_STALL_AFTER_MS"),
            }
        },
    }
}

/// The file Janus's own log goes to, once the server has named it (`log_into`). Process-wide
/// because a line is logged from anywhere, with an `App` at hand or not; it is set once and never
/// changes.
static LOG_FILE: OnceLock<PathBuf> = OnceLock::new();

/// Append Janus's own log to `file` from now on: the server's `logs/janus.log`, named once when
/// it starts. A process that never names one (the `janus` command, the tests, whose homes are
/// throwaway and must not write into the person's log) only prints its lines.
pub fn log_into(file: PathBuf) {
    LOG_FILE.get_or_init(|| file);
}

/// One line of Janus's own log: printed after `janus: `, and appended to the log file
/// (`log_into`).
pub fn log(line: impl AsRef<str>) {
    let line = line.as_ref();
    eprintln!("janus: {line}");
    if let Some(Ok(mut f)) = LOG_FILE.get().map(|file| crate::util::open_log(file)) {
        let _ = writeln!(f, "{} {line}", utc(crate::util::now_ms()));
    }
}

/// What `result` holds, or `None` with the error in Janus's log: for work that goes on without
/// what it could not read, so that the failure is not taken for an empty answer and lost.
pub fn logged<T>(result: anyhow::Result<T>, what: &str) -> Option<T> {
    result.map_err(|err| log(format!("{what}: {err:#}"))).ok()
}

/// `2026-10-30T14:05:09Z` for a Unix time in milliseconds.
pub fn utc(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms).unwrap_or_default().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_formats_unix_time() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(1_793_368_309_000), "2026-10-30T13:51:49Z");
    }

    #[test]
    fn concurrency_and_token_settings_clamp_and_ignore_non_positive() {
        let t: toml::Table =
            "max_concurrent_attempts = 6\nmax_running_runs = 2\nrun_token_reference = 500000".parse().unwrap();
        assert_eq!(parse_count(None, t.get("max_concurrent_attempts"), 3, 32), 6);
        assert_eq!(parse_count(None, t.get("max_running_runs"), DEFAULT_MAX_RUNNING_RUNS, 32), 2);
        assert_eq!(parse_count(Some("99"), t.get("max_concurrent_attempts"), 3, 32), 32);
        assert_eq!(parse_count(Some("0"), None, 3, 32), 1);
        assert_eq!(parse_count(None, None, DEFAULT_MAX_RUNNING_RUNS, 32), DEFAULT_MAX_RUNNING_RUNS);
        assert_eq!(parse_positive(None, t.get("run_token_reference")), Some(500_000));
        assert_eq!(parse_positive(Some("0"), t.get("run_token_reference")), None);
    }

    /// A wait a test shortens is a positive number of milliseconds; anything else leaves the
    /// built-in wait.
    #[test]
    fn a_shortened_wait_is_positive_milliseconds() {
        assert_eq!(parse_millis(Some(" 1500 ")), Some(Duration::from_millis(1500)));
        for unset in [None, Some(""), Some("0"), Some("-5"), Some("2s")] {
            assert_eq!(parse_millis(unset), None, "{unset:?}");
        }
    }
}
