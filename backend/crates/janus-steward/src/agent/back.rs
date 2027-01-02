//! The background's jobs, one at a time: the minute's check (`steward_tick`) and the person's
//! 「现在归纳」「现在收拾」 only queue a job (`BackJob`), and one task, started when a job is queued
//! and none runs, does them in turn. So the minute's check never waits for a wake (the brief and
//! the follow-ups due go on), and two looks never read the same items at once: each reads from
//! where the one before it ended. A job queued already, or under way, is not queued twice.
//!
//! What the person asked for goes first and at once. What the minute's check queued waits for its
//! place among all Janus does on its own (`janus_kernel::auto`), and is looked at again when it
//! has it: the person may have had it done meanwhile.
//!
//! Withdrawing the consent or forgetting the steward stops it (`stop_back`): what is queued goes,
//! the wake under way is stopped, and a job that ends after it writes nothing more.

use crate::Steward;
use crate::agent::model_error::ModelFailure;
use crate::agent::stops::Stops;
use crate::agent::work::{Task, Wake};
use crate::held::{Flag, Raised};
use crate::store::StewardDb;
use crate::store::activity::Timed;
use anyhow::Result;
use janus_kernel::auto::{Place, Side, Work};
use janus_kernel::when::Try;
use std::collections::VecDeque;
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
    /// The nightly revisit, of what changed since the last one first.
    Revisit,
    /// Look over what came in since the last look, with folder source `folder`'s tidy plan
    /// (none: the first folder due).
    Organize { folder: Option<String> },
    /// Do routine `n` (`routines`).
    Routine { n: i64 },
}

impl BackJob {
    /// What it is of all Janus does on its own; none when it calls no model.
    fn work(&self) -> Option<Work> {
        match self {
            BackJob::Merge => Some(Work::Merge),
            BackJob::FoldCopies => None,
            BackJob::Brief => Some(Work::Brief),
            BackJob::Revisit => Some(Work::Revisit),
            BackJob::Organize { .. } => Some(Work::Organize),
            BackJob::Routine { n } => Some(Work::Routine { n: *n }),
        }
    }
}

/// A job queued, and who asked for it.
struct Queued {
    job: BackJob,
    by_person: bool,
}

/// A job about to be done, with its place when it is Janus's own.
struct Ready {
    job: BackJob,
    place: Option<Place>,
}

/// The background's queue and the task doing it.
#[derive(Default)]
pub(crate) struct Back {
    queue: Mutex<VecDeque<Queued>>,
    /// Told when the queue changes: a job waiting for its place may have to let another go first.
    changed: tokio::sync::Notify,
    /// The job under way.
    current: Mutex<Option<BackJob>>,
    /// Raised while a task does the queue.
    running: Flag,
    /// What the wake under way waits for the model's provider to be over; none while it works. Over with
    /// the wake (`awake`).
    pub(crate) waits: tokio::sync::watch::Sender<Option<ModelFailure>>,
    /// Each ends the wake under way at once, and a job begun before it writes nothing after it.
    pub(crate) stops: Stops,
}

impl Back {
    /// Whether a job is under way, rather than waiting for its place.
    pub(crate) fn at_job(&self) -> bool {
        self.current.lock().unwrap().is_some()
    }
}

