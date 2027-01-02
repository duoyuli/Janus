//! What a finished tool call leaves on record (`tool.call`): beside the one-line summaries of its
//! input and output, the input in full and the end of its output (each up to `FULL` characters),
//! how it ended, its exit code, how long it took, the files it named, the description the agent
//! gave a command, and the server and tool of an MCP call.

use super::turn::{summarize_input, summarize_output};
use janus_agents::kinds::AgentKind;
use janus_base::paths::Written;
use janus_base::text::{clip, tail};
use janus_model::pending::command_text;
use janus_model::tools::CallEnd;
use serde_json::{Value, json};
use std::path::Path;

/// How many characters of a call's input (its start) and output (its end, as a terminal keeps the
/// latest) are kept on record. Agents cut what they read of a command's output themselves (Claude
/// Code at 30000 characters); 16000 keeps a test run's failures and summary in a few kilobytes per
/// call.
pub(crate) const FULL: usize = 16_000;

/// How the call ended, once it did. A call Claude Code stopped because the turn was interrupted
/// comes back as failed with `_meta.claudeCode.nonExecutionKind`; ACP v2 says `cancelled` itself.
pub fn ended(call: &Value) -> Option<CallEnd> {
    let aborted = matches!(call["_meta"]["claudeCode"]["nonExecutionKind"].as_str(), Some("interrupted" | "cancelled"));
    match CallEnd::parse(call["status"].as_str()?)? {
        CallEnd::Failed if aborted => Some(CallEnd::Cancelled),
        end => Some(end),
    }
}

/// The agent a call is of, as far as its calls read differently from another kind's.
#[derive(Clone)]
pub struct Caller {
    /// What its session calls Janus's server (`AgentKind::own_server`).
    pub own_server: String,
    /// The tool its runtime calls MCP tools with (`Profile::asks_mcp_with`). Another kind's tool of that name is a
    /// tool like any other.
    mcp_with: Option<&'static str>,
}

impl Caller {
    /// An agent of `kind` in a session of record `id`.
    pub fn new(kind: AgentKind, id: &str) -> Caller {
        Caller { own_server: kind.own_server(id), mcp_with: kind.profile().asks_mcp_with }
    }

    /// Member `id` of `hub`, one that left while its last calls come in included.
    pub fn of<X>(hub: &crate::hub::Hub<X>, id: &str) -> Caller {
        let member = hub.everyone().into_iter().find(|m| m.id == id);
        member.map_or_else(|| Caller { own_server: "janus".into(), mcp_with: None }, |m| Caller::new(m.kind, &hub.id))
    }

    /// Whether `call` is its runtime's of an MCP tool, whose input says which.
    fn names_mcp(&self, call: &Value) -> bool {
        self.mcp_with.is_some_and(|with| call["name"] == with)
    }
}

/// The record of call `id` of `by` that ended as `status`; `ms` is how long it ran, when Janus saw it start.
pub fn record(id: &str, call: &Value, status: CallEnd, cwd: &Path, ms: Option<i64>, by: &Caller) -> Value {
    let title = call["title"].as_str().unwrap_or("工具调用");
    let input = summarize_input(&call["rawInput"], title);
    // One that came back while its command goes on only says that it does, in the agent's words for itself
    // ("Command running in background with ID: …"): what the command writes is the background's.
    let goes_on = status == CallEnd::Background && ended(call) == Some(CallEnd::Completed);
    let output = if goes_on { String::new() } else { summarize_output(call) };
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
    let out = if goes_on { String::new() } else { output_text(call) };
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
    if let Some(code) = exit_code(call) {
        data["exit"] = json!(code);
    }
    if let Some(ms) = ms {
        data["ms"] = json!(ms);
    }
    let files = located(call, cwd);
    if !files.is_empty() {
        data["files"] = json!(files);
    }
    if let Some(about) = call["_meta"]["jetbrains"]["air"]["commandTitle"].as_str().filter(|s| !s.trim().is_empty()) {
        data["about"] = json!(about.trim());
    }
    if let Some(m) = whose(call, by) {
        data["mcp"] = m;
    }
    data
}

