//! All a subagent did, as the events a conversation of its own would have: kept in memory alone, folded
//! from its session updates as `turn` records those of a session. The view draws it with what draws every
//! conversation (`janus_view::subagents`).

use crate::acp::updates::{Turn, event_for, merge_call, tool_started};
use crate::calls;
use crate::turn::summarize_input;
use janus_model::record::events::EventKind;
use janus_model::record::log::{Ev, Event, ev};
use janus_model::record::{Actor, LogOwner};
use janus_model::tools::CallEnd;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::Path;

/// How much of one is kept: past either, its oldest goes (`Transcript::cut`). One that reads a whole
/// repository would else grow for as long as the service runs.
const EVENTS: usize = 3_000;
const BYTES: usize = 6_000_000;

/// What a subagent is at, for its one line where it was handed the work.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Doing {
    /// It said nothing yet.
    #[default]
    Starting,
    Thinking,
    Writing,
    /// In a call, or its last one came back and nothing followed yet (`over`).
    Call {
        tool: String,
        title: String,
        input: String,
        over: bool,
    },
}

#[derive(Default)]
pub struct Transcript {
    events: VecDeque<(Event, usize)>,
    bytes: usize,
    /// How many of its first events are no longer kept.
    cut: usize,
    last_seq: i64,
    turn: Turn,
    /// The seq of the message or thought being written, which its next piece goes on.
    open: Option<(i64, EventKind)>,
    /// The call that came back last and its record: Codex's replay has what it gave back in an update after that.
    back: Option<(String, Value, i64)>,
    /// The `tool.started` of each call still out.
    running: HashMap<String, i64>,
    pub calls: usize,
    doing: Doing,
}

impl Transcript {
    /// One that was told `prompt`, when the agent says what.
    pub fn new(prompt: &str, now: i64) -> Transcript {
        let mut t = Transcript::default();
        if !prompt.is_empty() {
            t.told(prompt, now);
        }
        t
    }

    fn push(&mut self, e: Ev, now: i64) -> i64 {
        let e = e.into_event("", LogOwner::Solo);
        self.add(Event { ts: now, ..e })
    }

    /// Put `e` on it, as its next event.
    pub(super) fn add(&mut self, e: Event) -> i64 {
        self.last_seq += 1;
        let size = e.data.as_ref().map_or(0, weight);
        self.bytes += size;
        self.events.push_back((Event { seq: self.last_seq, ..e }, size));
        while self.events.len() > EVENTS || (self.bytes > BYTES && self.events.len() > 1) {
            self.cut += 1;
            self.bytes -= self.events.pop_front().map_or(0, |(_, size)| size);
        }
        self.last_seq
    }

    /// It handed work to one of its own, or that one ended (`e`): what it says next is a message of its own.
    pub(super) fn hand_on(&mut self, e: Event) {
        self.open = None;
        self.add(e);
    }

    fn at(&mut self, seq: i64) -> Option<&mut (Event, usize)> {
        let first = self.events.front()?.0.seq;
        self.events.get_mut(usize::try_from(seq - first).ok()?)
    }

    fn told(&mut self, text: &str, now: i64) {
        self.push(ev(EventKind::UserMessage, Actor::Lead, "").to(Actor::Lead).data(json!({ "text": text })), now);
    }

    /// Its next piece of a message or a thought: on to the one being written, else a new one.
    fn say(&mut self, kind: EventKind, piece: &str, now: i64) {
        if piece.is_empty() {
            return;
        }
        let open = self.open.filter(|(_, k)| *k == kind).map(|(seq, _)| seq);
        if let Some((e, size)) = open.and_then(|seq| self.at(seq)) {
            let began = e.ts;
            if let Some(d) = e.data.as_mut() {
                if let Value::String(text) = &mut d["text"] {
                    text.push_str(piece);
                }
                if kind == EventKind::MemberThought {
                    d["ms"] = json!((now - began).max(0));
                }
            }
            *size += piece.len();
            self.bytes += piece.len();
            return;
        }
        let data = match kind {
            EventKind::MemberThought => json!({ "text": piece, "ms": 0 }),
            _ => json!({ "text": piece }),
        };
        let seq = self.push(ev(kind, Actor::Lead, "").data(data), now);
        self.open = Some((seq, kind));
    }

