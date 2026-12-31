//! How the comments the person sent from an artifact's page are coming along, read off the log of the session they
//! went to: its messages name the comments they carry (`user.message`, `data.comments`), and what became of each is
//! what became of its message (`ends`). Nothing of it is kept beside the log.

use crate::ends::{READ, end_since};
use crate::history::{reached_at, taken_back};
use janus_base::lang::Lang;
use janus_library::artifacts::comments::{Carried, Sent, Stage};
use janus_model::dispatch::HandedWhy;
use janus_model::record::RecordKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use serde::Deserialize;
use std::collections::HashMap;

/// The events `heard` reads.
pub(super) fn read() -> Vec<EventKind> {
    READ.into_iter().chain([EventKind::MessageRetracted]).collect()
}

/// Each comment sent from `artifact` and how it is coming along, by `events` (`read`) of a record of `kind`. One in a
/// message the person took back was never sent.
pub(super) fn heard(events: &[Event], kind: RecordKind, artifact: &str) -> HashMap<Sent, Stage> {
    let taken = taken_back(events);
    let mut out = HashMap::new();
    for (i, e) in events.iter().enumerate().filter(|(_, e)| e.kind() == EventKind::UserMessage) {
        let Some(d) = &e.data else { continue };
        let Ok(carried) = Carried::deserialize(&d["comments"]) else { continue };
        if carried.artifact == artifact && !taken.contains(d["id"].as_str().unwrap_or_default()) {
            let stage = stage(events, i, kind);
            out.extend(carried.sent.into_iter().map(|s| (s, stage)));
        }
    }
    out
}

