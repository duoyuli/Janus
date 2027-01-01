//! A message the person took back leaves the agent's own session too, where the agent can take it back
//! (`kinds::Rewind`): the same session goes on as if the message had not been sent. Where it cannot, or does
//! not manage to, the person's next message says what they took back (`messages::after_retract`).
//!
//! The files the agent changed stay as they are.

use crate::Sessions;
use crate::acp::client::AcpConn;
use crate::converse::{Conversant, recorded_system};
use crate::messages::after_retract;
use crate::open::{configure_session, new_session};
use crate::reopen::load_again;
use crate::*;
use anyhow::{Context, Result, bail};
use janus_agents::kinds::Rewind;
use janus_agents::session_options::is_plan_value;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_kernel::records::RecordsDb;
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Event, ev};
use janus_model::record::said::rewound as rewound_text;
use janus_model::session::delivery::{Delivery, PromptChannel};
use serde_json::{Value, json};
use std::collections::HashSet;

/// What `newest_turn` and `still_has` read of a record.
const TAKEN_BACK: [EventKind; 6] = [
    EventKind::UserMessage,
    EventKind::MessageRouted,
    EventKind::MessageDelivered,
    EventKind::MessageRetracted,
    EventKind::SessionPrompt,
    EventKind::SessionRewind,
];

/// The newest turn of a main session, begun by one message alone, which the person took back.
#[derive(Debug, PartialEq)]
struct Turn<'a> {
    /// The message.
    id: &'a str,
    /// Its prompt, as it was sent, and its event.
    prompt: &'a str,
    seq: i64,
    at: i64,
    /// The session has no turn before it that the agent still has.
    first: bool,
    /// The turn before it said the same words: what the agent repeats does not tell them apart.
    again: bool,
}

/// Said of a message the agent forgot, for what the person wrote before that was known: the words the
/// prompt began with, and what it begins with instead.
pub struct Unsaid {
    words: String,
    instead: String,
}

impl Unsaid {
    /// `prompt` without them.
    pub(crate) fn out_of(&self, prompt: &str) -> String {
        prompt.replacen(&self.words, &self.instead, 1)
    }
}

impl Sessions {
    // @project-doc docs/interfaces/20261031-acp_integration.md#rewind
    /// Take the newest turn of `h`'s main session out of the agent's session, when it is of a message the
    /// person took back; on record how it went (`session.rewind`). Between turns only. The id the session
    /// goes on under, when that is another. Fails when the agent is gone: nothing more goes into this session.
    pub(crate) async fn forget_taken_back<H: Conversant + ?Sized>(
        &self,
        h: &H,
        session: &mut PromptSession<'_>,
        ctl: &mut Control,
    ) -> Result<Option<String>> {
        let Some(way) = session.conn.rewinds() else { return Ok(None) };
        // A goal goes on by itself, and a session the person can take over is handed back with words.
        if h.takes_over() || h.hub().st.lock().unwrap().main.goal_active() {
            return Ok(None);
        }
        let events = self.k.db.events_of_kinds(&h.hub().id, &TAKEN_BACK)?;
        let lang = h.hub().lang;
        let Some(turn) = newest_turn(&events, session.sid, lang) else { return Ok(None) };
        let old = session.sid;
        let took = self.take_back(h, session, way, &turn, &events).await;
        let mut data = match &took {
            Ok(new) => json!({ "done": true, "session": new.as_deref().unwrap_or(old) }),
            Err(err) => json!({ "done": false, "session": old, "reason": clip(&format!("{err:#}"), 200) }),
        };
        (data["id"], data["since"]) = (json!(turn.id), json!(turn.seq));
        let new = took.as_ref().ok().cloned().flatten();
        if new.is_some() {
            data["from"] = json!(old);
        }
        self.emit(
            h,
            ev(EventKind::SessionRewind, Actor::Janus, rewound_text(&data, Lang::Zh)).to(Actor::Lead).data(data),
        );
        if session.conn.gone() {
            bail!("Agent 进程已退出");
        }
        if took.is_ok() {
            (ctl.owed, ctl.owed_by) = (None, None);
            let before = replaced(&events, turn.id).and_then(|id| still_has(&events, id));
            ctl.unsaid = Some(Unsaid {
                words: after_retract(said_in(&events, turn.id).unwrap_or_default(), lang),
                instead: before.map(|(_, text)| after_retract(text, lang)).unwrap_or_default(),
            });
        }
        if let Some(sid) = &new {
            let mut st = h.hub().st.lock().unwrap();
            let in_turn = st.main.in_turn();
            st.main.opened(sid);
            st.main.set_in_turn(in_turn);
        }
        Ok(new)
    }

