//! What Codex's session records say (`Records::reader`).
//!
//! `sessions/<yyyy>/<mm>/<dd>/rollout-<time>-<session>.jsonl`: each line a `type` and its `payload`.
//! The same turn is there twice, as the app saw it (`event_msg`) and as the model was sent it
//! (`response_item`): the person's words are taken from the first, which has none of what Codex adds
//! to them, the rest from the second. A thread Codex started for an agent of its own says so in its
//! first line, and is left out whole: the call that started it is in the session it came from.

use crate::session_records::{
    Calls, Entry, EntryKind, SessionReader, Taken, question_and_answer, text_of, time_of, typed,
};
use serde_json::Value;

/// What the IDE extension puts before the person's words.
const REQUEST: &str = "## My request for Codex:";
/// How Codex words a call the person turned down, and one they stopped.
const TURNED_DOWN: &str = "rejected by user";
const STOPPED: &str = "aborted by user";
const ASK: &str = "request_user_input";

#[derive(Default)]
pub(super) struct Reader {
    calls: Calls,
    /// Whose thread it is was read: a thread taken on from another repeats that one's first line.
    begun: bool,
}

impl Reader {
    /// `again`: it goes on from the middle of the records.
    pub(super) fn new(again: bool) -> Reader {
        Reader { begun: again, ..Reader::default() }
    }
}

impl SessionReader for Reader {
    fn knows(&mut self, call: &str, tool: &str) {
        self.calls.made(call, tool);
    }

    fn take(&mut self, v: &Value) -> Taken {
        let (p, at) = (&v["payload"], time_of(v));
        let mut out = Taken::default();
        match v["type"].as_str() {
            Some("session_meta") if !self.begun => {
                self.begun = true;
                out.cwd = p["cwd"].as_str().map(str::to_string);
                out.aside = p["source"].get("subagent").is_some();
            }
            Some("compacted") => {
                out.entries.push(Entry::new(EntryKind::Summary, at, p["message"].as_str().unwrap_or_default()));
            }
            Some("event_msg") => match p["type"].as_str() {
                Some("user_message") => out.entries.extend(said(p, at)),
                Some("turn_aborted") if p["reason"] == "interrupted" => {
                    out.entries.push(Entry::new(EntryKind::Interrupted, at, ""));
                }
                Some("error") => {
                    out.entries.push(Entry::new(EntryKind::Failure, at, p["message"].as_str().unwrap_or_default()));
                }
                Some("thread_name_updated") => out.title = p["thread_name"].as_str().map(str::to_string),
                _ => {}
            },
            Some("response_item") => out.entries.extend(self.item(p, at)),
            _ => {}
        }
        out.entries.retain(Entry::says);
        out
    }
}

fn said(p: &Value, at: i64) -> Option<Entry> {
    let whole = p["message"].as_str().unwrap_or_default();
    let text = typed(whole.split_once(REQUEST).map_or(whole, |(_, asked)| asked)).unwrap_or_default();
    let count = |k: &str| p[k].as_array().map_or(0, Vec::len);
    let pictures = count("images") + count("local_images");
    let text = match pictures {
        0 => text,
        _ if text.contains("[Image") => text,
        n => format!("{text}\n[Image ×{n}]").trim().to_string(),
    };
    (!text.is_empty()).then(|| Entry::new(EntryKind::Person, at, text))
}

impl Reader {
    fn item(&mut self, p: &Value, at: i64) -> Option<Entry> {
        let text = |k: &str| p[k].as_str().unwrap_or_default();
        let id = text("call_id");
        Some(match p["type"].as_str()? {
            "message" if p["role"] == "assistant" => Entry::new(EntryKind::Message, at, text_of(&p["content"])),
            "reasoning" => Entry::new(EntryKind::Thought, at, text_of(&p["summary"])),
            "function_call" => {
                self.calls.made(id, text("name"));
                let input = serde_json::from_str(text("arguments")).unwrap_or_else(|_| p["arguments"].clone());
                Entry::called(at, text("name"), id, &input)
            }
            "custom_tool_call" => {
                self.calls.made(id, text("name"));
                let mut e = Entry::called(at, text("name"), id, &p["input"]);
                // A patch is told by the files it changes.
                let files: Vec<&str> = text("input")
                    .lines()
                    .filter_map(|l| {
                        ["*** Add File: ", "*** Update File: ", "*** Delete File: "]
                            .iter()
                            .find_map(|h| l.strip_prefix(h))
                    })
                    .collect();
                if !files.is_empty() {
                    e.line = Some(janus_base::text::one_line(&files.join(", "), 300));
                }
                e
            }
            "local_shell_call" => {
                self.calls.made(id, "shell");
                Entry::called(at, "shell", id, &p["action"])
            }
            "web_search_call" => Entry::called(at, "web_search", id, &p["action"]),
            "function_call_output" | "custom_tool_call_output" => self.output(id, &p["output"], at),
            _ => return None,
        })
    }

    fn output(&mut self, id: &str, output: &Value, at: i64) -> Entry {
        let tool = self.calls.back(id);
        let (text, failed) = result(output);
        let entry = |kind, text: String| Entry::new(kind, at, text).of(&tool, id);
        if tool == ASK
            && let Some(answers) =
                serde_json::from_str::<Value>(&text).ok().and_then(|v| v["answers"].as_object().cloned())
        {
            let each = answers.iter().map(|(q, a)| {
                let chosen = a["answers"].as_array().into_iter().flatten().filter_map(Value::as_str);
                question_and_answer(q, &chosen.collect::<Vec<_>>().join(", "))
            });
            return entry(EntryKind::Answer, each.collect::<Vec<_>>().join("\n"));
        }
        // Said by Codex, in a line of its own: a command may well print these words.
        let begins = text.lines().next().unwrap_or_default();
        if begins.contains(TURNED_DOWN) {
            return entry(EntryKind::Refusal, String::new());
        }
        if begins.contains(STOPPED) {
            return entry(EntryKind::Interrupted, String::new());
        }
        entry(if failed { EntryKind::Failure } else { EntryKind::Output }, text)
    }
}

