//! What a finished tool call leaves on record (`tool.call`): beside the one-line summaries of its
//! input and output, the input in full and the end of its output (each up to `FULL` characters),
//! and how it ended.
// @project-doc docs/interfaces/20261031-acp_integration.md#session_view

use super::turn::{summarize_input, summarize_output, unwrap_output};
use crate::text::{clip, tail};
use serde_json::{Value, json};

/// How many characters of a call's input (its start) and output (its end, as a terminal keeps the
/// latest) are kept on record. Agents cut what they read of a command's output themselves (Claude
/// Code at 30000 characters); 16000 keeps a test run's failures and summary in a few kilobytes per
/// call.
pub(super) const FULL: usize = 16_000;

/// How the call ended, once it did: `completed`, `failed` or `cancelled`. A call Claude Code
/// stopped because the turn was interrupted comes back as failed with
/// `_meta.claudeCode.nonExecutionKind`; ACP v2 says `cancelled` itself.
pub(super) fn ended(call: &Value) -> Option<&'static str> {
    let aborted = matches!(call["_meta"]["claudeCode"]["nonExecutionKind"].as_str(), Some("interrupted" | "cancelled"));
    match call["status"].as_str()? {
        "completed" => Some("completed"),
        "failed" if aborted => Some("cancelled"),
        "failed" => Some("failed"),
        "cancelled" => Some("cancelled"),
        _ => None,
    }
}

/// The record of call `id` that ended as `status`.
pub(super) fn record(id: &str, call: &Value, status: &str) -> Value {
    let title = call["title"].as_str().unwrap_or("工具调用");
    let input = summarize_input(&call["rawInput"], title);
    let output = summarize_output(call);
    let mut data = json!({
        "callId": id,
        "tool": call["kind"].as_str().unwrap_or("tool"),
        "input": input,
        "output": output,
        "status": status,
    });
    let mut full = serde_json::Map::new();
    let whole = full_input(&call["rawInput"]);
    let n = whole.chars().count();
    if !whole.is_empty() && whole != input {
        full.insert("input".into(), json!(clip(&whole, FULL)));
        if n > FULL {
            full.insert("inputChars".into(), json!(n));
        }
    }
    let out = output_text(call);
    let n = out.chars().count();
    if !out.trim().is_empty() && out.trim() != output {
        full.insert("output".into(), json!(tail(&out, FULL)));
        if n > FULL {
            full.insert("outputChars".into(), json!(n));
        }
    }
    if !full.is_empty() {
        data["full"] = Value::Object(full);
    }
    data
}

/// A call's whole input: a command as it was run, else its arguments as indented JSON.
fn full_input(raw: &Value) -> String {
    match raw {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => match &v["command"] {
            Value::Array(parts) => parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "),
            Value::String(s) => s.clone(),
            _ => serde_json::to_string_pretty(v).unwrap_or_default(),
        },
    }
}

/// Everything a call gave back as text: what its content says, the output its command wrote
/// (`_meta.terminal_output`), else its raw output. Codex wraps a command's output in a JSON
/// envelope and an MCP call's in `{result, error}`; the text a person would read comes out.
pub(super) fn output_text(call: &Value) -> String {
    let mut parts: Vec<String> = call["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["content"]["text"].as_str().map(unwrap_output))
        .collect();
    if let Some(t) = call["_meta"]["terminal_output"]["data"].as_str() {
        parts.push(t.to_string());
    }
    if parts.iter().all(|p| p.trim().is_empty()) {
        return match &call["rawOutput"] {
            Value::Null => String::new(),
            Value::String(s) => unwrap_output(s),
            v => raw_text(v).unwrap_or_else(|| unwrap_output(&v.to_string())),
        };
    }
    parts.join("\n")
}

/// The text of a raw output Janus knows the shape of: a command's (`output`, `stdout`), an MCP
/// call's through Codex (`{result, error}`).
fn raw_text(v: &Value) -> Option<String> {
    if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
        return Some(e["message"].as_str().or(e.as_str()).map_or_else(|| e.to_string(), str::to_owned));
    }
    let texts: Vec<&str> = v["result"]["content"].as_array()?.iter().filter_map(|c| c["text"].as_str()).collect();
    Some(texts.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Value {
        json!([{ "type": "content", "content": { "type": "text", "text": t } }])
    }

    /// The summaries stay short; the record keeps the whole input and the end of a long output,
    /// saying how long it was.
    #[test]
    fn a_call_keeps_its_whole_input_and_the_end_of_its_output() {
        let long: String = (1..=3000).map(|i| format!("line {i}\n")).collect();
        let cmd = "cargo test --workspace -- --nocapture ".repeat(10);
        let call = json!({ "kind": "execute", "title": "cargo test", "rawInput": { "command": cmd }, "status": "completed", "content": text(&long) });
        let r = record("c1", &call, "completed");
        assert!(r["input"].as_str().unwrap().ends_with('…'), "the summary is clipped");
        assert_eq!(r["full"]["input"], cmd.trim(), "the whole command");
        assert!(r["full"].get("inputChars").is_none());
        let out = r["full"]["output"].as_str().unwrap();
        assert_eq!(out.chars().count(), FULL);
        assert!(out.ends_with("line 3000\n"), "the end is kept");
        assert_eq!(r["full"]["outputChars"].as_u64(), Some(long.chars().count() as u64));
        // Short ones are their summaries: nothing more is kept.
        let short = json!({ "kind": "read", "title": "Read a.rs", "rawInput": { "path": "/w/a.rs" }, "content": text("fn a() {}") });
        let r = record("c2", &short, "completed");
        assert_eq!(r["full"]["input"], "{\n  \"path\": \"/w/a.rs\"\n}", "a structured input in full");
        assert!(r["full"].get("output").is_none());
        assert_eq!(output_text(&json!({ "rawOutput": { "error": { "message": "no such repo" } } })), "no such repo");
    }

    #[test]
    fn an_interrupted_call_is_cancelled() {
        let call = |status: &str, kind: Option<&str>| {
            json!({ "status": status, "_meta": { "claudeCode": { "nonExecutionKind": kind } } })
        };
        assert_eq!(ended(&call("failed", Some("interrupted"))), Some("cancelled"));
        assert_eq!(ended(&call("failed", Some("user-rejected"))), Some("failed"));
        assert_eq!(ended(&call("cancelled", None)), Some("cancelled"));
        assert_eq!(ended(&call("in_progress", None)), None);
    }
}
