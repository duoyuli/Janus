//! How goal runs are set up (`RunsConfig`), built by the composition root from the settings.

use std::time::Duration;

/// The waits and limits of goal runs.
pub struct RunsConfig {
    /// How long a failed attempt waits before its subtask is tried again (`RETRY_AFTER`).
    pub retry_after: Duration,
    /// Maximum collaborator subtask attempts running concurrently in a run (`1..=32`).
    pub max_concurrent_attempts: usize,
    /// Goal runs working at the same time; more wait in the dispatch queue (`1..=32`).
    pub max_running_runs: usize,
    /// Default reference shown alongside reported token usage.
    pub run_token_reference: Option<i64>,
}

impl RunsConfig {
    /// How many subtasks a run works on at once: `max_concurrent_attempts`, at least one.
    pub fn attempt_slots(&self) -> usize {
        self.max_concurrent_attempts.max(1)
    }
}
