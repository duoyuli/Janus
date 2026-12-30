//! Which `janus` tools a session has (`Tools`): what its holder gives it and the server lists,
//! explains and lets it call. The tools themselves are in their own modules (the board, a Loop's,
//! a chat's, the project memory's, the artifacts); this names the sets and what they share. The tools
//! several roles hold are in `common`.

pub mod common;

use janus_base::lang::Lang;
use janus_base::wire_enum;
use serde_json::{Value, json};

wire_enum! {
    /// The `janus` tools whose recorded calls the view reads for what they mean: the lead waiting
    /// on or coordinating its collaborators, how things stand looked at, the artifacts, work dispatched to
    /// others. Each is spelled as its own set names it (`CommonTool`, `LeadTool`, `ArtifactTool`), which
    /// their tests hold to; those of an earlier Janus are here for the calls on record.
    pub enum JanusTool {
        Wait = "wait",
        Orchestrate = "orchestrate",
        PublishArtifact = "publish_artifact",
        ReadArtifact = "read_artifact",
        Dispatch = "dispatch",
        Send = "send",
        Status = "status",
        Stop = "stop",
        Ask = "ask",
        /// `status` of a goal run's lead and its collaborators, before.
        Board = "board",
        /// `status` of a chat that dispatches work, before.
        Dispatched = "dispatched",
        /// `send` of a goal run's lead, before.
        Reply = "reply",
        /// `ask` of a lead and of a Loop, before.
        AskUser = "ask_user",
    }
}

impl JanusTool {
    /// It only looks at how things stand.
    pub fn looks(self) -> bool {
        matches!(self, JanusTool::Status | JanusTool::Board | JanusTool::Dispatched)
    }

    /// It says something to one already at work.
    pub fn sends(self) -> bool {
        matches!(self, JanusTool::Send | JanusTool::Reply)
    }

    /// It asks whoever gave the work.
    pub fn asks(self) -> bool {
        matches!(self, JanusTool::Ask | JanusTool::AskUser)
    }
}

/// Whose tool a recorded call (`tool.started`, `tool.completed`, `tool.call`; their `data.tool`)
/// went to: one of the `janus` server's, which Janus records as `janus.<name>` (`None` for one
/// the view does not tell apart), or one of the agent's own.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CalledTool {
    Janus(Option<JanusTool>),
    Agent,
}

impl CalledTool {
    const JANUS: &str = "janus.";

    /// What a recorded call's `data.tool` names.
    pub fn of(tool: &str) -> CalledTool {
        match tool.strip_prefix(Self::JANUS) {
            Some(name) => CalledTool::Janus(JanusTool::parse(name)),
            None => CalledTool::Agent,
        }
    }

    /// The name a call of the `janus` server's tool `name` is recorded under.
    pub fn janus_name(name: &str) -> String {
        format!("{}{name}", Self::JANUS)
    }

    /// The tool's own name, for one of the `janus` server's.
    pub fn janus_call(tool: &str) -> Option<&str> {
        tool.strip_prefix(Self::JANUS)
    }

    pub fn is(self, tool: JanusTool) -> bool {
        self == CalledTool::Janus(Some(tool))
    }

    /// The `janus` tool it is, when it is one Janus tells apart.
    pub fn janus(self) -> Option<JanusTool> {
        match self {
            CalledTool::Janus(tool) => tool,
            CalledTool::Agent => None,
        }
    }
}

/// Whether recorded call `d` (the data of an agent's `tool.started` or `tool.call`) is the agent's own
/// report of a call to the `janus` server, which Janus records itself (`tool.completed`). A library
/// server's tool reached through the router is not, whatever that server is called.
pub fn janus_echo(d: &Value) -> bool {
    d["mcp"]["server"] == "janus" && d["mcp"]["via"].is_null()
}

/// One session's tools on the `janus` server: the set of its own, what it may do with the project's
/// memories, and whether it publishes artifacts. Its holder gives each session one (a goal by its
/// seat, `janus_runs::tools`; a Solo by its kind, `Solos::session_tools`); the tool list, the server's `instructions` and every call read the same one,
/// so a session is never offered a tool it cannot call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tools {
    /// The tools of its own, if any.
    pub own: Option<Toolset>,
    /// What it may do with its project's memories; nothing without a project.
    pub memory: Option<MemoryAccess>,
    /// Whether it publishes artifacts.
    pub artifacts: bool,
}

/// A session's own set of `janus` tools. Each set's tools, their descriptions and the lines the
/// server's `instructions` give them are in its own module; this names the sets and calls them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Toolset {
    /// A goal run's lead: the board.
    Lead,
    /// A collaborator in one of a goal run's subtasks.
    Member,
    /// Whoever critiques a goal run's work: all it hands in is what it found.
    Critic,
    /// A project Loop's session, by what its `dispatch` starts.
    Loop(Dispatches),
    /// A chat whose digital employee may do more than chat.
    Chat(ChatMay),
}

