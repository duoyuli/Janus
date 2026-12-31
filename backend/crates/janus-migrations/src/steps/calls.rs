//! What was on record only in words or in each agent's own terms, as fields (171): the agents' own reports of calls
//! to Janus's tools, and what Janus told a collaborator of the work its own builds on.

use anyhow::Result;
use rusqlite::{Transaction, params};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Data version 171: every agent's report of a call to Janus's own tools names the server and the tool
/// (`data.mcp`), as those recorded from here on do (`whose`, where a session records one): Janus records the call
/// itself, and a conversation leaves the agent's report out by this alone.
pub fn reports_of_janus_calls_say_so(tx: &Transaction) -> Result<usize> {
    let mut named: Vec<(i64, Value, String)> = vec![];
    let mut cut: BTreeMap<(String, String), Vec<Cut>> = BTreeMap::new();
    let opens = CUT.map(|(open, _)| format!("substr(json_extract(data, '$.input'), 1, {}) = '{open}'", open.len()));
    let mut rows = tx.prepare(&format!(
        "SELECT rowid, record_id, actor, seq, text, data FROM events WHERE type IN ('tool.call', 'tool.started')
           AND CASE WHEN json_valid(data) THEN json_type(data, '$.mcp') IS NULL
             AND (instr(text, 'janus') > 0 OR instr(data, 'janus') > 0 OR {}) ELSE 0 END
         ORDER BY record_id, seq",
        opens.join(" OR ")
    ))?;
    let mut rows = rows.query([])?;
    while let Some(r) = rows.next()? {
        let (rowid, record, actor, seq): (i64, String, Option<String>, i64) =
            (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
        let (title, data): (Option<String>, String) = (r.get(4)?, r.get(5)?);
        let d: Value = serde_json::from_str(&data)?;
        if let Some(tool) = janus_tool(&record, title.as_deref().unwrap_or_default(), &d) {
            named.push((rowid, d, tool));
        } else if let Some(said) = cut_short(&d) {
            let of = cut.entry((record, actor.unwrap_or_default())).or_default();
            // A call that began and ended is one.
            let id = d["callId"].as_str().map(str::to_owned);
            match of.iter_mut().find(|c| id.is_some() && c.id == id) {
                Some(c) => {
                    c.last = seq;
                    c.rows.push((rowid, d));
                }
                None => of.push(Cut { id, said, first: seq, last: seq, rows: vec![(rowid, d)] }),
            }
        }
    }
    for ((record, actor), mut reports) in cut {
        for own in own_calls(tx, &record, &actor)? {
            // The one it was made in, or the nearest: two agents' tools can be given the same words.
            let nearest = reports.iter().enumerate().filter(|(_, c)| own.is_in(&c.said));
            let nearest = nearest.min_by_key(|(_, c)| (c.first - own.last).max(own.first - c.last).max(0));
            if let Some(at) = nearest.map(|(at, _)| at) {
                named.extend(reports.remove(at).rows.into_iter().map(|(rowid, d)| (rowid, d, own.tool.clone())));
            }
        }
    }
    for (rowid, d, tool) in &mut named {
        d["mcp"] = json!({ "server": "janus", "tool": tool });
        tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![d.to_string(), *rowid])?;
    }
    Ok(named.len())
}

/// How the input of a call to an MCP tool reads on one line, its keys in order: what comes before the tool's
/// arguments, and after those of one of Janus's. Codex's, Antigravity's and Grok's.
const CUT: [(&str, &str); 3] = [
    ("{\"arguments\":", ",\"server\":\"janus\""),
    ("{\"Arguments\":", ",\"ServerName\":\"janus\""),
    ("{\"tool_input\":", ",\"tool_name\":\"janus__"),
];

/// A call an agent reported of which only the start of the input is on record: up to 2026-12-08 a line of 240
/// characters was all that was kept, and it still is of a call that never came back. The server comes after the
/// arguments, so it is what was cut.
struct Cut {
    id: Option<String>,
    said: String,
    first: i64,
    last: i64,
    rows: Vec<(i64, Value)>,
}

/// The start of the input of call `d`, when that is all there is of an MCP tool's.
fn cut_short(d: &Value) -> Option<String> {
    if d["full"]["input"].as_str().is_some_and(|whole| serde_json::from_str::<Value>(whole).is_ok()) {
        return None;
    }
    let said = d["input"].as_str()?.strip_suffix('…')?;
    CUT.iter().any(|(open, _)| said.len() > open.len() && said.starts_with(open)).then(|| said.to_owned())
}

/// A call of one of its tools as Janus itself put it on record, from its start to its end.
struct Own {
    id: Option<String>,
    tool: String,
    /// Its arguments on one line, as they came in; `whole` unless that was cut too.
    args: String,
    whole: bool,
    first: i64,
    last: i64,
}

impl Own {
    /// Whether an agent's report that begins with `said` is of this call.
    fn is_in(&self, said: &str) -> bool {
        CUT.iter().any(|(open, after)| {
            let Some(rest) = said.strip_prefix(open) else { return false };
            match rest.strip_prefix(self.args.as_str()).filter(|_| self.whole) {
                Some(rest) => rest.starts_with(after) || after.starts_with(rest),
                None => self.args.starts_with(rest),
            }
        })
    }
}

