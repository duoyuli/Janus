//! The `janus` MCP server of every held session, a goal run's or a Solo's: which tools each session
//! has (`Tools`), what the server tells it, and how a call is recorded and handed to the tool's
//! own module (`team::goal`'s board, `team::loops`, `team::memory`, `chat`,
//! `library::artifacts`).
// @project-doc docs/interfaces/20261031-board_mcp.md#transport

use super::{Holding, on_holding};
use crate::agent::record::LogOwner;
use crate::agent::record::events::EventKind;
use crate::agent::record::log::ev;
use crate::agent::session::SessionKey;
use crate::agent::session::turn::summarize_input;
use crate::app::App;
use crate::base::lang::{Lang, tr};
use crate::base::text::clip;
use crate::chat::ChatTool;
use crate::library::artifacts::tool::ArtifactTool;
use crate::library::mcp::code_mode::tool_text;
use crate::library::mcp::rpc::{METHOD_NOT_FOUND, initialize, rpc_error, rpc_result};
use crate::team::goal::board_tools::{LeadTool, MemberTool};
use crate::team::loops::LoopTool;
use crate::team::memory::{MemoryAccess, MemoryTool};
use anyhow::Result;
use serde_json::{Value, json};
use std::sync::Arc;

/// One session's tools on the `janus` server: the set of its own, what it may do with the team's
/// memories, and whether it publishes artifacts. Its holder gives each session one
/// (`Holding::tools`); the tool list, the server's `instructions` and every call read the same one,
/// so a session is never offered a tool it cannot call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Tools {
    /// The tools of its own, if any.
    pub(crate) own: Option<Toolset>,
    /// What it may do with its team's memories; nothing without a team.
    // @project-doc docs/interfaces/20261031-board_mcp.md#memory_tools
    pub(crate) memory: Option<MemoryAccess>,
    /// Whether it publishes artifacts.
    // @project-doc docs/interfaces/20261031-board_mcp.md#artifact_tools
    pub(crate) artifacts: bool,
}

/// A session's own set of `janus` tools. Each set's tools, their descriptions and the lines the
/// server's `instructions` give them are in its own module; this names the sets and calls them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Toolset {
    /// A goal run's lead: the board.
    Lead,
    /// A collaborator in one of a goal run's subtasks.
    Member,
    /// A team Loop's session.
    // @project-doc docs/interfaces/20261031-board_mcp.md#loop_tools
    Loop,
    /// A chat whose digital employee proposes digital employees (`Member::propose_employees`).
    // @project-doc docs/interfaces/20261031-board_mcp.md#chat_tools
    Proposer,
}

impl Toolset {
    /// The set's tools, described in `lang`.
    fn definitions(self, lang: Lang) -> Vec<Value> {
        match self {
            Toolset::Lead => LeadTool::ALL.iter().map(|t| t.definition(lang)).collect(),
            Toolset::Member => MemberTool::ALL.iter().map(|t| t.definition(lang)).collect(),
            Toolset::Loop => LoopTool::ALL.iter().map(|t| t.definition(lang)).collect(),
            Toolset::Proposer => ChatTool::ALL.iter().map(|t| t.definition(lang)).collect(),
        }
    }

    /// What `initialize` says of the set's tools, one line each.
    fn lines(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Toolset::Lead => LeadTool::LINES,
            Toolset::Member => MemberTool::LINES,
            Toolset::Loop => LoopTool::LINES,
            Toolset::Proposer => ChatTool::LINES,
        }
    }
}

impl Tools {
    /// Every tool the session has (`tools/list`), described in the run's language: its own, then
    /// the memory tools it may use, then the artifacts. The lead's memory tools suggest what to
    /// keep for the team.
    pub(crate) fn list(self, lang: Lang) -> Vec<Value> {
        let own = self.own.map(|set| set.definitions(lang)).unwrap_or_default();
        let lead = self.own == Some(Toolset::Lead);
        let memory = MemoryTool::ALL
            .iter()
            .filter(|t| self.memory.is_some_and(|access| t.allowed(access)))
            .map(|t| t.definition(lang, lead));
        let artifacts = ArtifactTool::ALL.iter().filter(|_| self.artifacts).map(|t| t.definition(lang));
        own.into_iter().chain(memory).chain(artifacts).collect()
    }

