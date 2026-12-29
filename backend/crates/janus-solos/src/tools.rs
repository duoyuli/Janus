//! The `janus` tools a Solo's session has of its own, by its kind: a chat's that proposes digital
//! employees (`chat::ChatTool`) or hands work out (`dispatch::WorkTool`), a Loop's (`loops::LoopTool`). The project memory's are beside them
//! (`memory::tools`), then the artifacts' (`janus_session::artifact_tool`); the Solos serve them
//! all, and the library's router, to their sessions (`janus_session::serve::SessionServers`).

use crate::Solos;
use crate::chat::ChatTool;
use crate::dispatch::WorkTool;
use crate::loops::LoopTool;
use crate::solo::Solo;
use anyhow::{Context, Result};
use janus_base::lang::Lang;
use janus_model::employee::fixed::Fixed;
use janus_model::record::SoloKind;
use janus_model::session::SessionKey;
use janus_model::tools::{ChatMay, Dispatches, MemoryAccess, Tools, Toolset};
use janus_session::mcp::{JanusTools, let_in, no_such_tool};
use janus_session::serve::{Calling, SessionServers, tool_instructions, tool_list};
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedReceiver;

/// The tools of `set`, described in `lang`; what a goal's sessions have is not a Solo's.
pub fn definitions(set: Toolset, lang: Lang) -> Vec<Value> {
    match set {
        Toolset::Loop(to) => LoopTool::of(to).map(|t| t.definition(to, lang)).collect(),
        Toolset::Chat(may) => {
            let propose = ChatTool::ALL.iter().filter(|_| may.propose).map(|t| t.definition(lang));
            propose.chain(WorkTool::ALL.iter().filter(|_| may.dispatch).map(|t| t.definition(lang))).collect()
        }
        Toolset::Lead | Toolset::Member | Toolset::Critic => vec![],
    }
}

/// What `initialize` says of the tools of `set`, one line each.
pub fn lines(set: Toolset) -> Vec<(&'static str, &'static str)> {
    match set {
        Toolset::Loop(to) => LoopTool::lines(to).to_vec(),
        Toolset::Chat(may) => {
            let (propose, dispatch) = (may.propose.then_some(ChatTool::LINES), may.dispatch.then_some(WorkTool::LINES));
            propose.into_iter().chain(dispatch).flatten().copied().collect()
        }
        Toolset::Lead | Toolset::Member | Toolset::Critic => vec![],
    }
}

impl Solos {
    /// The `janus` tools of `solo`'s one session: what its kind gives it, a Loop's by what it
    /// dispatches, and for a chat in a project, the project memory.
    pub fn session_tools(&self, solo: &Solo) -> Tools {
        let dispatches = self.loop_of(&solo.hub.id).map_or(Dispatches::Nothing, |def| def.dispatches());
        let propose = solo.hub.lead().is_ok_and(|m| m.fixed.is_some_and(Fixed::proposes));
        let mut tools = solo.kind.tools(ChatMay { propose, dispatch: solo.dispatches }, dispatches);
        if solo.kind == SoloKind::Chat && self.sessions.run_project(&solo.hub.id).is_some() {
            tools.memory = Some(MemoryAccess::Write);
        }
        tools
    }

    /// Tool `name` of `set` called by `solo`'s session; `None` when `set` has no such tool.
    pub async fn own_tool(
        &self,
        solo: &Arc<Solo>,
        set: Toolset,
        name: &str,
        args: &Value,
    ) -> Option<std::result::Result<String, String>> {
        match set {
            Toolset::Chat(may) => match (ChatTool::parse(name), WorkTool::parse(name)) {
                (Some(tool), _) if may.propose => Some(match tool {
                    ChatTool::ListEmployees => self.list_employees(solo, args),
                    ChatTool::ProposeEmployees => self.propose_employees(solo, args),
                    ChatTool::ProposeTidy => self.propose_tidy(solo, args),
                }),
                (_, Some(tool)) if may.dispatch => Some(self.work_tool(solo, tool, args).await),
                _ => None,
            },
            Toolset::Loop(to) => Some(self.loop_tool(solo, LoopTool::named(name, to)?, args).await),
            Toolset::Lead | Toolset::Member | Toolset::Critic => None,
        }
    }
}

