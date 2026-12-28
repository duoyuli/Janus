//! What Janus does on its own and with a model or an agent (`Work`): the steward's looks, briefs,
//! revisits, collections and routines, the projects' consolidations and their Loops' wakes. Many come due at
//! once when Janus opens; the pool (`Auto`) lets `AT_ONCE` of them be done at a time and the rest
//! wait in line, so opening it does not start an agent for each. What the person asks for (a chat,
//! a run, 「现在归纳」, 「现在开工」) never comes here and starts at once.
//!
//! The line is only in memory: after a restart each part works out again what is due from when it
//! was last done, and puts that in line. `when` says what is due and made up.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

/// How much Janus does on its own at a time, over everything it does.
pub const AT_ONCE: usize = 2;

/// Something Janus does on its own, one at a time each: the same work is not in line twice, nor
/// while it is done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    /// The steward looks over what came in.
    Organize,
    /// The steward writes the day's brief.
    Brief,
    /// The steward goes over its wiki at night.
    Revisit,
    /// The steward settles its wiki's conflicts with the person's repository.
    Merge,
    /// The steward collects the accounts it reads with a model.
    Collect,
    /// The steward does routine `n` of the person's.
    Routine { n: i64 },
    /// Project `project`'s memory is consolidated.
    Consolidation { project: String },
    /// Loop `id` of project `project` wakes by itself.
    LoopWake { id: String, project: String },
}

/// Whose work it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Steward,
    Projects,
}

impl Work {
    pub fn side(&self) -> Side {
        match self {
            Work::Organize | Work::Brief | Work::Revisit | Work::Merge | Work::Collect | Work::Routine { .. } => {
                Side::Steward
            }
            Work::Consolidation { .. } | Work::LoopWake { .. } => Side::Projects,
        }
    }

    /// The project it is done in.
    pub fn project(&self) -> Option<&str> {
        match self {
            Work::Consolidation { project } | Work::LoopWake { project, .. } => Some(project),
            Work::Organize | Work::Brief | Work::Revisit | Work::Merge | Work::Collect | Work::Routine { .. } => None,
        }
    }
}

/// The pool: what is being done and what waits in line, first come first served among those that
/// may start.
// @project-doc docs/domains/20261222-on_its_own.md#pool
#[derive(Clone)]
pub struct Auto(Arc<Pool>);

struct Pool {
    at_once: usize,
    line: Mutex<Line>,
}

#[derive(Default)]
struct Line {
    waiting: VecDeque<(u64, Work, oneshot::Sender<Place>)>,
    doing: Vec<(u64, Work)>,
    /// Nothing starts: the Mac just woke and may sleep again at once (`when`).
    held: bool,
    /// Numbers each one put in line.
    last: u64,
}

impl Default for Auto {
    fn default() -> Auto {
        Auto::of(AT_ONCE)
    }
}

impl Auto {
    /// A pool that does `at_once` at a time.
    fn of(at_once: usize) -> Auto {
        Auto(Arc::new(Pool { at_once, line: Mutex::default() }))
    }

    /// Put `work` in line; none when it is in line or being done already.
    pub fn queue(&self, work: Work) -> Option<Waiting> {
        let (called, turn) = oneshot::channel();
        let id = {
            let mut line = self.0.line.lock().unwrap();
            if line.waiting.iter().any(|(_, w, _)| *w == work) || line.doing.iter().any(|(_, w)| *w == work) {
                return None;
            }
            line.last += 1;
            let id = line.last;
            line.waiting.push_back((id, work, called));
            id
        };
        self.start_next();
        Some(Waiting { pool: self.clone(), id, turn })
    }

    /// Take what `which` picks out of the line: its consent was withdrawn, its project deleted, its
    /// Loop paused. What is being done goes on until whoever does it stops it.
    pub fn withdraw(&self, which: impl Fn(&Work) -> bool) {
        // Let go outside the lock: a sender dropped wakes whoever waits.
        let gone: VecDeque<_> = {
            let mut line = self.0.line.lock().unwrap();
            let (gone, stay) = std::mem::take(&mut line.waiting).into_iter().partition(|(_, w, _)| which(w));
            line.waiting = stay;
            gone
        };
        drop(gone);
    }

    /// Start nothing from now on, or start again.
    pub(crate) fn hold(&self, held: bool) {
        self.0.line.lock().unwrap().held = held;
        self.start_next();
    }

    /// What is being done now.
    pub fn doing(&self) -> Vec<Work> {
        self.0.line.lock().unwrap().doing.iter().map(|(_, w)| w.clone()).collect()
    }

    /// Call those in line that may start, in order. One that may not is passed over: a second one
    /// of a project does not hold up another project's.
    fn start_next(&self) {
        let mut called = vec![];
        {
            let mut line = self.0.line.lock().unwrap();
            let mut i = 0;
            while i < line.waiting.len() {
                if !self.may_start(&line, &line.waiting[i].1) {
                    i += 1;
                    continue;
                }
                let Some((id, work, call)) = line.waiting.remove(i) else { break };
                line.doing.push((id, work));
                called.push((call, Place { pool: self.clone(), id }));
            }
        }
        // Outside the lock: a place nobody waits for any more is given up as it is dropped.
        for (call, place) in called {
            let _ = call.send(place);
        }
    }

