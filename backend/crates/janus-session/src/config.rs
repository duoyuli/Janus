//! How the session layer is set up (`SessionsConfig`): the waits and limits of agent sessions,
//! built by the composition root from the settings.

use std::time::Duration;

/// The watchdog tells the lead about an attempt whose session has shown no sign of work this long.
pub const STALL_AFTER: Duration = Duration::from_secs(10 * 60);
/// Spawning the runtime and opening the session; separate from the turn clock so a hung start fails fast.
pub const STARTUP_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// A session idle this long (its turn over, nothing at work in its run) closes its agent process;
/// the next message or wake opens it again.
pub const IDLE_AFTER: Duration = Duration::from_secs(10 * 60);

/// The waits and limits of the session layer. Code reads these, never the process's settings, so
/// a test's `Sessions` runs on its own.
pub struct SessionsConfig {
    /// How long an attempt may show no sign of work before the watchdog tells the lead.
    pub stall_after: Duration,
    /// How long a goal run waits on the queue, or one of its sessions for an agent seat, before
    /// the person is told (`WAIT_NOTICE_AFTER`).
    pub wait_notice_after: Duration,
    /// How long a lead's session stays quiet with its goal still active before Janus asks it (`goal_settle`).
    pub goal_settle: Duration,
    /// How long Janus waits for the agent to confirm a steered message (`STEER_TIMEOUT`).
    pub steer_timeout: Duration,
    /// How long an agent's process may take to start, and then to open its session (`STARTUP_TIMEOUT`).
    pub startup_timeout: Duration,
    /// How long a session waits idle before its agent process is closed (`IDLE_AFTER`).
    pub idle_after: Duration,
    /// Agent processes open at the same time (`seats`); the service raises it to one more than the
    /// goal runs that may run at once.
    pub max_agent_sessions: usize,
    /// Chats whose sessions stay open at the same time; one more closes the one used longest ago.
    pub max_open_chats: usize,
    /// The program a script of `run_code` runs in: `janus-code-mode`, installed beside Janus's own
    /// (in Janus.app, in `JANUS_HOME/bin`, in Cargo's `target/<profile>`); in tests, the one
    /// `cargo test` builds (`janus_code_mode::testkit::helper`).
    pub code_mode: std::path::PathBuf,
}
