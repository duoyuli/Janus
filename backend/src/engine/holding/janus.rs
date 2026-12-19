//! The `janus` MCP server of every held session, a goal run's or a Solo's: which tools each session
//! has (`Tools`), what the server tells it, and how a call is recorded and handed to the tool's
//! own module (`team::run::board`, `team::loops`, `team::memory`, `chat`,
//! `library::artifacts`).

use super::{Holding, on_holding};
use crate::agents::kinds::BoardWait;
use crate::app::App;
use crate::chat::ChatTool;
use crate::engine::record::Actor;
use crate::engine::record::LogOwner;
use crate::engine::record::events::EventKind;
use crate::engine::record::log::ev;
use crate::engine::session::SessionKey;
use crate::engine::session::calls::CallEnd;
use crate::engine::session::turn::summarize_input;
use crate::engine::tools::{MemoryAccess, Tools, Toolset};
use crate::library::artifacts::tool::ArtifactTool;
use crate::library::mcp::rpc::{METHOD_NOT_FOUND, initialize, rpc_error, rpc_result};
use crate::team::loops::LoopTool;
use crate::team::memory::MemoryTool;
use crate::team::run::board::tools::{LeadTool, MemberTool};
use anyhow::Result;
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use janus_code_mode::tool_text;
use serde_json::{Value, json};
use std::sync::Arc;

impl Toolset {
    /// The set's tools, described in `lang`; `attempts` is how many subtasks a run works on at
    /// once, which the lead's `orchestrate` states, and `wait` how its lead waits for the board.
    fn definitions(self, lang: Lang, attempts: usize, wait: &BoardWait) -> Vec<Value> {
        match self {
            Toolset::Lead => LeadTool::ALL.iter().map(|t| t.definition(lang, attempts, wait)).collect(),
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
    /// keep for the team. `attempts` is how many subtasks a run works on at once
    /// (`max_concurrent_attempts`), and `wait` how a goal's lead waits for its board.
    pub(crate) fn list(self, lang: Lang, attempts: usize, wait: &BoardWait) -> Vec<Value> {
        let own = self.own.map(|set| set.definitions(lang, attempts, wait)).unwrap_or_default();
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
        let tools = self.session_tools(&holding, seat);
        let lang = holding.lang();
        let Some(id) = req.get("id").cloned() else {
            return Ok(None);
        };
        let result = match req["method"].as_str().unwrap_or("") {
            "initialize" => initialize(&req, "janus", &tools.instructions(lang)),
            "ping" => json!({}),
            "tools/list" => json!({ "tools": tools.list(lang, self.cfg.attempt_slots(), holding.board_wait()) }),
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
        let tool = crate::engine::tools::CalledTool::janus_name(if name.is_empty() { "工具" } else { name });
        let input = summarize_input(args, name);
        let started = ev(EventKind::ToolStarted, Actor::of(who), format!("调用 {tool}，等待返回")).data(json!({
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
        let completed = ev(EventKind::ToolCompleted, Actor::of(who), text).data(json!({
            "callId": call_id, "tool": tool, "input": input, "args": args, "output": clip(output, 8000),
            "status": if failed { CallEnd::Failed } else { CallEnd::Completed }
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
                Some(access) => {
                    let suggests = tools.own == Some(Toolset::Lead);
                    on_holding!(holding, h => self.memory_tool(&**h, seat, access, suggests, tool, args))
                }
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
                Some(LeadTool::SettleQuestions) => self.settle_questions(&**run, args),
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

impl App {
    /// The `janus` tools of the session in `seat`: its holder's, and for a chat working in a
    /// team's folder, searching that team's memory (`MemoryAccess::Read`).
    // @project-doc docs/domains/20261123-team_memory.md#memory_read
    fn session_tools(&self, holding: &Holding, seat: &SessionKey) -> Tools {
        let mut tools = holding.tools(seat);
        if let Holding::Solo(solo) = holding
            && solo.kind == crate::engine::solo::SoloKind::Chat
            && self.team_at(&solo.hub.workdir).is_some()
        {
            tools.memory = Some(MemoryAccess::Read);
        }
        tools
    }
}

impl Holding {
    /// The `janus` tools of the session in `seat`: a goal's board for its lead or a collaborator,
    /// or what a Solo's kind gives its one session.
    pub(crate) fn tools(&self, seat: &SessionKey) -> Tools {
        match self {
            Holding::Run(_) => crate::team::run::tools(seat),
            Holding::Solo(solo) => solo.kind.tools(&solo.hub.members[0]),
        }
    }

    /// How a goal's lead waits for its board; a Solo has no board.
    pub(crate) fn board_wait(&self) -> &'static BoardWait {
        match self {
            Holding::Run(run) => run.board_wait(),
            Holding::Solo(_) => &BoardWait::SHORT,
        }
    }
}

#[cfg(test)]
mod spelling_tests {
    use super::*;
    use crate::engine::tools::{CalledTool, JanusTool};

    /// The view reads a `janus` tool's recorded calls by the names its own set gives them: a
    /// name changed there changes here, or this fails.
    #[test]
    fn the_tools_the_view_reads_are_spelled_as_their_sets_spell_them() {
        let pairs = [
            (JanusTool::Board, LeadTool::Board.as_str()),
            (JanusTool::Wait, LeadTool::Wait.as_str()),
            (JanusTool::Reply, LeadTool::Reply.as_str()),
            (JanusTool::Orchestrate, LeadTool::Orchestrate.as_str()),
            (JanusTool::PublishArtifact, ArtifactTool::PublishArtifact.as_str()),
            (JanusTool::ListArtifacts, ArtifactTool::ListArtifacts.as_str()),
            (JanusTool::ReadArtifact, ArtifactTool::ReadArtifact.as_str()),
        ];
        for (tool, name) in pairs {
            assert_eq!(CalledTool::of(&CalledTool::janus_name(name)), CalledTool::Janus(Some(tool)), "{name}");
        }
        assert_eq!(CalledTool::of("janus.retry"), CalledTool::Janus(None));
        assert_eq!(CalledTool::of("execute"), CalledTool::Agent);
    }
}
