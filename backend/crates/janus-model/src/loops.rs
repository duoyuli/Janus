//! What the other parts see of a project's Loops (`janus_ports::SoloStarts::loops`): enough to name
//! one, find its project and say whether it sleeps; and why a Loop wakes, which its record says and
//! the views word.

use janus_base::lang::Lang;
use janus_base::wire_enum;

/// A Loop as another part sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopGlance {
    pub id: String,
    pub project: String,
    /// The Solo its session is.
    pub solo: String,
    /// What it is called: the name the person gave it, or the first line of its prompt.
    pub title: String,
    /// Whether the person paused its clock.
    pub paused: bool,
    /// Whether its session is at work on a wake now.
    pub awake: bool,
    /// When it wakes next by itself (ms); `None` while it only wakes when called.
    pub next: Option<i64>,
}

wire_enum! {
    /// Why a Loop woke (`loop.woke`, `data.reason`).
    pub enum WakeReason {
        /// Its schedule came round.
        Timer = "timer",
        /// The time it asked for with `next_wake` came round.
        Chosen = "self",
        /// The person asked it to wake now.
        Manual = "manual",
        /// The person answered its question.
        Answer = "answer",
        /// A run it dispatched ended (delivered, failed, cancelled), or a chat it opened replied.
        Dispatch = "dispatch",
    }
}

wire_enum! {
    /// How what a Loop handed to a chat came out (`loop.dispatch_ended`, `data.end`).
    pub enum ChatEnd {
        /// The chat's turn ended with a reply.
        Replied = "replied",
        /// Its session broke off.
        Failed = "failed",
        /// The person stopped the turn, or the chat.
        Stopped = "stopped",
    }
}

impl WakeReason {
    /// Whether the person woke it (asked, answered), not its clock or its runs: it then wakes even
    /// while paused, and waits for a seat as the person.
    pub fn by_person(self) -> bool {
        match self {
            WakeReason::Manual | WakeReason::Answer => true,
            WakeReason::Timer | WakeReason::Chosen | WakeReason::Dispatch => false,
        }
    }

    /// One wake for two that came while it was awake or in line: the person's goes before the rest,
    /// so a timer that comes after an answer does not leave a paused Loop asleep; what came back
    /// before its clock's, so a schedule changed meanwhile takes only the time with it; otherwise
    /// the first.
    pub fn merge(pending: Option<WakeReason>, new: WakeReason) -> WakeReason {
        let rank = |r: WakeReason| (r.by_person(), r == WakeReason::Dispatch);
        pending.filter(|&first| rank(first) >= rank(new)).unwrap_or(new)
    }

    /// Why it woke, in words.
    pub fn words(self, lang: Lang) -> &'static str {
        match self {
            WakeReason::Timer => lang.pick("按时间表", "on schedule"),
            WakeReason::Chosen => lang.pick("它约的时间到了", "at the time it asked for"),
            WakeReason::Manual => lang.pick("你让它开工", "you woke it"),
            WakeReason::Answer => lang.pick("你回答了它的问题", "you answered its question"),
            WakeReason::Dispatch => lang.pick("派出的事有了结果", "something it dispatched came to an end"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Wakes that come while it is awake are one: the person's is kept over a timer that comes
    /// after it (a paused Loop would not wake for the timer), the first is kept otherwise.
    #[test]
    fn a_wake_the_person_caused_is_not_lost_behind_a_timer() {
        use WakeReason::*;
        assert_eq!(WakeReason::merge(None, Timer), Timer);
        assert_eq!(WakeReason::merge(Some(Answer), Timer), Answer);
        assert_eq!(WakeReason::merge(Some(Answer), Dispatch), Answer);
        assert_eq!(WakeReason::merge(Some(Timer), Manual), Manual);
        assert_eq!(WakeReason::merge(Some(Manual), Answer), Manual);
        assert_eq!(WakeReason::merge(Some(Chosen), Timer), Chosen);
        assert_eq!(WakeReason::merge(Some(Timer), Dispatch), Dispatch);
        assert_eq!(WakeReason::merge(Some(Dispatch), Timer), Dispatch);
    }
}
