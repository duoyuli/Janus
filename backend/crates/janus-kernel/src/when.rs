//! When what Janus does on its own is due, over a restart and a Mac that slept: the one rule every
//! part goes by. Each thing has the time it should be done at (its slot) and is done once for it.
//! Janus closed at that time, or the try failed or was cut off: it is made up once, the next time
//! the person opens Janus, and then waits for its next slot. The Mac waking from sleep is opening
//! Janus too.
//!
//! What was done and tried is on record (`Try`), so opening Janus again and again neither starts
//! the interval over nor makes the same thing up twice. What the person does by hand is not a try.

use crate::Kernel;
use crate::told::Happened;
use janus_base::util::now_ms;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A clock that runs through sleep ahead of one that does not by more than this: the Mac slept.
const SLEPT_MS: i64 = 60_000;
/// How long the Mac stays awake before that counts as opening Janus: it wakes for a moment many
/// times a night, and its network takes a few seconds to come back.
const SETTLES_AFTER: Duration = Duration::from_secs(60);
/// How often the two clocks are compared (`Kernel::watch_sleep`).
pub const LOOK_EVERY: Duration = Duration::from_secs(15);

/// One try at what was due at `slot`, begun at `at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Try {
    pub slot: i64,
    pub at: i64,
    /// It made up for its slot, missed or tried before: there is no other for it.
    pub made_up: bool,
}

/// When the person last opened Janus: it started, or the Mac woke and stayed awake.
pub struct Opening(Mutex<Clocks>);

struct Clocks {
    opened_at: i64,
    /// The wall clock and the one that stops in sleep, as last seen.
    seen: (i64, Instant),
    /// Since when it is awake again, until that counts as opened.
    woke: Option<Instant>,
}

/// Whether the computer slept between two looks at the clocks (`Clocks::seen`).
pub fn slept(was: (i64, Instant), now: (i64, Instant)) -> bool {
    let ran = now.1.saturating_duration_since(was.1).as_millis() as i64;
    now.0 - was.0 - ran > SLEPT_MS
}

impl Default for Opening {
    fn default() -> Opening {
        let now = now_ms();
        Opening(Mutex::new(Clocks { opened_at: now, seen: (now, Instant::now()), woke: None }))
    }
}

impl Clocks {
    /// The clocks read `wall` and `awake`: whether the Mac slept since they were last seen.
    fn look(&mut self, wall: i64, awake: Instant) -> bool {
        let slept = slept(std::mem::replace(&mut self.seen, (wall, awake)), (wall, awake));
        if slept {
            self.woke = Some(awake);
        }
        slept
    }

    /// Whether it has been awake long enough by `awake` to count as opened, which it says once.
    fn settled(&mut self, awake: Instant) -> bool {
        let settled = self.woke.is_some_and(|woke| awake.saturating_duration_since(woke) >= SETTLES_AFTER);
        if settled {
            self.woke = None;
        }
        settled
    }

    /// `Kernel::up_since`, at `now`.
    fn up_since(&self, now: i64) -> i64 {
        if self.woke.is_some() { now } else { self.opened_at }
    }
}

impl Opening {
    /// When Janus was last opened (ms).
    pub fn at(&self) -> i64 {
        self.0.lock().unwrap().opened_at
    }

    /// Janus was opened `ms` earlier than it was (`testkit::time_passes`).
    pub(crate) fn opened_earlier(&self, ms: i64) {
        self.0.lock().unwrap().opened_at -= ms;
    }

    /// Whether `t`, which came to nothing, is made up for now: Janus was opened since, and it made
    /// up for nothing itself.
    pub fn makes_up(&self, t: &Try) -> bool {
        makes_up(t, self.at())
    }

    /// `due` as Janus was last opened, now: the try to begin.
    pub fn due(&self, slot: i64, done: Option<i64>, tried: Option<&Try>) -> Option<Try> {
        due(slot, done, tried, self.at(), now_ms())
    }

    /// Whether what is to be done at `slot` would begin if Janus were opened now: what the person
    /// is told of what came to nothing.
    pub fn would_be_due(&self, slot: i64, done: Option<i64>, tried: Option<&Try>) -> bool {
        let now = now_ms();
        due(slot, done, tried, now + 1, now).is_some()
    }