/// How the message at `at` is coming along: its end is the first its session came to after reading it, whatever it
/// was told later, unless it was told to go on from there.
fn stage(events: &[Event], mut at: usize, kind: RecordKind) -> Stage {
    let told = |i: &usize| events[*i].kind() == EventKind::UserMessage;
    let goes_on = |i: usize| events.get(i).and_then(|e| e.data.as_ref()).is_some_and(|d| d["goOn"] == true);
    'told: loop {
        let id = events[at].data.as_ref().and_then(|d| d["id"].as_str()).unwrap_or_default();
        let reached = reached_at(id, &events[at + 1..]).map(|i| events[at + 1 + i].seq);
        for next in (at + 1..events.len()).filter(told).chain([events.len()]) {
            let Some(end) = end_since(&events[..next], Some(at), kind, Lang::Zh) else { continue };
            // What broke off before it was read left it waiting.
            if reached.is_some_and(|r| r > end.until) {
                continue;
            }
            if goes_on(next) {
                at = next;
                continue 'told;
            }
            return match end.why {
                HandedWhy::Done | HandedWhy::Asked => Stage::Unanswered,
                HandedWhy::Stopped | HandedWhy::Failed | HandedWhy::OutOfQuota => Stage::Failed,
            };
        }
        return if reached.is_some() { Stage::Working } else { Stage::Waiting };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_model::record::log::{Ev, ev};
    use janus_model::record::status::{AfterRestart, RecordFailure};
    use janus_model::record::{Actor, LogOwner, SoloKind};
    use janus_model::session::status::{MemberStatus, StatusNote};
    use serde_json::{Value, json};

    const ARTIFACT: &str = "a0123456789abcdef";

    fn sent(id: &str, entry: u32) -> Ev {
        let comments = json!({ "artifact": ARTIFACT, "sent": [{ "entry": entry, "edits": 0 }] });
        said(id, json!({ "comments": comments }))
    }

    fn said(id: &str, more: Value) -> Ev {
        let mut d = json!({ "id": id });
        d.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        ev(EventKind::UserMessage, Actor::User, "").to(Actor::Lead).data(d)
    }

    fn routed(id: &str, how: &str) -> Ev {
        ev(EventKind::MessageRouted, Actor::Janus, "").to(Actor::Lead).data(json!({ "id": id, "delivery": how }))
    }

    fn delivered(id: &str) -> Ev {
        ev(EventKind::MessageDelivered, Actor::Janus, "").to(Actor::Lead).data(json!({ "ids": [id] }))
    }

    fn over() -> Ev {
        crate::status_ev("lead", MemberStatus::WaitingForInput, StatusNote::TurnOver, 0)
    }

    fn stages(evs: Vec<Ev>, kind: RecordKind) -> HashMap<u32, Stage> {
        let stored = evs.into_iter().enumerate();
        let log: Vec<_> =
            stored.map(|(i, e)| Event { seq: i as i64 + 1, ..e.into_event("r", LogOwner::Solo) }).collect();
        heard(&log, kind, ARTIFACT).into_iter().map(|(s, stage)| (s.entry, stage)).collect()
    }

    fn stage_of(evs: Vec<Ev>) -> Stage {
        stages(evs, RecordKind::Solo(SoloKind::Chat))[&1]
    }

    /// It waits until its session reads it, is worked on until that turn is over, and then went unanswered: also when
    /// the turn before it ends meanwhile, and whatever is said after.
    #[test]
    fn a_comment_waits_then_is_worked_on_then_goes_unanswered() {
        assert_eq!(stage_of(vec![sent("m", 1)]), Stage::Waiting);
        assert_eq!(stage_of(vec![sent("m", 1), routed("m", "queued"), over()]), Stage::Waiting);
        let read = || vec![sent("m", 1), routed("m", "queued"), over(), delivered("m")];
        assert_eq!(stage_of(read()), Stage::Working);
        assert_eq!(stage_of(vec![sent("m", 1), routed("m", "steer")]), Stage::Working);
        let done = || read().into_iter().chain([over()]);
        assert_eq!(stage_of(done().collect()), Stage::Unanswered);
        let later =
            done().chain([said("x", json!({})), routed("x", "prompt"), RecordFailure::SessionEnded.event("断了")]);
        assert_eq!(stage_of(later.collect()), Stage::Unanswered, "a later turn that broke off is not its own");
    }

    /// Stopped or broken off is a failure, one that goes on from there is worked on again, and a message taken back
    /// was never sent; another artifact's comments are not this one's.
    #[test]
    fn a_comment_whose_turn_broke_off_failed() {
        let read = || vec![sent("m", 1), routed("m", "prompt")];
        let stop = ev(EventKind::SessionInterrupted, Actor::User, "").to(Actor::Lead);
        assert_eq!(stage_of(read().into_iter().chain([stop, over()]).collect()), Stage::Failed);
        let restart = || ev(EventKind::RunInterrupted, Actor::Janus, "").data(json!({ "after": AfterRestart::Person }));
        let broke = || read().into_iter().chain([restart()]);
        assert_eq!(stage_of(broke().collect()), Stage::Failed);
        let again = || broke().chain([said("g", json!({ "goOn": true })), delivered("g")]);
        assert_eq!(stage_of(again().collect()), Stage::Working);
        assert_eq!(stage_of(again().chain([over()]).collect()), Stage::Unanswered);
        // Not read before the restart: it waits, and is worked on once its session is back.
        let waited = || vec![sent("m", 1), restart()];
        assert_eq!(stage_of(waited()), Stage::Failed);
        assert_eq!(stage_of(waited().into_iter().chain([delivered("m")]).collect()), Stage::Working);

        let back = ev(EventKind::MessageRetracted, Actor::User, "").data(json!({ "id": "m" }));
        let chat = RecordKind::Solo(SoloKind::Chat);
        assert!(stages(read().into_iter().chain([back]).collect(), chat).is_empty());
        let other = said("o", json!({ "comments": { "artifact": "a1", "sent": [{ "entry": 1, "edits": 0 }] } }));
        assert!(stages(vec![other], chat).is_empty());
    }

    /// A goal's lead rests while its goal goes on: a comment is over with the delivery.
    #[test]
    fn a_comment_to_a_goals_lead_is_over_with_its_delivery() {
        let read = || vec![sent("m", 1), routed("m", "steer"), over()];
        assert_eq!(stages(read(), RecordKind::Goal)[&1], Stage::Working);
        let done = ev(EventKind::RunDelivered, Actor::Janus, "").data(json!({}));
        assert_eq!(stages(read().into_iter().chain([done]).collect(), RecordKind::Goal)[&1], Stage::Unanswered);
    }
}