    /// Its session update `u`, which came at `now`. `by`: the agent that runs it.
    pub fn take(&mut self, u: &Value, now: i64, cwd: &Path, by: &calls::Caller) {
        let piece = || u["content"]["text"].as_str().unwrap_or_default();
        match u["sessionUpdate"].as_str().unwrap_or_default() {
            "agent_message_chunk" => {
                self.say(EventKind::MemberMessage, piece(), now);
                self.doing = Doing::Writing;
            }
            "agent_thought_chunk" => {
                self.say(EventKind::MemberThought, piece(), now);
                self.doing = Doing::Thinking;
            }
            // What it was told, known already where the agent said it as it handed out the work.
            "user_message_chunk" => self.hear(piece(), now),
            "tool_call" | "tool_call_update" => self.call(u, now, cwd, by),
            "plan" | "notice" => {
                if let Some((kind, text, data)) = event_for(u, &mut self.turn) {
                    self.push(ev(kind, Actor::Lead, text).data(data), now);
                }
            }
            _ => {}
        }
    }

    fn hear(&mut self, piece: &str, now: i64) {
        let told = self.events.back().filter(|(e, _)| e.kind() == EventKind::UserMessage).map(|(e, _)| e.seq);
        match told {
            Some(seq) if self.open == Some((seq, EventKind::UserMessage)) => {
                self.say(EventKind::UserMessage, piece, now);
            }
            Some(_) => {}
            None => {
                self.told(piece, now);
                self.open = Some((self.last_seq, EventKind::UserMessage));
            }
        }
    }

    fn call(&mut self, u: &Value, now: i64, cwd: &Path, by: &calls::Caller) {
        let id = u["toolCallId"].as_str().unwrap_or_default().to_string();
        let first = !self.turn.tools.contains_key(&id);
        if first && u["sessionUpdate"] == "tool_call_update" && self.events.iter().rev().any(|(e, _)| of_call(e, &id)) {
            return self.gave_back(&id, u, cwd, by);
        }
        self.open = None;
        let entry = self.turn.tools.entry(id.clone()).or_insert_with(|| json!({}));
        merge_call(entry, u);
        let title = entry["title"].as_str().unwrap_or("工具调用").to_string();
        let input = summarize_input(&entry["rawInput"], &title);
        let ended = calls::ended(entry);
        self.doing = Doing::Call {
            tool: entry["kind"].as_str().unwrap_or("tool").to_string(),
            title: title.clone(),
            input: input.clone(),
            over: ended.is_some(),
        };
        if first {
            self.calls += 1;
            self.turn.started.insert(id.clone(), now);
        }
        match ended {
            Some(how) => self.came_back(&id, how, now, cwd, by),
            None if first => {
                let data = tool_started(&id, entry, &input, by);
                let seq = self.push(ev(EventKind::ToolStarted, Actor::Lead, title).data(data), now);
                self.running.insert(id, seq);
            }
            None => {}
        }
    }

    fn came_back(&mut self, id: &str, how: CallEnd, now: i64, cwd: &Path, by: &calls::Caller) {
        let Some(entry) = self.turn.tools.remove(id) else { return };
        self.running.remove(id);
        let ms = self.turn.started.remove(id).map(|at| now - at);
        let mut data = calls::record(id, &entry, how, cwd, ms, by);
        let changed = crate::edits::edits(&entry, cwd);
        if !changed.is_empty() {
            data["diffs"] = json!(changed);
        }
        let title = entry["title"].as_str().unwrap_or("工具调用");
        let seq = self.push(ev(EventKind::ToolCall, Actor::Lead, title).data(data), now);
        self.back = Some((id.to_string(), entry, seq));
    }

