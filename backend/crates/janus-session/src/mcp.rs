//! How a session reaches Janus's MCP servers (the `janus` tools and the library router): at a URL
//! that carries a token derived from its holder's secret and the session's seat, so it opens
//! them only as itself. The `janus` server answers here (`serve_janus`); which tools a session
//! has there and what a call does are its holder's (`JanusTools`).

use crate::Holder;
use crate::Sessions;
use crate::turn::summarize_input;
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_code_mode::tool_text;
use janus_library::mcp::rpc::{METHOD_NOT_FOUND, initialize, rpc_error, rpc_result};
use janus_model::record::Actor;
use janus_model::record::events::EventKind;
use janus_model::record::log::ev;
use janus_model::session::SessionKey;
use janus_model::tools::CallEnd;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The token in one session's MCP URL: derived from the run's secret and the session's key, so
/// it only opens the board as that member.
pub fn session_token(run_token: &str, seat: &SessionKey) -> String {
    let seat = seat.path();
    janus_base::util::hex(&Sha256::digest(format!("{run_token}\0{seat}").as_bytes())[..16])
}

/// The run's board secret, from the system's random source. Without one there is no secret
/// worth the name, so the session does not start (AT-18).
pub fn random_token() -> Result<String> {
    Ok(janus_base::util::hex(&janus_base::util::random_bytes::<16>().context("无法生成看板令牌")?))
}

impl Sessions {
    /// The entry a session in `seat` is given for one of its holder's servers: `name` as the
    /// agent lists it, at `/mcp/<owner>/<id>/<token>/<seat><path>`.
    // @project-doc docs/interfaces/20261031-board_mcp.md#transport
    pub(crate) fn session_server<H: Holder + ?Sized>(&self, h: &H, seat: &SessionKey, name: &str, path: &str) -> Value {
        let token = session_token(&h.hub().st.lock().unwrap().mcp_token, seat);
        let hub = h.hub();
        let url =
            format!("http://{}/mcp/{}/{}/{token}/{}{path}", self.k.cfg.addr, hub.log.owner(), hub.id, seat.path());
        json!({ "type": "http", "name": name, "url": url, "headers": [] })
    }

    /// The router's entry for a session in `seat`, beside the board's: same token rule.
    pub fn tools_server<H: Holder + ?Sized>(&self, h: &H, seat: &SessionKey) -> Value {
        self.session_server(h, seat, janus_library::MCP_ROUTER, "/tools")
    }
}

/// Let the session in `seat` of `h` in when `token` is the one its URL carries.
pub fn let_in<H: Holder + ?Sized>(h: &H, token: &str, seat: &SessionKey) -> Result<()> {
    let secret = h.hub().st.lock().unwrap().mcp_token.clone();
    if secret.is_empty() || token != session_token(&secret, seat) {
        bail!("token 不对");
    }
    Ok(())
}

/// What a session that calls a `janus` tool it does not have reads.
pub fn no_such_tool(lang: Lang, name: &str) -> String {
    tr!(lang, "没有这个工具：{name}", "No such tool: {name}")
}

/// The `janus` tools of one session: what the server says of them, their definitions and a
/// call. Its holder's part above gives them (a goal's board, a Solo kind's tools, the project
/// memory, the artifacts).
pub trait JanusTools: Sync {
    /// What `initialize` says of the tools.
    fn instructions(&self) -> String;

    /// Every tool the session has (`tools/list`).
    fn list(&self) -> Vec<Value>;

    /// Run tool `name`; its error is the text the agent reads.
    fn call(&self, name: &str, args: &Value) -> impl Future<Output = Result<String, String>> + Send;
}

impl Sessions {
    /// One MCP request (streamable HTTP, JSON responses) to the `janus` server from the session in
    /// `seat` of `h`, which has `tools`. A call is recorded in the session as it starts and ends
    /// (`tool.started`, `tool.completed`). Notifications get no response.
    pub async fn serve_janus<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        tools: &impl JanusTools,
        req: Value,
    ) -> Option<Value> {
        let lang = h.hub().lang;
        let id = req.get("id").cloned()?;
        let result = match req["method"].as_str().unwrap_or("") {
            "initialize" => initialize(&req, "janus", &tools.instructions()),
            "ping" => json!({}),
            "tools/list" => json!({ "tools": tools.list() }),
            "tools/call" => {
                let name = req["params"]["name"].as_str().unwrap_or("");
                self.janus_call(h, seat, tools, name, &req["params"]["arguments"], &id.to_string()).await
            }
            m => return Some(rpc_error(id, METHOD_NOT_FOUND, tr!(lang, "不支持 {m}", "{m} is not supported"))),
        };
        Some(rpc_result(id, result))
    }

    /// A call of one of the `janus` server's tools, recorded in the caller's session as it starts
    /// and ends (`tool.started`, `tool.completed`).
    async fn janus_call<H: Holder + ?Sized>(
        &self,
        h: &H,
        seat: &SessionKey,
        tools: &impl JanusTools,
        name: &str,
        args: &Value,
        call_id: &str,
    ) -> Value {
        let who = seat.who();
        let tool = janus_model::tools::CalledTool::janus_name(if name.is_empty() { "工具" } else { name });
        let input = summarize_input(args, name);
        let started = ev(EventKind::ToolStarted, Actor::of(who), format!("调用 {tool}，等待返回")).data(json!({
            "callId": call_id, "tool": tool, "input": input, "args": args, "status": "pending"
        }));
        self.emit(h, started.in_session(seat));
        let result = match tools.call(name, args).await {
            Ok(text) => tool_text(&text, false),
            Err(text) => tool_text(&text, true),
        };
        let failed = result["isError"] == true;
        let output = result["content"][0]["text"].as_str().unwrap_or("");
        let text = if failed { format!("{tool} 失败") } else { format!("{tool} 返回结果") };
        let completed = ev(EventKind::ToolCompleted, Actor::of(who), text).data(json!({
            "callId": call_id, "tool": tool, "input": input, "args": args, "output": clip(output, 8000),
            "status": if failed { CallEnd::Failed } else { CallEnd::Completed }
        }));
        self.emit(h, completed.in_session(seat));
        result
    }
}
