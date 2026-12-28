//! What the records an agent keeps of its sessions say, entry by entry: what the person said and
//! answered, what they turned down or cut short, what the agent said, each call it made and how that
//! came back. How a line of a kind's records reads is its driver's (`Records::reader`); what an entry
//! is, and what counts as the person's own words, is here, the same for every kind.
//!
//! What a program put in the person's turn is no entry: system reminders, a skill's text, a
//! heartbeat, the instructions files (`typed`).

use janus_base::text::{one_line, squash};
use janus_base::wire_enum;
use serde_json::Value;
use std::collections::HashMap;

wire_enum! {
    /// What an entry of a session is.
    pub enum EntryKind {
        /// What the person said.
        Person = "said",
        /// What they answered when asked: a question with its answer, a plan agreed to.
        Answer = "answered",
        /// What they turned down: why when they said so, `tool` what it was of.
        Refusal = "refused",
        /// They stopped the agent.
        Interrupted = "stopped",
        /// What the agent said. The last of a turn is what the turn came to.
        Message = "replied",
        /// A plan it put to the person.
        Plan = "planned",
        /// A call of a tool, in one line.
        Call = "called",
        /// A call, or a turn, that failed: what it came back with.
        Failure = "went_wrong",
        /// What the agent thought.
        Thought = "thought",
        /// What a call came back with.
        Output = "came_back",
        /// What the agent's program wrote in place of an older part of the session.
        Summary = "summed_up",
    }
}

impl EntryKind {
    /// Whether what it says is kept. Of the others only that they are there: they are long, seldom
    /// asked for, and read again from where the session is (`reread`).
    pub fn kept(self) -> bool {
        !matches!(self, EntryKind::Thought | EntryKind::Output | EntryKind::Summary)
    }

    /// Whether the person said or did it themselves.
    pub fn of_person(self) -> bool {
        matches!(self, EntryKind::Person | EntryKind::Answer | EntryKind::Refusal | EntryKind::Interrupted)
    }
}

/// One entry, as read.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub kind: EntryKind,
    /// When (ms); 0 when the record does not say.
    pub at: i64,
    /// What it says, whole: a call's whole input.
    pub text: String,
    /// A call in one line; none for every other entry.
    pub line: Option<String>,
    /// The tool, for a call and what came of it.
    pub tool: String,
    /// The call's id, for a call and what came of it.
    pub call: String,
}

impl Entry {
    pub fn new(kind: EntryKind, at: i64, text: impl Into<String>) -> Entry {
        Entry { kind, at, text: text.into(), line: None, tool: String::new(), call: String::new() }
    }

    /// The call `id` of `tool` with `input`.
    pub fn called(at: i64, tool: &str, id: &str, input: &Value) -> Entry {
        let whole = match input {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            v => serde_json::to_string_pretty(v).unwrap_or_default(),
        };
        Entry { line: Some(call_line(input)), ..Entry::new(EntryKind::Call, at, whole).of(tool, id) }
    }

    /// This entry, of call `id` of `tool`.
    pub fn of(mut self, tool: &str, id: &str) -> Entry {
        (self.tool, self.call) = (tool.to_string(), id.to_string());
        self
    }

    /// Whether it says anything: an empty message or output is no entry. A refusal and a stop say
    /// something by being there, and so does a call with no input.
    pub fn says(&self) -> bool {
        matches!(self.kind, EntryKind::Call | EntryKind::Refusal | EntryKind::Interrupted)
            || !self.text.trim().is_empty()
    }
}

/// What one line of a session's records says.
#[derive(Debug, Default)]
pub struct Taken {
    pub entries: Vec<Entry>,
    /// The folder the session ran in.
    pub cwd: Option<String>,
    /// What the session is called from here on.
    pub title: Option<String>,
    /// The person gave it that title: one the agent makes up later does not replace it.
    pub named: bool,
    /// The session is one an agent held with another of its own: the person is not in it.
    pub aside: bool,
}

/// Reads a session's records line by line, in order.
pub trait SessionReader: Send {
    /// A call made before the line it goes on from: what comes back names only its id.
    fn knows(&mut self, call: &str, tool: &str);

    fn take(&mut self, line: &Value) -> Taken;
}

