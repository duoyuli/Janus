//! What was on record only in words or in each agent's own terms, as fields (171): the agents' own reports of calls
//! to Janus's tools, and what Janus told a collaborator of the work its own builds on.

use anyhow::Result;
use rusqlite::{Transaction, params};
use serde_json::{Value, json};

/// Data version 171: every agent's report of a call to Janus's own tools names the server and the tool
/// (`data.mcp`), as those recorded from here on do (`whose`, where a session records one): Janus records the call
/// itself, and a conversation leaves the agent's report out by this alone.
pub fn reports_of_janus_calls_say_so(tx: &Transaction) -> Result<usize> {
    let mut named = vec![];
    let mut rows = tx.prepare(
        "SELECT rowid, record_id, text, data FROM events WHERE type IN ('tool.call', 'tool.started')
           AND CASE WHEN json_valid(data) THEN json_type(data, '$.mcp') IS NULL ELSE 0 END
           AND (instr(text, 'janus') > 0 OR instr(data, 'janus') > 0)",
    )?;
    let mut rows = rows.query([])?;
    while let Some(r) = rows.next()? {
        let (rowid, record, title, data): (i64, String, Option<String>, String) =
            (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
        let mut d: Value = serde_json::from_str(&data)?;
        if let Some(tool) = janus_tool(&record, title.as_deref().unwrap_or_default(), &d) {
            d["mcp"] = json!({ "server": "janus", "tool": tool });
            named.push((rowid, d.to_string()));
        }
    }
    for (rowid, data) in &named {
        tx.execute("UPDATE events SET data = ?1 WHERE rowid = ?2", params![data, rowid])?;
    }
    Ok(named.len())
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