    /// Take `turn` out of the session the way its agent does it: the session it goes on in, when another.
    async fn take_back<H: Conversant + ?Sized>(
        &self,
        h: &H,
        session: &mut PromptSession<'_>,
        way: Rewind,
        turn: &Turn<'_>,
        events: &[Event],
    ) -> Result<Option<String>> {
        let (conn, sid) = (session.conn, session.sid);
        // Codex says no by itself; in another session nobody would hear of them.
        let hub = h.hub();
        if hub.st.lock().unwrap().background.any() || self.subagents.any_at_work(&hub.id) {
            bail!("the agent still has something at work in the background");
        }
        let sent = self.prompt_blocks(h, conn, turn.prompt);
        let text = sent.first().and_then(|b| b["text"].as_str()).unwrap_or_default();
        if way == Rewind::Points {
            return conn.rewind_to_point(sid, text, turn.at).await.map(|()| None);
        }
        let lead = h.hub().lead()?;
        let channel = lead.kind.profile().instructions;
        let system = recorded_system(events, sid).unwrap_or_default();
        let http = lead.kind.profile().takes_http_mcp(&conn.capabilities);
        let opening = self.conversation_opening(h, &lead, http, &channel, &system);
        let cwd = &h.hub().workdir;
        // Nothing of the session is left without it, and no agent gives a place before a session's first prompt.
        if turn.first {
            let new = new_session(conn, session.rx, cwd, &opening).await?;
            return self.go_on_in(h, session, &lead, &new).await.map(Some);
        }
        let find = || conn.prompts.newest(way).filter(|p| p.text.trim() == text.trim() && !(p.repeated && turn.again));
        let prompt = match find() {
            Some(prompt) => prompt,
            // Opened again since: loading it once more, the agent says where its prompts are.
            None if conn.capabilities["loadSession"] == true => {
                load_again(conn, session.rx, &opening, cwd, sid).await?;
                find().context("the agent does not say where the prompt is in its session")?
            }
            None => bail!("the agent cannot say where the prompt is in its session"),
        };
        if way == Rewind::Cursor {
            return conn.rewind_to_cursor(sid, &prompt).await.map(|()| None);
        }
        let new = conn.fork_before(opening.load_params(sid, cwd), &prompt).await?;
        self.go_on_in(h, session, &lead, &new).await.map(Some)
    }

    /// The conversation goes on in session `new`, set as the one it leaves was; that one closes.
    async fn go_on_in<H: Conversant + ?Sized>(
        &self,
        h: &H,
        session: &PromptSession<'_>,
        lead: &Member,
        new: &Value,
    ) -> Result<String> {
        let conn = session.conn;
        let sid = new["sessionId"].as_str().unwrap_or_default();
        if let Err(err) = self.set_as_before(h, conn, lead, new).await {
            conn.close_old(sid).await;
            return Err(err);
        }
        conn.close_old(session.sid).await;
        Ok(sid.to_string())
    }

