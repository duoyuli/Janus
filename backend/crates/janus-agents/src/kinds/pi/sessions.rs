//! What Pi's session records say (`Records::reader`): `sessions/<project>/<time>_<session>.jsonl`, a
//! line a message or an event. A command the person ran with `!` is a message of its own.

use crate::session_records::{Entry, EntryKind, SessionReader, Taken, person_text, text_of, time_of};
use serde_json::Value;

/// What comes back names its tool itself: nothing is kept between lines.
pub(super) struct Reader;

impl SessionReader for Reader {
    fn knows(&mut self, _call: &str, _tool: &str) {}

    fn take(&mut self, v: &Value) -> Taken {
        let mut out = Taken::default();
        let at = time_of(v);
        let text = |k: &str| v[k].as_str().map(str::to_string);
        match v["type"].as_str() {
            Some("session") => out.cwd = text("cwd"),
            Some("session_info") => out.title = text("name"),
            Some("compaction" | "branch_summary") => {
                out.entries.push(Entry::new(EntryKind::Summary, at, text("summary").unwrap_or_default()));
            }
            Some("message") => out.entries = message(&v["message"], at),
            _ => {}
        }
        out.entries.retain(Entry::says);
        out
    }
}

fn message(m: &Value, at: i64) -> Vec<Entry> {
    let text = |k: &str| m[k].as_str().unwrap_or_default();
    match m["role"].as_str() {
        Some("user") => person_text(&m["content"]).map(|t| Entry::new(EntryKind::Person, at, t)).into_iter().collect(),
        Some("assistant") => {
            let parts = m["content"].as_array().map(Vec::as_slice).unwrap_or_default();
            let mut out: Vec<Entry> = parts.iter().filter_map(|p| part(p, at)).collect();
            match m["stopReason"].as_str() {
                Some("aborted") => out.push(Entry::new(EntryKind::Interrupted, at, "")),
                Some("error") => out.push(Entry::new(EntryKind::Failure, at, text("errorMessage"))),
                _ => {}
            }
            out
        }
        Some("toolResult") => {
            let kind = if m["isError"] == true { EntryKind::Failure } else { EntryKind::Output };
            vec![Entry::new(kind, at, text_of(&m["content"])).of(text("toolName"), text("toolCallId"))]
        }
        Some("bashExecution") => {
            let failed = m["exitCode"].as_i64().is_some_and(|c| c != 0);
            let kind = if failed { EntryKind::Failure } else { EntryKind::Output };
            vec![
                Entry::new(EntryKind::Person, at, format!("! {}", text("command"))),
                Entry::new(kind, at, text("output")).of("bash", ""),
            ]
        }
        _ => vec![],
    }
}

fn part(p: &Value, at: i64) -> Option<Entry> {
    let text = |k: &str| p[k].as_str().unwrap_or_default();
    Some(match p["type"].as_str()? {
        "text" => Entry::new(EntryKind::Message, at, text("text")),
        "thinking" => Entry::new(EntryKind::Thought, at, text("thinking")),
        "toolCall" => Entry::called(at, text("name"), text("id"), &p["arguments"]),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_turn_reads_as_who_said_and_did_what() {
        use EntryKind::*;
        let m = |v: Value| json!({ "type": "message", "message": v, "timestamp": "2026-12-01T08:00:00Z" });
        let lines = [
            json!({ "type": "session", "cwd": "/work/notes" }),
            m(
                json!({ "role": "user", "content": [{ "type": "text", "text": "<skill name=\"x\" location=\"y\">\n全文\n</skill>\n\n整理笔记" }] }),
            ),
            m(json!({ "role": "assistant", "content": [
                { "type": "thinking", "thinking": "看目录" },
                { "type": "toolCall", "id": "1", "name": "bash", "arguments": { "command": "ls" } }
            ], "stopReason": "toolUse" })),
            m(
                json!({ "role": "toolResult", "toolCallId": "1", "toolName": "bash", "content": [{ "type": "text", "text": "没有权限" }], "isError": true }),
            ),
            m(json!({ "role": "assistant", "content": [{ "type": "text", "text": "读不了" }], "stopReason": "stop" })),
            m(json!({ "role": "bashExecution", "command": "pwd", "output": "/work", "exitCode": 0 })),
            m(json!({ "role": "assistant", "content": [], "stopReason": "error", "errorMessage": "429" })),
            m(json!({ "role": "assistant", "content": [], "stopReason": "aborted" })),
            json!({ "type": "compaction", "summary": "前面聊了笔记" }),
        ];
        let read: Vec<(EntryKind, String)> =
            lines.iter().flat_map(|l| Reader.take(l).entries).map(|e| (e.kind, e.line.unwrap_or(e.text))).collect();
        let want = [
            (Person, "整理笔记"),
            (Thought, "看目录"),
            (Call, "ls"),
            (Failure, "没有权限"),
            (Message, "读不了"),
            (Person, "! pwd"),
            (Output, "/work"),
            (Failure, "429"),
            (Interrupted, ""),
            (Summary, "前面聊了笔记"),
        ];
        assert_eq!(read, want.map(|(k, t)| (k, t.to_string())));
        assert_eq!(Reader.take(&lines[0]).cwd.as_deref(), Some("/work/notes"));
    }
}
