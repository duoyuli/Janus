//! What is held while something is under way, and let go however it ends: it returned, failed,
//! was dropped half way (its request went away) or panicked. Nothing here is reset by hand.
//!
//! - `Flag`: one holder at a time (the brief asked for, a collection the person asked for, the
//!   task giving the conversation's line to its agent); a second finds it raised.
//! - `Raised::then`: what is done once it is let go, as the lane of a wake said idle again.
//! - `SourceLock`: one collection of a source at a time, and a change of the source waits for it.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex};

/// Whether someone holds `m` now.
pub(crate) fn taken<T>(m: &Mutex<T>) -> bool {
    matches!(m.try_lock(), Err(std::sync::TryLockError::WouldBlock))
}

/// A flag one holder raises at a time.
#[derive(Default)]
pub(crate) struct Flag(Arc<AtomicBool>);

impl Flag {
    /// Raise it; none when it is raised already.
    pub(crate) fn raise(&self) -> Option<Raised> {
        (!self.0.swap(true, SeqCst)).then(|| Raised { flag: Some(self.0.clone()), then: None })
    }

    pub(crate) fn is_up(&self) -> bool {
        self.0.load(SeqCst)
    }
}

/// Held while what raised it is under way; dropping it lowers the flag, then does what it was
/// told to (`then`).
#[must_use]
pub(crate) struct Raised {
    flag: Option<Arc<AtomicBool>>,
    then: Option<Box<dyn FnOnce() + Send + Sync>>,
}

impl Raised {
    /// Held with no flag: only `then` is done once it goes.
    pub(crate) fn on_drop(then: impl FnOnce() + Send + Sync + 'static) -> Raised {
        Raised { flag: None, then: Some(Box::new(then)) }
    }

    /// Do `then` once it is let go, after the flag is lowered.
    pub(crate) fn then(mut self, then: impl FnOnce() + Send + Sync + 'static) -> Raised {
        self.then = Some(Box::new(then));
        self
    }
}

impl Drop for Raised {
    fn drop(&mut self) {
        if let Some(f) = self.flag.take() {
            f.store(false, SeqCst);
        }
        if let Some(then) = self.then.take() {
            then();
        }
    }
}

/// The sources being collected, by id: one collection of a source at a time, and a change of a
/// source waits for the collection under way. Collections of different sources go at once.
#[derive(Default)]
pub(crate) struct SourceLock {
    held: Mutex<HashSet<String>>,
    freed: Condvar,
    /// How many wait for a source: what a test watches for.
    #[cfg(test)]
    pub(crate) waiting: std::sync::atomic::AtomicUsize,
}

impl SourceLock {
    /// Hold source `id`, waiting (blocking the thread) for whoever holds it.
    pub(crate) fn hold(&self, id: &str) -> SourceHeld<'_> {
        let mut held = self.held.lock().unwrap();
        #[cfg(test)]
        self.waiting.fetch_add(1, SeqCst);
        while held.contains(id) {
            held = self.freed.wait(held).unwrap();
        }
        #[cfg(test)]
        self.waiting.fetch_sub(1, SeqCst);
        held.insert(id.to_string());
        SourceHeld { lock: self, id: id.to_string() }
    }

    /// Hold source `id`; none when it is held already, so a collection under way is not
    /// waited for but left to finish.
    pub(crate) fn try_hold(&self, id: &str) -> Option<SourceHeld<'_>> {
        let fresh = self.held.lock().unwrap().insert(id.to_string());
        fresh.then(|| SourceHeld { lock: self, id: id.to_string() })
    }

    /// Whether any source is being collected or changed.
    pub(crate) fn any_held(&self) -> bool {
        !self.held.lock().unwrap().is_empty()
    }

    /// Whether source `id` is being collected.
    pub(crate) fn is_held(&self, id: &str) -> bool {
        self.held.lock().unwrap().contains(id)
    }
}

/// Held while a source is collected or changed.
#[must_use]
pub(crate) struct SourceHeld<'a> {
    lock: &'a SourceLock,
    id: String,
}

impl Drop for SourceHeld<'_> {
    fn drop(&mut self) {
        self.lock.held.lock().unwrap().remove(&self.id);
        self.lock.freed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flag is lowered however its holder ends: dropped half way, or by a panic.
    #[test]
    fn a_flag_is_lowered_however_its_holder_ends() {
        let flag = Flag::default();
        let r = flag.raise().unwrap();
        assert!(flag.raise().is_none() && flag.is_up());
        drop(r);
        assert!(!flag.is_up());
        let told = Arc::new(AtomicBool::new(false));
        let t = told.clone();
        let flag = Arc::new(flag);
        let f = flag.clone();
        let panicked = std::thread::spawn(move || {
            let _r = f.raise().unwrap().then(move || t.store(true, SeqCst));
            panic!("half way");
        })
        .join();
        assert!(panicked.is_err());
        assert!(!flag.is_up() && told.load(SeqCst));
    }

    /// A change waits for the collection holding the source; a second collection skips it.
    #[test]
    fn a_source_is_held_by_one_at_a_time() {
        let lock = Arc::new(SourceLock::default());
        let held = lock.try_hold("s1").unwrap();
        assert!(lock.try_hold("s1").is_none() && lock.is_held("s1"));
        assert!(lock.try_hold("s2").is_some(), "another source goes at once");
        let l = lock.clone();
        let changing = std::thread::spawn(move || drop(l.hold("s1")));
        while lock.waiting.load(SeqCst) == 0 {
            std::thread::yield_now();
        }
        assert!(!changing.is_finished());
        drop(held);
        changing.join().unwrap();
        assert!(!lock.is_held("s1"));
    }
}
