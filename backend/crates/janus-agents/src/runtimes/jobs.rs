//! What this Janus is doing with each runtime: the install running, or how the last one ended.
//! Kept in memory; the log file has the full output. A restart leaves no job at all, so there is
//! no stale "running" to clear.

use crate::Agents;
use crate::kinds::AgentKind;
use anyhow::{Result, bail};
use janus_base::problem::install::Fault;
use janus_base::util::now_ms;
use janus_base::wire_enum;
use janus_kernel::Change;
use serde::Serialize;
use std::collections::HashMap;
use std::ops::Deref;
use std::sync::{Condvar, Mutex, MutexGuard};

wire_enum! {
    /// Where a runtime's job stands (`job.state`).
    pub enum JobState {
        Running = "running",
        Ok = "ok",
        Error = "error",
    }
}

wire_enum! {
    /// Who started the job: Janus checking for a newer version by itself, or a person installing a
    /// version, retrying, or resuming automatic updates, or installing the current version again.
    pub enum JobAction {
        Install = "install",
        Reinstall = "reinstall",
        Auto = "auto",
    }
}

/// An install that failed: Janus's words for it, and what it comes down to, decided when it failed.
#[derive(Clone, Debug)]
pub(crate) struct Failure {
    pub detail: String,
    pub fault: Fault,
}

/// One runtime's job: running, or how it ended.
#[derive(Clone, Debug)]
pub(crate) enum Job {
    Running { action: JobAction, started: i64 },
    Ended { action: JobAction, started: i64, ended: i64, outcome: std::result::Result<String, Failure> },
}

/// A job as `GET /api/runtimes` lists it.
#[derive(Clone, Debug, Serialize)]
pub struct JobView {
    pub state: JobState,
    pub action: JobAction,
    pub detail: String,
    pub started: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended: Option<i64>,
    /// What a failure comes down to (server-side only: the line's `problem` says it in words).
    #[serde(skip)]
    pub fault: Option<Fault>,
}

impl Job {
    pub(crate) fn view(&self) -> JobView {
        match self {
            Job::Running { action, started } => JobView {
                state: JobState::Running,
                action: *action,
                detail: String::new(),
                started: *started,
                ended: None,
                fault: None,
            },
            Job::Ended { action, started, ended, outcome } => {
                let (state, detail, fault) = match outcome {
                    Ok(detail) => (JobState::Ok, detail.clone(), None),
                    Err(f) => (JobState::Error, f.detail.clone(), Some(f.fault)),
                };
                JobView { state, action: *action, detail, started: *started, ended: Some(*ended), fault }
            }
        }
    }
}

/// Version directories that sessions run from, and how many sessions each.
pub(super) type Pins = std::sync::Arc<Mutex<HashMap<std::path::PathBuf, usize>>>;

/// What this Janus is doing with its runtimes: the job of each, the newest versions their sources
/// offered, and the version directories sessions run from. `Agents` holds it, so two homes (or tests
/// running in parallel) never share it.
#[derive(Default)]
pub struct RuntimeState {
    jobs: Mutex<HashMap<AgentKind, Job>>,
    /// Signalled whenever a job ends, for whoever waits for the runtime to be free.
    ended: Condvar,
    /// The newest version the source offers, from the last check: (version, checked at).
    pub(super) latest: Mutex<HashMap<AgentKind, (String, i64)>>,
    /// The version directories sessions run from; `prune` never removes them.
    pub(super) pins: Pins,
}

/// The runtime is busy with a job: nothing else may change its versions until it ends.
pub(super) const BUSY: &str = "运行组件正在更新，等它结束后再试";

