//! A session's resources in words (`resources::resources`): what its opening recorded, its own
//! calls and reads, and each item as the library has it now.

use super::super::resources::resources;
use super::*;
use std::collections::HashMap;

/// A server or skill the session was given, one it was not given and why, one the library no
/// longer has; the last error of a server's calls; the Agent's own `/mcp` at the end; and before
/// the session opened, that nothing is known yet.
#[test]
fn a_session_lists_what_it_was_given_and_why_not() {
    let delivered = json!([
        { "item": "m1", "name": "probe", "kind": "mcp", "revision": "r", "via": "mcpRouter" },
        { "item": "m2", "name": "remote", "kind": "mcp", "revision": "r", "via": "skipped", "why": "Pi 连不上 HTTP 服务器" },
        { "item": "gone", "name": "old", "kind": "mcp", "revision": "r", "via": "mcpRouter" },
        { "item": "s1", "name": "notes", "kind": "skill", "revision": "r", "via": "skillRouter" },
    ]);
    let library: HashMap<String, Value> = [
        (
            "m1",
            json!({ "id": "m1", "kind": "mcp", "revision": "r", "server": { "transport": "stdio" },
            "tools": [{ "name": "echo", "description": "原样返回" }] }),
        ),
        ("m2", json!({ "id": "m2", "kind": "mcp", "server": { "transport": "http" }, "tools": [] })),
        ("s1", json!({ "id": "s1", "kind": "skill", "description": "整理会议记录", "origin": { "type": "created" } })),
    ]
    .into_iter()
    .map(|(id, v)| (id.to_string(), v))
    .collect();
    let mut log = Log::default();
    for error in [Value::Null, json!("超时")] {
        log.add(
            ev("mcp.routed").actor("lead").data(json!({ "server": "probe", "tool": "echo", "ms": 3, "error": error })),
        );
    }
    log.add(ev("skill.used").actor("lead").data(json!({ "skill": "notes", "item": "s1", "revision": "r" })));
    let evs: Vec<&Event> = log.events.iter().collect();

    // How preparing each server went: `m1` is ready at its revision.
    let warm = |id: &str, revision: &str| {
        (id == "m1" && revision == "r").then(|| crate::library::Warm::Ready { revision: "r".into(), tools: 1 })
    };
    let r = resources(Some(&delivered), &evs, &library, &warm, true, Lang::Zh);
    let probe = &r.mcp.rows[0];
    assert_eq!((probe.item.as_deref(), probe.calls.as_str()), (Some("m1"), "本会话调用 2 次"));
    assert_eq!(probe.status.as_ref().map(|s| s.text.as_str()), Some("已准备好 · 1 个工具"));
    assert_eq!((probe.last_error.as_deref(), probe.tools_title.as_str()), (Some("上次出错：超时"), "1 个工具"));
    let remote = &r.mcp.rows[1];
    assert_eq!(
        (remote.note.as_deref(), remote.status.is_none()),
        (Some("没有给这个会话：Pi 连不上 HTTP 服务器"), true)
    );
    let old = &r.mcp.rows[2];
    assert_eq!((old.item.as_deref(), old.note.as_deref()), (None, Some("已从资源库删除")));
    assert_eq!(r.mcp.footer.as_deref(), Some("Agent 自己配的服务器，用 /mcp 看"));
    let notes = &r.skills.rows[0];
    assert_eq!(
        (notes.description.as_str(), notes.origin.as_str(), notes.used.as_str()),
        ("整理会议记录", "在 Janus 中新建", "本会话用过 1 次")
    );
    assert_eq!((r.mcp.empty.as_deref(), r.skills.empty.as_deref()), (None, None));

    let before = resources(None, &[], &library, &warm, false, Lang::En);
    assert_eq!(before.mcp.empty.as_deref(), Some("Known once the session opens"));
    assert_eq!(before.mcp.footer, None);
    let none = resources(Some(&json!([])), &[], &library, &warm, false, Lang::Zh);
    assert_eq!(none.skills.empty.as_deref(), Some("这个会话没有资源库的 Skill"));
}
