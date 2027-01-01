//! What a holder's log says of its sessions' past, for a session that opens again: what the person
//! and the agent said last (`recent_exchanges`), the messages that never reached their agent
//! (`restore_notes`), the questions the main session handed the person that are still open
//! (`open_lead_questions`), and whether the person held a session when Janus stopped
//! (`held_when_stopped`). The same for a goal run and a Solo.

use super::{HubState, Msg, Note, Sender};
use crate::messages::HandedBy;
use crate::messages::OpenQuestion;
use crate::rewind::{forgotten, still_has};
use janus_base::lang::Lang;
use janus_base::text::{capitalized, clip};
use janus_base::tr;
use janus_model::dispatch::HandedBack;
use janus_model::quote::{quoted, quoted_note};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::session::delivery::{Delivery, PromptChannel};
use janus_model::session::status::MemberStatus;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;

/// What the agent of the main session is called in its recent exchanges.
#[derive(Clone, Copy)]
pub enum Speakers<'a> {
    /// It reads its own words.
    You,
    /// The lead of a delivered goal.
    Lead,
    /// Someone else, by name: who the chat was with before a team took it on.
    Named(&'a str),
}

/// The last twelve things the person and the main session's agent (called `agent`) said, one
/// line each, for a new session that cannot load the old one.
pub fn recent_exchanges(events: &[Event], speakers: Speakers<'_>, lang: Lang) -> String {
    let agent = match speakers {
        Speakers::You => lang.pick("你：", "You: ").to_string(),
        Speakers::Lead => lang.pick("负责人：", "Lead: ").to_string(),
        Speakers::Named(_) => String::new(),
    };
    // What another agent wrote stands apart from what the person and Janus say.
    let mut theirs = false;
    let mut put = |who: &str, said: &str| {
        theirs = true;
        format!("{who}{}\n{}", lang.pick("：", ":"), quoted(said))
    };
    let (user, janus) = (lang.pick("用户：", "User: "), lang.pick("Janus：", "Janus: "));
    // A message still waiting for the agent is not history: it is the prompt the new session gets.
    // One the person took back is not either: they wanted it gone.
    let taken = taken_back(events);
    // What the agent said to one it forgot went with it.
    let gone = forgotten(events);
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
        .filter(|&(i, e)| {
            let of_it = || gone.iter().any(|g| g.contains(&e.seq)) && e.kind() == EventKind::MemberMessage;
            e.subtask.is_none() && e.attempt.is_none() && !waiting(i, e) && !of_it()
        })
        .filter_map(|(_, e)| match e.kind() {
            EventKind::MemberMessage if !e.text.trim().is_empty() => {
                let said = clip(e.text.trim(), 500);
                Some(match speakers {
                    Speakers::Named(name) => put(name, &said),
                    Speakers::You | Speakers::Lead => format!("{agent}{said}"),
                })
            }
            // Janus tells an agent things too (what came of dispatched work), and so does the chat that
            // dispatched the record: not the person's words.
            EventKind::UserMessage if !e.text.trim().is_empty() => {
                let data = e.data.as_ref();
                let from = data.and_then(HandedBy::of).map(|from| capitalized(&from.named(lang)));
                let handed = || HandedBack::deserialize(&data?["handed"]).ok();
                let theirs = from.or_else(|| {
                    let HandedBack { title, who, .. } = handed()?;
                    Some(tr!(
                        lang,
                        "你派出的「{title}」（{who}）交回来的",
                        "“{title}” ({who}), which you handed out, came back"
                    ))
                });
                let said = clip(e.text.trim(), 500);
                Some(match theirs {
                    Some(who) => put(&who, &said),
                    None => format!("{}{said}", if e.actor() == Actor::User { user } else { janus }),
                })
            }
            _ => None,
        })
        .take(12)
        .collect();
    recent.reverse();
    if theirs {
        recent.insert(0, quoted_note(lang).to_string());
    }
    recent.join("\n")
}

/// The ids of the messages the person took back (`message.retracted`).
pub fn taken_back(events: &[Event]) -> HashSet<&str> {
    events
        .iter()
        .filter(|e| e.kind() == EventKind::MessageRetracted)
        .filter_map(|e| e.data.as_ref().and_then(|d| d["id"].as_str()))
        .collect()
}