    /// A word more of call `id`, which is on record: what it gave back, when that has nothing yet.
    fn gave_back(&mut self, id: &str, u: &Value, cwd: &Path, by: &calls::Caller) {
        let Some((_, entry, seq)) = self.back.as_mut().filter(|(back, ..)| back == id) else { return };
        merge_call(entry, u);
        let (entry, seq) = (entry.clone(), *seq);
        let how = calls::ended(&entry).unwrap_or(CallEnd::Completed);
        let whole = calls::record(id, &entry, how, cwd, None, by);
        let Some((e, size)) = self.at(seq) else { return };
        let Some(data) = e.data.as_mut().filter(|d| d["output"].as_str().is_none_or(str::is_empty)) else { return };
        data["output"] = whole["output"].clone();
        let more = weight(&data["output"]);
        *size += more;
        self.bytes += more;
    }

    /// It is at work no more: a call still out never comes back.
    pub fn over(&mut self, now: i64, cwd: &Path, by: &calls::Caller) {
        self.open = None;
        let mut out: Vec<String> = self.turn.tools.keys().cloned().collect();
        out.sort();
        for id in out {
            self.came_back(&id, CallEnd::Cancelled, now, cwd, by);
        }
    }

    /// It ended at `at`, for one read back without the times of what it did.
    pub(super) fn ended_at(&mut self, at: i64) {
        if let Some((e, _)) = self.events.back_mut() {
            e.ts = e.ts.max(at);
        }
    }

    pub fn doing(&self) -> &Doing {
        &self.doing
    }

    /// What it said last: its answer, once it ended.
    pub fn answer(&self) -> String {
        let said = self.events.iter().rev().find(|(e, _)| e.kind() == EventKind::MemberMessage);
        let text = said.and_then(|(e, _)| e.data.as_ref()?["text"].as_str());
        text.unwrap_or_default().trim().to_string()
    }

    /// Its events as they stand, and how many before them are no longer kept. A call still out has what it
    /// gave back so far.
    pub fn read(&self) -> (Vec<Event>, usize) {
        let mut events: Vec<Event> = self.events.iter().map(|(e, _)| e.clone()).collect();
        let first = events.first().map_or(0, |e| e.seq);
        for (id, seq) in &self.running {
            let at = usize::try_from(seq - first).ok().and_then(|i| events.get_mut(i));
            let (Some(e), Some(entry)) = (at, self.turn.tools.get(id)) else { continue };
            let title = entry["title"].as_str().unwrap_or("工具调用");
            if let Some(d) = e.data.as_mut() {
                d["tool"] = json!(entry["kind"].as_str().unwrap_or("tool"));
                d["input"] = json!(summarize_input(&entry["rawInput"], title));
                d["output"] = json!(crate::live::tool_tail(entry).0);
            }
            e.text = title.to_string();
        }
        (events, self.cut)
    }
}

/// Whether `e` is the record of call `id`.
fn of_call(e: &Event, id: &str) -> bool {
    e.kind() == EventKind::ToolCall && e.data.as_ref().is_some_and(|d| d["callId"] == id)
}