    /// Session `new` runs as the employee is set, with what the person switched since the session opened.
    async fn set_as_before<H: Conversant + ?Sized>(
        &self,
        h: &H,
        conn: &AcpConn,
        lead: &Member,
        new: &Value,
    ) -> Result<()> {
        configure_session(conn, new, lead).await?;
        let sid = &new["sessionId"];
        let of = [EventKind::MemberStatus, EventKind::SessionControl];
        for d in switched(&self.k.db.events_of_kinds(&h.hub().id, &of)?) {
            // A chat's member has the mode it is in by now (`keep_mode`), which its agent may have left since.
            if h.plans() && (d["id"] == "mode" || d["via"] == ControlVia::Mode.as_str() || is_plan_value(&d["value"])) {
                continue;
            }
            let (id, value) = (&d["id"], &d["value"]);
            let (method, params) = match d["via"].as_str().and_then(ControlVia::parse) {
                Some(ControlVia::Mode) => ("session/set_mode", json!({ "sessionId": sid, "modeId": value })),
                _ => ("session/set_config_option", json!({ "sessionId": sid, "configId": id, "value": value })),
            };
            conn.request(method, params).await?;
        }
        Ok(())
    }

    /// What the person's next message to `h`'s main session says first, when they just took back `id`, which the
    /// agent read. A session they can take over waits for their word anyway, sent after it.
    pub(crate) fn owed_after<H: Holder + ?Sized>(&self, h: &H, id: &str) -> Option<String> {
        if h.takes_over() {
            return None;
        }
        let (_, text) = self.taken_back_and_had(&h.hub().id, id).ok()??;
        Some(after_retract(&text, h.hub().lang))
    }

    /// The message the person took back that the agent still has, when they wrote `id` last and took that back:
    /// that one, or the one it replaced when the agent forgot it or never read it. Its id and text.
    pub(crate) fn taken_back_and_had(&self, record_id: &str, id: &str) -> Result<Option<(String, String)>> {
        let events = self.k.db.events_of_kinds(record_id, &TAKEN_BACK)?;
        Ok(still_has(&events, id).map(|(id, text)| (id.to_string(), text.to_string())))
    }
}

/// What the person switched since the main session last opened, the last of each.
fn switched(events: &[Event]) -> Vec<&Value> {
    let opened =
        |e: &Event| e.kind() == EventKind::MemberStatus && e.data.as_ref().is_some_and(|d| d["session"].is_string());
    let from = events.iter().rposition(opened).map_or(0, |at| at + 1);
    let mut out: Vec<&Value> = vec![];
    let of_lead = |e: &&Event| e.kind() == EventKind::SessionControl && e.in_lead_session();
    for d in events[from..].iter().filter(of_lead).filter_map(|e| e.data.as_ref()) {
        if d["by"] == "user" && d["failed"] != true {
            out.retain(|x| x["id"] != d["id"]);
            out.push(d);
        }
    }
    out
}

fn str_in<'a>(d: &'a Value, key: &str) -> Option<&'a str> {
    d[key].as_str()
}

/// The `session.rewind`s that took something out of a session.
fn rewound(events: &[Event]) -> impl Iterator<Item = (&Event, &Value)> {
    events
        .iter()
        .filter(|e| e.kind() == EventKind::SessionRewind)
        .filter_map(|e| Some((e, e.data.as_ref()?)))
        .filter(|(_, d)| d["done"] == true)
}

/// Where the turns the agent forgot are in the log: from the prompt of each to where it forgot it.
pub(crate) fn forgotten(events: &[Event]) -> Vec<std::ops::Range<i64>> {
    rewound(events).filter_map(|(e, d)| Some(d["since"].as_i64()?..e.seq)).collect()
}

/// The session `sid` goes on from, when it was made to take a message back.
pub(crate) fn went_on_from<'a>(events: &'a [Event], sid: &str) -> Option<&'a str> {
    rewound(events).find(|(_, d)| d["session"] == sid && d["from"].is_string()).and_then(|(_, d)| str_in(d, "from"))
}

fn message<'a>(events: &'a [Event], id: &str) -> Option<&'a Value> {
    let data = events.iter().filter(|e| e.kind() == EventKind::UserMessage).filter_map(|e| e.data.as_ref());
    data.into_iter().find(|d| d["id"] == id)
}

fn said_in<'a>(events: &'a [Event], id: &str) -> Option<&'a str> {
    message(events, id).and_then(|d| str_in(d, "text"))
}

/// The message `id` was written in place of (`data.replaces`).
fn replaced<'a>(events: &'a [Event], id: &str) -> Option<&'a str> {
    message(events, id).and_then(|d| str_in(d, "replaces"))
}

