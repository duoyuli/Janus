//! The runs Janus holds in memory: each one live since it was started, revived or opened, until it
//! is deleted or its sessions end. Bringing a run back that is not live goes one at a time
//! (`revival`).

use super::Run;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The live runs by id, and the turns of bringing one back.
#[derive(Default)]
pub(crate) struct Runs {
    live: Mutex<HashMap<String, Arc<Run>>>,
    /// Taken while a run that is not live is brought back, accepted from the archive or deleted,
    /// so two requests for it (two messages sent quickly, a message and a delete) take turns and
    /// the second finds what the first did.
    revival: tokio::sync::Mutex<()>,
}

impl Runs {
    pub(crate) fn get(&self, id: &str) -> Option<Arc<Run>> {
        self.live.lock().unwrap().get(id).cloned()
    }

    pub(crate) fn insert(&self, run: Arc<Run>) {
        self.live.lock().unwrap().insert(run.hub.id.clone(), run);
    }

    pub(crate) fn remove(&self, id: &str) -> Option<Arc<Run>> {
        self.live.lock().unwrap().remove(id)
    }

    /// Every live run, as it is now; the map is not held while the caller looks at them.
    pub(crate) fn all(&self) -> Vec<Arc<Run>> {
        self.live.lock().unwrap().values().cloned().collect()
    }

    /// Wait for the turn to bring a run back, accept it from the archive or delete it.
    pub(crate) async fn revival(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.revival.lock().await
    }

    /// Take every run out, as a service that stops leaves them.
    #[cfg(test)]
    pub(crate) fn drain(&self) -> Vec<Arc<Run>> {
        self.live.lock().unwrap().drain().map(|(_, r)| r).collect()
    }
}
