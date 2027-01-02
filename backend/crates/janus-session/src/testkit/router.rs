//! What flow tests of the library's MCP router (`janus-mcp-router`) share: reaching it as a session
//! does, with the credential its URL carries, and reading what it answers.

use super::flow::{Stage, mcp_credential};
use crate::serve::SessionServers;
use anyhow::Result;
use janus_model::record::LogOwner;
use janus_model::session::SessionKey;
use serde_json::{Value, json};
use std::time::Duration;

/// Where a session reaches the router, as its URL says: owner, id, token, seat.
pub type Credential = (LogOwner, String, String, SessionKey);

/// The router's address as a session got it in `session/new` (`mcp [...]` in `calls.log`): the
/// credential a real client holds, never read from the run's state (AGENTS.md rule 1).
pub async fn router_url(h: &impl Stage, who: &str) -> Credential {
    for _ in 0..200 {
        let content = h.calls();
        for line in content.lines().rev().filter_map(|l| l.strip_prefix("mcp ")) {
            let servers: Vec<Value> = serde_json::from_str(line).unwrap_or_default();
            for s in servers.iter().filter(|s| s["name"] == janus_library::MCP_ROUTER) {
                if let Some(at) =
                    mcp_credential(s["url"].as_str().unwrap_or_default()).filter(|(_, _, _, seat)| seat.who() == who)
                {
                    return at;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no router for {who} in {}", h.calls());
}

/// The result of one request to the router.
pub async fn call(h: &impl Stage, at: &Credential, method: &str, params: Value) -> Result<Value> {
    Ok(reply(h, at, json!(1), method, params).await?["result"].clone())
}

/// The whole JSON-RPC reply to request `id`, error and all.
pub async fn reply(
    h: &impl Stage,
    (_, run, token, seat): &Credential,
    id: Value,
    method: &str,
    params: Value,
) -> Result<Value> {
    let req = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    Ok(h.app().routed(run, token, seat, req).await?.unwrap())
}

/// A name no server has is answered as MCP says for an unknown tool: a protocol error, -32602.
pub async fn unknown(h: &impl Stage, at: &Credential, name: &str) {
    let r = reply(h, at, json!(1), "tools/call", json!({ "name": name, "arguments": {} })).await.unwrap();
    assert!(r["error"]["code"] == -32602 && r["error"]["message"].as_str().unwrap().contains("没有叫"), "{r}");
}

/// Call tool `name` of the router.
pub async fn router_tool(h: &impl Stage, at: &Credential, name: &str, args: Value) -> Value {
    call(h, at, "tools/call", json!({ "name": name, "arguments": args })).await.unwrap()
}

/// Every tool behind the router, as `find_tools` with no query names them.
pub async fn found(h: &impl Stage, at: &Credential) -> Vec<String> {
    let said = text(&router_tool(h, at, "find_tools", json!({})).await);
    said.lines()
        .filter_map(|l| l.strip_prefix("- "))
        .map(|l| l.split(':').next().unwrap_or_default().to_string())
        .collect()
}

/// The text of a tool's result.
pub fn text(result: &Value) -> String {
    result["content"][0]["text"].as_str().unwrap_or_default().to_string()
}
