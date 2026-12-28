//! Stopping what the steward has under way: the conversation's agent and its commands, or the
//! background's wake.

use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use tokio::sync::Notify;

/// The stops of one lane. What begins notes how many there were (`times`), and is stopped by any
/// after that, also one that came before it was listening: a signal alone reaches only who
/// already waits for it, and what missed it would go on after the consent was withdrawn.
#[derive(Default)]
pub(crate) struct Stops {
    times: AtomicU64,
    told: Notify,
}

impl Stops {
    /// Stop what began before now.
    pub(crate) fn stop(&self) {
        self.times.fetch_add(1, SeqCst);
        self.told.notify_waiters();
    }

    /// How many there were: what begins now is stopped by the next.
    pub(crate) fn times(&self) -> u64 {
        self.times.load(SeqCst)
    }

    /// Whether what began at `since` was stopped.
    pub(crate) fn stopped(&self, since: u64) -> bool {
        self.times() != since
    }

    /// Until what began at `since` is stopped; at once when it was.
    pub(crate) async fn wait(&self, since: u64) {
        // Made before the count is read, it hears every stop the count does not show.
        let told = self.told.notified();
        if !self.stopped(since) {
            told.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Stops;
    use std::time::Duration;

    /// A stop that came before anyone waited, one that comes while someone does, and none.
    #[tokio::test]
    async fn a_stop_is_heard_whether_it_came_before_or_after() {
        let stops = Stops::default();
        let began = stops.times();
        // Looked at once, with no time given.
        let mut waiting = std::pin::pin!(stops.wait(began));
        assert!(tokio::time::timeout(Duration::ZERO, &mut waiting).await.is_err(), "nothing stopped it");
        stops.stop();
        assert!(tokio::time::timeout(Duration::ZERO, &mut waiting).await.is_ok(), "stopped while it waited");
        assert!(tokio::time::timeout(Duration::ZERO, stops.wait(began)).await.is_ok(), "stopped before it waited");
        let since = stops.times();
        assert!(tokio::time::timeout(Duration::ZERO, stops.wait(since)).await.is_err(), "what began since goes on");
    }
}