/// What a chat's digital employee may do beyond chatting, as the person set it.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct ChatMay {
    /// Propose digital employees (`Fixed::proposes`).
    pub propose: bool,
    /// Hand work out to others (`RecordRow::dispatches`).
    pub dispatch: bool,
}

/// What a Loop's `dispatch` starts: a Loop that only tells the person has no such tool, one that
/// hands its finds to one person opens a chat with them, one that hands them to a team starts a
/// goal run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dispatches {
    Nothing,
    Chats,
    Runs,
}

/// What a session may do with the project's memories: read and write them (every member of a goal
/// run, a chat, a Loop), or also remove them (the consolidation).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MemoryAccess {
    Write,
    Consolidate,
}

/// The `janus` tools touch nothing but Janus: no files, nothing outside this machine. Tools that
/// only read or post are marked read-only so agents do not stop to ask the person about them; the
/// ones that start or steer work are left to the agent's own permission mode.
pub fn read_hints() -> Value {
    json!({ "readOnlyHint": true, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false })
}

/// A tool that starts or steers work.
pub fn act_hints() -> Value {
    json!({ "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false })
}

/// A tool that removes something for good.
pub fn remove_hints() -> Value {
    json!({ "readOnlyHint": false, "destructiveHint": true, "idempotentHint": false, "openWorldHint": false })
}

/// `settle_questions`, the lead's and a Loop's alike, described in `lang`; its name is the caller's.
pub fn settle_questions_definition(lang: Lang) -> Value {
    let t = |zh: &str, en: &str| lang.pick(zh, en).to_string();
    json!({
        "description": t(
            "用户在对话里答了你用 ask_user 交出的问题时，按编号撤回这几个问题：它们离开用户的收件箱，卡片写明用户在对话里回复了。用户发给你的消息后面列着还在等回答的问题和它们的编号。只撤回这条消息答到的；没答到的不用撤回，也不用再问，照常等用户回答。",
            "When the user answered questions you handed them with ask_user in the conversation instead, withdraw those questions by number: they leave the user's inbox, and the card says the user replied in the conversation. The user's messages to you are followed by the questions still waiting for an answer, with their numbers. Withdraw only those the message answers; leave the rest, without asking again: they still wait for the user."
        ),
        "inputSchema": {
            "type": "object",
            "required": ["keys"],
            "properties": {
                "keys": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": t(
                    "这条消息答到的问题的编号，例如 #4",
                    "The numbers of the questions the message answers, #4 for one"
                ) }
            }
        },
        "annotations": act_hints()
    })
}

/// What `ask_user` takes, from the lead and from a Loop alike.
pub fn ask_user_schema(lang: Lang) -> Value {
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

impl MemoryAccess {
    /// How the `janus` server's instructions name the memory tools a session with this access has.
    pub fn lines(self) -> &'static [(&'static str, &'static str)] {
        match self {
            MemoryAccess::Write => &[(
                "recall、remember：开工前和卡住时（反复失败、行为奇怪）查项目记忆；记下之后的任务还用得上的事。",
                "recall, remember: search the project memory before you start and when stuck (repeated failures, odd behaviour); keep what later runs will need.",
            )],
            MemoryAccess::Consolidate => &[
                ("recall：搜记忆，读全文。", "recall: search the memories and read them in full."),
                ("remember：写一条记忆，或改写已有的一条。", "remember: write a memory, or rewrite one."),
                ("forget：删一条记忆，或把它并进另一条。", "forget: remove a memory, or merge it into another."),
            ],
        }
    }
}

janus_base::wire_enum! {
    /// How a tool call ended (`tool.call` and `tool.completed`, `data.status`).
    pub enum CallEnd {
        Completed = "completed",
        Failed = "failed",
        /// Stopped with its turn before it came back.
        Cancelled = "cancelled",
    }
}

#[cfg(test)]
mod tests {
    use super::common::CommonTool;
    use super::*;

    /// A call is read for what it does whichever Janus recorded it: today's names, and those of before.
    #[test]
    fn calls_are_known_by_their_names_of_today_and_of_before() {
        for tool in CommonTool::ALL {
            let called = CalledTool::of(&CalledTool::janus_name(tool.as_str()));
            assert_eq!(called.janus().map(JanusTool::as_str), Some(tool.as_str()));
        }
        let of = |name: &str| CalledTool::of(&CalledTool::janus_name(name)).janus().unwrap();
        assert!(["status", "board", "dispatched"].into_iter().all(|n| of(n).looks()));
        assert!(["send", "reply"].into_iter().all(|n| of(n).sends()));
        assert!(["ask", "ask_user"].into_iter().all(|n| of(n).asks()));
        let others = [JanusTool::Dispatch, JanusTool::Stop, JanusTool::Wait, JanusTool::Orchestrate];
        assert!(others.into_iter().all(|t| !t.looks() && !t.sends() && !t.asks()));
        // One Janus does not tell apart, and an agent's own tool of the same name.
        assert_eq!(CalledTool::of("janus.merge"), CalledTool::Janus(None));
        assert_eq!(CalledTool::of("status").janus(), None);
    }
}