impl Steward {
    /// The background's place (`busy`), for work the person waits for. What is at it may itself be waiting for
    /// the model's provider, longer than the person's request goes on: then, what the provider fails with.
    pub(crate) async fn back_for_person(&self) -> Result<tokio::sync::MutexGuard<'_, ()>> {
        let mut waits = self.state.back.waits.subscribe();
        tokio::select! {
            biased;
            one = self.state.busy.lock() => Ok(one),
            Ok(failure) = async { waits.wait_for(Option::is_some).await.map(|f| f.clone()) } => {
                Err(self.waited_out(failure.unwrap_or_default())?)
            }
        }
    }

    /// What the background waits for the model's provider to be over, if it does now, as the person reads it.
    pub(crate) fn back_waits(&self) -> Result<Option<anyhow::Error>> {
        let failure = self.state.back.waits.borrow().clone();
        failure.map(|f| self.waited_out(f)).transpose()
    }

    /// `failure`, which the background waits out, for a person who does not.
    fn waited_out(&self, failure: ModelFailure) -> Result<anyhow::Error> {
        let failure = ModelFailure { ms: None, ..failure };
        Ok(self.steward_settings()?.model_error(&failure, self.k.language()).into())
    }

    /// Queue `job` for the background, as the minute's check does, unless it is queued or under
    /// way already.
    pub(crate) fn queue_back(self: &Arc<Self>, job: BackJob) {
        self.queue_for(job, false);
    }

    /// Queue `job` as the person asks for it: after the job under way, before what the minute's
    /// check queued, and without waiting for a place.
    pub(crate) fn queue_back_now(self: &Arc<Self>, job: BackJob) {
        self.queue_for(job, true);
    }

    fn queue_for(self: &Arc<Self>, job: BackJob, by_person: bool) {
        {
            let back = &self.state.back;
            let mut queue = back.queue.lock().unwrap();
            let queued = queue.iter().position(|q| q.job == job);
            if back.current.lock().unwrap().as_ref() == Some(&job)
                || queued.is_some_and(|at| !by_person || queue[at].by_person)
            {
                return;
            }
            // Queued by the minute's check, and now the person wants it: it is theirs.
            if let Some(at) = queued {
                queue.remove(at);
            }
            let at = if by_person { queue.iter().take_while(|q| q.by_person).count() } else { queue.len() };
            queue.insert(at, Queued { job, by_person });
        }
        self.state.back.changed.notify_waiters();
        self.run_back_if_idle();
    }

    fn run_back_if_idle(self: &Arc<Self>) {
        if let Some(running) = self.state.back.running.raise() {
            let app = self.clone();
            tokio::spawn(async move { app.run_back(running).await });
        }
    }

    /// Do the queue until it is empty. A job queued as it lets go starts another task; one that
    /// panicked lets go too, and the next job queued starts the queue again.
    async fn run_back(self: Arc<Self>, running: Raised) {
        loop {
            let Some(ready) = self.next_back().await else {
                drop(running);
                if !self.state.back.queue.lock().unwrap().is_empty() {
                    self.run_back_if_idle();
                }
                return;
            };
            let done = {
                let app = self.clone();
                Raised::on_drop(move || *app.state.back.current.lock().unwrap() = None)
            };
            janus_base::config::logged(self.back_job(ready).await, "steward background job failed");
            drop(done);
        }
    }

    /// The first job of the queue, once it may be done; it is under way from then on. None when
    /// nothing is queued.
    async fn next_back(&self) -> Option<Ready> {
        let back = &self.state.back;
        loop {
            let changed = back.changed.notified();
            tokio::pin!(changed);
            changed.as_mut().enable();
            let (job, work) = {
                let queue = back.queue.lock().unwrap();
                let first = queue.front()?;
                (first.job.clone(), first.job.work().filter(|_| !first.by_person))
            };
            let place = match work {
                None => None,
                Some(work) => {
                    let Some(waiting) = self.k.queue_auto(work) else {
                        // Its last one is not over yet (a brief being answered): the minute's
                        // check asks for it again if it is still due then.
                        self.state.back.queue.lock().unwrap().pop_front_if(|q| q.job == job);
                        continue;
                    };
                    tokio::select! {
                        place = waiting.turn() => match place {
                            Some(place) => Some(place),
                            // Withdrawn; what withdrew it empties the queue too.
                            None => {
                                back.queue.lock().unwrap().pop_front_if(|q| q.job == job);
                                continue;
                            }
                        },
                        () = &mut changed => continue,
                    }
                }
            };
            let mut queue = back.queue.lock().unwrap();
            if queue.pop_front_if(|q| q.job == job).is_none() {
                // The queue changed as its turn came.
                continue;
            }
            *back.current.lock().unwrap() = Some(job.clone());
            return Some(Ready { job, place });
        }
    }

    async fn back_job(self: &Arc<Self>, Ready { job, place }: Ready) -> Result<()> {
        // Queued before the person withdrew their consent, or before the model was taken away.
        let Ok(s) = self.steward_set_up() else { return Ok(()) };
        // Janus's own waited for its place and may be done by now, so it is looked at again. It is
        // on record as tried once it begins, or a restart half way would begin it again and again.
        match job {
            BackJob::Merge if !self.merge_due() => Ok(()),
            BackJob::Merge => self.steward_merge().await,
            BackJob::FoldCopies => {
                let _one = self.state.busy.lock().await;
                self.fold_kind_copies(&mut Wake::new(Task::Revisit, None, None), self.k.language());
                Ok(())
            }
            BackJob::Brief => {
                let Some(t) = self.brief_due(&s)? else { return Ok(()) };
                self.k.db.note_tried(Timed::Brief, &t)?;
                self.k.db.note_tried(Timed::Organize, &Try { slot: t.at, ..t })?;
                // The brief reads what the look made of what came in; a look that fails holds it
                // back no longer than this once.
                let era = self.back_era();
                let looked =
                    janus_base::config::logged(self.organize_since_last(None).await, "organize before the brief");
                // The person wrote one while it looked, or stopped it all.
                if self.back_stopped(era) || self.brief_slot(&s)?.is_none() {
                    return Ok(());
                }
                // What a look did not get to may be news.
                if looked.is_some() && !self.brief_has_news() {
                    return self.leave_brief_out();
                }
                // Its place is kept until the brief is written.
                self.ask_brief(place)
            }
            BackJob::Revisit => {
                let Some((t, since)) = self.revisit_due(&s)? else { return Ok(()) };
                self.k.db.note_tried(Timed::Revisit, &t)?;
                self.steward_revisit(since).await
            }
            BackJob::Organize { folder } => {
                if place.is_some() {
                    let Some(t) = self.look_due(&s)? else { return Ok(()) };
                    self.k.db.note_tried(Timed::Organize, &t)?;
                }
                self.organize_since_last(folder).await
            }
            BackJob::Routine { n } => self.do_routine(n, place.is_none()).await,
        }
    }

    /// Whether the background has nothing queued or under way.
    pub(crate) fn back_idle(&self) -> bool {
        self.state.back.queue.lock().unwrap().is_empty() && !self.state.back.running.is_up()
    }

    /// Stop the background: the consent was withdrawn, or everything forgotten. What waits for a
    /// place leaves the line.
    pub(crate) fn stop_back(&self) {
        let back = &self.state.back;
        back.queue.lock().unwrap().clear();
        self.k.auto.withdraw(|w| w.side() == Side::Steward);
        back.changed.notify_waiters();
        back.stops.stop();
    }

    /// Routine `n` was paused or deleted: what is queued of it goes, and what is under way ends.
    pub(crate) fn stop_routine(&self, n: i64) {
        let back = &self.state.back;
        let job = BackJob::Routine { n };
        back.queue.lock().unwrap().retain(|q| q.job != job);
        self.k.auto.withdraw(|w| *w == Work::Routine { n });
        back.changed.notify_waiters();
        // Under the lock the next job begins under: the stop ends this one and no other.
        let current = back.current.lock().unwrap();
        if current.as_ref() == Some(&job) {
            self.state.routine_stops.stop();
        }
    }

    /// Whether routine `n` waits its turn or is under way: which.
    pub(crate) fn routine_queued(&self, n: i64) -> Option<bool> {
        let job = BackJob::Routine { n };
        let queue = self.state.back.queue.lock().unwrap();
        let current = self.state.back.current.lock().unwrap();
        match current.as_ref() == Some(&job) {
            true => Some(true),
            false => queue.iter().any(|q| q.job == job).then_some(false),
        }
    }

    /// How many times the background was stopped: what a job compares once its wake is done.
    pub(crate) fn back_era(&self) -> u64 {
        self.state.back.stops.times()
    }

    /// Whether the background was stopped since `era`.
    pub(crate) fn back_stopped(&self, era: u64) -> bool {
        self.state.back.stops.stopped(era)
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
        janus_base::testkit::until("the background is done", || self.back_idle()).await;
    }
}
