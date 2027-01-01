//! What Claude Code's session records say (`Records::reader`).
//!
//! `projects/<project>/<session>.jsonl`: one line an event. A `user` line is the person's turn or what
//! a call came back with; what Claude Code adds itself is marked (`isMeta`, `isCompactSummary`,
//! `origin`). An `assistant` line has one part of an answer. A message sent while Claude works is an
//! `attachment`. A subagent's lines are in files of their own, or marked `isSidechain` in earlier
//! versions: the call that started it is what the session has of it.

use crate::session_records::{
    Calls, Entry, EntryKind, SessionReader, Taken, person_text, question_and_answer, text_of, time_of, within,
};
use serde_json::Value;

/// How Claude Code words a call the person turned down, and what comes before their reason.
const TURNED_DOWN: &[&str] =
    &["The user doesn't want to proceed with this tool use", "The user doesn't want to take this action"];
const REASON: &str = "the user said:";
pub(super) const STOPPED: &str = "[Request interrupted by user";
const PLAN: &str = "ExitPlanMode";

#[derive(Default)]
pub(super) struct Reader {
    calls: Calls,
    /// The person named the session: the names Claude gives it no longer count.
    named: bool,
}

impl SessionReader for Reader {
    fn knows(&mut self, call: &str, tool: &str) {
        self.calls.made(call, tool);
    }

    fn take(&mut self, v: &Value) -> Taken {
        let mut out = Taken { cwd: v["cwd"].as_str().map(str::to_string), ..Taken::default() };
        if v["isSidechain"] == true {
            return out;
        }
        let at = time_of(v);
        match v["type"].as_str() {
            Some("custom-title") => {
                out.title = v["customTitle"].as_str().map(str::to_string);
                out.named = out.title.is_some();
                self.named |= out.named;
            }
            Some("ai-title") if !self.named => out.title = v["aiTitle"].as_str().map(str::to_string),
            Some("user") => out.entries = self.user(v, at),
            Some("assistant") => out.entries = self.assistant(v, at),
            Some("attachment") => {
                let a = &v["attachment"];
                let prompt = a["commandMode"].as_str().is_none_or(|m| m == "prompt");
                if a["type"] == "queued_command" && prompt && a["isMeta"] != true && by_person(a) {
                    out.entries.extend(said(&a["prompt"], at));
                }
            }
            _ => {}
        }
        out.entries.retain(Entry::says);
        out
    }
}

/// Whether a turn is the person's own, not another agent's or a program's.
fn by_person(v: &Value) -> bool {
    v["origin"]["kind"].as_str().is_none_or(|k| k == "human")
}

/// What the person said in `content`: a slash command as they typed it, a command of their own
/// after `!`.
fn said(content: &Value, at: i64) -> Option<Entry> {
    let whole = text_of(content);
    let text = if let Some(name) = within(&whole, "command-name") {
        let args = within(&whole, "command-args").unwrap_or_default();
        Some(format!("{name} {args}").trim().to_string())
    } else if let Some(command) = within(&whole, "bash-input") {
        Some(format!("! {command}"))
    } else {
        person_text(content)
    };
    text.map(|t| Entry::new(EntryKind::Person, at, t))
}

