//! What a run's sessions are writing and running right now, before it is on record, as each
//! conversation shows it. The run's event stream carries `live` frames beside its events; a frame
//! only previews, so it shows only while no newer record of the same output has gone out, and the
//! end of a turn drops whatever it previewed. Each stream works this out for what it sends, and
//! sends each conversation's whole preview when it changes, so a client only puts it in place.

use super::headings;
use super::lines::Stage;
use super::output::{self, Tail};
use super::sessions::{member_key, subtask_key};
use super::{text, truthy};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::session::goal_settle::unmarked_so_far;
use janus_session::subagents::Doing;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A conversation a preview shows in: a subtask's, or an agent's. Written as its key (`subtask:<id>`,
/// `member:<id>`, `sessions::subtask_key`) only in the frame the client reads.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Conversation {
    Subtask(String),
    Member(String),
}

impl Conversation {
    fn key(&self) -> String {
        match self {
            Conversation::Subtask(t) => subtask_key(t),
            Conversation::Member(a) => member_key(a),
        }
    }
}

/// A running tool call as its newest frame describes it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tool {
    pub title: String,
    pub tool: String,
    pub input: String,
    pub output: String,
    /// The end of `output`, for a command (`output::tail`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail: Option<Tail>,
    pub status: String,
    /// The call in one line as it stands now (`lines::label`): `正在运行` and the command.
    pub verb: String,
    pub what: String,
    pub mono: bool,
}

/// A subagent at work as its newest frame has it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AtWork {
    /// What it does now (`subagents::doing`).
    pub doing: String,
    /// Counts what it did.
    pub moved: u64,
}

/// One session's preview: its text and thought not yet recorded, its running calls by call id.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Preview {
    pub text: String,
    pub thought: String,
    /// The newest heading the agent gave this thinking (`headings`), kept while it goes on: `thought` is
    /// only its end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    pub tools: BTreeMap<String, Tool>,
    /// The last lines of what runs in the background, by the id it runs under. They outlive a turn.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub background: BTreeMap<String, String>,
    /// The subagents at work, by id: one a page shows opened is read again when its entry changes.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub subagents: BTreeMap<String, AtWork>,
    /// The run's newest event when the text was previewed.
    #[serde(skip)]
    seq: i64,
}

impl Preview {
    fn is_empty(&self) -> bool {
        self.text.is_empty()
            && self.thought.is_empty()
            && self.tools.is_empty()
            && self.background.is_empty()
            && self.subagents.is_empty()
    }
}

/// A session: the agent speaking and the subtask it works on (none for the lead's own).
type Session = (String, Option<String>);

/// Every session's preview of one run, and what the records already cover; running calls are
/// worded in `lang`, paths relative to the run's directory `workdir`. Events and frames come by two
/// broadcasts in no fixed order, so which is newer is told by `seq`, never by which came first.
#[derive(Default)]
pub struct Previews {
    lang: janus_base::lang::Lang,
    workdir: String,
    sessions: BTreeMap<Session, Preview>,
    /// The newest recorded text or thought of each session, by seq.
    said: BTreeMap<Session, i64>,
    /// When each call, and what ran in the background, came on record, by session and id: an agent may use an id
    /// again later.
    done: HashMap<(Session, String), i64>,
}

impl Previews {
    pub fn new(lang: janus_base::lang::Lang, workdir: String) -> Previews {
        Previews { lang, workdir, ..Previews::default() }
    }

    /// A new event: the text, thought or call it records is no longer a preview. The
    /// conversations whose preview changed.
    pub fn recorded(&mut self, e: &Event) -> Vec<Conversation> {
        let k: Session = (e.actor.clone(), e.subtask.clone());
        let d = e.data.as_ref().unwrap_or(&Value::Null);
        match e.kind() {
            EventKind::MemberMessage | EventKind::MemberThought => {
                self.said.insert(k.clone(), e.seq);
                match self.sessions.get_mut(&k) {
                    Some(s) if e.seq > s.seq && !(s.text.is_empty() && s.thought.is_empty()) => {
                        s.text.clear();
                        s.thought.clear();
                        s.heading = None;
                        self.touched(&k)
                    }
                    _ => vec![],
                }
            }
            EventKind::ToolCall => {
                let id = text(&d["callId"]);
                if id.is_empty() {
                    return vec![];
                }
                self.done.insert((k.clone(), id.clone()), e.seq);
                let removed = self.sessions.get_mut(&k).is_some_and(|s| s.tools.remove(&id).is_some());
                if removed { self.touched(&k) } else { vec![] }
            }
            EventKind::BackgroundEnded => {
                let id = text(&d["id"]);
                let removed = self.sessions.get_mut(&k).is_some_and(|s| s.background.remove(&id).is_some());
                self.done.insert((k.clone(), id), e.seq);
                if removed { self.touched(&k) } else { vec![] }
            }
            EventKind::SubagentEnded => {
                let removed = self.sessions.get_mut(&k).is_some_and(|s| s.subagents.remove(&text(&d["id"])).is_some());
                if removed { self.touched(&k) } else { vec![] }
            }
            _ => vec![],
        }
    }

