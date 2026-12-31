//! The `janus` tools of a Loop's session: the project hub's (`dispatch::tools`), and what it asks the person
//! with, who is not there when it wakes.

use crate::Solos;
use crate::dispatch::tools as work;
use crate::solo::Solo;
use janus_base::lang::Lang;
use janus_base::tr;
use janus_model::tools::common::{self, CommonTool};
use janus_model::tools::settle_questions_definition;
use serde_json::{Value, json};
use std::sync::Arc;

const SETTLE: &str = "settle_questions";

/// What `ask` does for a Loop alone.
const ASKS: (&str, &str) = (
    "你的活是用户交给的，问题会进用户的收件箱。用户正在这个对话里和你说话时，直接在回复里问。问完结束这一轮，回答会叫醒你。",
    "The user gave you your work, so the question goes to their inbox. While they are talking with you in this conversation, ask in your reply instead. End the turn once you asked: the answer wakes you.",
);

/// What `tools/list` says of each, in `lang`.
pub fn definitions(lang: Lang) -> Vec<Value> {
    let mut settle = settle_questions_definition(lang);
    settle["name"] = json!(SETTLE);
    work::definitions(lang).chain([CommonTool::Ask.definition(ASKS, lang), settle]).collect()
}

/// What `initialize` says of each, one line.
pub fn lines() -> Vec<(&'static str, &'static str)> {
    let settle = (
        "settle_questions：用户在对话里答了你交出的问题时，撤回答到的那几个。",
        "settle_questions: withdraw the questions you handed the user that they answered in the conversation.",
    );
    work::lines().chain([CommonTool::Ask.line(), settle]).collect()
}

impl Solos {
    /// Tool `name` called by a Loop's session; its error is the text the agent reads. `None` when a Loop has
    /// no such tool.
    pub(crate) async fn loop_tool(
        &self,
        solo: &Arc<Solo>,
        name: &str,
        args: &Value,
    ) -> Option<std::result::Result<String, String>> {
        let l = solo.hub.lang;
        let tool = CommonTool::parse(name).filter(|t| *t == CommonTool::Ask || work::TOOLS.contains(t));
        if tool.is_none() && name != SETTLE {
            return None;
        }
        if self.loop_of(&solo.hub.id).is_none() {
            return Some(Err(tr!(l, "这个值班已经被删除", "This Loop was deleted")));
        }
        Some(match tool {
            Some(CommonTool::Ask) => common::read(args, l).and_then(|ask| {
                self.sessions.ask(&**solo, &ask, None)?;
                Ok(tr!(
                    l,
                    "问题进了用户的收件箱。结束这一轮，回答会叫醒你。",
                    "The question is in the user's inbox. End the turn: the answer wakes you."
                ))
            }),
            Some(tool) => self.work_tool(solo, tool, args).await,
            None => self.sessions.settle_questions(&**solo, args),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Loop is the project hub that wakes on a schedule: it has the project hub's tools word for word, and two to
    /// ask the person with.
    #[test]
    fn a_loop_has_the_project_hubs_tools_and_asks_the_person() {
        for lang in [Lang::Zh, Lang::En] {
            let (all, project_hub) = (definitions(lang), work::definitions(lang).collect::<Vec<_>>());
            assert_eq!(all[..project_hub.len()], project_hub);
            let more: Vec<&str> = all[project_hub.len()..].iter().map(|d| d["name"].as_str().unwrap()).collect();
            assert_eq!(more, ["ask", SETTLE]);
            assert_eq!(lines().len(), all.len());
        }
    }
}