    /// What `initialize` says of the server to this session: its tools, one line each, saying only
    /// what each is for. Agents load MCP tools on demand (Claude Code starts with their names and
    /// each server's instructions, Codex with each server's namespace and these words), so this is
    /// how a session learns which tools it has; their usage and limits are in their descriptions.
    // @project-doc docs/interfaces/20261031-board_mcp.md#transport
    pub(crate) fn instructions(self, lang: Lang) -> String {
        let head = tr!(
            lang,
            "Janus 的协作工具。每个工具的详细用法和限制写在它自己的说明里，用到时再看：",
            "Janus's collaboration tools. Each tool's own description has its full usage and limits; read it when you need the tool:"
        );
        let own = self.own.map_or(&[][..], Toolset::lines);
        let memory = self.memory.map_or(&[][..], MemoryAccess::lines);
        let artifacts = if self.artifacts { ArtifactTool::LINES } else { &[] };
        let lines: Vec<String> =
            own.iter().chain(memory).chain(artifacts).map(|(zh, en)| format!("- {}", lang.pick(zh, en))).collect();
        format!("{head}\n{}", lines.join("\n"))
    }
}

impl App {
    /// One MCP request (streamable HTTP, JSON responses) from a session of a run or a Solo. Its
    /// `seat`, with its holder, says which tools the session has (`Tools`). Notifications get no
    /// response.
    // @project-doc docs/interfaces/20261031-board_mcp.md#transport
    pub async fn mcp(
        self: &Arc<Self>,
        owner: LogOwner,
        record_id: &str,
        token: &str,
        seat: &SessionKey,
        req: Value,
    ) -> Result<Option<Value>> {
        let holding = self.session_holder(owner, record_id, token, seat)?;
        // A chat's token reaches only the tools of its caller: never a board, which a chat does
        // not have, nor a tool its digital employee lacks.
        // @project-doc docs/domains/20261120-chats.md#chat_model
        let tools = holding.tools(seat);
        let lang = holding.lang();
        let Some(id) = req.get("id").cloned() else {
            return Ok(None);
        };
        let result = match req["method"].as_str().unwrap_or("") {
            "initialize" => initialize(&req, "janus", &tools.instructions(lang)),
            "ping" => json!({}),
            "tools/list" => json!({ "tools": tools.list(lang) }),
            "tools/call" => {
                let name = req["params"]["name"].as_str().unwrap_or("");
                self.janus_tool_call(&holding, seat, tools, name, &req["params"]["arguments"], &id.to_string()).await
            }
            m => {
                return Ok(Some(rpc_error(id, METHOD_NOT_FOUND, tr!(lang, "不支持 {m}", "{m} is not supported"))));
            }
        };
        Ok(Some(rpc_result(id, result)))
    }

    /// A call of one of the `janus` server's tools, recorded in the caller's session as it starts
    /// and ends (`tool.started`, `tool.completed`).
    async fn janus_tool_call(
        self: &Arc<Self>,
        holding: &Holding,
        seat: &SessionKey,
        tools: Tools,
        name: &str,
        args: &Value,
        call_id: &str,
    ) -> Value {
        let who = seat.who();
        let tool = format!("janus.{}", if name.is_empty() { "工具" } else { name });
        let input = summarize_input(args, name);
        let started = ev(EventKind::ToolStarted, who, format!("调用 {tool}，等待返回")).data(json!({
            "callId": call_id, "tool": tool, "input": input, "args": args, "status": "pending"
        }));
        self.emit_in(holding, started.in_session(seat));
        let result = match self.janus_tool(holding, seat, tools, name, args).await {
            Ok(text) => tool_text(&text, false),
            Err(text) => tool_text(&text, true),
        };
        let failed = result["isError"] == true;
        let output = result["content"][0]["text"].as_str().unwrap_or("");
        let text = if failed { format!("{tool} 失败") } else { format!("{tool} 返回结果") };
        let completed = ev(EventKind::ToolCompleted, who, text).data(json!({
            "callId": call_id, "tool": tool, "input": input, "args": args, "output": clip(output, 8000),
            "status": if failed { "failed" } else { "completed" }
        }));
        self.emit_in(holding, completed.in_session(seat));
        result
    }