/// The calls whose return has not been read yet: the tool by the call's id.
#[derive(Default)]
pub(crate) struct Calls(HashMap<String, String>);

impl Calls {
    pub(crate) fn made(&mut self, id: &str, tool: &str) {
        self.0.insert(id.to_string(), tool.to_string());
    }

    /// The tool of call `id`, which came back; empty when it was not seen being made.
    pub(crate) fn back(&mut self, id: &str) -> String {
        self.0.remove(id).unwrap_or_default()
    }
}

/// How much of a call its line shows.
const CALL_LINE: usize = 300;

/// A call's input in one line: what it is mostly about, else all of it.
pub fn call_line(input: &Value) -> String {
    /// The arguments that say what a call is about, the most telling first.
    const TELLING: &[&str] = &[
        "command",
        "cmd",
        "file_path",
        "path",
        "pattern",
        "query",
        "url",
        "questions",
        "question",
        "description",
        "prompt",
        "skill",
        "name",
    ];
    let Some(o) = input.as_object() else { return one_line(&plain(input), CALL_LINE) };
    let told = TELLING.iter().filter_map(|k| o.get(*k)).map(plain).find(|t| !t.trim().is_empty());
    one_line(&told.unwrap_or_else(|| if o.is_empty() { String::new() } else { input.to_string() }), CALL_LINE)
}

/// An argument as text: a command given word by word as the line it is, without the shell that runs it.
fn plain(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Array(a) if !a.is_empty() && a.iter().all(Value::is_string) => {
            let words: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
            match words.as_slice() {
                [_, flag, line] if matches!(*flag, "-c" | "-lc" | "-Command") => line.to_string(),
                _ => words.join(" "),
            }
        }
        v => v.to_string(),
    }
}

/// When a line was written: `timestamp`, as text or in milliseconds.
pub(crate) fn time_of(v: &Value) -> i64 {
    match &v["timestamp"] {
        Value::String(s) => s.parse::<jiff::Timestamp>().map_or(0, |t| t.as_millisecond()),
        t => t.as_i64().or_else(|| t.as_f64().map(|f| f as i64)).unwrap_or(0),
    }
}

/// The text of a message's or a result's content: a string, or its parts that are text.
pub(crate) fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// What the person typed of a turn's `content`, and how many pictures they sent with it, as one
/// text; none when they typed and sent nothing.
pub(crate) fn person_text(content: &Value) -> Option<String> {
    let (texts, pictures) = match content {
        Value::String(s) => (vec![s.as_str()], 0),
        Value::Array(parts) => (
            parts.iter().filter_map(|p| p["text"].as_str()).collect(),
            parts.iter().filter(|p| matches!(p["type"].as_str(), Some("image" | "input_image"))).count(),
        ),
        _ => return None,
    };
    let said: Vec<String> = texts.into_iter().filter_map(typed).collect();
    let text = said.join("\n");
    // A picture its text names already is not told again.
    if pictures > 0 && !text.contains("[Image") {
        return Some(format!("{text}\n[Image ×{pictures}]").trim().to_string());
    }
    (!text.is_empty()).then_some(text)
}

/// The tags agents' programs put around what they add to the person's turn.
const ADDED: &[&str] = &[
    "system-reminder",
    "system_reminder",
    "local-command-caveat",
    "local-command-stdout",
    "local-command-stderr",
    "command-message",
    "bash-stdout",
    "bash-stderr",
    "task-notification",
    "teammate-message",
    "agent-message",
    "cross-session-message",
    "heartbeat",
    "environment_context",
    "user_instructions",
    "INSTRUCTIONS",
    "permissions",
    "collaboration_mode",
    "turn_aborted",
    "subagent_notification",
    "user_shell_command",
    "hook_prompt",
    "ide_opened_file",
    "ide_selection",
    "skills_instructions",
    "skill",
];
/// How the texts they add without a tag begin.
const BEGINS: &[&str] = &["Caveat:", "# AGENTS.md instructions", "Base directory for this skill:"];

