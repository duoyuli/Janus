//! The JSON-RPC envelope Janus's MCP servers speak (the `janus` server of each held session and
//! the library router): `initialize`'s answer, results and errors.
// @project-doc docs/interfaces/20261031-board_mcp.md#transport

use crate::library::mcp::router::client::agreed_version;
use serde_json::{Value, json};

/// JSON-RPC: the method does not exist.
pub(crate) const METHOD_NOT_FOUND: i64 = -32601;
/// JSON-RPC: the params are wrong; MCP uses it for a tool no server has.
pub(crate) const INVALID_PARAMS: i64 = -32602;

/// The answer to `initialize`: the protocol version both sides speak, tools only, and what the
/// server says of itself (`instructions`): which tools it has and what each is for. Agents show
/// those words to the model before any tool is loaded (Claude Code under "MCP Server
/// Instructions", Codex as the server's namespace); how each tool is used stays in its own
/// description.
pub(crate) fn initialize(req: &Value, name: &str, instructions: &str) -> Value {
    json!({
        "protocolVersion": agreed_version(&req["params"]["protocolVersion"]),
        "capabilities": { "tools": { "listChanged": false } },
        "serverInfo": { "name": name, "version": crate::VERSION },
        "instructions": instructions,
    })
}

/// The response to request `id`.
pub(crate) fn rpc_result(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// The error response to request `id`.
pub(crate) fn rpc_error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message.into() } })
}
