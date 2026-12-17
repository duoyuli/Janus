//! What a holder's log says of its sessions' past, for a session that opens again: what the person
//! and the agent said last (`recent_exchanges`), the messages that never reached their agent
//! (`restore_notes`), the questions the main session handed the person that are still open
//! (`open_lead_questions`), and whether the person held a session when Janus stopped
//! (`held_when_stopped`). The same for a goal run and a Solo.

use super::{HubState, Msg, Note, Sender};
use crate::base::lang::Lang;
use crate::base::text::clip;
use crate::engine::record::Actor;
use crate::engine::record::events::EventKind;
use crate::engine::session::delivery::Delivery;
use crate::store::db::Event;
use serde_json::Value;
use std::collections::HashSet;

/// What the agent of the main session is called in its recent exchanges.
#[derive(Clone, Copy)]
pub(crate) enum Speakers {
    /// It reads its own words.
    You,
    /// The lead of a delivered goal.
    Lead,
}

/// The last twelve things the person and the main session's agent (called `agent`) said, one
/// line each, for a new session that cannot load the old one.
pub(crate) fn recent_exchanges(events: &[Event], speakers: Speakers, lang: Lang) -> String {
    let agent = match speakers {
        Speakers::You => lang.pick("你：", "You: "),
        Speakers::Lead => lang.pick("负责人：", "Lead: "),
    };
    let user = lang.pick("用户：", "User: ");
    // A message still waiting for the agent is not history: it is the prompt the new session gets.
    // One the person took back is not either: they wanted it gone.
    let taken = taken_back(events);
    let waiting = |i: usize, e: &Event| {
        e.kind() == EventKind::UserMessage
            && e.data
                .as_ref()
                .and_then(|d| d["id"].as_str())
                .is_some_and(|id| taken.contains(id) || !reached_agent(id, &events[i + 1..]))
    };
    let mut recent: Vec<String> = events
        .iter()
        .enumerate()
        .rev()
        .filter(|&(i, e)| e.subtask.is_none() && e.attempt.is_none() && !waiting(i, e))
        .filter_map(|(_, e)| match e.kind() {
            EventKind::MemberMessage if !e.text.trim().is_empty() => {
                Some(format!("{agent}{}", clip(e.text.trim(), 500)))
            }
            EventKind::UserMessage if !e.text.trim().is_empty() => Some(format!("{user}{}", clip(e.text.trim(), 500))),
            _ => None,
        })
        .take(12)
        .collect();
    recent.reverse();
    recent.join("\n")
}

/// The ids of the messages the person took back (`message.retracted`).
pub(crate) fn taken_back(events: &[Event]) -> HashSet<&str> {
    events
        .iter()
        .filter(|e| e.kind() == EventKind::MessageRetracted)
        .filter_map(|e| e.data.as_ref().and_then(|d| d["id"].as_str()))
        .collect()
}

