//! Where Janus keeps the user's things, and the few settings it reads. Everything that belongs to
//! this machine's user (database, agent configs, credentials, ACP adapters, run data, logs) lives
//! in Janus home; the checkout only holds code.
//!
//! A setting comes from its environment variable, else from `<home>/config.toml`, else its default.

use std::io::Write;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::Duration;

// @project-doc docs/interfaces/20261031-configuration.md#settings
pub struct Settings {
    /// Janus home: `JANUS_HOME`, default `~/.janus`.
    pub home: PathBuf,
    /// HTTP listen address, also written into the board's MCP URL.
    pub addr: String,
    /// Node executable the ACP adapters run on and are installed with.
    pub node: String,
    /// Maximum collaborator task attempts running at the same time in one run (`1..=32`, default `3`).
    pub max_concurrent_attempts: usize,
    /// Goal runs working at the same time across all workspaces; more wait in the dispatch queue
    /// (`1..=32`, default `8`).
    pub max_running_runs: usize,
    /// Agent processes open at the same time across goal runs, chats and Loops (`1..=64`, default
    /// `12`); never fewer than `max_running_runs + 1` (`seats`).
    pub max_agent_sessions: usize,
    /// Chats whose sessions stay open at the same time (`1..=64`, default `8`); opening one more
    /// closes the one used longest ago (`App::trim_chats`).
    pub max_open_chats: usize,
    /// Optional reference for displaying reported token usage.
    pub run_token_budget: Option<i64>,
    /// The person's own home folder, which agents' and MCP servers' HOME mirrors but for what is hidden
    /// (`host_env`): `JANUS_HOST_HOME`, default `$HOME`.
    pub host_home: PathBuf,
    /// The one address phone access listens on instead of every interface: `JANUS_LAN_HOST`, for
    /// tests (`::1`), so a build made a moment ago never waits on the macOS firewall's question.
    /// A value that is not an address is an error, not every interface (`lan_host`).
    pub lan_host: Result<Option<std::net::IpAddr>, String>,
    /// Where binding the steward to WeChat starts: `JANUS_WEIXIN_URL`, default Tencent's iLink
    /// (`https://ilinkai.weixin.qq.com`). Only the tests set it, to a stand-in on the loopback.
    pub weixin_url: String,
    /// Where the steward's connector presets are reached instead of their makers' servers:
    /// `JANUS_CONNECTORS_URL`, each preset under it (`<it>/github`). Empty, the default, for the
    /// makers' own. Only the tests set it, to a stand-in on the loopback.
    pub connectors_url: String,
    /// Where the steward's Gmail preset reads mail instead of `imaps://imap.gmail.com:993`:
    /// `JANUS_MAIL_URL` (`imap://127.0.0.1:<port>` takes plain IMAP on the loopback). Empty, the
    /// default, for Gmail's own. Only the tests set it, to a stand-in on the loopback.
    pub mail_url: String,
    /// The program the steward reads Calendar, Reminders and Notes with instead of the
    /// `janus-apple` beside the server in Janus.app: `JANUS_APPLE_HELPER`. Empty, the default, for
    /// that one. The tests set it to a stand-in; a server run from source, to one `swift build` made.
    pub apple_helper: String,
    /// The waits the end-to-end tests shorten (`Timers`).
    pub timers: Timers,
}

/// Waits a test may shorten, each read in milliseconds from its environment variable; unset, the
/// wait is the one written beside its use. Only the end-to-end tests set them, so a scenario does
/// not sit through minutes of real time.
// @project-doc docs/interfaces/20261031-configuration.md#test_timers
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timers {
    /// `JANUS_RETRY_AFTER_MS`: how long a failed attempt waits before its task is tried again.
    pub retry_after: Option<Duration>,
    /// `JANUS_ADAPTER_CHECK_AFTER_MS`: how long after start the adapters are first checked for a
    /// newer version.
    pub adapter_check_after: Option<Duration>,
    /// `JANUS_STEWARD_TICK_MS`: how often the steward looks whether its brief is due, reads
    /// the notifications and judges what came in.
    pub steward_tick: Option<Duration>,
    /// `JANUS_STEWARD_QUIET_MS`: how long the conversation with the steward is quiet before
    /// what came in is judged.
    pub steward_quiet: Option<Duration>,
    /// `JANUS_STEWARD_FIRST_WAIT_MS`: how long the first event of a new batch has waited.
    pub steward_first_wait: Option<Duration>,
}