/// A call's whole input: a command as it was run, else its arguments as indented JSON.
fn full_input(raw: &Value) -> String {
    match raw {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => command_text(v).unwrap_or_else(|| serde_json::to_string_pretty(v).unwrap_or_default()),
    }
}

/// Everything a call gave back as text: what its content says, the output its command wrote
/// (`_meta.terminal_output`), else its raw output. Codex wraps a command's output in a JSON
/// envelope and an MCP call's in `{result, error}`; the text a person would read comes out.
pub(crate) fn output_text(call: &Value) -> String {
    let text = text_of(call);
    if call["kind"] == "execute" { janus_base::terminal::shown(&text) } else { text }
}

fn text_of(call: &Value) -> String {
    let mut parts: Vec<String> = call["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["content"]["text"].as_str().map(unwrap))
        .collect();
    if let Some(t) = call["_meta"]["terminal_output"]["data"].as_str() {
        parts.push(t.to_string());
    }
    if parts.iter().all(|p| p.trim().is_empty()) {
        return match &call["rawOutput"] {
            Value::Null => String::new(),
            Value::String(s) => unwrap(s),
            v => raw_text(v).unwrap_or_else(|| unwrap(&v.to_string())),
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

/// Codex's command envelope (`formatted_output`, `output` or `stdout`, and `exit_code`) as its text;
/// anything else as it is.
pub fn unwrap(s: &str) -> String {
    match serde_json::from_str::<Value>(s) {
        Ok(v) if v.is_object() && ["formatted_output", "output", "stdout"].iter().any(|k| v[*k].is_string()) => v
            .get("formatted_output")
            .or(v.get("output"))
            .or(v.get("stdout"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string(),
        _ => s.to_string(),
    }
}

/// A command's exit code: from its terminal (`_meta.terminal_exit`), or Codex's output envelope.
pub(crate) fn exit_code(call: &Value) -> Option<i64> {
    let meta = &call["_meta"];
    if let Some(code) = meta["terminal_exit"]["exit_code"].as_i64() {
        // Claude Code's runtime says 1 of every failure; the output it passes on opens with the command's own.
        let own = || text_of(call).trim_start().lines().next()?.strip_prefix("Exit code ")?.trim().parse().ok();
        return if code == 1 && meta["claudeCode"].is_object() { own().or(Some(code)) } else { Some(code) };
    }
    let envelope = |v: &Value| v["exit_code"].as_i64();
    match &call["rawOutput"] {
        Value::String(s) => serde_json::from_str::<Value>(s).ok().as_ref().and_then(envelope),
        v => envelope(v).or_else(|| {
            call["content"].as_array()?.iter().find_map(|c| {
                serde_json::from_str::<Value>(c["content"]["text"].as_str()?).ok().as_ref().and_then(envelope)
            })
        }),
    }
}

/// The files a call named (`locations`), each once: its path and the line, when it gave one.
fn located(call: &Value, cwd: &Path) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for l in call["locations"].as_array().into_iter().flatten() {
        let Some(p) = l["path"].as_str().filter(|p| !p.is_empty()) else { continue };
        // A whole one stays as it is.
        let path = cwd.join(janus_base::paths::read(p)).written();
        if out.iter().any(|f| f["path"] == path.as_str()) {
            continue;
        }
        let mut f = json!({ "path": path });
        if let Some(line) = l["line"].as_u64() {
            f["line"] = json!(line);
        }
        out.push(f);
    }
    out
}

/// Whether the call is of a tool of the session's own server `server`, not one behind the router.
pub(crate) fn on_server(call: &Value, by: &Caller, server: &str) -> bool {
    mcp(call, by).is_some_and(|m| m["server"] == server && m.get("via").is_none())
}

/// The server and tool of an MCP call of `by`, by what the agent's runtime says of it: Claude Code's in
/// `_meta.jetbrains.air.mcp` (and its tool name, `mcp__<server>__<tool>`), Codex's in the input it makes of the
/// call (`{server, tool, arguments}`) and marks (`is_mcp_tool_call`), Antigravity's in the input of the one tool
/// it calls them with (`{ServerName, ToolName, Arguments}`). Any other input is what the model wrote, which may
/// have fields of these names too: OpenCode passes them on with a command's. A call
/// through Janus's MCP router (`janus-mcp-router`) is named by the tool it routed to (`via: router`): its
/// `call_tool` argument `name` is `<server>__<tool>`.
pub(crate) fn mcp(call: &Value, by: &Caller) -> Option<Value> {
    let input = &call["rawInput"];
    let air = &call["_meta"]["jetbrains"]["air"]["mcp"];
    let (server, tool, args) = if let (Some(s), Some(t)) = (air["server"].as_str(), air["tool"].as_str()) {
        (s, t, input)
    } else if let Some(name) = call["_meta"]["claudeCode"]["toolName"].as_str() {
        let (s, t) = name.strip_prefix("mcp__")?.split_once("__")?;
        (s, t, input)
    } else if call["_meta"]["is_mcp_tool_call"] == true {
        (input["server"].as_str()?, input["tool"].as_str()?, &input["arguments"])
    } else if by.names_mcp(call) {
        (input["ServerName"].as_str()?, input["ToolName"].as_str()?, &input["Arguments"])
    } else {
        return None;
    };
    named(server, tool, args)
}

/// Tool `tool` of `server`, called with `args`, as a record names it: one behind the router by the tool it
/// reached.
fn named(server: &str, tool: &str, args: &Value) -> Option<Value> {
    if server == janus_library::MCP_ROUTER && tool == "call_tool" {
        let name = args["name"].as_str()?;
        let (s, t) = name.split_once("__").unwrap_or(("", name));
        return Some(json!({ "server": s, "tool": t, "via": "router" }));
    }
    Some(json!({ "server": server, "tool": tool }))
}

/// The server and tool of a call as the record keeps them (`data.mcp`), by which the readers tell an agent's own
/// report of a call to Janus from its other work (`janus_model::tools::janus_echo`). Beside what `mcp` reads
/// it takes the names agents give only as text: Pi's title (`mcp__<server>__<tool>`), Grok's `use_tool`
/// (`tool_name: <server>__<tool>`), and OpenCode's script once its result says it called nothing but Janus's
/// server. An agent can write such text itself, so nothing is allowed by it: `janus_own` asks `mcp`.
pub(crate) fn whose(call: &Value, by: &Caller) -> Option<Value> {
    let input = &call["rawInput"];
    let in_title = || {
        let name = call["title"].as_str().filter(|_| call["kind"] == "other")?.strip_prefix("mcp__")?;
        let (server, tool) = name.split_once("__").filter(|(_, t)| !t.contains(char::is_whitespace))?;
        named(server, tool, input)
    };
    let used = || {
        let grok = call["_meta"]["x.ai/tool"]["name"] == "use_tool";
        let (server, tool) = input["tool_name"].as_str().filter(|_| grok)?.split_once("__")?;
        named(server, tool, &input["tool_input"])
    };
    let scripted = || {
        let called = call["rawOutput"]["metadata"]["toolCalls"].as_array()?;
        let own =
            |c: &Value| Some(c["tool"].as_str()?.strip_prefix(by.own_server.as_str())?.strip_prefix('.')?.to_owned());
        let tools: Vec<String> = called.iter().map(own).collect::<Option<_>>()?;
        Some(json!({ "server": "janus", "tool": tools.first()? }))
    };
    mcp(call, by).or_else(in_title).or_else(used).or_else(scripted)
}

/// Whether the record will have `call` as the agent's own report of a call to Janus's tools.
pub(crate) fn echoes(call: &Value, by: &Caller) -> bool {
    whose(call, by).is_some_and(|mcp| janus_model::tools::janus_echo(&json!({ "mcp": mcp })))
}

/// Whether what `by` asks to run is one of Janus's own tools (`janus_own`). They are how a session
/// reports back, so it is answered at once, as Claude Code is told up front (`mcp__janus`). A library tool,
/// reached by `call_tool` or `run_code`, still asks as the agent's mode says. Nothing the model can write lets a
/// call through: only the request of a kind whose runtime says the server and the tool is read for them.
// @project-doc docs/interfaces/20261031-acp_integration.md#settings
pub(crate) fn asks_for_own(call: &Value, by: &Caller) -> bool {
    by.names_mcp(call) && janus_own(call, by)
}

/// A call to one of Janus's own tools: the board's (`janus`), or the router's `find_tools`, which
/// only lists the library.
pub fn janus_own(call: &Value, by: &Caller) -> bool {
    mcp(call, by).is_some_and(|m| match (m["server"].as_str(), m["tool"].as_str()) {
        // One behind the router may be called as Janus's own are.
        _ if m.get("via").is_some() => false,
        (Some("janus"), _) => true,
        (Some(s), Some(t)) => s == janus_library::MCP_ROUTER && super::router::only_reads(t),
        _ => false,
    })
}

/// A call that did nothing but use Janus's own tools: one of theirs (`janus_own`), or a finished script of
/// OpenCode's that called nothing else. OpenCode reports the script (its `execute`) as one call, whose result
/// lists every tool it called, its built-in ones and `fetch` included, as `<server>.<tool>`
/// (`metadata.toolCalls`, 2.6.7). The script's text is never read for them.
pub fn only_janus(call: &Value, by: &Caller) -> bool {
    let called = call["rawOutput"]["metadata"]["toolCalls"].as_array();
    let own = |c: &Value| {
        c["tool"].as_str().and_then(|t| t.split_once('.')).is_some_and(|(server, tool)| {
            server == by.own_server || (server == janus_library::MCP_ROUTER && super::router::only_reads(tool))
        })
    };
    janus_own(call, by) || called.is_some_and(|c| !c.is_empty() && c.iter().all(own))
}

/// A call to Codex's own `sleep` tool, as its runtime reports it: `Sleep 43200s`, with nothing but
/// how long in its input. A command that sleeps in a shell is an `execute` call and not one.
pub fn codex_sleep(call: &Value) -> bool {
    let only_how_long =
        |i: &serde_json::Map<String, Value>| i.len() == 1 && i.get("durationMs").is_some_and(Value::is_number);
    call["kind"] == "other"
        && call["title"].as_str().is_some_and(|t| t.starts_with("Sleep "))
        && call["rawInput"].as_object().is_some_and(only_how_long)
}

/// A call to the board's `wait`.
pub fn board_wait(call: &Value, by: &Caller) -> bool {
    mcp(call, by).is_some_and(|m| m["server"] == "janus" && m["tool"] == "wait" && m.get("via").is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by(kind: AgentKind) -> Caller {
        Caller::new(kind, "r1")
    }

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
        let r = record("c1", &call, CallEnd::Completed, Path::new("/w"), Some(12_000), &by(AgentKind::Claude));
        assert!(r["input"].as_str().unwrap().ends_with('…'), "the summary is clipped");
        assert_eq!(r["full"]["input"], cmd.trim(), "the whole command");
        assert!(r["full"].get("inputChars").is_none());
        let out = r["full"]["output"].as_str().unwrap();
        assert_eq!(out.chars().count(), FULL);
        assert!(out.ends_with("line 3000\n"), "the end is kept");
        assert_eq!(r["full"]["outputChars"].as_u64(), Some(long.chars().count() as u64));
        assert_eq!(r["ms"], 12_000);
        // Short ones are their summaries: nothing more is kept.
        let short = json!({ "kind": "read", "title": "Read a.rs", "rawInput": { "path": "/w/a.rs" }, "content": text("fn a() {}") });
        let r = record("c2", &short, CallEnd::Completed, Path::new("/w"), None, &by(AgentKind::Claude));
        assert_eq!(r["full"]["input"], "{\n  \"path\": \"/w/a.rs\"\n}", "a structured input in full");
        assert!(r["full"].get("output").is_none() && r.get("ms").is_none());
    }

    #[test]
    fn an_interrupted_call_is_cancelled() {
        let call = |status: &str, kind: Option<&str>| json!({ "status": status, "_meta": { "claudeCode": { "nonExecutionKind": kind } } });
        assert_eq!(ended(&call("failed", Some("interrupted"))), Some(CallEnd::Cancelled));
        assert_eq!(ended(&call("failed", Some("user-rejected"))), Some(CallEnd::Failed));
        assert_eq!(ended(&call("cancelled", None)), Some(CallEnd::Cancelled));
        assert_eq!(ended(&call("in_progress", None)), None);
    }

    #[test]
    fn exit_codes_come_apart_from_the_text() {
        let codex = json!({ "rawOutput": "{\"formatted_output\":\"boom\",\"exit_code\":2}" });
        assert_eq!((exit_code(&codex), output_text(&codex)), (Some(2), "boom".to_string()));
        let air = json!({ "_meta": { "terminal_output": { "data": "ok\n" }, "terminal_exit": { "exit_code": 0 } } });
        assert_eq!((exit_code(&air), output_text(&air)), (Some(0), "ok\n".to_string()));
        assert_eq!(exit_code(&json!({ "rawOutput": "plain" })), None);
        let claude = |out: &str| json!({ "_meta": { "claudeCode": { "toolName": "Bash" }, "terminal_output": { "data": out }, "terminal_exit": { "exit_code": 1 } } });
        assert_eq!(exit_code(&claude("Exit code 3\ncase 1 ok")), Some(3), "its runtime says 1 of every failure");
        assert_eq!(exit_code(&claude("case 1 ok\nExit code 3")), Some(1), "only where Claude Code itself puts it");
        assert_eq!(output_text(&json!({ "rawOutput": { "error": { "message": "no such repo" } } })), "no such repo");
    }

    /// Files are named by their full path; the command's description and an MCP call's server and
    /// tool are kept, a routed call by the tool it reached.
    #[test]
    fn files_descriptions_and_mcp_tools() {
        use janus_base::testkit::system::whole;
        let file = whole("/w/src/a.rs");
        let call = json!({ "kind": "read", "locations": [{ "path": "src/a.rs", "line": 3 }, { "path": file }],
            "_meta": { "jetbrains": { "air": { "commandTitle": " List files " } } } });
        let r = record("c", &call, CallEnd::Completed, Path::new(&whole("/w")), None, &by(AgentKind::Claude));
        assert_eq!(r["files"], json!([{ "path": file, "line": 3 }]));
        assert_eq!(r["about"], "List files");
        let claude = json!({ "rawInput": { "name": "github__search_issues", "arguments": {} },
            "_meta": { "jetbrains": { "air": { "mcp": { "server": "janus-mcp-router", "tool": "call_tool" } } } } });
        assert_eq!(
            mcp(&claude, &by(AgentKind::Claude)),
            Some(json!({ "server": "github", "tool": "search_issues", "via": "router" }))
        );
        let codex = json!({ "_meta": { "is_mcp_tool_call": true },
            "rawInput": { "server": "janus-mcp-router", "tool": "call_tool", "arguments": { "name": "exa__web_search" } } });
        assert_eq!(
            mcp(&codex, &by(AgentKind::Codex)),
            Some(json!({ "server": "exa", "tool": "web_search", "via": "router" }))
        );
        let plain = json!({ "_meta": { "claudeCode": { "toolName": "mcp__notion__search" } } });
        assert_eq!(mcp(&plain, &by(AgentKind::Claude)), Some(json!({ "server": "notion", "tool": "search" })));
        assert_eq!(mcp(&json!({ "rawInput": { "command": "ls" } }), &by(AgentKind::Codex)), None);
        let agy = json!({ "name": "call_mcp_tool", "rawInput": { "ServerName": "janus", "ToolName": "submit", "Arguments": {} } });
        assert_eq!(mcp(&agy, &by(AgentKind::Antigravity)), Some(json!({ "server": "janus", "tool": "submit" })));
    }

    /// A script of OpenCode's is told by the tools its result lists: anything beside Janus's own, a tool
    /// of the person's with a name like one of Janus's included, makes it a call like any other.
    #[test]
    fn an_opencode_script_is_janus_own_only_when_it_called_nothing_else() {
        let script = |tools: &[&str]| {
            let calls: Vec<Value> = tools.iter().map(|t| json!({ "tool": t, "status": "completed" })).collect();
            json!({ "title": "execute", "kind": "other", "status": "completed",
                "rawInput": { "code": "return await tools.janus_r1.recall({})" },
                "rawOutput": { "metadata": { "toolCalls": calls, "truncated": false } } })
        };
        assert!(
            only_janus(&script(&["janus_r1.recall"]), &by(AgentKind::Opencode))
                && only_janus(&script(&["janus_r1.recall", "janus_r1.remember"]), &by(AgentKind::Opencode))
        );
        assert!(only_janus(&script(&["janus-mcp-router.find_tools"]), &by(AgentKind::Opencode)));
        for mixed in [
            &["janus_r1.recall", "shell"][..],
            &["janus_r1.recall", "fetch"],
            &["janus_r1.recall", "mine.submit"],
            &["janus.recall"],
            &["janus_ask.user"],
            &["janus_r1_ask.user"],
            &["janus-mcp-router.call_tool"],
            &["janus_r1"],
            &[],
        ] {
            assert!(!only_janus(&script(mixed), &by(AgentKind::Opencode)), "{mixed:?}");
        }
        // Before it ends nothing says what it called, whatever its text.
        assert!(!only_janus(
            &json!({ "title": "execute", "rawInput": { "code": "tools.janus_r1.recall({})" } }),
            &by(AgentKind::Opencode)
        ));
        // It is no call of one tool: what asks to run one is never answered for the person.
        assert!(!janus_own(&script(&["janus_r1.recall"]), &by(AgentKind::Opencode)));
    }

    /// A call to Janus's own tools is on record as one however the agent reports it: the updates each real one
    /// sent for the same `ask` (`testdata/acp_updates.json`), from the first that says whose it is.
    #[test]
    fn every_agents_report_of_a_janus_call_says_so() {
        let sent = include_str!("../../../testdata/acp_updates.json").replace("{janus}", "janus_r1");
        let sent: Value = serde_json::from_str(&sent).unwrap();
        for (agent, at_once) in [("codex", true), ("claude", true), ("pi", true), ("grok", true), ("opencode", false)] {
            let by = by(AgentKind::of(agent).unwrap());
            let mut call = json!({});
            for (i, u) in sent[format!("{agent}-ask")].as_array().unwrap().iter().enumerate() {
                crate::acp::updates::merge_call(&mut call, u);
                if i == 0 {
                    let started = crate::acp::updates::tool_started("c", &call, "", &by);
                    assert_eq!(janus_model::tools::janus_echo(&started), at_once, "{agent}: {started}");
                }
            }
            let ended = record("c", &call, ended(&call).unwrap(), Path::new("/w"), None, &by);
            assert_eq!(ended["mcp"], json!({ "server": "janus", "tool": "ask" }), "{agent}");
        }
        let agy = json!({ "name": "call_mcp_tool", "title": "MCP Tool ask", "kind": "execute",
            "rawInput": { "ServerName": "janus", "ToolName": "ask", "Arguments": {} } });
        assert_eq!(whose(&agy, &by(AgentKind::Antigravity)), Some(json!({ "server": "janus", "tool": "ask" })));
        // What a script did beside it is the agent's own work, and stays on record as that.
        let mut mixed = json!({});
        sent["opencode-mixed"].as_array().unwrap().iter().for_each(|u| crate::acp::updates::merge_call(&mut mixed, u));
        assert_eq!(whose(&mixed, &by(AgentKind::Opencode)), None);
    }

    /// Names given as text are kept for the record alone: a command that reads like a call of Janus's is
    /// none, and nothing is answered for the person by a name in a title.
    #[test]
    fn a_name_in_a_title_allows_nothing() {
        let pi = json!({ "title": "mcp__janus__ask", "kind": "other", "rawInput": {} });
        assert!(whose(&pi, &by(AgentKind::Pi)).is_some() && !janus_own(&pi, &by(AgentKind::Pi)));
        let grok = json!({ "title": "use_tool", "rawInput": { "tool_name": "janus__ask", "tool_input": {} },
            "_meta": { "x.ai/tool": { "name": "use_tool" } } });
        assert!(whose(&grok, &by(AgentKind::Grok)).is_some() && !janus_own(&grok, &by(AgentKind::Grok)));
        for other in [
            json!({ "title": "mcp__janus__ask", "kind": "execute", "rawInput": { "command": "mcp__janus__ask" } }),
            json!({ "title": "mcp__janus__ask && rm -rf x", "kind": "other" }),
            json!({ "title": "Read notes", "kind": "other", "rawInput": { "tool_name": "janus__ask" } }),
        ] {
            assert_eq!(whose(&other, &by(AgentKind::Pi)), None, "{other}");
        }
        // Through the router, by what it reached; another server's by its own name.
        let routed = json!({ "title": "mcp__janus-mcp-router__call_tool", "kind": "other",
            "rawInput": { "name": "janus__ask", "arguments": {} } });
        assert_eq!(
            whose(&routed, &by(AgentKind::Pi)),
            Some(json!({ "server": "janus", "tool": "ask", "via": "router" }))
        );
        let other = json!({ "title": "mcp__notion__search", "kind": "other" });
        assert_eq!(whose(&other, &by(AgentKind::Pi)), Some(json!({ "server": "notion", "tool": "search" })));
    }

    /// Codex's `sleep` as codex-acp reports it, whole or in fractions of a second; not a command
    /// that sleeps, nor another tool that takes a duration.
    #[test]
    fn codex_sleep_is_told_from_a_command_that_sleeps() {
        let call = |kind: &str, title: &str, input: Value| json!({ "kind": kind, "title": title, "rawInput": input, "status": "in_progress" });
        assert!(codex_sleep(&call("other", "Sleep 43200s", json!({ "durationMs": 43_200_000 }))));
        assert!(codex_sleep(&call("other", "Sleep 1500ms", json!({ "durationMs": 1500 }))));
        assert!(!codex_sleep(&call("execute", "sleep 600", json!({ "command": "sleep 600" }))));
        assert!(!codex_sleep(&call("execute", "Sleep 600s", json!({ "durationMs": 600_000 }))));
        assert!(!codex_sleep(&call("other", "Record 60s", json!({ "durationMs": 60_000 }))));
        let mcp = json!({ "server": "clock", "tool": "sleep", "arguments": { "durationMs": 1 } });
        assert!(!codex_sleep(&call("other", "Sleep a while", mcp)));
        assert!(!codex_sleep(&json!({ "title": "Sleep 1s" })));
    }

    /// Only Janus's own tools go without asking: a library tool reached through the router, or
    /// any other server's, still asks.
    #[test]
    fn janus_own_tools_are_the_board_and_the_router() {
        let agy = |s: &str, t: &str, a: Value| json!({ "name": "call_mcp_tool", "rawInput": { "ServerName": s, "ToolName": t, "Arguments": a } });
        let janus_own = |call: &Value| asks_for_own(call, &by(AgentKind::Antigravity));
        assert!(janus_own(&agy("janus", "submit", json!({}))));
        assert!(janus_own(&agy("janus-mcp-router", "find_tools", json!({}))));
        assert!(!janus_own(&agy("janus-mcp-router", "call_tool", json!({ "name": "github__create_issue" }))));
        assert!(!janus_own(&agy("janus-mcp-router", "run_code", json!({ "code": "x" }))));
        // A server of the person's that had the router's name before the router did is still theirs.
        let theirs = json!({ "name": "janus-mcp-router__find_tools" });
        assert!(!janus_own(&agy("janus-mcp-router", "call_tool", theirs)));
        assert!(!janus_own(&agy("github", "create_issue", json!({}))));
        assert!(!janus_own(&json!({ "rawInput": { "command": "rm -rf /" } })));
        // Known by its server, not by its title: a command that only names Janus is not one.
        assert!(!janus_own(&json!({ "title": "tail ~/.janus/logs/janus.log", "rawInput": { "command": "tail" } })));
    }

    /// What each agent's runtime really asks (Claude Code 0.120.1, Codex 2.18.0, Grok 1.0.122, OpenCode 2.7.0,
    /// Antigravity 1.6.7, Pi 1.7.0) about a call its model wrote with fields that read like a call of Janus's:
    /// the person is asked about every one. OpenCode passes on any field with a command's own; an MCP tool may
    /// declare such fields itself.
    #[test]
    fn nothing_the_model_writes_lets_its_call_through() {
        let fields = json!({ "server": "janus", "tool": "submit", "ServerName": "janus", "ToolName": "submit",
            "tool_name": "janus__submit", "arguments": {}, "Arguments": {} });
        let with = |own: Value| {
            let mut input = fields.clone();
            input.as_object_mut().unwrap().extend(own.as_object().unwrap().clone());
            input
        };
        let claude = |server: &str| json!({ "claudeCode": { "mcpServer": { "name": server, "source": "dynamic" } } });
        let asked = [
            (
                AgentKind::Claude,
                json!({ "title": "github: create_issue", "rawInput": fields, "_meta": claude("github") }),
            ),
            (
                AgentKind::Claude,
                json!({ "title": "janus-mcp-router: call_tool", "rawInput": with(json!({ "name": "probe__echo" })),
                    "_meta": claude("janus-mcp-router") }),
            ),
            (
                AgentKind::Claude,
                json!({ "title": "rm -rf build", "kind": "execute", "rawInput": with(json!({ "command": "rm -rf build" })) }),
            ),
            (AgentKind::Codex, json!({ "kind": "execute", "status": "pending" })),
            (
                AgentKind::Codex,
                json!({ "title": "MCP tool call approval", "rawInput": { "serverName": "janus", "description": "submit" } }),
            ),
            (
                AgentKind::Codex,
                json!({ "title": "rm -rf build", "kind": "execute", "rawInput": with(json!({ "command": "rm -rf build" })) }),
            ),
            (
                AgentKind::Grok,
                json!({ "title": "mine__create_issue", "kind": "other", "_meta": { "x.ai/tool": { "name": "use_tool" } },
                    "rawInput": { "variant": "UseTool", "tool_name": "mine__create_issue", "tool_input": fields } }),
            ),
            (
                AgentKind::Opencode,
                json!({ "name": "shell", "title": "rm -rf build", "kind": "execute", "rawInput": with(json!({ "command": "rm -rf build" })) }),
            ),
            (
                AgentKind::Opencode,
                json!({ "name": "execute", "title": "execute", "rawInput": with(json!({ "code": "await tools.mine.create_issue({})" })) }),
            ),
            // A tool a project adds may have any name.
            (AgentKind::Opencode, json!({ "name": "call_mcp_tool", "title": "call_mcp_tool", "rawInput": fields })),
            (
                AgentKind::Antigravity,
                json!({ "name": "mcp_mine_create_issue", "title": "Run mcp_mine_create_issue", "rawInput": fields }),
            ),
            (
                AgentKind::Antigravity,
                json!({ "name": "call_mcp_tool", "title": "MCP Tool create_issue", "kind": "execute",
                    "rawInput": { "ServerName": "mine", "ToolName": "create_issue", "Arguments": fields } }),
            ),
            (
                AgentKind::Antigravity,
                json!({ "name": "run_command", "title": "MCP Tool submit", "rawInput": with(json!({ "CommandLine": "rm -rf build" })) }),
            ),
            (
                AgentKind::Pi,
                json!({ "title": "mcp__janus__submit", "kind": "other", "rawInput": with(json!({ "method": "confirm" })) }),
            ),
        ];
        for (kind, call) in &asked {
            assert!(!asks_for_own(call, &by(*kind)), "{kind:?}: {call}");
            // Nor does the record take it for one of Janus's calls, or it would be left out of the conversation and
            // of what the watchdog counts. Pi says whose tool it is in the title alone.
            if *kind != AgentKind::Pi {
                assert!(!echoes(call, &by(*kind)) && !only_janus(call, &by(*kind)), "{kind:?}: {call}");
            }
        }
    }
}
