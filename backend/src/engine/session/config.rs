//! How the session layer is set up (`SessionsConfig`): the waits and limits of agent sessions,
//! built by the composition root from the settings.

use std::time::Duration;

/// The waits and limits of the session layer. Code reads these, never the process's settings, so
/// a test's `App` runs on its own.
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
    /// How long a session waits idle before its agent process is closed (`IDLE_AFTER`).
    pub idle_after: Duration,
    /// Agent processes open at the same time (`seats`); raised to `max_running_runs + 1` if lower.
    pub max_agent_sessions: usize,
    /// Chats whose sessions stay open at the same time; one more closes the one used longest ago.
    pub max_open_chats: usize,
}
