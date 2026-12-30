//! The `janus` tools of a chat with the liaison: what each does and how it is
//! described to its agent. How to work with them is in `guide`.

use crate::Solos;
use crate::solo::Solo;
use janus_base::lang::Lang;
use janus_base::wire_enum;
use janus_model::tools::{act_hints, read_hints};
use serde_json::{Value, json};
use std::sync::Arc;

wire_enum! {
    /// A tool of a chat that dispatches work (`ChatMay::dispatch`).
    pub enum WorkTool {
        Dispatch = "dispatch",
        Dispatched = "dispatched",
        Stop = "stop",
    }
}

impl WorkTool {
    /// What the `janus` server's `instructions` say of these tools, one line each.
    pub const LINES: &[(&str, &str)] = &[
        (
            "dispatch：把一件事派给一个 Agent 或一支团队去做；对派出过的，补充要求或发回返工。",
            "dispatch: hand a piece of work to an Agent or a team; for one already handed out, add to it or send it back.",
        ),
        (
            "dispatched：看派出去的事各到哪一步，展开一件看过程和改动。",
            "dispatched: see where each piece of work stands, or one with what was done and changed.",
        ),
        ("stop：停下一件派出去的事。", "stop: stop a piece of work you handed out."),
    ];

    /// What `tools/list` says about the tool, in `lang`.
    pub fn definition(self, lang: Lang) -> Value {
        let t = |zh, en| lang.pick(zh, en);
        let s = |zh, en| json!({ "type": "string", "description": lang.pick(zh, en) });
        let mut d = match self {
            WorkTool::Dispatch => json!({
                "description": t(
                    "派一件事出去，立即返回它的 id，不等它做完：停下时结果会作为消息送来。写了 id 时，goal 发给那件事原来的人（补充要求、发回返工），它做完了、停着也能接着做。",
                    "Hand out a piece of work; returns its id at once without waiting: when it stops, what came of it is sent to you as a message. With id, goal goes to whoever already has that work (more to do, work sent back), also when it is done or idle."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "goal": s("要它做的事，写给做的人看：它看不到你和用户的对话。", "What it is to do, written for whoever does it: they do not see your conversation with the user."),
                    "title": s("几个字的标题，用户在列表里看到它。", "A title of a few words; the user sees it in the list."),
                    "to": s("交给谁：Agent 或团队的 id 或名字，派新的事时必写。", "Who new work goes to, always given then: the id or name of an Agent or a team."),
                    "uncommitted": { "type": "boolean", "description": t(
                        "从用户还没提交的内容接着做。默认不带，它看不到那些内容。",
                        "Go on from what the user has not committed. By default it is not brought along and they do not see it."
                    ) },
                    "id": s("派出过的那件事的 id。写了它就不再写 title、to、uncommitted。", "The id of work already handed out. With it, leave out title, to and uncommitted."),
                    "question": s("回答派出去的人问你的问题或审批时写：消息里给出的编号，例如 #4，goal 就是回答，不用写 id。", "To answer a question or an approval of work you handed out: its number, as its message gave it (#4, say); goal is then the answer, and id is not needed.")
                }, "required": ["goal"], "additionalProperties": false },
                "annotations": act_hints()
            }),
            WorkTool::Dispatched => json!({
                "description": t(
                    "你派出去的每件事现在怎样。写了 id 时只看那一件：它的回复、最近做了什么、副本在哪里、改了哪些文件。不用反复查看来等结果，结果会送来。",
                    "How each piece of work you handed out stands. With id, that one alone: its reply, what it did lately, where its copy is and which files changed. Do not poll it for a result; results are sent to you."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "id": s("只看这一件。", "Only this one.")
                }, "additionalProperties": false },
                "annotations": read_hints()
            }),
            WorkTool::Stop => json!({
                "description": t(
                    "停下一件正在做的事。Agent 做的停这一轮，之后还能用 dispatch 接着做。团队的任务还没交付就停，任务就结束，不能再接；交付过又在返工的只停这一轮，交付过的结果不变。已经改的不撤回：在副本里做的留在副本里，直接改文件夹的（例如不是 Git 仓库）就留在文件夹里。",
                    "Stop a piece of work under way. An Agent's stops this turn and can go on with dispatch later. A team's run stopped before it delivered ends for good; one that goes on after its delivery stops that round alone, and what it delivered stands. Nothing changed is undone: it stays in the copy when the work is done in one, and in the folder itself when that is changed directly (outside a Git repository, for one)."
                ),
                "inputSchema": { "type": "object", "properties": {
                    "id": s("要停的那件事的 id。", "The id of the work to stop.")
                }, "required": ["id"], "additionalProperties": false },
                "annotations": act_hints()
            }),
        };
        d["name"] = json!(self.as_str());
        d
    }
}

impl Solos {
    /// Tool `tool` called by the chat `solo`; its error is the text the agent reads.
    pub(crate) async fn work_tool(&self, solo: &Arc<Solo>, tool: WorkTool, args: &Value) -> Result<String, String> {
        let answer = match tool {
            WorkTool::Dispatch => self.dispatch_work(solo, args).await,
            WorkTool::Dispatched => self.dispatched_work(solo, args),
            WorkTool::Stop => self.stop_work(solo, args).await,
        };
        answer.map(|v| v.to_string()).map_err(|err| format!("{err:#}"))
    }
}

#[cfg(test)]
mod tests {
    use super::WorkTool;
    use janus_base::lang::Lang;
    use janus_model::tools::{CalledTool, JanusTool};

    /// The view reads these calls by the names they have here.
    #[test]
    fn the_view_reads_these_tools_by_their_names() {
        let pairs = [
            (JanusTool::Dispatch, WorkTool::Dispatch),
            (JanusTool::Dispatched, WorkTool::Dispatched),
            (JanusTool::Stop, WorkTool::Stop),
        ];
        for (read, tool) in pairs {
            assert_eq!(read.as_str(), tool.as_str());
        }
        assert!(CalledTool::of("janus.dispatch").is(JanusTool::Dispatch));
    }

    /// Not all work is done in a copy, so what is said of stopping it names the folder as well.
    #[test]
    fn stopping_says_where_the_changes_stay_in_a_copy_or_not() {
        for (lang, words) in [(Lang::Zh, ["副本", "文件夹", "交付"]), (Lang::En, ["copy", "folder", "delivered"])]
        {
            let said = WorkTool::Stop.definition(lang)["description"].as_str().unwrap().to_string();
            assert!(words.iter().all(|w| said.contains(w)), "{said}");
        }
    }
}
