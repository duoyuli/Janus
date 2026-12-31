//! The tools the project hub hands work out with, in a chat and as a Loop: the common ones
//! (`janus_model::tools::common`), with what holds for it alone. How to work with them is in `guide`.

use crate::Solos;
use crate::solo::Solo;
use janus_base::lang::Lang;
use janus_model::tools::common::{self, CommonTool};
use serde_json::Value;
use std::sync::Arc;

/// Those of the project hub, a Loop's too.
pub const TOOLS: [CommonTool; 4] = [CommonTool::Dispatch, CommonTool::Send, CommonTool::Status, CommonTool::Stop];

/// What `tools/list` says of each, in `lang`.
pub fn definitions(lang: Lang) -> impl Iterator<Item = Value> {
    TOOLS.into_iter().map(move |tool| tool.definition(own_words(tool), lang))
}

/// What `initialize` says of each, one line.
pub fn lines() -> impl Iterator<Item = (&'static str, &'static str)> {
    TOOLS.into_iter().map(CommonTool::line)
}

/// What holds of `tool` for the project hub alone.
fn own_words(tool: CommonTool) -> (&'static str, &'static str) {
    match tool {
        CommonTool::Dispatch => (
            "你派的都在自己的项目里做，project 不用写；to 必写，照名单写一个 Agent 或一支团队。",
            "What you hand out is done in your own project, so leave project out; to is always given: an Agent or a team of the list.",
        ),
        CommonTool::Status => (
            "看单个 Agent 的一件时，还列出合并前要核对的：副本在哪里、最新的提交、是不是在用户分支的最新提交之上、改了哪些文件。",
            "One an Agent does also lists what to check before a merge: where its copy is, its latest commit, whether that is on top of the user's branch, and which files changed.",
        ),
        CommonTool::Send | CommonTool::Stop | CommonTool::Ask => ("", ""),
    }
}

impl Solos {
    /// `tool` called by `solo`, a chat that dispatches or a Loop's session; its error is the text the agent
    /// reads.
    pub(crate) async fn work_tool(&self, solo: &Arc<Solo>, tool: CommonTool, args: &Value) -> Result<String, String> {
        let l = solo.hub.lang;
        let failed = |err: anyhow::Error| format!("{err:#}");
        let by = self.hands(solo).map_err(failed)?;
        let answer = match tool {
            CommonTool::Dispatch => self.dispatch_work(solo, &by, common::read(args, l)?).await,
            CommonTool::Send => self.send_to_work(&by, common::read(args, l)?).await,
            CommonTool::Status => self.work_status(solo, &by, common::read(args, l)?),
            CommonTool::Stop => self.stop_work(solo, &by, common::read(args, l)?).await,
            CommonTool::Ask => return Err(janus_session::mcp::no_such_tool(l, tool.as_str())),
        };
        answer.map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The project hub's tools are the common ones, each with all that is said of it to everyone; it has no
    /// `ask`, since whoever it would ask is in the chat.
    #[test]
    fn the_project_hubs_tools_are_the_common_ones() {
        for lang in [Lang::Zh, Lang::En] {
            let names: Vec<String> = definitions(lang).map(|d| d["name"].as_str().unwrap().to_string()).collect();
            assert_eq!(names, ["dispatch", "send", "status", "stop"]);
            assert_eq!(lines().count(), names.len());
        }
    }
}
