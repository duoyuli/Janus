//! What Janus's own chats and goal runs say, from their logs: the person's messages, answers and
//! refusals, what the agents said and called, how it was delivered. What Janus told the agents
//! (`session.prompt`) is none of it. Kept in the sessions' database when the person has that source
//! (`Of`), and read whole when an agent looks at one (`Whole`, `said`).

use super::db::{Head, New, Words, shown};
use super::entries::{Listing, Telling, whole};
use anyhow::Result;
use janus_agents::session_records::{Entry, EntryKind, question_and_answer};
use janus_base::lang::Lang;
use janus_base::numbered::Record;
use janus_base::text::Clock;
use janus_kernel::records::{RecordRow, RecordsDb};
use janus_library::loops::LoopDef;
use janus_model::record::Actor;
use janus_model::record::RecordKind;
use janus_model::record::events::EventKind;
use janus_model::record::log::Event;
use janus_model::tools::{CallEnd, janus_echo};
use janus_session::InputAction;
use janus_session::RecordSnapshot;
use janus_store::Db;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// The events a session is read from.
pub(super) const KINDS: &[EventKind] = &[
    EventKind::UserMessage,
    EventKind::MessageRetracted,
    EventKind::QuestionAnswered,
    EventKind::InputAnswered,
    EventKind::ApprovalDenied,
    EventKind::SessionInterrupted,
    EventKind::RunCancelled,
    EventKind::RunRoundStopped,
    EventKind::MemberMessage,
    EventKind::MemberThought,
    EventKind::ToolCall,
    EventKind::ToolStarted,
    EventKind::ToolCompleted,
    EventKind::ResultSubmitted,
    EventKind::IssueRaised,
    EventKind::RunDelivered,
    EventKind::AttemptFailed,
    EventKind::LeadFailed,
    EventKind::RunFailed,
];

/// What asks the person something.
const ASKED: &[EventKind] =
    &[EventKind::QuestionAsked, EventKind::QuestionEscalated, EventKind::ApprovalRequested, EventKind::InputRequested];

/// The record a session is of, as its entries are read.
pub(super) struct Of {
    id: String,
    goal: Option<String>,
    snapshot: RecordSnapshot,
    /// What each request asked, by its key, read when the first answer comes.
    asked: Option<HashMap<String, String>>,
}

impl Of {
    pub(super) fn new(row: &RecordRow) -> Of {
        Of {
            id: row.id.clone(),
            goal: (row.kind == RecordKind::Goal).then(|| row.goal.trim().to_string()),
            // Of one whose members do not read, who said what is left out, not what was said.
            snapshot: RecordSnapshot::of(&row.snapshot).unwrap_or_default(),
            asked: None,
        }
    }

