//! The `janus` MCP server of every held session, a goal run's or a Solo's: which tools each session
//! has (`Tools`), what the server tells it of them, and which module a call goes to
//! (`janus_runs::board`, `janus_solos`'s `loops`, `memory` and `chat`, `artifact_tool`). The server
//! itself, and how a call is recorded, is the session layer's (`Sessions::serve_janus`).

use super::artifact_tool::ArtifactTool;
use super::{Holding, on_holding};
use crate::app::App;
use anyhow::Result;
use janus_agents::kinds::BoardWait;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_model::record::LogOwner;
use janus_model::session::SessionKey;
use janus_model::tools::{MemoryAccess, Tools, Toolset};
use janus_runs::board;
use janus_session::mcp::{JanusTools, no_such_tool};
use janus_solos::chat::ChatTool;
use janus_solos::loops::LoopTool;
use janus_solos::memory::MemoryTool;
use serde_json::Value;
use std::sync::Arc;

/// The tools of `set`, described in `lang`; `attempts` is how many subtasks a run works on at
/// once, which the lead's `orchestrate` states, and `wait` how its lead waits for the board.
fn definitions(set: Toolset, lang: Lang, attempts: usize, wait: &BoardWait) -> Vec<Value> {
    match set {
        Toolset::Lead | Toolset::Member => board::definitions(set, lang, attempts, wait),
        Toolset::Loop => LoopTool::ALL.iter().map(|t| t.definition(lang)).collect(),
        Toolset::Proposer => ChatTool::ALL.iter().map(|t| t.definition(lang)).collect(),
    }
}

/// What `initialize` says of the tools of `set`, one line each.
fn lines(set: Toolset) -> &'static [(&'static str, &'static str)] {
    match set {
        Toolset::Lead | Toolset::Member => board::lines(set),
        Toolset::Loop => LoopTool::LINES,
        Toolset::Proposer => ChatTool::LINES,
    }
}

/// Every tool a session with `tools` has (`tools/list`), described in the run's language: its own,
/// then the memory tools it may use, then the artifacts. The lead's memory tools suggest what to
/// keep for the team. `attempts` is how many subtasks a run works on at once
/// (`max_concurrent_attempts`), and `wait` how a goal's lead waits for its board.
pub(crate) fn tool_list(tools: Tools, lang: Lang, attempts: usize, wait: &BoardWait) -> Vec<Value> {
    let own = tools.own.map(|set| definitions(set, lang, attempts, wait)).unwrap_or_default();
    let lead = tools.own == Some(Toolset::Lead);
    let memory = MemoryTool::ALL
        .iter()
        .filter(|t| tools.memory.is_some_and(|access| t.allowed(access)))
        .map(|t| t.definition(lang, lead));
    let artifacts = ArtifactTool::ALL.iter().filter(|_| tools.artifacts).map(|t| t.definition(lang));
    own.into_iter().chain(memory).chain(artifacts).collect()
}

/// What `initialize` says of the server to a session with `tools`: its tools, one line each, saying
/// only what each is for. Agents load MCP tools on demand (Claude Code starts with their names and
/// each server's instructions, Codex with each server's namespace and these words), so this is how
/// a session learns which tools it has; their usage and limits are in their descriptions.
pub(crate) fn tool_instructions(tools: Tools, lang: Lang) -> String {
    let head = tr!(
        lang,
        "Janus 的协作工具。每个工具的详细用法和限制写在它自己的说明里，用到时再看：",
        "Janus's collaboration tools. Each tool's own description has its full usage and limits; read it when you need the tool:"
    );
    let own = tools.own.map_or(&[][..], lines);
    let memory = tools.memory.map_or(&[][..], MemoryAccess::lines);
    let artifacts = if tools.artifacts { ArtifactTool::LINES } else { &[] };
    let lines: Vec<String> =
        own.iter().chain(memory).chain(artifacts).map(|(zh, en)| format!("- {}", lang.pick(zh, en))).collect();
    format!("{head}\n{}", lines.join("\n"))
}

/// The `janus` tools of one session of a run or a Solo, as its server serves them.
struct Served<'a> {
    app: &'a Arc<App>,
    holding: &'a Holding,
    seat: &'a SessionKey,
    tools: Tools,
}

impl JanusTools for Served<'_> {
    fn instructions(&self) -> String {
        tool_instructions(self.tools, self.holding.lang())
    }

    fn list(&self) -> Vec<Value> {
        let attempts = self.app.runs.cfg.attempt_slots();
        tool_list(self.tools, self.holding.lang(), attempts, self.holding.board_wait())
    }

    async fn call(&self, name: &str, args: &Value) -> std::result::Result<String, String> {
        self.app.janus_tool(self.holding, self.seat, self.tools, name, args).await
    }
}

impl App {
    /// One MCP request to the `janus` server from a session of a run or a Solo, let in by its
    /// token. Its `seat`, with its holder, says which tools the session has (`Tools`).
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
        let served = Served { app: self, holding: &holding, seat, tools };
        Ok(on_holding!(&holding, h => self.sessions.serve_janus(&**h, seat, &served, req).await))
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
        let missing = || Err(no_such_tool(holding.lang(), name));
        if let Some(tool) = MemoryTool::parse(name) {
            return match tools.memory.filter(|access| tool.allowed(*access)) {
                Some(access) => {
                    let suggests = tools.own == Some(Toolset::Lead);
                    on_holding!(holding, h => self.solos.memories.memory_tool(&**h, seat, access, suggests, tool, args))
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
                Some(ChatTool::ListEmployees) => self.solos.list_employees(solo, args),
                Some(ChatTool::ProposeEmployees) => self.solos.propose_employees(solo, args),
                None => missing(),
            },
            (Some(Toolset::Loop), Holding::Solo(solo)) => match LoopTool::parse(name) {
                Some(tool) => self.solos.loop_tool(solo, tool, args).await,
                None => missing(),
            },
            (Some(set @ (Toolset::Lead | Toolset::Member)), Holding::Run(run)) => {
                self.runs.board_tool(run, seat, set, name, args).await.unwrap_or_else(missing)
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
            && solo.kind == janus_model::record::SoloKind::Chat
            && self.library.team_at(&solo.hub.workdir).is_some()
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
            Holding::Run(_) => janus_runs::tools(seat),
            Holding::Solo(solo) => solo.kind.tools(solo.hub.members[0].propose_employees),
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
    use janus_model::tools::{CalledTool, JanusTool};
    use janus_runs::board::tools::LeadTool;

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
