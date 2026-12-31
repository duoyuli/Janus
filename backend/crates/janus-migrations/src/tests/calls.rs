//! The upgrade of the calls agents reported, and of what Janus told of upstream work (171).

use super::*;

/// Version 171: an agent's own report of a call to Janus's tools says so whichever way that agent named it
/// then; its other calls, a library server's of the same look included, stay as they were.
#[test]
fn an_agents_report_of_a_janus_call_names_the_tool() {
    let path = temp_path("janus-calls");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 169);
    let ask = json!({ "question": "保留旧入口吗？" });
    let full = |v: Value| json!({ "full": { "input": serde_json::to_string_pretty(&v).unwrap() } });
    let with = |kind: &str, mut more: Value| {
        more["tool"] = json!(kind);
        more
    };
    let code = |c: &str| with("other", full(json!({ "code": c })));
    // Title, data and the tool it is of Janus's, if one.
    let calls: Vec<(&str, &str, Value, Option<&str>)> = vec![
        ("tool.call", "mcp__janus__ask", with("other", json!({ "input": ask.to_string() })), Some("ask")),
        ("tool.started", "mcp__janus__wait", with("other", json!({ "input": "{}", "live": true })), Some("wait")),
        (
            "tool.call",
            "mcp.janus.board_post",
            with("execute", json!({ "input": "{\"arguments\":…" })),
            Some("board_post"),
        ),
        (
            "tool.call",
            "调用",
            with("execute", full(json!({ "server": "janus", "tool": "submit", "arguments": {} }))),
            Some("submit"),
        ),
        (
            "tool.call",
            "MCP Tool submit",
            with("execute", full(json!({ "ServerName": "janus", "ToolName": "submit", "Arguments": {} }))),
            Some("submit"),
        ),
        (
            "tool.started",
            "use_tool",
            with("tool", json!({ "input": json!({ "tool_name": "janus__ask", "tool_input": ask }).to_string() })),
            Some("ask"),
        ),
        (
            "tool.call",
            "janus__ask",
            with("other", full(json!({ "variant": "UseTool", "tool_name": "janus__ask", "tool_input": ask }))),
            Some("ask"),
        ),
        ("tool.call", "execute", code("return await tools.janus_r_1.ask({question:\"留吗\"})"), Some("ask")),
        // Not Janus's, or not only.
        ("tool.call", "execute", code("await tools.janus_r_1.ask({}); return await tools.shell({})"), None),
        ("tool.call", "execute", code("await tools.janus_r_1.ask({}); return await fetch('http://x')"), None),
        ("tool.call", "execute", code("const t = tools; await tools.janus_r_1.ask({})"), None),
        ("tool.call", "execute", code("return await tools.janus_other.ask({})"), None),
        ("tool.call", "cat ~/.janus/README.md", with("execute", json!({ "input": "cat ~/.janus/README.md" })), None),
        ("tool.call", "mcp.notion.search", with("execute", full(json!({ "server": "notion", "tool": "janus" }))), None),
        (
            "tool.call",
            "janus-tools",
            with("other", full(json!({ "server": "janus-tools", "tool": "find_tools" }))),
            None,
        ),
        ("tool.completed", "janus.ask", json!({ "tool": "janus.ask", "args": ask }), None),
    ];
    for (seq, (kind, title, data, _)) in calls.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (owner, record_id, seq, ts, type, actor, text, data) VALUES ('run', 'r-1', ?1, 0, ?2, 'm1', ?3, ?4)",
            params![seq as i64 + 1, kind, title, data.to_string()],
        )
        .unwrap();
    }
    let routed = json!({ "tool": "other", "mcp": { "server": "janus", "tool": "ask", "via": "router" } });
    conn.execute(
        "INSERT INTO events (owner, record_id, seq, ts, type, actor, text, data) VALUES ('run', 'r-1', 99, 0, 'tool.call', 'm1', 'mcp__janus__ask', ?1)",
        [routed.to_string()],
    )
    .unwrap();
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    let data = |seq: i64| -> Value {
        let d: String = conn.query_row("SELECT data FROM events WHERE seq = ?1", [seq], |r| r.get(0)).unwrap();
        serde_json::from_str(&d).unwrap()
    };
    for (seq, (_, title, before, tool)) in calls.iter().enumerate() {
        let mut want = before.clone();
        if let Some(tool) = tool {
            want["mcp"] = json!({ "server": "janus", "tool": tool });
        }
        assert_eq!(data(seq as i64 + 1), want, "{title}");
    }
    assert_eq!(data(99), routed, "one that says whose it is stays");
}

/// Version 171: what Janus told a collaborator of the work its own builds on says which subtask and what happened to
/// it; whatever else Janus or anybody else said stays as it was.
#[test]
fn what_janus_told_of_upstream_work_names_it() {
    let said = [
        ("janus", Some("T2"), "[Janus] 上游子任务 T1 正在返工，它的结果和改过的文件可能会变", Some(("T1", "reworked"))),
        (
            "janus",
            Some("T2"),
            "[Janus] The upstream subtask T1 is being reworked; its result",
            Some(("T1", "reworked")),
        ),
        (
            "janus",
            Some("T2"),
            "[Janus] 负责人修订了上游子任务 api-2 的结论，以修订为准：\n> 改",
            Some(("api-2", "amended")),
        ),
        (
            "janus",
            Some("T2"),
            "[Janus] The lead revised the conclusion of the upstream subtask T1, and the revision stands: v2",
            Some(("T1", "amended")),
        ),
        ("janus", Some("T2"), "[Janus] 挑错结束了，上游子任务 T1 正在返工，", None),
        ("janus", None, "[Janus] 上游子任务 T1 正在返工，", None),
        ("lead", Some("T2"), "[Janus] 上游子任务 T1 正在返工，", None),
        ("user", Some("T2"), "上游子任务 T1 正在返工，", None),
    ];
    let path = temp_path("upstream-told");
    drop(open_db(&path).unwrap());
    let conn = Connection::open(&path).unwrap();
    rewind(&conn, 169);
    for (seq, (actor, subtask, text, _)) in said.iter().enumerate() {
        conn.execute(
            "INSERT INTO events (owner, record_id, seq, ts, type, actor, subtask, text, data)
               VALUES ('run', 'r-1', ?1, 0, 'user.message', ?2, ?3, '', ?4)",
            params![seq as i64 + 1, actor, subtask, json!({ "id": "m", "text": text }).to_string()],
        )
        .unwrap();
    }
    drop(conn);
    open_db(&path).unwrap();
    let conn = Connection::open(&path).unwrap();
    for (seq, (_, _, text, up)) in said.iter().enumerate() {
        let d: String =
            conn.query_row("SELECT data FROM events WHERE seq = ?1", [seq as i64 + 1], |r| r.get(0)).unwrap();
        let mut want = json!({ "id": "m", "text": text });
        if let Some((subtask, change)) = up {
            want["upstream"] = json!({ "subtask": subtask, "change": change });
        }
        assert_eq!(serde_json::from_str::<Value>(&d).unwrap(), want);
    }
}