/// The person's own words in `text`, without what a program added; none when nothing is left. What
/// they typed themselves stays whole, tags and all, when it is no tag of a program's.
pub fn typed(text: &str) -> Option<String> {
    let mut text = without(text, "system-reminder");
    loop {
        let t = text.trim_start();
        let Some(tag) = ADDED.iter().find(|tag| opens(t, tag)) else { break };
        // One that never closes is all there is.
        let close = format!("</{tag}>");
        let rest = t.find(&close).map(|at| t[at + close.len()..].to_string())?;
        text = rest;
    }
    let t = text.trim();
    (!t.is_empty() && !BEGINS.iter().any(|b| t.starts_with(b))).then(|| t.to_string())
}

/// Whether `t` begins with the tag `tag`, with or without attributes.
fn opens(t: &str, tag: &str) -> bool {
    t.strip_prefix('<')
        .and_then(|t| t.strip_prefix(tag))
        .is_some_and(|rest| rest.starts_with(|c: char| c == '>' || c.is_whitespace()))
}

/// `text` without what stands between the tags `tag`, wherever they are.
fn without(text: &str, tag: &str) -> String {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(&open) {
        let Some(end) = rest[at..].find(&close) else { break };
        out.push_str(&rest[..at]);
        rest = &rest[at + end + close.len()..];
    }
    out + rest
}

/// What stands between `<tag>` and `</tag>` in `text`.
pub(crate) fn within<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let from = text.find(&open)? + open.len();
    let to = text[from..].find(&close)?;
    Some(text[from..from + to].trim())
}

/// A question and its answer as one text, the way an answer is kept.
pub fn question_and_answer(question: &str, answer: &str) -> String {
    match squash(question) {
        q if q.is_empty() => answer.trim().to_string(),
        q => format!("{q} → {}", answer.trim()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// What a program put in the person's turn goes; what they typed stays, a tag of their own too.
    #[test]
    fn only_what_the_person_typed_is_theirs() {
        assert_eq!(typed("修一下登录").as_deref(), Some("修一下登录"));
        assert_eq!(typed("修一下\n<system-reminder>\n别说\n</system-reminder>").as_deref(), Some("修一下"));
        assert_eq!(typed("<ide_opened_file>a.rs</ide_opened_file>\n看这里").as_deref(), Some("看这里"));
        assert_eq!(typed("<skill name=\"x\">\n很长\n</skill>\n\n用中文").as_deref(), Some("用中文"));
        assert_eq!(typed("<div>这段为什么不居中</div>").as_deref(), Some("<div>这段为什么不居中</div>"));
        assert_eq!(typed("<skills>是什么").as_deref(), Some("<skills>是什么"), "another tag that begins alike");
        for not in [
            "",
            "  ",
            "<heartbeat>醒来</heartbeat>",
            "<environment_context>\n  <cwd>/x</cwd>",
            "<task-notification id=\"1\">done</task-notification>",
            "# AGENTS.md instructions for /x",
            "Base directory for this skill: /x",
        ] {
            assert_eq!(typed(not), None, "{not}");
        }
    }

    #[test]
    fn a_call_is_told_in_one_line() {
        assert_eq!(call_line(&json!({ "command": "ls\n  -la", "description": "列出" })), "ls -la");
        assert_eq!(call_line(&json!({ "command": ["bash", "-lc", "cargo test"] })), "cargo test");
        assert_eq!(call_line(&json!({ "command": ["git", "status"] })), "git status");
        assert_eq!(call_line(&json!({ "x": 1 })), r#"{"x":1}"#);
        assert_eq!((call_line(&json!({})), call_line(&Value::Null)), (String::new(), String::new()));
        assert_eq!(call_line(&json!("*** Begin Patch")), "*** Begin Patch");
    }

    #[test]
    fn pictures_are_counted_once() {
        let image = json!({ "type": "image", "source": {} });
        assert_eq!(person_text(&json!([image, { "type": "text", "text": "看图" }])).unwrap(), "看图\n[Image ×1]");
        assert_eq!(person_text(&json!([image])).unwrap(), "[Image ×1]");
        assert_eq!(person_text(&json!([image, { "type": "text", "text": "[Image #1] 看" }])).unwrap(), "[Image #1] 看");
        assert_eq!(person_text(&json!([{ "type": "tool_result", "content": "x" }])), None);
    }
}