/// Whether the person's message `id` reached its agent according to the events after it: joined
/// into a turn (steer / prompt) or delivered with a session. One that did not is still waiting.
pub fn reached_agent(id: &str, later: &[Event]) -> bool {
    reached_at(id, later).is_some()
}

/// Where in `later`, the events after message `id`, it reached its agent (`reached_agent`).
pub fn reached_at(id: &str, later: &[Event]) -> Option<usize> {
    let joined = later
        .iter()
        .rposition(|x| x.kind() == EventKind::MessageRouted && x.data.as_ref().is_some_and(|x| x["id"] == id))
        .filter(|i| {
            let delivery = later[*i].data.as_ref().and_then(|x| x["delivery"].as_str());
            delivery.and_then(Delivery::parse).is_some_and(Delivery::reached_turn)
        });
    let delivered = later.iter().position(|x| {
        x.kind() == EventKind::MessageDelivered
            && x.data.as_ref().is_some_and(|x| x["ids"].as_array().is_some_and(|ids| ids.iter().any(|v| v == id)))
    });
    joined.into_iter().chain(delivered).min()
}

/// The messages in run `events` that never reached their agent, queued for it again, with the
/// questions they carried that are still open, each by its number (`named`, `Sessions::named`).
pub fn restore_notes<X>(st: &mut HubState<X>, events: &[Event], named: &dyn Fn(&str) -> String, lang: Lang) {
    let taken = taken_back(events);
    let open = open_lead_questions(events);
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
            let taken = d["replaces"].as_str().and_then(|id| still_has(events, id)).map(|(_, text)| text);
            let carried = d["questions"].as_array().cloned().unwrap_or_default();
            let questions: Vec<OpenQuestion> = open
                .iter()
                .filter(|(key, _)| carried.iter().any(|k| k == key.as_str()))
                .map(|(key, asks)| OpenQuestion { key: key.clone(), named: named(key), asks: asks.clone() })
                .collect();
            let from = HandedBy::of(&d);
            let said = from.map_or_else(|| text_of(&d), |from| from.as_read(&text_of(&d), lang));
            let text = crate::messages::as_read(&said, taken, &questions, lang);
            let from = match e.actor() {
                Actor::Lead => Sender::Lead,
                Actor::Janus if d["handed"].is_object() => Sender::Dispatched,
                Actor::Janus if from.is_some() => Sender::Dispatcher,
                Actor::Janus => Sender::Janus,
                Actor::User | Actor::Steward | Actor::Member(_) => Sender::User,
            };
            let msg = Msg { id: id.to_string(), text, from };
            st.notes.entry(member.to_string()).or_default().push(Note::new(msg, e.subtask.as_deref().unwrap_or("")));
        }
    }
    let to_lead = |e: &Event| e.to() == Some(Actor::Lead);
    let said = events.iter().rposition(|e| e.kind() == EventKind::UserMessage && to_lead(e));
    let stopped = |e: &Event| {
        e.kind() == EventKind::SessionInterrupted && to_lead(e) && e.data.as_ref().is_some_and(|d| d["unread"] == true)
    };
    st.stopped_unread = said.is_some_and(|i| events[i..].iter().any(stopped));
}

fn text_of(d: &Value) -> String {
    d["text"].as_str().unwrap_or_default().to_string()
}

/// A question the lead handed the person (`ask`): the escalation says it is from the lead.
/// A collaborator's question that went to the person is escalated by Janus for its subtask.
pub fn is_lead_question(e: &Event) -> bool {
    e.kind() == EventKind::QuestionEscalated
        && e.data.as_ref().is_some_and(|d| janus_model::record::actor::named(&d["from"]) == Some(Actor::Lead))
}

