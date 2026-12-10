//! A lock that guards no data, only whose turn it is: one change of a kind happens at a time.
//! Each owner says in its own type what the turns keep apart.

use std::sync::{Mutex, MutexGuard};

/// Changes of one kind take turns while each holds what `take` returns. A turn that panicked
/// still ends: the lock guards no data that could be left half written.
#[derive(Default)]
pub(crate) struct Turns(Mutex<()>);

impl Turns {
    pub(crate) fn take(&self) -> MutexGuard<'_, ()> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}
