//! What Janus's two MCP servers for a run's sessions share: the shared board (`board`) and the
//! library router (`mcp_router`). Each session reaches them at a URL that carries a token derived
//! from the run's secret and the session's `who`, so it opens them only as itself; both speak
//! streamable HTTP with JSON responses and wrap their tools in the same JSON-RPC envelope.
// @project-doc docs/interfaces/20261031-board_mcp.md#transport

use super::*;
use crate::library::mcp::router::client::agreed_version;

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

pub(super) use crate::library::mcp::code_mode::tool_text;

impl App {
    /// The live run or Solo a request to its MCP servers comes from, when the URL's token is the
    /// one Janus gave the session in `seat`. The token is bound to its seat, so a collaborator
    /// cannot make itself the lead or another subtask: only the session Janus started holds the
    /// token for it.
    pub(crate) fn session_holder(&self, owner: LogOwner, id: &str, token: &str, seat: &SessionKey) -> Result<Holding> {
        let holding = self.holding(id).filter(|h| h.owner() == owner).context("这个任务不在运行")?;
        let secret = on_holding!(&holding, h => h.hub.st.lock().unwrap().mcp_token.clone());
        if secret.is_empty() || token != session_token(&secret, seat) {
            bail!("token 不对");
        }
        Ok(holding)
    }
}

impl Ev {
    /// The event happens in the session in `seat`: a collaborator's is its subtask's, the lead's
    /// belongs to no subtask.
    pub(crate) fn in_session(self, seat: &SessionKey) -> Ev {
        match seat {
            SessionKey::Lead => self,
            SessionKey::Subtask(id) => self.subtask(id),
        }
    }
}