    /// `t` as it begins now, having waited for its place: missed when Janus was opened after its
    /// slot, it makes up for that, and there is no other.
    pub fn begins(&self, t: Try) -> Try {
        Try { at: now_ms(), made_up: t.made_up || t.slot < self.at(), ..t }
    }

    /// `slot_every` as Janus was last opened.
    pub fn slot_every(&self, every: i64, done: Option<i64>, tried: Option<&Try>) -> Option<i64> {
        slot_every(every, done, tried, self.at())
    }
}

fn makes_up(t: &Try, opened_at: i64) -> bool {
    !t.made_up && t.at < opened_at
}

/// The try to begin `now` for what is to be done at `slot`, when it is due: it was `done` last at
/// that time, `tried` is its latest try, done or not, and Janus was last opened at `opened_at`.
// @project-doc docs/domains/20261222-on_its_own.md#made_up_once
fn due(slot: i64, done: Option<i64>, tried: Option<&Try>, opened_at: i64, now: i64) -> Option<Try> {
    if slot > now || done.is_some_and(|at| at >= slot) {
        return None;
    }
    let made_up = match tried.filter(|t| t.slot == slot) {
        Some(t) if !makes_up(t, opened_at) => return None,
        Some(_) => true,
        None => slot < opened_at,
    };
    Some(Try { slot, at: now, made_up })
}

/// The slot of what is done `every` ms: that of a try that came to nothing while it is still made
/// up for, else `every` after it was last done or tried; none before either, when it is due at once.
fn slot_every(every: i64, done: Option<i64>, tried: Option<&Try>, opened_at: i64) -> Option<i64> {
    let failed = tried.filter(|t| done.is_none_or(|at| at < t.at));
    match failed.filter(|t| makes_up(t, opened_at)) {
        Some(t) => Some(t.slot),
        None => done.max(tried.map(|t| t.at)).map(|at| at + every),
    }
}

impl Kernel {
    /// Compare the clocks (every `LOOK_EVERY`): what Janus does on its own waits from when the Mac
    /// wakes until it has stayed awake a while, which counts as opening Janus.
    pub fn watch_sleep(&self) {
        self.look_at_clocks();
        let settled = self.opening.0.lock().unwrap().settled(Instant::now());
        if settled {
            self.opened();
        }
    }

    /// Hold what Janus does on its own if the Mac just woke: asked before each is put in line too,
    /// as a job of the minute may come before the next look at the clocks.
    fn look_at_clocks(&self) {
        let slept = self.opening.0.lock().unwrap().look(now_ms(), Instant::now());
        if slept {
            self.auto.hold(true);
        }
    }

    /// Since when Janus runs on a Mac that is awake: now, until one that just woke has stayed awake a
    /// while. What is to last before the person hears of it lasts from here at the earliest.
    pub fn up_since(&self) -> i64 {
        self.look_at_clocks();
        self.opening.0.lock().unwrap().up_since(now_ms())
    }

    /// The person opened Janus now: what came to nothing before may be made up for, and every part
    /// hears of it (`Happened::Opened`).
    pub fn opened(&self) {
        self.opening.0.lock().unwrap().opened_at = now_ms();
        self.auto.hold(false);
        self.tell(Happened::Opened);
    }

