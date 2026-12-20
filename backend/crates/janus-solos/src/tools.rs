//! The `janus` tools a Solo's session has of its own, by its kind: a chat's that proposes digital
//! employees (`chat::ChatTool`), a Loop's (`loops::LoopTool`). The team memory's are beside them
//! (`memory::tools`); the service adds the artifacts' and serves them all (`engine::holding`).

use crate::Solos;
use crate::chat::ChatTool;
use crate::loops::LoopTool;
use crate::solo::Solo;
use janus_base::lang::Lang;
use janus_model::record::SoloKind;
use janus_model::tools::{MemoryAccess, Tools, Toolset};
use serde_json::Value;
use std::sync::Arc;

/// The tools of `set`, described in `lang`; a goal's board is not a Solo's.
pub fn definitions(set: Toolset, lang: Lang) -> Vec<Value> {
    match set {
        Toolset::Loop => LoopTool::ALL.iter().map(|t| t.definition(lang)).collect(),
        Toolset::Proposer => ChatTool::ALL.iter().map(|t| t.definition(lang)).collect(),
        Toolset::Lead | Toolset::Member => vec![],
    }
}

/// What `initialize` says of the tools of `set`, one line each.
pub fn lines(set: Toolset) -> &'static [(&'static str, &'static str)] {
    match set {
        Toolset::Loop => LoopTool::LINES,
        Toolset::Proposer => ChatTool::LINES,
        Toolset::Lead | Toolset::Member => &[],
    }
}

impl Solos {
    /// The `janus` tools of `solo`'s one session: what its kind gives it, and for a chat working
    /// in a team's folder, searching that team's memory (`MemoryAccess::Read`).
    // @project-doc docs/domains/20261123-team_memory.md#memory_read
    pub fn session_tools(&self, solo: &Solo) -> Tools {
        let mut tools = solo.kind.tools(solo.hub.members[0].propose_employees);
        if solo.kind == SoloKind::Chat && self.library.team_at(&solo.hub.workdir).is_some() {
            tools.memory = Some(MemoryAccess::Read);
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
            Toolset::Proposer => Some(match ChatTool::parse(name)? {
                ChatTool::ListEmployees => self.list_employees(solo, args),
                ChatTool::ProposeEmployees => self.propose_employees(solo, args),
            }),
            Toolset::Loop => Some(self.loop_tool(solo, LoopTool::parse(name)?, args).await),
            Toolset::Lead | Toolset::Member => None,
        }
    }
}