/// The calls of Janus's tools `actor` made in `record`, oldest first.
fn own_calls(tx: &Transaction, record: &str, actor: &str) -> Result<Vec<Own>> {
    let mut rows = tx.prepare(
        "SELECT seq, type, data FROM events WHERE record_id = ?1 AND actor = ?2 AND type IN ('tool.started', 'tool.completed')
           AND CASE WHEN json_valid(data) THEN json_extract(data, '$.tool') LIKE 'janus.%' ELSE 0 END ORDER BY seq",
    )?;
    let mut rows = rows.query([record, actor])?;
    let mut calls: Vec<Own> = vec![];
    while let Some(r) = rows.next()? {
        let (seq, kind, data): (i64, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
        let d: Value = serde_json::from_str(&data)?;
        let Some(tool) = d["tool"].as_str().and_then(|t| t.strip_prefix("janus.")) else { continue };
        let id = d["callId"].as_str().map(str::to_owned);
        // Each session counts its calls from one: the newest under that id.
        let open = |c: &&mut Own| c.last == c.first && id.is_some() && c.id == id && c.tool == tool;
        if let Some(c) = calls.iter_mut().rev().filter(|_| kind == "tool.completed").find(open) {
            c.last = seq;
            continue;
        }
        // The line keeps the names the arguments had then; an upgrade may have renamed them in `args` since.
        let line = d["input"].as_str().filter(|line| line.starts_with('{'));
        let (args, whole) = match line {
            Some(line) => line.strip_suffix('…').map_or((line.to_owned(), true), |start| (start.to_owned(), false)),
            // One that names a file or a command has only that there.
            None if d["args"].is_object() => (d["args"].to_string(), true),
            None => continue,
        };
        calls.push(Own { id, tool: tool.to_owned(), args, whole, first: seq, last: seq });
    }
    Ok(calls)
}

/// The tool of Janus's that call `d`, titled `title` in record `record`, went to, by what each agent said
/// of it: its name in the title or as its kind (`mcp__janus__ask` of Claude Code's and Pi's,
/// `mcp.janus.ask` of an earlier Codex's), or its input.
fn janus_tool(record: &str, title: &str, d: &Value) -> Option<String> {
    let kind = d["tool"].as_str().unwrap_or_default();
    if kind.starts_with("janus.") {
        return None;
    }
    let word = |t: &&str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let by_name = |s: &str| {
        let tool = s.strip_prefix("mcp__janus__").or_else(|| s.strip_prefix("mcp.janus.")).filter(word)?;
        Some(tool.to_owned())
    };
    if let Some(tool) = by_name(title).or_else(|| by_name(kind)) {
        return Some(tool);
    }
    let said = d["full"]["input"].as_str().or(d["input"].as_str())?;
    let input: Value = serde_json::from_str(said).ok()?;
    let of = |server: &str, tool: &str| input[tool].as_str().filter(|_| input[server] == "janus").map(str::to_owned);
    of("server", "tool")
        .or_else(|| of("ServerName", "ToolName"))
        .or_else(|| {
            let grok = title == "use_tool" || input["variant"] == "UseTool";
            let tool = input["tool_name"].as_str().filter(|_| grok)?.strip_prefix("janus__")?;
            Some(tool.to_owned())
        })
        .or_else(|| {
            input["code"].as_str().filter(|_| title == "execute" && kind == "other").and_then(|c| script(record, c))
        })
}

/// The first of Janus's tools OpenCode's script `code` calls, when everything it calls is one: what a script
/// called was not kept, so one that reaches for anything else in any way is left as it was. Janus's server
/// has the record's id in its name there.
fn script(record: &str, code: &str) -> Option<String> {
    let id: String = record.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    let own = format!(".janus_{id}.");
    let mut calls = code.split("tools");
    let before = calls.next()?;
    let mut first = None;
    if before.contains("fetch") {
        return None;
    }
    for call in calls {
        let rest = call.strip_prefix(own.as_str())?;
        if rest.contains("fetch") {
            return None;
        }
        let tool: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        first.get_or_insert(tool);
    }
    first.filter(|t| !t.is_empty())
}

/// Data version 171: what Janus told a collaborator of the work its own builds on names the subtask and what
/// happened to its result (`data.upstream`), as `tell_takers` records it from here on. Its words were always these.
pub fn told_of_upstream_says_which(tx: &Transaction) -> Result<usize> {
    let mut named = vec![];
    let mut rows = tx.prepare(
        "SELECT rowid, data FROM events WHERE type = 'user.message' AND actor = 'janus' AND subtask IS NOT NULL
           AND CASE WHEN json_valid(data) THEN json_type(data, '$.upstream') IS NULL ELSE 0 END",
    )?;
    let mut rows = rows.query([])?;
    while let Some(r) = rows.next()? {
        let (rowid, data): (i64, String) = (r.get(0)?, r.get(1)?);
        let mut d: Value = serde_json::from_str(&data)?;
        if let Some((subtask, change)) = d["text"].as_str().and_then(upstream) {
            d["upstream"] = json!({ "subtask": subtask, "change": change });
            named.push((rowid, d.to_string()));
        }
    }
    for (rowid, data) in &named {
        tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![data, rowid])?;
    }
    Ok(named.len())
}

/// The upstream subtask that Janus's words `text` are about, and what happened to its result.
fn upstream(text: &str) -> Option<(String, &'static str)> {
    let said = text.strip_prefix("[Janus] ")?;
    let forms = [
        ("上游子任务 ", " 正在返工，", "reworked"),
        ("The upstream subtask ", " is being reworked; ", "reworked"),
        ("负责人修订了上游子任务 ", " 的结论，以修订为准：", "amended"),
        ("The lead revised the conclusion of the upstream subtask ", ", and the revision stands:", "amended"),
    ];
    forms.into_iter().find_map(|(before, after, change)| {
        let (id, _) = said.strip_prefix(before)?.split_once(after)?;
        (!id.is_empty() && !id.contains(char::is_whitespace)).then(|| (id.to_string(), change))
    })
}