impl RuntimeState {
    /// The jobs, held while nothing else may start one for `kind`: fails while one is running.
    /// Whatever changes the runtime's versions without a job of its own (switching back) does it
    /// holding this, so it never interleaves with an install.
    pub(super) fn slot(&self, kind: AgentKind) -> Result<MutexGuard<'_, HashMap<AgentKind, Job>>> {
        let jobs = self.jobs.lock().unwrap();
        if matches!(jobs.get(&kind), Some(Job::Running { .. })) {
            bail!(BUSY);
        }
        Ok(jobs)
    }

    /// Wait until `kind` has no job running.
    pub(super) fn wait_idle(&self, kind: AgentKind) {
        let jobs = self.jobs.lock().unwrap();
        let _idle = self.ended.wait_while(jobs, |jobs| matches!(jobs.get(&kind), Some(Job::Running { .. }))).unwrap();
    }

    pub(super) fn running(&self, kind: AgentKind) -> bool {
        matches!(self.jobs.lock().unwrap().get(&kind), Some(Job::Running { .. }))
    }

    pub(super) fn jobs(&self) -> HashMap<AgentKind, Job> {
        self.jobs.lock().unwrap().clone()
    }

    fn end(&self, kind: AgentKind, outcome: std::result::Result<String, Failure>) {
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(Job::Running { action, started }) = jobs.get(&kind).cloned() {
            jobs.insert(kind, Job::Ended { action, started, ended: now_ms(), outcome });
        }
        self.ended.notify_all();
    }
}

/// A runtime's job while it runs. It ends with `finish`; dropped without it (the install panicked),
/// it ends as failed, so the runtime is never left running for good.
pub(super) struct JobGuard<A: Deref<Target = Agents>> {
    app: A,
    kind: AgentKind,
    ended: bool,
}

impl<A: Deref<Target = Agents>> JobGuard<A> {
    /// Start a job for `kind`, unless one is running; the app hears of it on the global stream.
    pub(super) fn begin(app: A, kind: AgentKind, action: JobAction) -> Result<Self> {
        Ok(Self::begin_if(app, kind, action, |_| true)?.expect("a job that is always wanted starts"))
    }

    /// Start a job for `kind` if `wanted` still holds once no other job can start or switch a
    /// version: `None` when it no longer does (the person pinned a version meanwhile).
    pub(super) fn begin_if(
        app: A,
        kind: AgentKind,
        action: JobAction,
        wanted: impl FnOnce(&Agents) -> bool,
    ) -> Result<Option<Self>> {
        {
            let mut jobs = app.runtime_state.slot(kind)?;
            if !wanted(&app) {
                return Ok(None);
            }
            jobs.insert(kind, Job::Running { action, started: now_ms() });
        }
        let _ = app.k.changes.send(Change::Runtimes);
        Ok(Some(JobGuard { app, kind, ended: false }))
    }

    pub(super) fn app(&self) -> &Agents {
        &self.app
    }

    /// End the job with what it came to; a failure keeps what it comes down to (`install::fault`).
    pub(super) fn finish(mut self, r: std::result::Result<String, &anyhow::Error>) {
        let outcome = r.map_err(|err| {
            let log = janus_base::util::file_tail(&self.app.k.cfg.layout.runtime_log(self.kind.as_str()), 15);
            Failure { detail: format!("{err:#}"), fault: janus_base::problem::install::fault(err, &log) }
        });
        self.end(outcome);
    }

    fn end(&mut self, outcome: std::result::Result<String, Failure>) {
        self.ended = true;
        self.app.runtime_state.end(self.kind, outcome);
        let _ = self.app.k.changes.send(Change::Runtimes);
    }
}

impl<A: Deref<Target = Agents>> Drop for JobGuard<A> {
    fn drop(&mut self) {
        if !self.ended {
            self.end(Err(Failure { detail: "安装中途出错停止了".into(), fault: Fault::Unknown }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A job whose install panics ends as failed, and whoever waited for the runtime goes on.
    #[test]
    fn a_job_whose_install_panics_ends_as_failed() {
        let dir = janus_base::testkit::scratch::dir("runtime-job-panic");
        let app = crate::testkit::agents(&dir);
        let job = JobGuard::begin(app.clone(), AgentKind::Claude, JobAction::Install).unwrap();
        assert!(JobGuard::begin(app.clone(), AgentKind::Claude, JobAction::Auto).is_err(), "one job at a time");
        let t = std::thread::spawn(move || {
            let _job = job;
            panic!("the install broke");
        });
        assert!(t.join().is_err());
        app.runtime_state.wait_idle(AgentKind::Claude);
        let view = app.runtime_state.jobs()[&AgentKind::Claude].view();
        assert_eq!((view.state, view.fault), (JobState::Error, Some(Fault::Unknown)));
        assert!(view.ended.is_some());
        assert!(JobGuard::begin(app.clone(), AgentKind::Claude, JobAction::Install).is_ok(), "free again");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