    /// Put `work` in the line of what Janus does on its own (`Auto::queue`).
    pub fn queue_auto(&self, work: crate::auto::Work) -> Option<crate::auto::Waiting> {
        self.look_at_clocks();
        self.auto.queue(work)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3_600_000;
    const ON_TIME: Option<bool> = Some(false);
    const MADE_UP: Option<bool> = Some(true);

    /// Whether it is due, and whether that makes it up.
    fn due(slot: i64, done: Option<i64>, tried: Option<&Try>, opened_at: i64, now: i64) -> Option<bool> {
        super::due(slot, done, tried, opened_at, now).map(|t| {
            assert_eq!((t.slot, t.at), (slot, now));
            t.made_up
        })
    }

    /// Done at its time once; missed, made up for once Janus opens; and not again after it was
    /// done, however often Janus opens.
    #[test]
    fn what_is_missed_is_made_up_once() {
        let slot = 9 * HOUR;
        assert_eq!(due(slot, None, None, 8 * HOUR, slot - 1), None, "not yet");
        assert_eq!(due(slot, None, None, 8 * HOUR, slot), ON_TIME);
        assert_eq!(due(slot, None, None, 10 * HOUR, 10 * HOUR), MADE_UP, "opened after it");
        assert_eq!(due(slot, Some(slot + 5), None, 10 * HOUR, 10 * HOUR), None, "done");
        assert_eq!(due(slot, Some(slot - HOUR), None, 8 * HOUR, slot), ON_TIME, "the one before was");
    }

    /// Failed, it waits for Janus to open again, and is tried only once more: opening it a third
    /// time does nothing until the next slot.
    #[test]
    fn what_failed_is_tried_once_more_when_janus_opens() {
        let slot = 9 * HOUR;
        let first = Try { slot, at: slot + 1, made_up: false };
        assert_eq!(due(slot, None, Some(&first), 8 * HOUR, slot + HOUR), None, "Janus was not opened since");
        assert_eq!(due(slot, None, Some(&first), 10 * HOUR, 10 * HOUR), MADE_UP);
        let second = Try { slot, at: 10 * HOUR, made_up: true };
        assert_eq!(due(slot, None, Some(&second), 11 * HOUR, 11 * HOUR), None, "made up for already");
        let next = slot + 24 * HOUR;
        assert_eq!(due(next, None, Some(&second), 11 * HOUR, next), ON_TIME);
    }

    /// By an interval, it counts from the last time it was done or tried, not from when Janus
    /// opened; a failed try is due again at once after Janus opens, once.
    #[test]
    fn an_interval_goes_on_over_a_restart() {
        let every = HOUR;
        assert_eq!(slot_every(every, None, None, 0), None, "never done: at once");
        assert_eq!(slot_every(every, Some(5 * HOUR), None, 6 * HOUR), Some(6 * HOUR));
        let failed = Try { slot: 6 * HOUR, at: 6 * HOUR + 1, made_up: false };
        assert_eq!(slot_every(every, Some(5 * HOUR), Some(&failed), HOUR), Some(7 * HOUR + 1));
        assert_eq!(slot_every(every, Some(5 * HOUR), Some(&failed), 7 * HOUR), Some(6 * HOUR), "made up for");
        let made_up = Try { slot: 6 * HOUR, at: 7 * HOUR, made_up: true };
        assert_eq!(slot_every(every, Some(5 * HOUR), Some(&made_up), 7 * HOUR + 5), Some(8 * HOUR));
        assert_eq!(slot_every(every, Some(7 * HOUR), Some(&failed), 7 * HOUR + 5), Some(8 * HOUR), "done since");
    }

    /// The wall clock running ahead of the one that stops in sleep is a sleep; it counts as opened
    /// once the Mac stayed awake a minute, starting over if it sleeps again.
    #[test]
    fn a_mac_that_slept_and_stayed_awake_opened_janus() {
        let start = Instant::now();
        let after = |secs: u64| start + Duration::from_secs(secs);
        let mut c = Clocks { opened_at: 0, seen: (0, start), woke: None };
        assert!(!c.look(15_000, after(15)) && !c.settled(after(15)), "awake all along");
        assert_eq!(c.up_since(15_000), 0);
        assert!(c.look(HOUR, after(20)), "it slept");
        assert_eq!(c.up_since(HOUR), HOUR, "up again from now on");
        assert!(!c.look(HOUR + 15_000, after(35)) && !c.settled(after(35)), "awake for a moment");
        assert!(c.look(2 * HOUR, after(40)), "asleep again");
        assert!(!c.settled(after(90)));
        assert!(c.settled(after(100)));
        assert!(!c.settled(after(200)), "once");
    }

    /// Opening Janus again lets go what was held and tells every part.
    #[tokio::test]
    async fn opening_starts_what_waited() {
        let k = crate::testkit::kernel("opening");
        let before = k.opening.at();
        k.auto.hold(true);
        let waiting = k.queue_auto(crate::auto::Work::Brief).unwrap();
        assert!(k.auto.doing().is_empty());
        k.opened();
        assert!(waiting.turn().await.is_some());
        assert!(k.opening.at() >= before);
    }
}