    /// Who it was with: a chat's agent, a goal run's team.
    pub(super) fn agent(&self) -> String {
        let members = self.snapshot.members();
        let names = || members.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(" · ");
        match (&self.goal, members.first()) {
            (None, Some(m)) if m.name != m.agent_name => format!("{} ({})", m.name, m.agent_name),
            (None, _) => names(),
            (Some(_), _) => {
                self.snapshot.team.as_ref().map(|t| t.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(names)
            }
        }
    }

    /// The project it is in, else its folder.
    pub(super) fn project(&self, row: &RecordRow) -> String {
        self.snapshot.project.as_ref().map(|p| p.name.clone()).filter(|n| !n.is_empty()).unwrap_or(row.workdir.clone())
    }

    /// A goal run's goal, the first thing the person said in it, or the agent of the chat or the Loop that
    /// dispatched it.
    pub(super) fn first(&self, db: &Db, row: &RecordRow) -> Result<Option<New>> {
        let Some(goal) = self.goal.clone().filter(|g| !g.is_empty()) else { return Ok(None) };
        let (kind, who) = match (row.origin.chat_id(), row.origin.loop_id()) {
            (Some(chat), _) => {
                let chat = db.record(chat)?.and_then(|chat| RecordSnapshot::of(&chat.snapshot).ok());
                let name = chat.and_then(|s| s.members().first().map(|m| m.name.clone()));
                (EntryKind::Message, name.unwrap_or_default())
            }
            (None, Some(of_loop)) => {
                (EntryKind::Message, db.get::<LoopDef>(of_loop)?.map(|l| l.title()).unwrap_or_default())
            }
            (None, None) => (EntryKind::Person, String::new()),
        };
        let entry = Entry::new(kind, row.created_at, goal);
        Ok(Some(New { entry, who, aside: String::new(), origin: 0, part: 0 }))
    }

    /// What request `key` asked.
    fn asked(&mut self, db: &Db, key: &str) -> Result<String> {
        if self.asked.is_none() {
            let mut all: HashMap<String, String> = HashMap::new();
            for e in db.events_of_kinds(&self.id, ASKED)? {
                let d = e.data.unwrap_or_default();
                let what = ["question", "title"].iter().find_map(|k| d[*k].as_str()).unwrap_or(&e.text);
                // One passed on to the person names only its key: what it asks came before.
                all.entry(d["key"].as_str().unwrap_or_default().to_string()).or_insert_with(|| what.to_string());
            }
            self.asked = Some(all);
        }
        Ok(self.asked.as_ref().and_then(|a| a.get(key).cloned()).unwrap_or_default())
    }

    /// The entries of event `e`, and the message it took back.
    pub(super) fn read(&mut self, db: &Db, e: &Event) -> Result<(Vec<New>, Option<String>)> {
        let null = Value::Null;
        let d = e.data.as_ref().unwrap_or(&null);
        let text = |k: &str| d[k].as_str().unwrap_or_default().trim().to_string();
        let entry = |kind, text: String| Entry::new(kind, e.ts, text);
        let by_person = e.actor() == Actor::User;
        let entries = match e.kind() {
            EventKind::MessageRetracted => return Ok((vec![], Some(text("id")))),
            EventKind::UserMessage if by_person => {
                let said = text("text");
                // Its goal is there already, and a team's `/goal` is Janus wrapping it.
                if self.goal.as_ref().is_some_and(|g| *g == said || said.starts_with("/goal")) {
                    vec![]
                } else {
                    vec![entry(EntryKind::Person, said).of("", &text("id"))]
                }
            }
            EventKind::QuestionAnswered if by_person => {
                let answer = [text("answer"), text("note")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>();
                let question = self.asked(db, &text("key"))?;
                vec![entry(EntryKind::Answer, question_and_answer(&question, &answer.join("\n")))]
            }
            EventKind::InputAnswered if by_person => {
                let question = self.asked(db, &text("key"))?;
                match d["action"].as_str().and_then(InputAction::parse) {
                    Some(InputAction::Accept) => {
                        vec![entry(EntryKind::Answer, question_and_answer(&question, &d["content"].to_string()))]
                    }
                    _ => vec![entry(EntryKind::Refusal, question)],
                }
            }
            EventKind::ApprovalDenied if by_person => vec![entry(EntryKind::Refusal, self.asked(db, &text("key"))?)],
            EventKind::SessionInterrupted | EventKind::RunCancelled | EventKind::RunRoundStopped if by_person => {
                vec![entry(EntryKind::Interrupted, e.text.clone())]
            }
            EventKind::MemberMessage => vec![entry(EntryKind::Message, text("text"))],
            EventKind::MemberThought => vec![entry(EntryKind::Thought, text("text"))],
            // Its own report of a call to Janus's tools: Janus's record of it is there.
            EventKind::ToolCall | EventKind::ToolStarted if janus_echo(d) => vec![],
            EventKind::ToolCall => called(e.ts, d),
            EventKind::ToolStarted if d["live"] != true => {
                vec![Entry::called(e.ts, &text("tool"), &text("callId"), &d["args"])]
            }
            EventKind::ToolCompleted => vec![came_back(e.ts, d, text("output"))],
            EventKind::ResultSubmitted => vec![entry(EntryKind::Message, text("summary"))],
            EventKind::IssueRaised => vec![entry(EntryKind::Message, text("what"))],
            EventKind::RunDelivered => {
                let said = [text("headline"), text("summary")];
                vec![entry(
                    EntryKind::Message,
                    said.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n"),
                )]
            }
            EventKind::AttemptFailed | EventKind::LeadFailed | EventKind::RunFailed => {
                vec![entry(EntryKind::Failure, e.text.clone())]
            }
            _ => vec![],
        };
        let (who, aside) = (self.who(e), e.subtask.clone().unwrap_or_default());
        let new =
            |(part, entry)| New { entry, who: who.clone(), aside: aside.clone(), origin: e.seq, part: part as i64 };
        Ok((entries.into_iter().enumerate().filter(|(_, e)| e.says()).map(new).collect(), None))
    }

    /// Who of a goal run's team did it, by name; nobody named for a chat, had with one agent.
    fn who(&self, e: &Event) -> String {
        let members = if self.goal.is_some() { self.snapshot.members() } else { &[] };
        let member = match e.actor() {
            Actor::Lead => members.iter().find(|m| m.lead),
            Actor::Member(id) => members.iter().find(|m| m.id == id),
            _ => None,
        };
        member.map(|m| m.name.clone()).unwrap_or_default()
    }
}

/// Who chat or goal run `row` is with, by name.
pub(crate) fn with_whom(row: &RecordRow) -> String {
    Of::new(row).agent()
}

/// All a chat or a goal run holds, straight from its log: read when it is asked for, whether or not
/// the person has the Agent sessions source. Entries are numbered from 1 in the order they came, one
/// taken back since keeping its number, so a number means the same the next time.
pub(crate) struct Whole {
    agent: String,
    entries: Vec<(Head, New)>,
}

impl Whole {
    pub(crate) fn of(db: &Db, row: &RecordRow) -> Result<Whole> {
        let mut of = Of::new(row);
        let mut all: Vec<New> = of.first(db, row)?.into_iter().collect();
        let mut taken_back = HashSet::new();
        for e in db.events_of_kinds(&row.id, KINDS)? {
            let (entries, taken) = of.read(db, &e)?;
            all.extend(entries);
            taken_back.extend(taken);
        }
        let head = |(i, new): (usize, New)| {
            let e = &new.entry;
            let head = Head {
                n: i as i64 + 1,
                kind: e.kind,
                at: e.at,
                chars: e.text.trim().chars().count(),
                who: new.who.clone(),
                aside: new.aside.clone(),
            };
            (head, new)
        };
        let gone = |e: &Entry| e.kind == EntryKind::Person && taken_back.contains(&e.call);
        let entries = all.into_iter().enumerate().map(head).filter(|(_, new)| !gone(&new.entry)).collect();
        Ok(Whole { agent: of.agent(), entries })
    }

    /// Who it was with, by name.
    pub(super) fn agent(&self) -> &str {
        &self.agent
    }

    /// Every entry, oldest first, with what heads it.
    pub(super) fn entries(&self) -> &[(Head, New)] {
        &self.entries
    }

    fn telling<'a>(&'a self, every: bool, clock: &'a Clock, l: Lang) -> Telling<'a> {
        Telling { agent: &self.agent, every, clock, l }
    }

    fn words(new: &New) -> Words {
        let e = &new.entry;
        let (tool, call) = (e.tool.clone(), e.call.clone());
        Words { text: shown(e), tool, call, origin: new.origin, part: new.part as usize }
    }

    /// A part of it: the outline or `every` entry, the latest or those `after` a number.
    pub(crate) fn listed(
        &self,
        record: &Record,
        every: bool,
        after: Option<i64>,
        clock: &Clock,
        l: Lang,
    ) -> Result<Listing> {
        let heads: Vec<Head> = self.entries.iter().map(|(h, _)| h.clone()).collect();
        let at: HashMap<i64, usize> = heads.iter().enumerate().map(|(i, h)| (h.n, i)).collect();
        self.telling(every, clock, l).listed(record, &heads, after, |h| Ok(Self::words(&self.entries[at[&h.n]].1)))
    }

    /// Entry `n` in full, or the part of a long one that matches `words`; none when there is none.
    pub(crate) fn entry(&self, n: i64, words: Option<&str>, clock: &Clock, l: Lang) -> Option<String> {
        let (h, new) = self.entries.iter().find(|(h, _)| h.n == n)?;
        let head = self.telling(true, clock, l).head(h, &Self::words(new));
        Some(format!("{head}\n{}", whole(new.entry.text.trim(), words, l)))
    }
}

/// An agent's call, recorded once it ended: the call, then what it came back with.
fn called(at: i64, d: &Value) -> Vec<Entry> {
    let tool = match (d["mcp"]["server"].as_str(), d["mcp"]["tool"].as_str()) {
        (Some(server), Some(tool)) => format!("{server}.{tool}"),
        _ => d["tool"].as_str().unwrap_or_default().to_string(),
    };
    let line = d["input"].as_str().unwrap_or_default();
    let mut call = Entry::new(EntryKind::Call, at, d["full"]["input"].as_str().unwrap_or(line))
        .of(&tool, d["callId"].as_str().unwrap_or_default());
    call.line = Some(line.to_string());
    let output = d["full"]["output"].as_str().or(d["output"].as_str()).unwrap_or_default();
    let mut back = came_back(at, d, output.to_string());
    back.tool = tool;
    vec![call, back]
}

fn came_back(at: i64, d: &Value, output: String) -> Entry {
    let failed = d["exit"].as_i64().is_some_and(|c| c != 0)
        || d["status"].as_str().and_then(CallEnd::parse) == Some(CallEnd::Failed);
    let kind = if failed { EntryKind::Failure } else { EntryKind::Output };
    Entry::new(kind, at, output).of(d["tool"].as_str().unwrap_or_default(), d["callId"].as_str().unwrap_or_default())
}