/// A call's output as text, and whether the call failed: a command's exit code is in an envelope
/// around it or in the lines before it.
fn result(output: &Value) -> (String, bool) {
    let text = match output {
        Value::String(s) => s.clone(),
        Value::Object(o) if o.contains_key("content") => {
            return (text_of(&output["content"]), output["success"] == false);
        }
        v => text_of(v),
    };
    if let Ok(v) = serde_json::from_str::<Value>(&text)
        && let (Some(out), Some(code)) = (v["output"].as_str(), v["metadata"]["exit_code"].as_i64())
    {
        return (out.to_string(), code != 0);
    }
    let code = text.lines().take(6).find_map(|l| {
        let n = l.strip_prefix("Exit code: ").or_else(|| l.strip_prefix("Process exited with code "))?;
        n.trim().parse::<i64>().ok()
    });
    (text, code.is_some_and(|c| c != 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(kind: &str, payload: Value) -> Value {
        json!({ "type": kind, "payload": payload, "timestamp": "2026-12-01T08:00:00Z" })
    }

    fn read(lines: &[Value]) -> Vec<(EntryKind, String)> {
        let mut r = Reader::new(false);
        lines.iter().flat_map(|l| r.take(l).entries).map(|e| (e.kind, e.line.unwrap_or(e.text))).collect()
    }

    #[test]
    fn a_turn_reads_as_who_said_and_did_what() {
        use EntryKind::*;
        let item = |p| line("response_item", p);
        let call = |id: &str, cmd: &str| {
            item(
                json!({ "type": "function_call", "call_id": id, "name": "exec_command", "arguments": json!({ "cmd": cmd }).to_string() }),
            )
        };
        let back = |id: &str, out: &str| item(json!({ "type": "function_call_output", "call_id": id, "output": out }));
        let read = read(&[
            line("session_meta", json!({ "id": "s", "cwd": "/work/site", "source": "cli" })),
            item(
                json!({ "type": "message", "role": "user", "content": [{ "type": "input_text", "text": "<environment_context>…" }] }),
            ),
            item(
                json!({ "type": "message", "role": "developer", "content": [{ "type": "input_text", "text": "规矩" }] }),
            ),
            line(
                "event_msg",
                json!({ "type": "user_message", "message": "# Context from my IDE setup:\n…\n## My request for Codex:\n修一下构建" }),
            ),
            line("event_msg", json!({ "type": "agent_message", "message": "好" })),
            item(
                json!({ "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": "好" }] }),
            ),
            item(json!({ "type": "reasoning", "summary": [{ "type": "summary_text", "text": "想想" }] })),
            call("1", "npm run build"),
            back("1", "Chunk ID: a\nProcess exited with code 1\nOutput:\n缺依赖"),
            call("2", "npm ci"),
            back("2", "{\"output\":\"added 3\",\"metadata\":{\"exit_code\":0}}"),
            call("3", "rm -rf dist"),
            back("3", "exec command rejected by user"),
            item(
                json!({ "type": "custom_tool_call", "call_id": "4", "name": "apply_patch", "input": "*** Begin Patch\n*** Update File: a.ts\n+x" }),
            ),
            line("event_msg", json!({ "type": "turn_aborted", "reason": "interrupted" })),
        ]);
        let want = [
            (Person, "修一下构建"),
            (Message, "好"),
            (Thought, "想想"),
            (Call, "npm run build"),
            (Failure, "Chunk ID: a\nProcess exited with code 1\nOutput:\n缺依赖"),
            (Call, "npm ci"),
            (Output, "added 3"),
            (Call, "rm -rf dist"),
            (Refusal, ""),
            (Call, "a.ts"),
            (Interrupted, ""),
        ];
        assert_eq!(read, want.map(|(k, t)| (k, t.to_string())));
    }

    /// A thread of an agent's own is not the person's; the thread it came from, repeated in one
    /// taken on from it, changes nothing.
    #[test]
    fn whose_thread_it_is_comes_from_the_first_line() {
        let sub = line("session_meta", json!({ "cwd": "/a", "source": { "subagent": { "thread_spawn": {} } } }));
        let own = line("session_meta", json!({ "cwd": "/b", "source": "vscode" }));
        assert!(Reader::new(false).take(&sub).aside);
        let mut r = Reader::new(false);
        assert_eq!(r.take(&own).cwd.as_deref(), Some("/b"));
        assert!(!r.take(&sub).aside);
        assert!(!Reader::new(true).take(&sub).aside);
    }

    #[test]
    fn an_answer_goes_with_its_question() {
        let mut r = Reader::new(true);
        r.knows("q", ASK);
        let out = json!({ "answers": { "数据库": { "answers": ["Postgres"] } } }).to_string();
        let e =
            r.take(&line("response_item", json!({ "type": "function_call_output", "call_id": "q", "output": out })));
        assert_eq!((e.entries[0].kind, e.entries[0].text.as_str()), (EntryKind::Answer, "数据库 → Postgres"));
    }
}