impl Reader {
    fn user(&mut self, v: &Value, at: i64) -> Vec<Entry> {
        let content = &v["message"]["content"];
        if v["isCompactSummary"] == true {
            return vec![Entry::new(EntryKind::Summary, at, text_of(content))];
        }
        let mut out: Vec<Entry> = content
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["type"] == "tool_result")
            .map(|p| self.result(p, &v["toolUseResult"], at))
            .collect();
        if v["isMeta"] == true || !by_person(v) {
            return out;
        }
        if text_of(content).trim_start().starts_with(STOPPED) {
            out.push(Entry::new(EntryKind::Interrupted, at, ""));
        } else {
            out.extend(said(content, at));
        }
        out
    }

    /// What call `p` came back with; `told` is what Claude Code keeps of it beside its text.
    fn result(&mut self, p: &Value, told: &Value, at: i64) -> Entry {
        let id = p["tool_use_id"].as_str().unwrap_or_default();
        let tool = self.calls.back(id);
        let text = text_of(&p["content"]);
        let entry = |kind, text: String| Entry::new(kind, at, text).of(&tool, id);
        if TURNED_DOWN.iter().any(|t| text.contains(t)) {
            let reason = text.split_once(REASON).map(|(_, r)| r.split("\n\nNote:").next().unwrap_or(r).trim());
            return entry(EntryKind::Refusal, reason.unwrap_or_default().to_string());
        }
        if text.trim_start().starts_with(STOPPED) {
            return entry(EntryKind::Interrupted, String::new());
        }
        if p["is_error"] == true {
            return entry(EntryKind::Failure, text);
        }
        if let Some(answers) = told["answers"].as_object().filter(|a| !a.is_empty()) {
            let each = answers.iter().map(|(q, a)| question_and_answer(q, &answer(a)));
            return entry(EntryKind::Answer, each.collect::<Vec<_>>().join("\n"));
        }
        if tool == PLAN {
            return entry(EntryKind::Answer, "✓".into());
        }
        entry(EntryKind::Output, text)
    }

    fn assistant(&mut self, v: &Value, at: i64) -> Vec<Entry> {
        let content = &v["message"]["content"];
        if v["isApiErrorMessage"] == true {
            return vec![Entry::new(EntryKind::Failure, at, text_of(content))];
        }
        if let Some(text) = content.as_str() {
            return vec![Entry::new(EntryKind::Message, at, text)];
        }
        let parts = content.as_array().map(Vec::as_slice).unwrap_or_default();
        parts.iter().filter_map(|p| self.part(p, at)).collect()
    }

    fn part(&mut self, p: &Value, at: i64) -> Option<Entry> {
        let text = |k: &str| p[k].as_str().unwrap_or_default();
        Some(match p["type"].as_str()? {
            "text" => Entry::new(EntryKind::Message, at, text("text")),
            "thinking" => Entry::new(EntryKind::Thought, at, text("thinking")),
            "tool_use" | "server_tool_use" => {
                let (id, tool) = (text("id"), text("name"));
                self.calls.made(id, tool);
                match p["input"]["plan"].as_str().filter(|_| tool == PLAN) {
                    Some(plan) => Entry::new(EntryKind::Plan, at, plan).of(tool, id),
                    None => Entry::called(at, tool, id, &p["input"]),
                }
            }
            _ => return None,
        })
    }
}

