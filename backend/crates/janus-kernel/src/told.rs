//! What happened in a part, told to whoever listens. A part says what happened (`Kernel::tell`
//! with a `Happened`) and names none of the parts that act on it; each of those listens
//! (`Listener`), and the service registers them once at start (`Kernel::listen`). A new reaction
//! is a new listener: neither the part that tells nor the others change. A listener acts at once,
//! in the order registered; long work goes in the background, out of the teller's way, since the
//! teller may hold locks.

use crate::Kernel;
use crate::records::RecordRow;
use janus_model::record::LogOwner;
use janus_model::record::status::RecordStatus;
use janus_model::who::Who;
use std::sync::{Arc, OnceLock, Weak};

/// Something that happened, as a part tells it.
#[derive(Clone, Copy, Debug)]
pub enum Happened<'a> {
    /// Record `id`, a goal run's or a Solo's (`owner`), is now `status`, stored.
    Status { id: &'a str, owner: LogOwner, status: RecordStatus },
    /// Record `row` was deleted, with everything Janus kept for it.
    Gone(&'a RecordRow),
    /// Record `id` shows differently in the lists while its status stays: it was just made, it
    /// got another title (a chat's first message, or none again once that is taken back; a Loop's
    /// name), a goal run was paused or continued, or it left memory after its last event (its
    /// session ended: stopped, closed for a seat, its agent gone).
    Relisted(&'a str),
    /// Chat `id` is goal run `id` from now on (others were brought in): what it logged so far was
    /// rewritten where it named the chat's own directory.
    BecameGoal(&'a str),
    /// A turn of chat `id` ended with `text`, its reply.
    ChatReplied { id: &'a str, text: &'a str },
    /// Chat `id`'s session broke off on `error`.
    ChatBrokeOff { id: &'a str, error: &'a str },
    /// Chat `id` was stopped before it read what waits for it: no turn began whose end would tell of it.
    ChatStopped(&'a str),
    /// Consolidation `id` was undone: what it changed in the project's memory went back.
    ConsolidationUndone(&'a str),
    /// Project `id` was saved, new or changed.
    ProjectSaved(&'a str),
    /// Project `id` was deleted.
    ProjectGone(&'a str),
    /// Preset `was` was deleted: what went to it goes to `people`, the team it was.
    PresetGone { was: &'a Who, people: &'a Who },
    /// Agent `id` was deleted.
    AgentGone(&'a str),
    /// Library item `id` changed or was deleted.
    ItemChanged(&'a str),
    /// A session waits for a seat.
    SeatWanted,
    /// The person chose another time zone.
    TimeZoneChanged,
    /// The person opened Janus again: the Mac slept and stays awake now (`when`). Starting Janus
    /// opens it too, before anyone listens.
    Opened,
}

/// A part that acts on what happened elsewhere. It holds what it acts with itself (the service it
/// belongs to), so the bus knows nothing above it.
// @project-doc docs/architecture/20261116-modules.md#agent_parts
pub trait Listener: Send + Sync {
    fn heard(&self, what: Happened<'_>);
}

/// A listener the bus holds without keeping it alive: a service object that holds the kernel and
/// listens registers itself through this (`weakly`), so the two do not keep each other alive.
pub struct Weakly<T>(Weak<T>);

/// `listener` as the bus holds it, without keeping it alive.
pub fn weakly<T: Listener + 'static>(listener: &Arc<T>) -> Arc<dyn Listener> {
    Arc::new(Weakly(Arc::downgrade(listener)))
}

impl<T: Listener> Listener for Weakly<T> {
    fn heard(&self, what: Happened<'_>) {
        if let Some(listener) = self.0.upgrade() {
            listener.heard(what);
        }
    }
}

/// The listeners, registered once.
#[derive(Default)]
pub(crate) struct Bus(OnceLock<Vec<Arc<dyn Listener>>>);

impl Kernel {
    /// Register every listener, in the order each hears. The service does this once, at start;
    /// what is told before that reaches no one.
    pub fn listen(&self, listeners: Vec<Arc<dyn Listener>>) {
        assert!(self.bus.0.set(listeners).is_ok(), "the listeners are registered once");
    }

    /// Tell every listener what happened.
    pub fn tell(&self, what: Happened<'_>) {
        for listener in self.bus.0.get().into_iter().flatten() {
            listener.heard(what);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::kernel;
    use std::sync::Mutex;

    /// Writes down what it hears, with its name.
    struct Ear(&'static str, Arc<Mutex<Vec<String>>>);

    impl Listener for Ear {
        fn heard(&self, what: Happened<'_>) {
            self.1.lock().unwrap().push(format!("{} {what:?}", self.0));
        }
    }

    /// Every registered listener hears each thing told, in the order registered; before any is
    /// registered, nothing is heard.
    #[test]
    fn registered_listeners_hear_what_happened_in_order() {
        let k = kernel("told");
        let heard = Arc::new(Mutex::new(Vec::new()));
        k.tell(Happened::SeatWanted);
        k.listen(vec![Arc::new(Ear("first", heard.clone())), Arc::new(Ear("second", heard.clone()))]);
        k.tell(Happened::ProjectGone("t1"));
        assert_eq!(*heard.lock().unwrap(), ["first ProjectGone(\"t1\")", "second ProjectGone(\"t1\")"]);
    }

    /// A listener registered weakly hears while it lives and keeps nothing alive.
    #[test]
    fn a_weakly_registered_listener_is_not_kept_alive() {
        let k = kernel("told-weakly");
        let heard = Arc::new(Mutex::new(Vec::new()));
        let ear = Arc::new(Ear("weak", heard.clone()));
        k.listen(vec![weakly(&ear)]);
        k.tell(Happened::SeatWanted);
        drop(ear);
        k.tell(Happened::ProjectGone("t1"));
        assert_eq!(*heard.lock().unwrap(), ["weak SeatWanted"]);
    }

    /// The listeners are registered once: a second registration is a mistake in the service.
    #[test]
    #[should_panic(expected = "registered once")]
    fn listeners_are_registered_once() {
        let k = kernel("told-twice");
        k.listen(vec![]);
        k.listen(vec![]);
    }
}
