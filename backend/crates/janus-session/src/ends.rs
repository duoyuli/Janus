//! Where a record stands with what it was told, read off its own log: whether it has come to an end since
//! a message there, and what that end is: for whoever dispatched it (`end_of`), and for the comments the
//! person sent from an artifact's page (`end_since`).

use crate::history::reached_at;
use crate::messages::HandedBy;
use janus_base::lang::Lang;
use janus_base::problem::agent::out_of_quota;
use janus_model::dispatch::HandedWhy;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::record::quota::RanOut;
use janus_model::record::status::{AfterRestart, RecordFailure};
use janus_model::record::{Actor, RecordKind};
use janus_model::run::event_data::LeadNext;
use janus_model::run::merge::delivery_text;
use janus_model::session::status::{MemberStatus, StatusNote};
use serde::Deserialize;
use serde_json::Value;

/// The events an end is read off (`end_of`).
pub const READ: [EventKind; 16] = [
    EventKind::UserMessage,
    EventKind::MessageRouted,
    EventKind::MessageDelivered,
    EventKind::MemberMessage,
    EventKind::MemberStatus,
    EventKind::SessionInterrupted,
    EventKind::RunDelivered,
    EventKind::RunFailed,
    EventKind::LeadFailed,
    EventKind::RunCancelled,
    EventKind::RunRoundStopped,
    EventKind::RunInterrupted,
    EventKind::RunPaused,
    EventKind::RunResumed,
    EventKind::QuotaRanOut,
    EventKind::QuotaSettled,
];

/// How a piece of work ended.
#[derive(Debug, PartialEq)]
pub struct End {
    pub why: HandedWhy,
    /// Where in its log.
    pub until: i64,
    /// Its own words: the reply, the delivery, or why it broke off.
    pub said: String,
}

/// Where in `events` (`READ`) what whoever dispatched it last said there is.
pub fn last_told(events: &[Event]) -> Option<usize> {
    let theirs = |e: &Event| e.data.as_ref().is_some_and(|d| HandedBy::of(d).is_some());
    events.iter().rposition(|e| e.kind() == EventKind::UserMessage && e.actor() == Actor::Janus && theirs(e))
}

/// Whether, after `e`, a goal's report waits to be delivered, which it did (`waits`) or not before.
fn report_waits(waits: bool, e: &Event) -> bool {
    match e.kind() {
        EventKind::RunDelivered | EventKind::RunRoundStopped => false,
        EventKind::MemberStatus if e.in_lead_session() => {
            waits || e.data.as_ref().is_some_and(|d| d["note"] == StatusNote::ReportReady.as_str())
        }
        _ => waits,
    }
}

/// The end record of `kind` with `events` (`READ`) has come to since they last said something there; `None`
/// while it is at work, or has yet to read that. A goal run was told its goal when it was made.
pub fn end_of(events: &[Event], kind: RecordKind, l: Lang) -> Option<End> {
    end_since(events, last_told(events), kind, l)
}

