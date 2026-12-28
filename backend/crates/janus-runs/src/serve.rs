//! The MCP servers of a goal run's sessions, which goal runs serve themselves
//! (`janus_session::serve::SessionServers`): the `janus` server with the board, the project memory's
//! tools (asked through `ProjectMemory`) and the artifacts', and the library's router.

use crate::Runs;
use crate::board;
use crate::orchestrator::Run;
use anyhow::{Context, Result};
use janus_agents::kinds::BoardWait;
use janus_base::lang::Lang;
use janus_model::session::SessionKey;
use janus_model::tools::Tools;
use janus_session::mcp::{JanusTools, let_in, no_such_tool};
use janus_session::serve::{Calling, SessionServers, tool_instructions, tool_list};
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedReceiver;

impl Runs {
    /// Every tool a session of a goal run with `tools` has (`tools/list`), described in `lang`:
    /// its board, the memory tools (the lead's suggest what to keep for the project), the lead's artifacts.
    /// `wait` is how the lead waits for the board; the lead's `orchestrate` states how many
    /// subtasks a run works on at once.
    pub fn tool_list(&self, tools: Tools, lang: Lang, wait: &BoardWait) -> Vec<Value> {
        let attempts = self.cfg.attempt_slots();
        let own = tools.own.map(|set| board::definitions(set, lang, attempts, wait)).unwrap_or_default();
        tool_list(tools, own, self.memory.tool_definitions(tools, lang), lang)
    }

    /// What `initialize` says of the server to a session of a goal run with `tools`.
    pub fn tool_instructions(tools: Tools, lang: Lang) -> String {
        tool_instructions(tools, tools.own.map_or(&[][..], board::lines), lang)
    }

    /// Run one of the `janus` tools of the session in `seat` of `run`; its error is the text the
    /// agent reads.
    async fn janus_tool(
        self: &Arc<Self>,
        run: &Arc<Run>,
        seat: &SessionKey,
        tools: Tools,
        name: &str,
        args: &Value,
    ) -> std::result::Result<String, String> {
        let caller = Calling { sessions: &self.sessions, holder: &**run };
        if let Some(answer) = self.memory.tool(&caller, seat, tools, name, args) {
            return answer;
        }
        if let Some(answer) = self.sessions.artifact_call(&**run, seat, tools, name, args) {
            return answer;
        }
        let missing = || Err(no_such_tool(run.hub.lang, name));
        let Some(set) = tools.own else { return missing() };
        self.board_tool(run, seat, set, name, args).await.unwrap_or_else(missing)
    }

    /// Live run `id`, when `token` lets the session in `seat` in. The token is bound to its seat,
    /// so a collaborator cannot make itself the lead or another subtask: only the session Janus
    /// started holds the token for it.
    fn let_in(&self, id: &str, token: &str, seat: &SessionKey) -> Result<Arc<Run>> {
        let run = self.run(id).context("这个任务不在运行")?;
        let_in(&*run, token, seat)?;
        Ok(run)
    }
}

/// The `janus` tools of one session of a goal run, as its server serves them.
struct Served<'a> {
    runs: &'a Arc<Runs>,
    run: &'a Arc<Run>,
    seat: &'a SessionKey,
    tools: Tools,
}

impl JanusTools for Served<'_> {
    fn instructions(&self) -> String {
        Runs::tool_instructions(self.tools, self.run.hub.lang)
    }

    fn list(&self) -> Vec<Value> {
        self.runs.tool_list(self.tools, self.run.hub.lang, self.run.board_wait())
    }

    async fn call(&self, name: &str, args: &Value) -> std::result::Result<String, String> {
        self.runs.janus_tool(self.run, self.seat, self.tools, name, args).await
    }
}

impl SessionServers for Runs {
    async fn janus(&self, id: &str, token: &str, seat: &SessionKey, req: Value) -> Result<Option<Value>> {
        let run = self.let_in(id, token, seat)?;
        let runs = self.me.upgrade().context("Janus is stopping")?;
        let served = Served { runs: &runs, run: &run, seat, tools: crate::tools(&run, seat) };
        Ok(self.sessions.serve_janus(&*run, seat, &served, req).await)
    }

    async fn routed(&self, id: &str, token: &str, seat: &SessionKey, req: Value) -> Result<Option<Value>> {
        let run = self.let_in(id, token, seat)?;
        self.sessions.router_request(&run, seat, req).await
    }

    fn computer_use(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        message: Value,
    ) -> Result<Option<UnboundedReceiver<Value>>> {
        let run = self.let_in(id, token, seat)?;
        self.sessions.computer_use_request(&*run, seat, message)
    }
}

#[cfg(test)]
mod spelling_tests {
    use crate::board::tools::LeadTool;
    use janus_model::tools::{CalledTool, JanusTool};
    use janus_session::artifact_tool::ArtifactTool;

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
            (JanusTool::ReadArtifact, ArtifactTool::ReadArtifact.as_str()),
        ];
        for (tool, name) in pairs {
            assert_eq!(CalledTool::of(&CalledTool::janus_name(name)), CalledTool::Janus(Some(tool)), "{name}");
        }
        assert_eq!(CalledTool::of("janus.retry"), CalledTool::Janus(None));
        assert_eq!(CalledTool::of("execute"), CalledTool::Agent);
    }
}
