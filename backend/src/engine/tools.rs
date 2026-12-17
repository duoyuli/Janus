//! Which `janus` tools a session has (`Tools`): what its holder gives it and the server lists,
//! explains and lets it call. The tools themselves are in their own modules (the board, a Loop's,
//! a chat's, the team memory's, the artifacts); this names the sets and what they share.

use crate::base::lang::Lang;
use crate::base::wire::wire_enum;
use serde_json::{Value, json};

wire_enum! {
    /// The `janus` tools whose recorded calls the view reads for what they mean: the lead waiting
    /// on or coordinating its collaborators, the board read, the artifacts. Each is spelled as its
    /// own set names it (`LeadTool`, `ArtifactTool`), which their tests hold to.
    pub(crate) enum JanusTool {
        Board = "board",
        Wait = "wait",
        Reply = "reply",
        Orchestrate = "orchestrate",
        PublishArtifact = "publish_artifact",
        ListArtifacts = "list_artifacts",
        ReadArtifact = "read_artifact",
    }
}

/// Whose tool a recorded call (`tool.started`, `tool.completed`, `tool.call`; their `data.tool`)
/// went to: one of the `janus` server's, which Janus records as `janus.<name>` (`None` for one
/// the view does not tell apart), or one of the agent's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CalledTool {
    Janus(Option<JanusTool>),
    Agent,
}

impl CalledTool {
    const JANUS: &str = "janus.";

    /// What a recorded call's `data.tool` names.
    pub(crate) fn of(tool: &str) -> CalledTool {
        match tool.strip_prefix(Self::JANUS) {
            Some(name) => CalledTool::Janus(JanusTool::parse(name)),
            None => CalledTool::Agent,
        }
    }

    /// The name a call of the `janus` server's tool `name` is recorded under.
    pub(crate) fn janus_name(name: &str) -> String {
        format!("{}{name}", Self::JANUS)
    }

    /// The tool's own name, for one of the `janus` server's.
    pub(crate) fn janus_call(tool: &str) -> Option<&str> {
        tool.strip_prefix(Self::JANUS)
    }

    pub(crate) fn is(self, tool: JanusTool) -> bool {
        self == CalledTool::Janus(Some(tool))
    }
}

/// One session's tools on the `janus` server: the set of its own, what it may do with the team's
/// memories, and whether it publishes artifacts. Its holder gives each session one
/// (`Holding::tools`); the tool list, the server's `instructions` and every call read the same one,
/// so a session is never offered a tool it cannot call.
// @project-doc docs/interfaces/20261031-board_mcp.md#transport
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

/// What a session may do with the team's memories: only search and read them (a chat working in
/// the team's folder), read and write them (every member of a goal run, a Loop), or also remove
/// them (the consolidation).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MemoryAccess {
    Read,
    Write,
    Consolidate,
}

/// The `janus` tools touch nothing but Janus: no files, nothing outside this machine. Tools that
/// only read or post are marked read-only so agents do not stop to ask the person about them; the
/// ones that start or steer work are left to the agent's own permission mode.
pub(crate) fn read_hints() -> Value {
    json!({ "readOnlyHint": true, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false })
}

/// A tool that starts or steers work.
pub(crate) fn act_hints() -> Value {
    json!({ "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false })
}

/// A tool that removes something for good.
pub(crate) fn remove_hints() -> Value {
    json!({ "readOnlyHint": false, "destructiveHint": true, "idempotentHint": false, "openWorldHint": false })
}

/// `settle_questions`, the lead's and a Loop's alike, described in `lang`; its name is the caller's.
pub(crate) fn settle_questions_definition(lang: Lang) -> Value {
    let t = |zh: &str, en: &str| lang.pick(zh, en).to_string();
    json!({
        "description": t(
            "用户在对话里答了你用 ask_user 交出的问题时，按 key 撤回这几个问题：它们离开用户的收件箱，卡片写明用户在对话里回复了。用户发给你的消息后面列着还在等回答的问题和它们的 key。只撤回这条消息答到的；没答到的不用撤回，也不用再问，照常等用户回答。",
            "When the user answered questions you handed them with ask_user in the conversation instead, withdraw those questions by key: they leave the user's inbox, and the card says the user replied in the conversation. The user's messages to you are followed by the questions still waiting for an answer, with their keys. Withdraw only those the message answers; leave the rest, without asking again: they still wait for the user."
        ),
        "inputSchema": {
            "type": "object",
            "required": ["keys"],
            "properties": {
                "keys": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": t(
                    "这条消息答到的问题的 key",
                    "The keys of the questions the message answers"
                ) }
            }
        },
        "annotations": act_hints()
    })
}

/// What `ask_user` takes, from the lead and from a Loop alike.
pub(crate) fn ask_user_schema(lang: Lang) -> Value {
    let t = |zh: &str, en: &str| lang.pick(zh, en).to_string();
    json!({
        "type": "object",
        "required": ["question", "why"],
        "properties": {
            "question": { "type": "string" },
            "why": { "type": "string", "description": t(
                "为什么必须由用户决定，不同答案会怎样影响结果",
                "Why the user must decide, and how the answers would change the result"
            ) },
            "options": { "type": "array", "items": { "type": "string" } },
            "recommend": { "type": "string", "description": t("你建议的选项", "The option you recommend") }
        }
    })
}