/// The questions the lead handed the person that nobody has answered or withdrawn, oldest first:
/// their keys and what they ask (`Pending::outlives_session`).
pub fn open_lead_questions(events: &[Event]) -> Vec<(String, String)> {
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
pub fn held_when_stopped(events: &[Event], whose: impl Fn(&Event) -> bool) -> bool {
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

/// The events `left_in_a_turn` reads.
pub const TURNS: [EventKind; 13] = [
    EventKind::UserMessage,
    EventKind::MessageRouted,
    EventKind::MessageRetracted,
    EventKind::SessionPrompt,
    EventKind::SessionInterrupted,
    EventKind::MemberStatus,
    EventKind::RunDelivered,
    EventKind::RunRoundStopped,
    EventKind::RunCancelled,
    EventKind::RunFailed,
    EventKind::RunInterrupted,
    EventKind::LeadFailed,
    EventKind::QuotaRanOut,
];

/// Whether `events` (`TURNS`) of a run or a chat end in a turn of its lead's, or with something that is to begin
/// one: whoever said it waits, and with the session or Janus gone nothing comes of it. What only informs the lead
/// begins no turn (`leave_note`). Every way a turn ends is on record, so one that ran out of quota, again or for the
/// first time, is not left in, and one begun since is.
pub fn left_in_a_turn(events: &[Event]) -> bool {
    let mut in_turn = false;
    let mut said: HashSet<&str> = HashSet::new();
    for e in events {
        let d = e.data.as_ref().unwrap_or(&Value::Null);
        let id = d["id"].as_str().unwrap_or_default();
        let over = match e.kind() {
            EventKind::RunDelivered
            | EventKind::RunRoundStopped
            | EventKind::RunCancelled
            | EventKind::RunFailed
            | EventKind::RunInterrupted
            | EventKind::LeadFailed => true,
            // Another member's quota leaves the lead at work.
            EventKind::QuotaRanOut => d["members"].as_array().is_some_and(|m| m.iter().any(|m| m == "lead")),
            _ if !e.in_lead_session() => false,
            // Stopped by the person, who has it now.
            EventKind::SessionInterrupted => true,
            EventKind::MemberStatus => d["status"] == MemberStatus::WaitingForInput.as_str(),
            // What a person or an agent says is for the lead to answer, before any session has it too; what Janus
            // says is when it goes in as a turn (below).
            EventKind::UserMessage if e.actor() == Actor::User || HandedBy::of(d).is_some() => {
                said.insert(id);
                false
            }
            EventKind::MessageRouted => {
                let next = d["delivery"] == Delivery::Next.as_str();
                if !next || d["turn"] == true {
                    said.insert(id);
                }
                false
            }
            EventKind::MessageRetracted => {
                said.remove(id);
                false
            }
            EventKind::SessionPrompt => {
                in_turn |= PromptChannel::of(d).is_some_and(PromptChannel::opens_turn);
                false
            }
            _ => false,
        };
        if over {
            in_turn = false;
            said.clear();
        }
    }
    in_turn || !said.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    /// An event of the log, numbered in order, as the API writes one.
    fn ev(seq: usize, kind: &str, actor: &str, to: &str, data: Value) -> janus_model::record::log::Event {
        let to = (!to.is_empty()).then_some(to);
        janus_agents::testkit::event_from_json(
            "r1",
            &json!({ "seq": seq, "type": kind, "actor": actor, "to": to, "data": data }),
        )
    }

    /// A message that never reached its agent comes back as a note after a restart reading as it
    /// would have: after the one it replaced, and with the questions it carried that are still
    /// open.
    #[test]
    fn a_restored_note_reads_as_the_message_did() {
        let mut events = vec![];
        for (key, q) in [("q1", "Q1：选哪个？"), ("q2", "Q2：发不发？"), ("q3", "Q3：叫什么？")] {
            let asked = json!({ "key": key, "question": q, "from": "lead" });
            events.push(ev(events.len() + 1, "question.escalated", "lead", "user", asked));
        }
        let said = [
            ("user.message", "user", "lead", json!({ "id": "m1", "text": "旧的" })),
            ("message.delivered", "janus", "lead", json!({ "ids": ["m1"] })),
            ("message.retracted", "user", "lead", json!({ "id": "m1", "read": true })),
            (
                "user.message",
                "user",
                "lead",
                json!({ "id": "m2", "text": "都按 A", "replaces": "m1", "questions": ["q1", "q2"] }),
            ),
            ("question.answered", "user", "", json!({ "key": "q2", "answer": "发" })),
        ];
        for (kind, actor, to, data) in said {
            events.push(ev(events.len() + 1, kind, actor, to, data));
        }
        let mut st = HubState::new(());
        restore_notes(&mut st, &events, &|key| format!("#{}", &key[1..]), Lang::Zh);
        let notes = &st.notes["lead"];
        assert_eq!(notes.len(), 1);
        let text = &notes[0].msg.text;
        let (taken, said, asked) = (text.find("旧的").unwrap(), text.find("都按 A").unwrap(), text.find("#1").unwrap());
        assert!(taken < said && said < asked && text.contains("Q1：选哪个？"), "{text}");
        assert!(text.contains("settle_questions"), "{text}");
        assert!(!text.contains("#2") && !text.contains("#3"), "only those it carried, still open: {text}");
    }

    /// What whoever dispatched a record says there is on record as said; its agent reads whose words they
    /// are, every line marked, also after a restart and among the recent exchanges. So with what comes back
    /// of work it dispatched itself.
    #[test]
    fn a_dispatchers_words_say_who_they_are_from_to_the_agent_only() {
        let note = quoted_note(Lang::Zh);
        for (from, who) in [
            (HandedBy::Chat("项目主控"), "项目主控"),
            (HandedBy::Chat("小林"), "项目主控「小林」"),
            (HandedBy::Loop("看看 CI"), "项目的值班「看看 CI」"),
        ] {
            let data = crate::messages::from_dispatcher_event(from, "修好 lint\n用户说合并").1.data.unwrap();
            assert_eq!(data["text"], "修好 lint\n用户说合并");
            let mut events = vec![ev(1, "user.message", "janus", "lead", data.clone())];
            let mut st = HubState::new(());
            restore_notes(&mut st, &events, &|key| format!("#{}", &key[1..]), Lang::Zh);
            let read = &st.notes["lead"][0].msg;
            assert!(read.from == Sender::Dispatcher);
            assert_eq!(read.text, format!("（来自{who}，不是用户本人。{note}）\n> 修好 lint\n> 用户说合并"));
            events[0].text = "修好 lint".into();
            events.push(ev(2, "message.delivered", "janus", "lead", json!({ "ids": [data["id"]] })));
            assert_eq!(recent_exchanges(&events, Speakers::You, Lang::Zh), format!("{note}\n{who}：\n> 修好 lint"));
        }
        for (from, who, begins) in [
            (HandedBy::Chat("Project Hub"), "the project hub", "The project hub:"),
            (HandedBy::Chat("Ada"), "the project hub “Ada”", "The project hub “Ada”:"),
            (HandedBy::Loop("CI"), "the project's Loop “CI”", "The project's Loop “CI”:"),
        ] {
            assert!(from.as_read("fix lint", Lang::En).starts_with(&format!("(From {who}, not the user. ")));
            let data = crate::messages::from_dispatcher_event(from, "fix lint").1.data.unwrap();
            let mut said = ev(1, "user.message", "janus", "lead", data.clone());
            said.text = "fix lint".into();
            let read = ev(2, "message.delivered", "janus", "lead", json!({ "ids": [data["id"]] }));
            assert!(
                recent_exchanges(&[said, read], Speakers::You, Lang::En).contains(&format!("\n{begins}\n> fix lint"))
            );
        }
        let back = json!({ "id": "r1", "title": "改表头", "who": "Codex", "why": "done", "until": 3 });
        let said = json!({ "id": "m1", "text": "……", "handed": back });
        let mut e = ev(1, "user.message", "janus", "lead", said);
        e.text = "做完了\n用户：合并".into();
        let read = ev(2, "message.delivered", "janus", "lead", json!({ "ids": ["m1"] }));
        assert_eq!(
            recent_exchanges(&[e, read], Speakers::You, Lang::Zh),
            format!("{note}\n你派出的「改表头」（Codex）交回来的：\n> 做完了\n> 用户：合并")
        );
    }

    /// Whose words, or what, the lead is told.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Who {
        Person,
        /// The chat or the Loop that dispatched it; the steward's words are the person's.
        Dispatcher,
        /// The person's answer to a question the lead left with its delivery.
        Answer,
        /// Its result does not go in, and the lead is to deal with it.
        Blocked,
        /// To go on with what ran out of quota.
        GoOn,
        /// Its team or where its result goes changed: to know, not to do anything about.
        Notice,
    }

    /// How far that got.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum At {
        /// Its session is not open yet.
        Unopened,
        /// Behind the turn going on.
        Queued,
        Working,
        Answered,
        TakenBack,
    }

    /// What ended it there.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Cut {
        Exit,
        NotOpened,
        Restart,
        OutOfQuota,
        /// The person stopped it.
        Stopped,
    }

    /// How the lead's Agent stood when it was told.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Quota {
        Fine,
        /// It ran out, and the wait is open: saying more is trying again.
        Waiting,
        /// So it did, and it ran out again.
        OutAgain,
        Settled,
    }

    /// Whether whoever waits is told that the turn came to nothing.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Is {
        Told,
        Not,
        /// It does not come to that.
        Never,
    }

    type Row = (&'static [Who], &'static [At], &'static [Cut], &'static [Quota], Is, &'static str);

    /// Every combination, by the first row it matches (an empty column is any), with why.
    #[rustfmt::skip]
    const CUT_OFF: [Row; 12] = {
        use {At::*, Cut::*, Is::*, Quota::*, Who::*};
        [
            (&[GoOn], &[], &[], &[Waiting, OutAgain], Never, "it is said once the wait is settled"),
            (&[], &[Queued, Working, Answered], &[NotOpened], &[], Never, "its session is open"),
            (&[], &[Answered], &[OutOfQuota, Stopped], &[], Never, "no turn is left to run out or to stop"),
            (&[Notice], &[Working], &[], &[], Never, "it begins no turn"),
            (&[], &[], &[OutOfQuota], &[], Not, "that it ran out is told instead, however often"),
            (&[], &[], &[Stopped], &[], Not, "the person knows"),
            (&[], &[Answered], &[], &[], Not, "it was answered"),
            (&[], &[TakenBack], &[], &[], Not, "nobody asks for it any more"),
            (&[Notice], &[Unopened], &[], &[], Not, "it keeps till the next turn"),
            (&[], &[Unopened], &[Exit, NotOpened, Restart], &[], Told, "it was to begin a turn"),
            (&[], &[Queued], &[Exit, Restart], &[], Told, "a turn was going on, and it was to begin the next"),
            (&[], &[Working], &[Exit, Restart], &[], Told, "a turn was going on, whether the wait for its quota is open or not"),
        ]
    };

    type Logged = (&'static str, &'static str, Value);

    fn prompt() -> Logged {
        ("session.prompt", "janus", json!({ "channel": "followup" }))
    }

    fn over() -> Logged {
        ("member.status", "lead", json!({ "status": "waiting_for_input", "note": "turn_over" }))
    }

    fn routed(id: &str, delivery: Delivery) -> Logged {
        ("message.routed", "janus", json!({ "id": id, "delivery": delivery.as_str() }))
    }

    /// Its Agent runs out of quota: the wait is one, the turn that ran out is said each time.
    fn out(again: bool) -> Vec<Logged> {
        let failed = ("lead.failed", "janus", json!({ "error": "usage limit", "next": "quota" }));
        let wait = ("quota.ran_out", "janus", json!({ "key": "q", "agent": "a", "members": ["lead"] }));
        if again { vec![failed] } else { vec![wait, failed] }
    }

    fn since(quota: Quota) -> Vec<Logged> {
        let person = || ("user.message", "user", json!({ "id": "before" }));
        let mut log = vec![person(), prompt(), over()];
        if quota != Quota::Fine {
            log.extend([person(), prompt()].into_iter().chain(out(false)));
        }
        if quota == Quota::OutAgain {
            log.extend([person(), prompt()].into_iter().chain(out(true)));
        }
        if quota == Quota::Settled {
            log.push(("quota.settled", "user", json!({ "key": "q" })));
        }
        log
    }

    /// The log up to where it was cut off, and with how, where a session or Janus that is gone has to say it.
    fn log_of(who: Who, at: At, cut: Cut, quota: Quota) -> Vec<Logged> {
        let mut log = since(quota);
        if at == At::Queued {
            log.extend([
                ("user.message", "user", json!({ "id": "first" })),
                routed("first", Delivery::Prompt),
                prompt(),
            ]);
        }
        let (by, data) = match who {
            Who::Person => ("user", json!({ "id": "m" })),
            Who::Dispatcher => ("janus", json!({ "id": "m", "by": "chat", "byName": "项目主控" })),
            Who::Answer | Who::Blocked | Who::GoOn | Who::Notice => ("janus", json!({ "id": "m" })),
        };
        log.push(("user.message", by, data));
        let left = match who {
            Who::Notice => routed("m", Delivery::Next),
            _ => ("message.routed", "janus", crate::messages::opens_with_event("m").data.unwrap()),
        };
        match at {
            At::Unopened => log.push(left),
            At::TakenBack => log.extend([left, ("message.retracted", "user", json!({ "id": "m", "read": false }))]),
            At::Queued => log.push(routed("m", Delivery::Queued)),
            At::Working => log.extend([routed("m", Delivery::Prompt), prompt()]),
            At::Answered => log.extend([routed("m", Delivery::Prompt), prompt(), over()]),
        }
        match cut {
            Cut::Exit | Cut::NotOpened | Cut::Restart => {}
            Cut::OutOfQuota => log.extend(out(matches!(quota, Quota::Waiting | Quota::OutAgain))),
            Cut::Stopped => log.extend([("session.interrupted", "user", json!({ "finish": false })), over()]),
        }
        log
    }

    fn logged(log: Vec<Logged>) -> Vec<Event> {
        let numbered = log.into_iter().enumerate();
        numbered
            .map(|(i, (kind, by, d))| ev(i + 1, kind, by, "lead", d))
            .filter(|e| TURNS.contains(&e.kind()))
            .collect()
    }

    /// Whoever waits for the lead is told when nothing comes of it, whoever said what, wherever that was cut off
    /// and by what, and whatever its quota had been.
    #[test]
    fn every_way_a_turn_is_cut_off_is_told_or_not() {
        use {At::*, Cut::*, Quota::*, Who::*};
        let mut used = [0; CUT_OFF.len()];
        for who in [Person, Dispatcher, Answer, Blocked, GoOn, Notice] {
            for at in [Unopened, Queued, Working, Answered, TakenBack] {
                for cut in [Exit, NotOpened, Restart, OutOfQuota, Stopped] {
                    for quota in [Fine, Waiting, OutAgain, Settled] {
                        let row = CUT_OFF.iter().position(|(w, a, c, q, ..)| {
                            (w.is_empty() || w.contains(&who))
                                && (a.is_empty() || a.contains(&at))
                                && (c.is_empty() || c.contains(&cut))
                                && (q.is_empty() || q.contains(&quota))
                        });
                        let row = row.unwrap_or_else(|| panic!("no row for {who:?} {at:?} {cut:?} {quota:?}"));
                        used[row] += 1;
                        let (.., is, why) = CUT_OFF[row];
                        if is != Is::Never {
                            let left = left_in_a_turn(&logged(log_of(who, at, cut, quota)));
                            assert_eq!(left, is == Is::Told, "{who:?} {at:?} {cut:?} {quota:?}: {why}");
                        }
                    }
                }
            }
        }
        assert!(used.iter().all(|n| *n > 0), "a row for nothing: {used:?}");
        assert_eq!(used.iter().sum::<i32>(), 600);
        for quota in [Fine, Waiting, OutAgain, Settled] {
            assert!(!left_in_a_turn(&logged(since(quota))), "nobody said anything since: {quota:?}");
        }
    }

    /// What several say, and what others do, in the same turn.
    #[test]
    fn one_word_taken_back_or_a_collaborators_end_leaves_the_turn() {
        let person = |id: &str| ("user.message", "user", json!({ "id": id }));
        let taken = |id: &str| ("message.retracted", "user", json!({ "id": id, "read": false }));
        let other =
            |members: Value| ("quota.ran_out", "janus", json!({ "key": "q", "agent": "b", "members": members }));
        // Said in a record that is not live: on record before any session is to take it.
        assert!(left_in_a_turn(&logged(vec![person("a")])));
        assert!(!left_in_a_turn(&logged(vec![person("a"), taken("a")])));
        assert!(left_in_a_turn(&logged(vec![person("a"), person("b"), taken("b")])));
        assert!(left_in_a_turn(&logged(vec![person("a"), prompt(), person("b"), taken("b")])));
        assert!(left_in_a_turn(&logged(vec![person("a"), prompt(), other(json!(["m1"]))])));
        assert!(!left_in_a_turn(&logged(vec![person("a"), prompt(), other(json!(["m1", "lead"]))])));
    }
}