/// An answer as text: one choice, or several.
fn answer(a: &Value) -> String {
    match a {
        Value::String(s) => s.clone(),
        Value::Array(all) => all.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        v => v.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The kind and the shown text of what `lines` say, read in order.
    fn read(lines: &[Value]) -> Vec<(EntryKind, String)> {
        let mut r = Reader::default();
        lines.iter().flat_map(|l| r.take(l).entries).map(|e| (e.kind, e.line.unwrap_or(e.text))).collect()
    }

    fn user(content: Value) -> Value {
        json!({ "type": "user", "message": { "role": "user", "content": content }, "timestamp": "2026-12-01T08:00:00.000Z" })
    }

    fn assistant(part: Value) -> Value {
        json!({ "type": "assistant", "message": { "content": [part] } })
    }

    fn back(id: &str, text: &str, error: bool) -> Value {
        user(json!([{ "type": "tool_result", "tool_use_id": id, "content": text, "is_error": error }]))
    }

    #[test]
    fn a_turn_reads_as_who_said_and_did_what() {
        use EntryKind::*;
        let call = |id: &str, cmd: &str| {
            assistant(json!({ "type": "tool_use", "id": id, "name": "Bash", "input": { "command": cmd } }))
        };
        let refused = "The user doesn't want to proceed with this tool use. To tell you how to proceed, the user said:\n先别推\n\nNote: more";
        let read = read(&[
            user(json!("登录一直 401")),
            assistant(json!({ "type": "thinking", "thinking": "先看日志", "signature": "x" })),
            call("t1", "cat log"),
            back("t1", "很长的日志", false),
            call("t2", "cargo test"),
            back("t2", "exit 1", true),
            call("t3", "git push"),
            back("t3", refused, true),
            assistant(json!({ "type": "text", "text": "时钟差了五分钟" })),
            user(json!([{ "type": "text", "text": "[Request interrupted by user]" }])),
        ]);
        let want = [
            (Person, "登录一直 401"),
            (Thought, "先看日志"),
            (Call, "cat log"),
            (Output, "很长的日志"),
            (Call, "cargo test"),
            (Failure, "exit 1"),
            (Call, "git push"),
            (Refusal, "先别推"),
            (Message, "时钟差了五分钟"),
            (Interrupted, ""),
        ];
        assert_eq!(read, want.map(|(k, t)| (k, t.to_string())));
    }

    /// What Claude Code put in the person's turn is not theirs; a slash command is, as they typed it.
    #[test]
    fn what_the_program_added_is_not_the_persons() {
        use EntryKind::*;
        let mut meta = user(json!("Base directory for this skill: /x"));
        meta["isMeta"] = json!(true);
        let mut summary = user(json!("This session is being continued"));
        summary["isCompactSummary"] = json!(true);
        let mut other = user(json!("队友说的"));
        other["origin"] = json!({ "kind": "peer" });
        let mut side = user(json!("给子 Agent 的话"));
        side["isSidechain"] = json!(true);
        let queued = json!({ "type": "attachment", "attachment": { "type": "queued_command", "prompt": "顺便改文档", "commandMode": "prompt" } });
        let note = json!({ "type": "attachment", "attachment": { "type": "queued_command", "prompt": "跑完了", "commandMode": "task-notification" } });
        let read = read(&[
            meta,
            summary,
            other,
            side,
            queued,
            note,
            user(json!(
                "<command-message>goal</command-message>\n<command-name>/goal</command-name>\n<command-args>发版</command-args>"
            )),
            user(json!("<local-command-stdout>ok</local-command-stdout>")),
            user(json!("<bash-input>ls</bash-input>")),
            user(json!("<task-notification>\n<id>1</id>\n</task-notification>")),
        ]);
        let want = [
            (Summary, "This session is being continued"),
            (Person, "顺便改文档"),
            (Person, "/goal 发版"),
            (Person, "! ls"),
        ];
        assert_eq!(read, want.map(|(k, t)| (k, t.to_string())));
    }

    #[test]
    fn answers_and_plans_are_told_apart() {
        use EntryKind::*;
        let ask = assistant(
            json!({ "type": "tool_use", "id": "q", "name": "AskUserQuestion", "input": { "questions": [{ "question": "用哪个库？" }] } }),
        );
        let mut answered = back("q", "User has answered", false);
        answered["toolUseResult"] = json!({ "answers": { "用哪个库？": "sqlx" } });
        let plan =
            assistant(json!({ "type": "tool_use", "id": "p", "name": "ExitPlanMode", "input": { "plan": "先改表" } }));
        let read = read(&[ask, answered, plan, back("p", "User has approved your plan", false)]);
        assert_eq!(read[1], (Answer, "用哪个库？ → sqlx".into()));
        assert_eq!(read[2..], [(Plan, "先改表".into()), (Answer, "✓".into())]);
    }

    /// Going on from where it stopped, a reader told of the calls before knows whose what comes back is;
    /// a name the person gave stays.
    #[test]
    fn it_goes_on_from_the_middle() {
        let mut r = Reader::default();
        r.knows("t1", "Read");
        let e = r.take(&back("t1", "x", false)).entries.remove(0);
        assert_eq!((e.tool.as_str(), e.call.as_str(), e.at), ("Read", "t1", 1_796_112_000_000));
        let title = |v: Value, r: &mut Reader| r.take(&v).title;
        assert_eq!(title(json!({ "type": "ai-title", "aiTitle": "登录" }), &mut r).as_deref(), Some("登录"));
        assert_eq!(title(json!({ "type": "custom-title", "customTitle": "我的" }), &mut r).as_deref(), Some("我的"));
        assert_eq!(title(json!({ "type": "ai-title", "aiTitle": "又一个" }), &mut r), None);
    }
}
