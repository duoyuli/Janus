//! The holders Janus keeps in memory, one map per kind of holder (goal runs, Solos): each live
//! since it was started, revived or opened, until it is deleted or its sessions end. Bringing one
//! back that is not live goes one at a time (`revival`).

use super::Holder;
use anyhow::{Result, anyhow};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long a message waits for a holder closing to free its seat (`park`) to leave memory.
const PARK_WAIT: Duration = Duration::from_secs(30);

/// The live holders by id, and the turns of bringing one back.
pub struct Registry<T> {
    pub(crate) live: Mutex<HashMap<String, Arc<T>>>,
    /// Taken while a holder that is not live is brought back, accepted from the archive or
    /// deleted, so two requests for it (two messages sent quickly, a message and a delete) take
    /// turns and the second finds what the first did.
    revival: tokio::sync::Mutex<()>,
    /// Told whenever a holder leaves memory (`remove`).
    left: tokio::sync::Notify,
}

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Registry {
            live: Mutex::new(HashMap::new()),
            revival: tokio::sync::Mutex::new(()),
            left: tokio::sync::Notify::new(),
        }
    }
}

impl<T: Holder> Registry<T> {
    pub fn get(&self, id: &str) -> Option<Arc<T>> {
        self.live.lock().unwrap().get(id).cloned()
    }

    pub fn insert(&self, h: Arc<T>) {
        self.live.lock().unwrap().insert(h.hub().id.clone(), h);
    }

    pub fn remove(&self, id: &str) -> Option<Arc<T>> {
        let gone = self.live.lock().unwrap().remove(id);
        self.left.notify_waiters();
        gone
    }

    /// Wait until holder `id` is no longer closing to free its seat (`park`): a session closing
    /// that way is not reused, so the caller opens it anew once it left memory and nothing it
    /// sends goes to the closing session. Woken by `remove`, not by polling; one that has not
    /// let go within `PARK_WAIT` is an error, never the closing holder.
    pub async fn parked_gone(&self, id: &str) -> Result<()> {
        let wait = async {
            loop {
                let left = self.left.notified();
                tokio::pin!(left);
                // Listening before looking, so a removal in between is not missed.
                left.as_mut().enable();
                match self.get(id) {
                    Some(h) if h.hub().st.lock().unwrap().main.parking() => left.await,
                    _ => return,
                }
            }
        };
        tokio::time::timeout(PARK_WAIT, wait).await.map_err(|_| anyhow!("上一个会话还没关好，请稍后再试"))
    }

    /// Wait until holder `id` left memory; the caller asked it to close.
    pub async fn gone(&self, id: &str) {
        loop {
            let left = self.left.notified();
            tokio::pin!(left);
            // Listening before looking, so a removal in between is not missed.
            left.as_mut().enable();
            if self.get(id).is_none() {
                return;
            }
            left.await;
        }
    }

    /// Every live holder, as it is now; the map is not held while the caller looks at them.
    pub fn all(&self) -> Vec<Arc<T>> {
        self.live.lock().unwrap().values().cloned().collect()
    }

    /// Wait for the turn to bring a holder back, accept it from the archive or delete it.
    pub async fn revival(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.revival.lock().await
    }
}