impl Solos {
    /// Every tool a Solo's session with `tools` has (`tools/list`), described in `lang`: its
    /// kind's own, the memory tools it may use, the artifacts.
    pub fn tool_list(tools: Tools, lang: Lang) -> Vec<Value> {
        let own = tools.own.map(|set| definitions(set, lang)).unwrap_or_default();
        tool_list(tools, own, crate::memory::tools::definitions(tools, lang), lang)
    }

    /// What `initialize` says of the server to a Solo's session with `tools`.
    pub fn tool_instructions(tools: Tools, lang: Lang) -> String {
        tool_instructions(tools, &tools.own.map(lines).unwrap_or_default(), lang)
    }

    /// Run one of the `janus` tools of `solo`'s session in `seat`; its error is the text the
    /// agent reads.
    async fn janus_tool(
        &self,
        solo: &Arc<Solo>,
        seat: &SessionKey,
        tools: Tools,
        name: &str,
        args: &Value,
    ) -> std::result::Result<String, String> {
        let caller = Calling { sessions: &self.sessions, holder: &**solo };
        if let Some(answer) = self.memories.janus_tool(&caller, seat, tools, name, args) {
            return answer;
        }
        if let Some(answer) = self.sessions.artifact_call(&**solo, seat, tools, name, args) {
            return answer;
        }
        let missing = || Err(no_such_tool(solo.hub.lang, name));
        let Some(set) = tools.own else { return missing() };
        self.own_tool(solo, set, name, args).await.unwrap_or_else(missing)
    }

    /// Live Solo `id`, when `token` lets the session in `seat` in.
    fn let_in(&self, id: &str, token: &str, seat: &SessionKey) -> Result<Arc<Solo>> {
        let solo = self.solo(id).context("这个任务不在运行")?;
        let_in(&*solo, token, seat)?;
        Ok(solo)
    }
}

/// The `janus` tools of a Solo's session, as its server serves them.
struct Served<'a> {
    solos: &'a Solos,
    solo: &'a Arc<Solo>,
    seat: &'a SessionKey,
    tools: Tools,
}

impl JanusTools for Served<'_> {
    fn instructions(&self) -> String {
        Solos::tool_instructions(self.tools, self.solo.hub.lang)
    }

    fn list(&self) -> Vec<Value> {
        Solos::tool_list(self.tools, self.solo.hub.lang)
    }

    async fn call(&self, name: &str, args: &Value) -> std::result::Result<String, String> {
        self.solos.janus_tool(self.solo, self.seat, self.tools, name, args).await
    }
}

impl SessionServers for Solos {
    /// A chat's token reaches only the tools of its caller: never a board, which a chat does not
    /// have, nor a tool its digital employee lacks.
    async fn janus(&self, id: &str, token: &str, seat: &SessionKey, req: Value) -> Result<Option<Value>> {
        let solo = self.let_in(id, token, seat)?;
        let served = Served { solos: self, solo: &solo, seat, tools: self.session_tools(&solo) };
        Ok(self.sessions.serve_janus(&*solo, seat, &served, req).await)
    }

    async fn routed(&self, id: &str, token: &str, seat: &SessionKey, req: Value) -> Result<Option<Value>> {
        let solo = self.let_in(id, token, seat)?;
        self.sessions.router_request(&solo, seat, req).await
    }

    fn computer_use(
        &self,
        id: &str,
        token: &str,
        seat: &SessionKey,
        message: Value,
    ) -> Result<Option<UnboundedReceiver<Value>>> {
        let solo = self.let_in(id, token, seat)?;
        self.sessions.computer_use_request(&*solo, seat, message)
    }
}