/// A wait in milliseconds: a positive whole number, anything else is unset.
fn parse_millis(env: Option<&str>) -> Option<Duration> {
    parse_positive_i64(env, None).map(|ms| Duration::from_millis(ms as u64))
}

/// `JANUS_LAN_HOST` read: unset or empty is every interface; anything else must be an address.
pub fn lan_host(raw: Option<&str>) -> Result<Option<std::net::IpAddr>, String> {
    match raw.map(str::trim).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(v) => v.parse().map(Some).map_err(|_| format!("JANUS_LAN_HOST 不是 IP 地址：{v}")),
    }
}

pub const DEFAULT_MAX_CONCURRENT_ATTEMPTS: usize = 3;
pub const DEFAULT_MAX_RUNNING_RUNS: usize = 8;
pub const DEFAULT_MAX_AGENT_SESSIONS: usize = 12;
pub const DEFAULT_MAX_OPEN_CHATS: usize = 8;

/// A count from 1 to `max` from the environment, else `config.toml`, else `default`.
fn parse_count(env: Option<&str>, toml_val: Option<&toml::Value>, default: usize, max: i64) -> usize {
    env.filter(|v| !v.trim().is_empty())
        .and_then(|v| v.trim().parse::<i64>().ok())
        .or_else(|| toml_val.and_then(|v| v.as_integer().or_else(|| v.as_str()?.trim().parse().ok())))
        .map(|n| n.clamp(1, max) as usize)
        .unwrap_or(default)
}

/// A count from 1 to 32 from the environment, else `config.toml`, else `default`.
fn parse_concurrency(env: Option<&str>, toml_val: Option<&toml::Value>, default: usize) -> usize {
    parse_count(env, toml_val, default, 32)
}

fn parse_positive_i64(env: Option<&str>, toml_val: Option<&toml::Value>) -> Option<i64> {
    env.filter(|v| !v.trim().is_empty())
        .and_then(|v| v.trim().parse::<i64>().ok())
        .or_else(|| toml_val.and_then(|v| v.as_integer().or_else(|| v.as_str()?.trim().parse().ok())))
        .filter(|n| *n > 0)
}