/// Whether the person's message `id` reached its agent according to the events after it: joined
/// into a turn (steer / prompt) or delivered with a session. One that did not is still waiting.
pub(crate) fn reached_agent(id: &str, later: &[Event]) -> bool {
    let routed = later
        .iter()
        .rev()
        .find(|x| x.kind() == EventKind::MessageRouted && x.data.as_ref().is_some_and(|x| x["id"] == id));
    let joined = routed.is_some_and(|x| {
        x.data.as_ref().unwrap()["delivery"].as_str().and_then(Delivery::parse).is_some_and(Delivery::reached_turn)
    });
    joined
        || later.iter().any(|x| {
            x.kind() == EventKind::MessageDelivered
                && x.data.as_ref().is_some_and(|x| x["ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v == id)))
        })
}

/// The messages in run `events` that never reached their agent, queued for it again, with the
/// questions they carried that are still open.
pub(crate) fn restore_notes<X>(st: &mut HubState<X>, events: &[Event], lang: Lang) {
    let taken = taken_back(events);
    let open = open_lead_questions(events);
    let said = |id: &str| {
        events.iter().find_map(|e| {
            let d = e.data.as_ref()?;
            (e.kind() == EventKind::UserMessage && d["id"] == id).then(|| text_of(d))
        })
    };
    for (i, e) in events.iter().enumerate() {
        let Some(member) = e.to.as_deref() else {
            continue;
        };
        let d = e.data.clone().unwrap_or_default();
        if e.kind() != EventKind::UserMessage {
            continue;
        }
        let Some(id) = d["id"].as_str() else { continue };
        if !reached_agent(id, &events[i + 1..]) && !taken.contains(id) {
            let taken = d["replaces"].as_str().and_then(said);
            let carried = d["questions"].as_array().cloned().unwrap_or_default();
            let questions: Vec<(String, String)> =
                open.iter().filter(|(key, _)| carried.iter().any(|k| k == key.as_str())).cloned().collect();
            let text = crate::engine::session::messages::as_read(&text_of(&d), taken.as_deref(), &questions, lang);
            let from = match e.actor() {
                Actor::Lead => Sender::Lead,
                Actor::Janus => Sender::Janus,
                Actor::User | Actor::Steward | Actor::Member(_) => Sender::User,
            };
            let msg = Msg { id: id.to_string(), text, from };
            st.notes.entry(member.to_string()).or_default().push(Note::new(msg, e.subtask.as_deref().unwrap_or("")));
        }
    }
}

fn text_of(d: &Value) -> String {
    d["text"].as_str().unwrap_or_default().to_string()
}

/// A question the lead handed the person (`ask_user`): the escalation says it is from the lead.
/// A collaborator's question that went to the person is escalated by Janus for its subtask.
pub(crate) fn is_lead_question(e: &Event) -> bool {
    e.kind() == EventKind::QuestionEscalated
        && e.data.as_ref().is_some_and(|d| crate::engine::record::actor::named(&d["from"]) == Some(Actor::Lead))
}

/// The questions the lead handed the person that nobody has answered or withdrawn, oldest first:
/// their keys and what they ask (`Pending::outlives_session`).
// @project-doc docs/domains/20261031-goal_mode.md#question_routing
pub(crate) fn open_lead_questions(events: &[Event]) -> Vec<(String, String)> {
    let key_of = |e: &Event| e.data.as_ref().and_then(|d| d["key"].as_str().map(str::to_owned));
    events
        .iter()
        .filter(|e| is_lead_question(e))
        .filter_map(|asked| {
            let key = key_of(asked)?;
            let settled = events.iter().any(|e| {
                e.seq > asked.seq && EventKind::SETTLES_REQUEST.contains(&e.kind()) && key_of(e).as_ref() == Some(&key)
            });
            let question = asked.data.as_ref().and_then(|d| d["question"].as_str()).unwrap_or_default().to_string();
            (!settled).then_some((key, question))
        })
        .collect()
}

/// Whether the person held a session when Janus stopped: the last of its takeovers, stopped
/// turns and hand-backs among `events` (`whose` picks the session's) left it with them. A turn
/// stopped to finish with the result so far does not.
pub(crate) fn held_when_stopped(events: &[Event], whose: impl Fn(&Event) -> bool) -> bool {
    events
        .iter()
        .rfind(|e| {
            matches!(
                e.kind(),
                EventKind::SessionTakenOver | EventKind::SessionHandedBack | EventKind::SessionInterrupted
            ) && whose(e)
        })
        .is_some_and(|e| match e.kind() {
            EventKind::SessionTakenOver => true,
            EventKind::SessionInterrupted => e.data.as_ref().is_none_or(|d| d["finish"] != true),
            _ => false,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::view::testkit::{Log, ev};
    use serde_json::json;

    /// A message that never reached its agent comes back as a note after a restart reading as it
    /// would have: after the one it replaced, and with the questions it carried that are still
    /// open.
    #[test]
    fn a_restored_note_reads_as_the_message_did() {
        let mut log = Log::default();
        for (key, q) in [("q1", "Q1：选哪个？"), ("q2", "Q2：发不发？"), ("q3", "Q3：叫什么？")] {
            let asked = json!({ "key": key, "question": q, "from": "lead" });
            log.add(ev("question.escalated").actor("lead").to("user").data(asked));
        }
        log.add(ev("user.message").actor("user").to("lead").data(json!({ "id": "m1", "text": "旧的" })));
        log.add(ev("message.delivered").to("lead").data(json!({ "ids": ["m1"] })));
        log.add(ev("message.retracted").actor("user").to("lead").data(json!({ "id": "m1", "read": true })));
        let replied = json!({ "id": "m2", "text": "都按 A", "replaces": "m1", "questions": ["q1", "q2"] });
        log.add(ev("user.message").actor("user").to("lead").data(replied));
        log.add(ev("question.answered").actor("user").data(json!({ "key": "q2", "answer": "发" })));
        let mut st = HubState::new(());
        restore_notes(&mut st, &log.events, Lang::Zh);
        let notes = &st.notes["lead"];
        assert_eq!(notes.len(), 1);
        let text = &notes[0].msg.text;
        let (taken, said, asked) = (text.find("旧的").unwrap(), text.find("都按 A").unwrap(), text.find("q1").unwrap());
        assert!(taken < said && said < asked && text.contains("Q1：选哪个？"), "{text}");
        assert!(text.contains("settle_questions"), "{text}");
        assert!(!text.contains("q2") && !text.contains("q3"), "only those it carried, still open: {text}");
    }
}