/// The message the person's next one goes in place of, `id` being the last they took back: that one while the
/// agent has it; gone from its session, or never in it, the one it was to replace. Its id and text.
pub(crate) fn still_has<'a>(events: &'a [Event], id: &str) -> Option<(&'a str, &'a str)> {
    let unread = events.iter().filter(|e| e.kind() == EventKind::MessageRetracted).filter_map(|e| e.data.as_ref());
    let unread = unread.filter(|d| d["read"] == false).filter_map(|d| str_in(d, "id"));
    let gone: HashSet<&str> = rewound(events).filter_map(|(_, d)| str_in(d, "id")).chain(unread).collect();
    let mut at = message(events, id)?;
    while gone.contains(str_in(at, "id")?) {
        at = message(events, str_in(at, "replaces")?)?;
    }
    Some((str_in(at, "id")?, str_in(at, "text")?))
}

/// The newest turn of session `sid`, when it is of one message alone that the person took back and the agent
/// still has. None when something else went in with it or since: that stays.
fn newest_turn<'a>(events: &'a [Event], sid: &str, lang: Lang) -> Option<Turn<'a>> {
    let opens = |e: &Event| {
        let of = e.data.as_ref().and_then(PromptChannel::of);
        e.kind() == EventKind::SessionPrompt && e.in_lead_session() && of.is_some_and(PromptChannel::opens_turn)
    };
    let at = events.iter().rposition(opens)?;
    let d = events[at].data.as_ref()?;
    let prompt = str_in(d, "prompt")?;
    if d["session"] != sid {
        return None;
    }
    let before = events[..at].iter().rposition(opens).map_or(0, |i| i + 1);
    let mut ids: HashSet<&str> = HashSet::new();
    for (i, e) in events.iter().enumerate().skip(before).filter(|(_, e)| e.in_lead_session()) {
        let Some(d) = e.data.as_ref() else { continue };
        match e.kind() {
            // What was put into a turn is of the turn that ran then.
            EventKind::MessageDelivered if d["applied"] != true || i > at => {
                ids.extend(d["ids"].as_array().into_iter().flatten().filter_map(Value::as_str));
            }
            EventKind::MessageRouted => {
                let how = str_in(d, "delivery").and_then(Delivery::parse);
                if how == Some(Delivery::Prompt) || (how == Some(Delivery::Steer) && i > at) {
                    ids.extend(str_in(d, "id"));
                }
            }
            _ => {}
        }
    }
    let mut ids = ids.into_iter();
    let (Some(id), None) = (ids.next(), ids.next()) else { return None };
    let taken = |e: &Event| {
        e.kind() == EventKind::MessageRetracted && e.data.as_ref().is_some_and(|d| d["id"] == id && d["read"] == true)
    };
    if !events[at..].iter().any(taken) || rewound(events).any(|(_, d)| d["id"] == id) {
        return None;
    }
    // Nothing of Janus's went ahead of it in the same prompt.
    let (head, _) = prompt.split_once(said_in(events, id)?)?;
    let mut replaces = replaced(events, id);
    while !head.is_empty()
        && replaces.is_some_and(|id| after_retract(said_in(events, id).unwrap_or_default(), lang) != head)
    {
        replaces = replaced(events, replaces?);
    }
    if !head.is_empty() && replaces.is_none() {
        return None;
    }
    let mut sessions = vec![sid];
    while let Some(from) = sessions.last().and_then(|sid| went_on_from(events, sid)).filter(|s| !sessions.contains(s)) {
        sessions.push(from);
    }
    let gone = forgotten(events);
    let last = events[..at].iter().rfind(|e| {
        let of = e.data.as_ref().and_then(|d| str_in(d, "session"));
        opens(e) && of.is_some_and(|s| sessions.contains(&s)) && !gone.iter().any(|g| g.contains(&e.seq))
    });
    let again = last.is_some_and(|e| e.data.as_ref().is_some_and(|d| d["prompt"] == prompt));
    Some(Turn { id, prompt, seq: events[at].seq, at: events[at].ts, first: last.is_none(), again })
}