    /// Run one of the session's tools; its error is the text the agent reads. A goal's board is
    /// its run's; a Loop's and a chat's own tools are their Solo's.
    async fn janus_tool(
        self: &Arc<Self>,
        holding: &Holding,
        seat: &SessionKey,
        tools: Tools,
        name: &str,
        args: &Value,
    ) -> std::result::Result<String, String> {
        let missing = || Err(tr!(holding.lang(), "没有这个工具：{name}", "No such tool: {name}"));
        if let Some(tool) = MemoryTool::parse(name) {
            return match tools.memory.filter(|access| tool.allowed(*access)) {
                Some(access) => self.memory_tool(holding, seat, access, tool, args),
                None => missing(),
            };
        }
        if let Some(tool) = ArtifactTool::parse(name) {
            return if tools.artifacts {
                on_holding!(holding, h => self.artifact_tool(&**h, seat, tool, args))
            } else {
                missing()
            };
        }
        match (tools.own, holding) {
            (Some(Toolset::Proposer), Holding::Solo(solo)) => match ChatTool::parse(name) {
                Some(ChatTool::ListEmployees) => self.list_employees(solo, args),
                Some(ChatTool::ProposeEmployees) => self.propose_employees(solo, args),
                None => missing(),
            },
            (Some(Toolset::Loop), Holding::Solo(solo)) => match LoopTool::parse(name) {
                Some(tool) => self.loop_tool(solo, tool, args).await,
                None => missing(),
            },
            (Some(Toolset::Lead), Holding::Run(run)) => match LeadTool::parse(name) {
                Some(LeadTool::Board) => match args["subtask"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
                    Some(subtask) => self.subtask_detail(run, subtask),
                    None => Ok(self.board_members(run)),
                },
                Some(LeadTool::Orchestrate) => self.board_orchestrate(run, args),
                Some(LeadTool::Wait) => self.board_wait(run, args).await,
                Some(LeadTool::Reply) => self.board_reply(run, args),
                Some(LeadTool::Retry) => self.board_retry(run, args),
                Some(LeadTool::Amend) => self.board_amend(run, args),
                Some(LeadTool::Cancel) => self.board_cancel(run, args),
                Some(LeadTool::AskUser) => self.board_ask_user(run, args),
                None => missing(),
            },
            (Some(Toolset::Member), Holding::Run(run)) => {
                let SessionKey::Subtask(subtask) = seat else { return missing() };
                match MemberTool::parse(name) {
                    Some(MemberTool::BoardPost) => self.board_post(run, subtask, args),
                    Some(MemberTool::Board) => self.board_peers(run, subtask, args),
                    Some(MemberTool::Submit) => self.board_submit(run, subtask, args),
                    Some(MemberTool::Ask) => self.board_ask(run, subtask, args),
                    None => missing(),
                }
            }
            // Each holder gives its sessions only its own sets (`Holding::tools`).
            (None, _)
            | (Some(Toolset::Proposer | Toolset::Loop), Holding::Run(_))
            | (Some(Toolset::Lead | Toolset::Member), Holding::Solo(_)) => missing(),
        }
    }
}

impl Holding {
    /// The `janus` tools of the session in `seat`: a goal's board for its lead or a collaborator,
    /// or what a Solo's kind gives its one session.
    pub(crate) fn tools(&self, seat: &SessionKey) -> Tools {
        match self {
            Holding::Run(_) => crate::team::goal::tools(seat),
            Holding::Solo(solo) => solo.kind.tools(&solo.hub.members[0]),
        }
    }
}
