//! The holders Janus keeps in memory, one map per kind of holder (goal runs, Solos): each live
//! since it was started, revived or opened, until it is deleted or its sessions end. Bringing one
//! back that is not live goes one at a time (`revival`).

use super::Holder;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The live holders by id, and the turns of bringing one back.
pub(crate) struct Registry<T> {
    live: Mutex<HashMap<String, Arc<T>>>,
    /// Taken while a holder that is not live is brought back, accepted from the archive or
    /// deleted, so two requests for it (two messages sent quickly, a message and a delete) take
    /// turns and the second finds what the first did.
    revival: tokio::sync::Mutex<()>,
}

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Registry { live: Mutex::new(HashMap::new()), revival: tokio::sync::Mutex::new(()) }
    }
}

impl<T: Holder> Registry<T> {
    pub(crate) fn get(&self, id: &str) -> Option<Arc<T>> {
        self.live.lock().unwrap().get(id).cloned()
    }

    pub(crate) fn insert(&self, h: Arc<T>) {
        self.live.lock().unwrap().insert(h.hub().id.clone(), h);
    }

    pub(crate) fn remove(&self, id: &str) -> Option<Arc<T>> {
        self.live.lock().unwrap().remove(id)
    }

    /// Every live holder, as it is now; the map is not held while the caller looks at them.
    pub(crate) fn all(&self) -> Vec<Arc<T>> {
        self.live.lock().unwrap().values().cloned().collect()
    }

    /// Wait for the turn to bring a holder back, accept it from the archive or delete it.
    pub(crate) async fn revival(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.revival.lock().await
    }

    /// Take every holder out, as a service that stops leaves them.
    #[cfg(test)]
    pub(crate) fn drain(&self) -> Vec<Arc<T>> {
        self.live.lock().unwrap().drain().map(|(_, r)| r).collect()
    }
}
