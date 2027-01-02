//! The holders Janus keeps in memory, one map per kind of holder (goal runs, Solos): each live
//! since it was started, revived or opened, until it is deleted or its sessions end. Bringing one
//! back that is not live, or deleting it, takes that holder's turn (`revival`).

use super::Holder;
use anyhow::{Result, anyhow};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// How long a message waits for a holder closing to free its seat (`park`) to leave memory.
const PARK_WAIT: Duration = Duration::from_secs(30);

/// The live holders by id, and the turns of bringing one back.
pub struct Registry<T> {
    pub(crate) live: Mutex<HashMap<String, Arc<T>>>,
    /// A turn per holder someone has or waits for (`revival`).
    turns: Mutex<HashMap<String, Weak<tokio::sync::Mutex<()>>>>,
    /// Told whenever a holder leaves memory (`remove`, `leave`).
    left: tokio::sync::Notify,
}

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Registry {
            live: Mutex::new(HashMap::new()),
            turns: Mutex::new(HashMap::new()),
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

    /// `remove` for `h` itself: one brought back in its place since stays. Says whether `h` was still there.
    pub fn leave(&self, h: &T) -> bool {
        let was_there = {
            let mut live = self.live.lock().unwrap();
            let id = &h.hub().id;
            live.get(id).is_some_and(|held| std::ptr::eq(&**held, h)) && live.remove(id).is_some()
        };
        self.left.notify_waiters();
        was_there
    }

    /// Wait until holder `id` is no longer closing to free its seat (`park`): a session closing
    /// that way is not reused, so the caller opens it anew once it left memory and nothing it
    /// sends goes to the closing session. Woken as it leaves, not by polling; one that has not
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
}

impl<T> Registry<T> {
    /// Wait for the turn to bring holder `id` back, delete it or change it while it is not live, so
    /// two requests for it (two messages sent quickly, a message and a delete) take turns and the
    /// second finds what the first did. Other holders do not wait: one may take long (a chat's
    /// files copied to another volume).
    pub async fn revival(&self, id: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let turn = {
            let mut turns = self.turns.lock().unwrap();
            turns.retain(|_, turn| turn.strong_count() > 0);
            let turn = turns.get(id).and_then(Weak::upgrade).unwrap_or_default();
            turns.insert(id.to_string(), Arc::downgrade(&turn));
            turn
        };
        turn.lock_owned().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two requests for one holder take turns; one for another holder does not wait for them.
    #[tokio::test]
    async fn a_turn_is_one_holders() {
        let held = Registry::<()>::default();
        let first = held.revival("a").await;
        let soon = Duration::from_millis(50);
        assert!(tokio::time::timeout(soon, held.revival("a")).await.is_err(), "its turn is taken");
        assert!(tokio::time::timeout(soon, held.revival("b")).await.is_ok(), "another's is not");
        drop(first);
        assert!(tokio::time::timeout(soon, held.revival("a")).await.is_ok(), "its turn is free again");
        assert_eq!(held.turns.lock().unwrap().len(), 1, "turns nobody has are not kept");
    }
}