    /// A frame from the sessions (`session::live`). The conversations whose preview changed.
    pub fn apply(&mut self, f: &Value) -> Vec<Conversation> {
        let k: Session = (text(&f["actor"]), f["subtask"].as_str().map(str::to_owned));
        let seq = f["seq"].as_i64().unwrap_or(0);
        match f["kind"].as_str().unwrap_or("") {
            "say" => {
                // Made before the newest record of this session: that record already holds it.
                if self.said.get(&k).is_some_and(|&s| seq < s) {
                    return vec![];
                }
                let s = self.sessions.entry(k.clone()).or_default();
                let said = text(&f["text"]);
                let leads = k.1.is_none() && k.0 == Actor::Lead.as_str();
                s.text = leads.then(|| unmarked_so_far(&said)).flatten().unwrap_or(said);
                s.thought = text(&f["thought"]);
                s.heading = match headings::newest(&s.thought) {
                    None if !s.thought.is_empty() => s.heading.take(),
                    newest => newest,
                };
                s.seq = seq;
            }
            "tool" => {
                let id = text(&f["callId"]);
                if id.is_empty() || self.done.get(&(k.clone(), id.clone())).is_some_and(|&at| seq < at) {
                    return vec![];
                }
                let (title, kind, input) = (text(&f["title"]), text(&f["tool"]), text(&f["input"]));
                let shown = if input.is_empty() { title.clone() } else { input.clone() };
                let (verb, what, mono) =
                    super::lines::label(&kind, &shown, &title, Stage::Running, &self.workdir, self.lang);
                let output = text(&f["output"]);
                let tail = (kind == "execute")
                    .then(|| {
                        output::tail(
                            &super::lines::in_workdir(&shown, &self.workdir),
                            &output,
                            truthy(&f["cut"]),
                            self.lang,
                        )
                    })
                    .flatten();
                let tool =
                    Tool { title, tool: kind, input, output, tail, status: text(&f["status"]), verb, what, mono };
                self.sessions.entry(k.clone()).or_default().tools.insert(id, tool);
            }
            "background" => {
                let id = text(&f["id"]);
                if self.done.get(&(k.clone(), id.clone())).is_some_and(|&at| seq < at) {
                    return vec![];
                }
                self.sessions.entry(k.clone()).or_default().background.insert(id, text(&f["output"]));
            }
            "subagent" => {
                let id = text(&f["id"]);
                let of = &mut self.sessions.entry(k.clone()).or_default().subagents;
                if f["over"] == true {
                    if of.remove(&id).is_none() {
                        return vec![];
                    }
                } else {
                    let doing = super::subagents::doing(&Doing::of(f), &self.workdir, self.lang);
                    of.insert(id, AtWork { doing, moved: f["moved"].as_u64().unwrap_or_default() });
                }
            }
            // What it has in the background and its subagents may go on after its turn.
            "end" => {
                let Some(Preview { background, subagents, .. }) = self.sessions.remove(&k) else { return vec![] };
                let left = Preview { background, subagents, ..Preview::default() };
                if !left.is_empty() {
                    self.sessions.insert(k.clone(), left);
                }
            }
            _ => return vec![],
        }
        self.touched(&k)
    }

    /// The conversations session `k` shows in: its subtask's, and its agent's.
    fn touched(&self, k: &Session) -> Vec<Conversation> {
        let mut shown = vec![Conversation::Member(k.0.clone())];
        if let Some(t) = &k.1 {
            shown.insert(0, Conversation::Subtask(t.clone()));
        }
        shown
    }

    /// The preview a conversation shows: a subtask's session, or one agent's (its own outside any
    /// subtask first). None when there is nothing to preview.
    pub fn of(&self, shown: &Conversation) -> Option<&Preview> {
        let found = match shown {
            Conversation::Subtask(subtask) => {
                self.sessions.iter().find(|(k, _)| k.1.as_deref() == Some(subtask.as_str())).map(|(_, s)| s)
            }
            Conversation::Member(member) => self
                .sessions
                .get(&(member.clone(), None))
                .or_else(|| self.sessions.iter().find(|(k, _)| &k.0 == member).map(|(_, s)| s)),
        };
        found.filter(|s| !s.is_empty())
    }

    /// The `live` frame a stream sends for conversations `keys`: each one's whole preview, or
    /// null for one with nothing to preview any more, going with event `seq`. The app puts it in
    /// place once the view it shows covers that event: a preview cleared because its text went on
    /// record goes in the same redraw as the record, not a moment before, which had the conversation
    /// shrink and grow back.
    pub fn frame(&self, shown: &[Conversation], seq: i64) -> Option<Value> {
        if shown.is_empty() {
            return None;
        }
        let unique: BTreeSet<&Conversation> = shown.iter().collect();
        let previews: serde_json::Map<String, Value> =
            unique.into_iter().map(|c| (c.key(), self.of(c).map_or(Value::Null, |p| json!(p)))).collect();
        Some(json!({ "previews": previews, "seq": seq }))
    }
}