    /// Whether `work` may start beside what is being done. Each side leaves one place to the other:
    /// a Loop's wake can take hours, and two of them would keep the steward from its brief and its
    /// looks all that time; the steward's work never holds the projects' up either.
    fn may_start(&self, line: &Line, work: &Work) -> bool {
        let of_side = line.doing.iter().filter(|(_, w)| w.side() == work.side()).count();
        !line.held
            && line.doing.len() < self.0.at_once
            && of_side < self.0.at_once.saturating_sub(1).max(1)
            && !line.doing.iter().any(|(_, w)| w.project().is_some() && w.project() == work.project())
    }
}

/// One in line. Dropping it leaves the line.
#[must_use]
pub struct Waiting {
    pool: Auto,
    id: u64,
    turn: oneshot::Receiver<Place>,
}

impl Waiting {
    /// Wait for its turn; none when it was withdrawn.
    pub async fn turn(mut self) -> Option<Place> {
        (&mut self.turn).await.ok()
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let gone = {
            let mut line = self.pool.0.line.lock().unwrap();
            let at = line.waiting.iter().position(|(id, ..)| *id == self.id);
            at.and_then(|at| line.waiting.remove(at))
        };
        drop(gone);
    }
}

/// Held while the work is done; dropping it calls the next in line.
#[must_use]
pub struct Place {
    pool: Auto,
    id: u64,
}

impl Drop for Place {
    fn drop(&mut self) {
        self.pool.0.line.lock().unwrap().doing.retain(|(id, _)| *id != self.id);
        self.pool.start_next();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn wake(id: &str, project: &str) -> Work {
        Work::LoopWake { id: id.into(), project: project.into() }
    }

    fn consolidation(project: &str) -> Work {
        Work::Consolidation { project: project.into() }
    }

    /// Whether `w` got its turn by now.
    async fn called(w: &mut Option<Waiting>) -> Option<Place> {
        let mut waiting = w.take()?;
        match tokio::time::timeout(Duration::from_millis(20), &mut waiting.turn).await {
            Ok(place) => place.ok(),
            Err(_) => {
                *w = Some(waiting);
                None
            }
        }
    }

    /// Two long wakes come first: only one is done, and the steward's work starts at once beside
    /// it; the second starts when the first ends.
    #[tokio::test]
    async fn a_long_wake_leaves_the_steward_its_place() {
        let auto = Auto::default();
        let (mut a, mut b) = (auto.queue(wake("a", "p1")), auto.queue(wake("b", "p2")));
        let first = called(&mut a).await.expect("the first starts");
        assert!(called(&mut b).await.is_none(), "the other place is the steward's");
        let mut brief = auto.queue(Work::Brief);
        let brief = called(&mut brief).await.expect("the steward does not wait for a wake");
        assert_eq!(auto.doing().len(), AT_ONCE);
        let mut look = auto.queue(Work::Organize);
        assert!(called(&mut look).await.is_none(), "nor does it take the projects' place");
        drop(first);
        let second = called(&mut b).await.expect("the next wake starts");
        assert!(called(&mut look).await.is_none());
        drop(brief);
        assert!(called(&mut look).await.is_some());
        drop(second);
        assert!(auto.doing().is_empty());
    }

    /// With more places, a project still has one at a time, and one passed over holds nobody up.
    #[tokio::test]
    async fn a_project_has_one_at_a_time() {
        let auto = Auto::of(4);
        let (mut a, mut b, mut c) =
            (auto.queue(consolidation("p1")), auto.queue(wake("l", "p1")), auto.queue(wake("m", "p2")));
        let a = called(&mut a).await.unwrap();
        assert!(called(&mut b).await.is_none());
        assert!(called(&mut c).await.is_some());
        drop(a);
        assert!(called(&mut b).await.is_some());
    }

    /// The same work is in line once, and not again while it is done; once done it may be again.
    #[tokio::test]
    async fn the_same_work_is_not_in_line_twice() {
        let auto = Auto::default();
        let mut first = auto.queue(Work::Organize);
        assert!(auto.queue(Work::Organize).is_none(), "being done");
        let mut brief = auto.queue(Work::Brief);
        assert!(auto.queue(Work::Brief).is_none(), "in line");
        let place = called(&mut first).await.unwrap();
        assert!(called(&mut brief).await.is_none());
        drop(place);
        assert!(called(&mut brief).await.is_some());
        assert!(auto.queue(Work::Organize).is_some());
    }

    /// One withdrawn never gets a turn, one that left the line lets the next come, and one that
    /// left as it was called gives its place back.
    #[tokio::test]
    async fn one_withdrawn_or_gone_does_not_start() {
        let auto = Auto::default();
        let mut doing = auto.queue(consolidation("p0"));
        let doing = called(&mut doing).await.unwrap();
        let (a, b, mut c) =
            (auto.queue(consolidation("p1")), auto.queue(wake("l", "p2")), auto.queue(consolidation("p3")));
        auto.withdraw(|w| w.project() == Some("p1"));
        assert!(a.unwrap().turn().await.is_none());
        drop(b);
        drop(doing);
        let place = called(&mut c).await.expect("the third is next");
        drop(place);
        // Called at once, and dropped before it looked.
        drop(auto.queue(wake("m", "p4")));
        assert!(auto.doing().is_empty());
    }

    /// Held, nothing starts; let go, the line goes on.
    #[tokio::test]
    async fn held_nothing_starts() {
        let auto = Auto::default();
        auto.hold(true);
        let mut brief = auto.queue(Work::Brief);
        assert!(called(&mut brief).await.is_none());
        auto.hold(false);
        assert!(called(&mut brief).await.is_some());
    }
}