// @project-doc docs/operations/20261031-deployment.md#layout
static SETTINGS: LazyLock<Settings> = LazyLock::new(|| {
    let home = std::env::var("JANUS_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".janus"));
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
    let max_concurrent_attempts = parse_concurrency(
        std::env::var("JANUS_MAX_CONCURRENT_ATTEMPTS").ok().as_deref(),
        file.get("max_concurrent_attempts"),
        DEFAULT_MAX_CONCURRENT_ATTEMPTS,
    );
    let max_running_runs = parse_concurrency(
        std::env::var("JANUS_MAX_RUNNING_RUNS").ok().as_deref(),
        file.get("max_running_runs"),
        DEFAULT_MAX_RUNNING_RUNS,
    );
    let max_agent_sessions = parse_count(
        std::env::var("JANUS_MAX_AGENT_SESSIONS").ok().as_deref(),
        file.get("max_agent_sessions"),
        DEFAULT_MAX_AGENT_SESSIONS,
        64,
    );
    let max_open_chats = parse_count(
        std::env::var("JANUS_MAX_OPEN_CHATS").ok().as_deref(),
        file.get("max_open_chats"),
        DEFAULT_MAX_OPEN_CHATS,
        64,
    );
    let run_token_budget =
        parse_positive_i64(std::env::var("JANUS_RUN_TOKEN_BUDGET").ok().as_deref(), file.get("run_token_budget"));
    Settings {
        addr: pick("JANUS_ADDR", "addr", "127.0.0.1:7878"),
        node: pick("JANUS_NODE", "node", "node"),
        home,
        max_concurrent_attempts,
        max_running_runs,
        max_agent_sessions,
        max_open_chats,
        run_token_budget,
        host_home: std::env::var("JANUS_HOST_HOME")
            .ok()
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default())),
        // Read lossily: a value that is not text fails as an address instead of reading as unset.
        weixin_url: pick("JANUS_WEIXIN_URL", "weixin_url", "https://ilinkai.weixin.qq.com"),
        connectors_url: pick("JANUS_CONNECTORS_URL", "connectors_url", ""),
        mail_url: pick("JANUS_MAIL_URL", "mail_url", ""),
        apple_helper: pick("JANUS_APPLE_HELPER", "apple_helper", ""),
        lan_host: lan_host(std::env::var_os("JANUS_LAN_HOST").map(|v| v.to_string_lossy().into_owned()).as_deref()),
        timers: {
            let millis = |env: &str| parse_millis(std::env::var(env).ok().as_deref());
            Timers {
                retry_after: millis("JANUS_RETRY_AFTER_MS"),
                adapter_check_after: millis("JANUS_ADAPTER_CHECK_AFTER_MS"),
                steward_tick: millis("JANUS_STEWARD_TICK_MS"),
                steward_quiet: millis("JANUS_STEWARD_QUIET_MS"),
                steward_first_wait: millis("JANUS_STEWARD_FIRST_WAIT_MS"),
            }
        },
    }
});

pub fn settings() -> &'static Settings {
    &SETTINGS
}

/// One line of Janus's own log: printed after `janus: `, and appended to `logs/janus.log` in
/// Janus home.
pub fn log(line: impl AsRef<str>) {
    let line = line.as_ref();
    eprintln!("janus: {line}");
    // Tests run against throwaway homes of their own; they must not write into the user's log.
    if cfg!(test) {
        return;
    }
    if let Ok(mut f) = crate::util::open_log(&crate::layout::Layout::new(settings().home.clone()).janus_log()) {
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

    /// Phone access listens on every interface unless an address is given; a value that is not
    /// one is an error, never every interface.
    #[test]
    fn the_lan_host_is_an_address_or_every_interface() {
        assert_eq!(lan_host(None), Ok(None));
        assert_eq!(lan_host(Some("  ")), Ok(None));
        assert_eq!(lan_host(Some("::1")), Ok(Some(std::net::Ipv6Addr::LOCALHOST.into())));
        assert!(lan_host(Some("localhost")).is_err());
    }

    #[test]
    fn utc_formats_unix_time() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(1_793_368_309_000), "2026-10-30T13:51:49Z");
    }

    #[test]
    fn concurrency_and_token_settings_clamp_and_ignore_non_positive() {
        let t: toml::Table =
            "max_concurrent_attempts = 6\nmax_running_runs = 2\nrun_token_budget = 500000".parse().unwrap();
        assert_eq!(parse_concurrency(None, t.get("max_concurrent_attempts"), 3), 6);
        assert_eq!(parse_concurrency(None, t.get("max_running_runs"), DEFAULT_MAX_RUNNING_RUNS), 2);
        assert_eq!(parse_concurrency(Some("99"), t.get("max_concurrent_attempts"), 3), 32);
        assert_eq!(parse_concurrency(Some("0"), None, 3), 1);
        assert_eq!(parse_concurrency(None, None, DEFAULT_MAX_RUNNING_RUNS), DEFAULT_MAX_RUNNING_RUNS);
        assert_eq!(parse_positive_i64(None, t.get("run_token_budget")), Some(500_000));
        assert_eq!(parse_positive_i64(Some("0"), t.get("run_token_budget")), None);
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
