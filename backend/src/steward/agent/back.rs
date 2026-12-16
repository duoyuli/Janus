//! The background's jobs, one at a time: the minute's check (`steward_tick`) and the person's
//! 「现在归纳」「现在收拾」 only queue a job (`BackJob`), and one task, started when a job is queued
//! and none runs, does them in turn. So the minute's check never waits for a wake (the brief and
//! the follow-ups due go on), and two looks never read the same items at once: each reads from
//! where the one before it ended. A job queued already, or under way, is not queued twice.
//!
//! Withdrawing the consent or forgetting the steward stops it (`stop_back`): what is queued goes,
//! the wake under way is stopped, and a job that ends after it writes nothing more.

use crate::app::App;
use crate::steward::agent::work::{Task, Wake};
use crate::steward::held::{Flag, Raised};
use anyhow::Result;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

/// What the background does on its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BackJob {
    /// Settle the conflicts with the person's Git repository (`wiki::remote`).
    Merge,
    /// Fold back the copies an earlier version named with their kind: once after the service
    /// starts.
    FoldCopies,
    /// Look over what came in, then ask the conversation's agent for today's brief.
    Brief,
    /// The nightly revisit, of what changed since `since` first.
    Revisit { since: i64 },
    /// Look over what came in since the last look, with folder source `folder`'s tidy plan
    /// (none: the first folder due).
    Organize { folder: Option<String> },
}

/// The background's queue and the task doing it.
#[derive(Default)]
pub(crate) struct Back {
    queue: Mutex<VecDeque<BackJob>>,
    /// The job under way.
    current: Mutex<Option<BackJob>>,
    /// Raised while a task does the queue.
    running: Flag,
    /// Raised by each stop: a job begun before it writes nothing after it.
    era: AtomicU64,
    /// Told on each stop: the wake under way ends at once.
    pub(crate) stop: tokio::sync::Notify,
}

impl App {
    /// Queue `job` for the background, unless it is queued or under way already.
    // @project-doc docs/domains/20261202-steward.md#wakes
    pub(crate) fn queue_back(self: &Arc<Self>, job: BackJob) {
        {
            let back = &self.steward.back;
            let mut queue = back.queue.lock().unwrap();
            if queue.contains(&job) || back.current.lock().unwrap().as_ref() == Some(&job) {
                return;
            }
            queue.push_back(job);
        }
        self.run_back_if_idle();
    }

    fn run_back_if_idle(self: &Arc<Self>) {
        if let Some(running) = self.steward.back.running.raise() {
            let app = self.clone();
            tokio::spawn(async move { app.run_back(running).await });
        }
    }

    /// Do the queue until it is empty. A job queued as it lets go starts another task; one that
    /// panicked lets go too, and the next job queued starts the queue again.
    async fn run_back(self: Arc<Self>, running: Raised) {
        loop {
            let job = {
                let back = &self.steward.back;
                let job = back.queue.lock().unwrap().pop_front();
                *back.current.lock().unwrap() = job.clone();
                job
            };
            let Some(job) = job else {
                drop(running);
                if !self.steward.back.queue.lock().unwrap().is_empty() {
                    self.run_back_if_idle();
                }
                return;
            };
            let done = {
                let app = self.clone();
                Raised::on_drop(move || *app.steward.back.current.lock().unwrap() = None)
            };
            crate::base::config::logged(self.back_job(job).await, "steward background job failed");
            drop(done);
        }
    }

    async fn back_job(self: &Arc<Self>, job: BackJob) -> Result<()> {
        // Queued before the person withdrew their consent, or before the model was taken away.
        if self.steward_set_up().is_err() {
            return Ok(());
        }
        match job {
            BackJob::Merge => self.steward_merge().await,
            BackJob::FoldCopies => {
                let _one = self.steward.busy.lock().await;
                self.fold_kind_copies(&mut Wake::new(Task::Revisit, None, None), self.language());
                Ok(())
            }
            BackJob::Brief => {
                // The brief reads what the look made of what came in; a look that fails holds it
                // back no longer than this once.
                crate::base::config::logged(self.organize_since_last(None).await, "organize before the brief");
                self.ask_brief()
            }
            BackJob::Revisit { since } => self.steward_revisit(since).await,
            BackJob::Organize { folder } => self.organize_since_last(folder).await,
        }
    }

    /// Whether the background has nothing queued or under way.
    pub(crate) fn back_idle(&self) -> bool {
        self.steward.back.queue.lock().unwrap().is_empty() && !self.steward.back.running.is_up()
    }

    /// Stop the background: the consent was withdrawn, or everything forgotten.
    pub(crate) fn stop_back(&self) {
        let back = &self.steward.back;
        back.queue.lock().unwrap().clear();
        back.era.fetch_add(1, SeqCst);
        back.stop.notify_waiters();
    }

    /// How many times the background was stopped: what a job compares once its wake is done.
    pub(crate) fn back_era(&self) -> u64 {
        self.steward.back.era.load(SeqCst)
    }

    /// Whether the background was stopped since `era`.
    pub(crate) fn back_stopped(&self, era: u64) -> bool {
        self.back_era() != era
    }

    /// The minute's check, and the background's jobs it queued done: what a test waits for.
    #[cfg(test)]
    pub(crate) async fn steward_tick_done(self: &Arc<Self>) -> Result<()> {
        self.steward_tick().await?;
        self.back_done().await;
        Ok(())
    }

    /// Wait for the background's queue to be done.
    #[cfg(test)]
    pub(crate) async fn back_done(&self) {
        crate::base::testkit::until("the background is done", || self.back_idle()).await;
    }
}