/// The end record of `kind` with `events` (`READ`) has come to since the message at `asked` there, or since it
/// was made; `None` while it is at work, or has yet to read that message.
pub fn end_since(events: &[Event], asked: Option<usize>, kind: RecordKind, l: Lang) -> Option<End> {
    let later = &events[asked.map_or(0, |i| i + 1)..];
    let id = asked.and_then(|i| events[i].data.as_ref()?["id"].as_str());
    // Until it is read, a turn that ends or a delivery is of what came before.
    let read = match id {
        Some(id) => reached_at(id, later).unwrap_or(usize::MAX),
        None => 0,
    };
    let goal = kind == RecordKind::Goal;
    let before = &events[..events.len() - later.len()];
    let mut delivered = before.iter().any(|e| e.kind() == EventKind::RunDelivered);
    // A report of the lead's waits for what comes before it (a critique, its collaborators): until the
    // delivery, what it says in between is no end.
    let mut reported = before.iter().fold(false, report_waits);
    let mut end: Option<End> = None;
    let mut said = String::new();
    let mut stopped = false;
    let null = Value::Null;
    for (i, e) in later.iter().enumerate() {
        let d = e.data.as_ref().unwrap_or(&null);
        let text = |k: &str| d[k].as_str().unwrap_or_default().to_string();
        let ended = |why, said| Some(End { why, until: e.seq, said });
        reported = report_waits(reported, e);
        match e.kind() {
            EventKind::MemberMessage if e.in_lead_session() => said = text("text"),
            EventKind::SessionInterrupted if e.in_lead_session() && d["unread"] == true => {
                end = ended(HandedWhy::Stopped, String::new());
            }
            EventKind::SessionInterrupted if e.in_lead_session() => stopped = i >= read,
            // Its turn is over with nothing waiting for it; before a goal is delivered that is no end.
            EventKind::MemberStatus
                if i >= read
                    && e.in_lead_session()
                    && d["status"] == MemberStatus::WaitingForInput.as_str()
                    && d["note"] == StatusNote::TurnOver.as_str()
                    && (!goal || delivered && (stopped || !reported)) =>
            {
                let why = if stopped { HandedWhy::Stopped } else { HandedWhy::Done };
                stopped = false;
                end = ended(why, said.clone());
            }
            EventKind::RunDelivered => {
                delivered = true;
                if i >= read {
                    end = ended(HandedWhy::Done, delivery_text(d));
                }
            }
            EventKind::RunCancelled | EventKind::RunRoundStopped => end = ended(HandedWhy::Stopped, String::new()),
            // Its agent exited between turns: what it did, or the stop, stands.
            EventKind::RunFailed
                if !goal && end.as_ref().is_some_and(|x| matches!(x.why, HandedWhy::Done | HandedWhy::Stopped)) => {}
            // What it waits for comes right after; they are one end.
            EventKind::RunFailed if out_of_quota(&text("error")) => {
                end = ended(HandedWhy::OutOfQuota, text("error"));
            }
            EventKind::RunFailed => end = ended(HandedWhy::Failed, RecordFailure::of(d).text(l, &text("error"))),
            // In a goal still pursued, it goes back to it or the run fails.
            EventKind::LeadFailed if LeadNext::of(d) == Some(LeadNext::Person) => {
                end = ended(HandedWhy::Failed, janus_model::record::said::said(e, l));
            }
            // Again after the delivery, with the wait for it still open: that is said this way alone.
            EventKind::LeadFailed
                if delivered
                    && LeadNext::of(d) == Some(LeadNext::Quota)
                    && end.as_ref().is_none_or(|x| x.why != HandedWhy::OutOfQuota) =>
            {
                end = ended(HandedWhy::OutOfQuota, text("error"));
            }
            EventKind::QuotaRanOut if end.as_ref().is_none_or(|x| x.why != HandedWhy::OutOfQuota) => {
                let out = RanOut::deserialize(d).map(|o| o.text(l)).unwrap_or_default();
                end = ended(HandedWhy::OutOfQuota, out);
            }
            EventKind::QuotaSettled | EventKind::RunResumed => end = None,
            EventKind::RunPaused if e.actor() == Actor::Janus => end = ended(HandedWhy::Failed, text("error")),
            // One that goes on by itself did not end, nor one the person paused.
            EventKind::RunInterrupted if end.is_none() => match AfterRestart::of(d) {
                Some(AfterRestart::GoesOn | AfterRestart::Paused) => {}
                _ => {
                    let why = AfterRestart::said(d, l);
                    end = ended(HandedWhy::Failed, why.unwrap_or_else(|| AfterRestart::Person.text(l, &text("error"))));
                }
            },
            _ => {}
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_model::record::log::{Ev, ev};
    use janus_model::record::{LogOwner, SoloKind};
    use serde_json::json;

    const CHAT: RecordKind = RecordKind::Solo(SoloKind::Chat);

    fn log(evs: Vec<Ev>) -> Vec<Event> {
        let stored = evs.into_iter().enumerate();
        stored.map(|(i, e)| Event { seq: i as i64 + 1, ..e.into_event("r", LogOwner::Solo) }).collect()
    }

    fn told(id: &str) -> Ev {
        ev(EventKind::UserMessage, Actor::Janus, "").to(Actor::Lead).data(json!({ "id": id, "by": "chat" }))
    }

    fn read(id: &str) -> Ev {
        ev(EventKind::MessageDelivered, Actor::Janus, "").to(Actor::Lead).data(json!({ "ids": [id] }))
    }

    fn reply(text: &str) -> Ev {
        ev(EventKind::MemberMessage, Actor::Lead, "").data(json!({ "text": text }))
    }

    fn over() -> Ev {
        crate::status_ev("lead", MemberStatus::WaitingForInput, StatusNote::TurnOver, 0)
    }

    fn end(evs: Vec<Ev>, kind: RecordKind) -> Option<(HandedWhy, i64, String)> {
        end_of(&log(evs), kind, Lang::Zh).map(|e| (e.why, e.until, e.said))
    }

    /// The end of the turn that read it is its end, not that of the turn before, however late that comes.
    #[test]
    fn a_turn_that_ends_before_it_reads_the_message_is_of_what_came_before() {
        assert_eq!(end(vec![told("a"), read("a"), reply("好了")], CHAT), None, "still in its turn");
        let done = || vec![told("a"), read("a"), reply("好了"), over()];
        assert_eq!(end(done(), CHAT), Some((HandedWhy::Done, 4, "好了".into())));
        let more = || done().into_iter().chain([told("b"), reply("先前的"), over()]);
        assert_eq!(end(more().collect(), CHAT), None);
        let read = more().chain([read("b"), reply("也好了"), over()]).collect();
        assert_eq!(end(read, CHAT), Some((HandedWhy::Done, 10, "也好了".into())));
    }

    /// Out of quota is one end, though two events say it, and none once it goes on; stopped by the
    /// person is one with whatever it had said; broken off by a restart is one only when it had not
    /// answered.
    #[test]
    fn each_other_end_is_told_from_the_rest() {
        let begun = || vec![told("a"), read("a"), reply("在改")];
        let with = |more: Vec<Ev>| begun().into_iter().chain(more).collect::<Vec<_>>();
        let failed = |error: &str| RecordFailure::SessionEnded.event(error);
        let out = || ev(EventKind::QuotaRanOut, Actor::Janus, "").data(json!({}));
        let quota = "You've hit your usage limit";
        let (why, until, _) = end(with(vec![failed(quota), out()]), CHAT).unwrap();
        assert_eq!((why, until), (HandedWhy::OutOfQuota, 4));
        let settled = ev(EventKind::QuotaSettled, Actor::User, "").data(json!({}));
        assert_eq!(end(with(vec![failed(quota), out(), settled]), CHAT), None);
        assert_eq!(end(with(vec![failed("进程退出了")]), CHAT).unwrap().0, HandedWhy::Failed);

        let stop = ev(EventKind::SessionInterrupted, Actor::User, "").to(Actor::Lead);
        assert_eq!(end(with(vec![stop, over()]), CHAT).unwrap().0, HandedWhy::Stopped);
        let restart = || ev(EventKind::RunInterrupted, Actor::Janus, "").data(json!({ "after": AfterRestart::Person }));
        assert_eq!(end(with(vec![restart()]), CHAT).unwrap().0, HandedWhy::Failed);
        assert_eq!(end(with(vec![over(), restart()]), CHAT).unwrap().0, HandedWhy::Done);
        assert_eq!(end(with(vec![over(), failed("进程退出了")]), CHAT).unwrap().0, HandedWhy::Done);

        // Stopped before it read it: that is the end, whatever turn was going on, until it is told more.
        let unread =
            || ev(EventKind::SessionInterrupted, Actor::User, "").to(Actor::Lead).data(json!({ "unread": true }));
        let early = || vec![told("a"), unread(), over()];
        assert_eq!(end(early(), CHAT), Some((HandedWhy::Stopped, 2, String::new())));
        assert_eq!(end(early().into_iter().chain([told("b")]).collect(), CHAT), None);
    }

    /// A goal's lead rests many times before its delivery, which is the end; after it, a turn that
    /// answers the chat without delivering again is.
    #[test]
    fn a_goal_ends_with_its_delivery_then_with_each_answer() {
        let delivered = || ev(EventKind::RunDelivered, Actor::Janus, "").data(json!({ "headline": "做好了" }));
        assert_eq!(end(vec![reply("拆好了"), over()], RecordKind::Goal), None);
        let done = || vec![reply("拆好了"), over(), delivered()];
        assert_eq!(end(done(), RecordKind::Goal), Some((HandedWhy::Done, 3, "做好了".into())));
        let asked = || done().into_iter().chain([told("a"), read("a"), reply("测试在 CI 里")]);
        assert_eq!(end(asked().collect(), RecordKind::Goal), None);
        let answered = asked().chain([over()]).collect();
        assert_eq!(end(answered, RecordKind::Goal), Some((HandedWhy::Done, 7, "测试在 CI 里".into())));
    }

    /// A turn after the delivery that breaks off ends it, until it is told more; a goal still pursued goes on
    /// or fails as a run.
    #[test]
    fn a_turn_that_breaks_off_after_the_delivery_is_an_end() {
        let broke =
            |next: LeadNext| ev(EventKind::LeadFailed, Actor::Janus, "").data(json!({ "error": "断了", "next": next }));
        assert_eq!(end(vec![reply("拆好了"), broke(LeadNext::Reopen)], RecordKind::Goal), None);
        let delivered = ev(EventKind::RunDelivered, Actor::Janus, "").data(json!({ "headline": "做好了" }));
        let cut = || vec![told("a"), read("a"), reply("在合并"), broke(LeadNext::Person)];
        let done: Vec<_> = [delivered].into_iter().chain(cut()).collect();
        let (why, until, said) = end(done, RecordKind::Goal).unwrap();
        assert_eq!((why, until), (HandedWhy::Failed, 5));
        assert!(said.contains("断了") && said.contains("再发一条消息"), "{said}");
        assert_eq!(end(cut().into_iter().chain([told("b")]).collect(), RecordKind::Goal), None);

        // Out of quota, that is one end however often it is said, and one again once more is asked for.
        let out = || ev(EventKind::QuotaRanOut, Actor::Janus, "").data(json!({}));
        let done = || ev(EventKind::RunDelivered, Actor::Janus, "").data(json!({}));
        let first = || vec![done(), told("a"), read("a"), out(), broke(LeadNext::Quota)];
        let (why, until, _) = end(first(), RecordKind::Goal).unwrap();
        assert_eq!((why, until), (HandedWhy::OutOfQuota, 4));
        let again = first().into_iter().chain([told("b"), read("b"), broke(LeadNext::Quota)]).collect();
        let (why, until, _) = end(again, RecordKind::Goal).unwrap();
        assert_eq!((why, until), (HandedWhy::OutOfQuota, 8));
        let pursued = vec![told("a"), read("a"), broke(LeadNext::Quota)];
        assert_eq!(end(pursued, RecordKind::Goal), None, "before it, the wait alone says so");

        let data = json!({ "next": LeadNext::Person, "after": AfterRestart::Person });
        let restarted = ev(EventKind::LeadFailed, Actor::Janus, "").data(data);
        let (why, _, said) = end(vec![told("a"), read("a"), restarted], RecordKind::Goal).unwrap();
        assert!(why == HandedWhy::Failed && said.contains("重启"), "{said}");
    }

    /// With its report left to a critique, a turn of the lead's in between is no end, whoever it answers; the
    /// delivery is, or the stop of that round. The next round is judged anew.
    #[test]
    fn a_word_while_the_report_waits_for_a_critique_is_no_end() {
        let delivered =
            |headline: &str| ev(EventKind::RunDelivered, Actor::Janus, "").data(json!({ "headline": headline }));
        let ready = || crate::status_ev("lead", MemberStatus::WaitingForInput, StatusNote::ReportReady, 0);
        let waits = || vec![delivered("做好了"), told("a"), read("a"), reply("补好了"), ready()];
        let word = || waits().into_iter().chain([reply("在等挑错"), over()]);
        assert_eq!(end(word().collect(), RecordKind::Goal), None);
        // The chat asked something meanwhile, and the round goes on from before that.
        let asked = || word().chain([told("b"), read("b"), reply("还没有结果"), over()]);
        assert_eq!(end(asked().collect(), RecordKind::Goal), None);
        let done = || asked().chain([delivered("补好了")]);
        assert_eq!(end(done().collect(), RecordKind::Goal), Some((HandedWhy::Done, 12, "补好了".into())));
        let answered = || vec![told("c"), read("c"), reply("在 CI 里"), over()];
        let after = done().chain(answered()).collect();
        assert_eq!(end(after, RecordKind::Goal), Some((HandedWhy::Done, 16, "在 CI 里".into())));
        let stopped = ev(EventKind::RunRoundStopped, Actor::User, "");
        let after = word().chain([stopped]).chain(answered()).collect();
        assert_eq!(end(after, RecordKind::Goal), Some((HandedWhy::Done, 12, "在 CI 里".into())));
    }
}