/// About how much memory `v` takes: its text.
fn weight(v: &Value) -> usize {
    match v {
        Value::String(s) => s.len(),
        Value::Array(a) => a.iter().map(weight).sum(),
        Value::Object(o) => o.values().map(weight).sum::<usize>() + 32 * o.len(),
        _ => 8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude() -> calls::Caller {
        calls::Caller::new(janus_agents::kinds::AgentKind::Claude, "r1")
    }

    fn said(kind: &str, text: &str) -> Value {
        json!({ "sessionUpdate": kind, "content": { "type": "text", "text": text } })
    }

    fn kinds(t: &Transcript) -> Vec<(i64, String)> {
        t.read().0.iter().map(|e| (e.seq, e.kind.clone())).collect()
    }

    /// Words go on in the same event, so its row keeps its place while they come; a call's record takes the
    /// place of its running line; one still out at the end is cancelled.
    #[test]
    fn it_reads_as_a_conversation() {
        let mut t = Transcript::new("数一下 a.txt 有几行", 1);
        let take = |t: &mut Transcript, u: Value, now| t.take(&u, now, Path::new("/w"), &claude());
        take(&mut t, said("user_message_chunk", "数一下 a.txt 有几行"), 1);
        take(&mut t, said("agent_thought_chunk", "先"), 10);
        take(&mut t, said("agent_thought_chunk", "看看"), 30);
        assert_eq!(t.doing(), &Doing::Thinking);
        let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "c1", "title": "wc -l a.txt", "kind": "execute",
            "status": "in_progress", "rawInput": { "command": "wc -l a.txt" } });
        take(&mut t, call, 40);
        let piece = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1",
            "_meta": { "terminal_output_delta": { "data": "3 a.txt\n" } } });
        take(&mut t, piece, 50);
        assert!(matches!(t.doing(), Doing::Call { input, over: false, .. } if input == "wc -l a.txt"));
        let (events, _) = t.read();
        assert_eq!(events[1].data.as_ref().unwrap()["ms"], 20);
        assert_eq!(events[2].data.as_ref().unwrap()["output"], "3 a.txt");
        take(&mut t, json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed" }), 90);
        take(&mut t, json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed" }), 91);
        // A replay may say what a call gave back once it is over.
        let whole = json!({ "sessionUpdate": "tool_call", "toolCallId": "r", "title": "ls", "kind": "execute", "status": "completed" });
        let mut replayed = Transcript::default();
        take(&mut replayed, whole, 1);
        let gave = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "r",
            "_meta": { "terminal_output_delta": { "data": "a.txt\n" }, "terminal_exit": { "exit_code": 0 } } });
        take(&mut replayed, gave, 1);
        assert_eq!(replayed.read().0[0].data.as_ref().unwrap()["output"], "a.txt");
        take(&mut t, said("agent_message_chunk", "3 "), 100);
        take(&mut t, said("agent_message_chunk", "行"), 110);
        assert_eq!(t.answer(), "3 行");
        take(
            &mut t,
            json!({ "sessionUpdate": "tool_call", "toolCallId": "c2", "title": "sleep", "kind": "execute" }),
            120,
        );
        t.over(200, Path::new("/w"), &claude());
        let want = [
            "user.message",
            "member.thought",
            "tool.started",
            "tool.call",
            "member.message",
            "tool.started",
            "tool.call",
        ];
        assert_eq!(kinds(&t), (1..).zip(want.map(str::to_owned)).collect::<Vec<_>>());
        let (events, cut) = t.read();
        assert_eq!((events[3].data.as_ref().unwrap()["ms"].as_i64(), cut, t.calls), (Some(50), 0, 2));
        assert_eq!(events[6].data.as_ref().unwrap()["status"], "cancelled");
    }

    /// However much it does, what is kept of it stays within bounds, and says that it was cut.
    #[test]
    fn a_long_one_keeps_its_newest() {
        let mut t = Transcript::new("读完整个仓库", 0);
        let page = "x".repeat(15_000);
        for i in 0..4_000 {
            let call = json!({ "sessionUpdate": "tool_call", "toolCallId": format!("c{i}"), "title": "cat", "kind": "read",
                "status": "completed", "content": [{ "type": "content", "content": { "type": "text", "text": page } }] });
            t.take(&call, i, Path::new("/w"), &claude());
        }
        let (events, cut) = t.read();
        assert!(t.bytes <= BYTES && events.len() <= EVENTS, "{} {}", t.bytes, events.len());
        assert_eq!((events.len() + cut, t.calls), (4_001, 4_000));
        assert_eq!(events.last().unwrap().seq, 4_001);
    }
}
