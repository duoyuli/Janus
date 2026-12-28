//! How what is said reaches a session, as its events record it: which part of the system layer or
//! which prompt Janus sent (`PromptChannel`), and how a person's message went in (`Delivery`).

use janus_base::wire_enum;

wire_enum! {
    /// What a prompt Janus records for a session is (`session.prompt`, `data.channel`): a part of
    /// the system layer, or a prompt sent into the session and why.
    pub enum PromptChannel {
        /// System layer: Janus's collaboration text (`*_collaboration`), how to work with Janus and
        /// the other members. A goal's, a Loop's and a consolidation's sessions get it; a chat does not.
        Collaboration = "collaboration",
        /// System layer: a reopened chat's recent exchanges.
        History = "history",
        /// System layer: the digital employee's own standing instructions.
        Instructions = "instructions",
        /// System layer: 「关于你」, the person's preferences and ways of working from their wiki
        /// (`AboutYou`).
        AboutYou = "about_you",
        /// `/goal <goal>`.
        Goal = "goal",
        /// What comes next in the lead's session: the person's message, or messages that waited.
        Followup = "followup",
        /// Board entries pushed into the lead's running turn.
        Board = "board",
        /// Janus asks a lead whose goal does not settle whether it is done.
        GoalCheck = "goal_check",
        /// The lead's own session loaded again after a restart: what happened meanwhile.
        Resume = "resume",
        /// A chat's own session goes on as the lead of the team brought into it: how a lead works.
        Crew = "crew",
        /// A collaborator whose turn ended without handing anything in, reminded to hand in.
        Fix = "fix",
    }
}

impl PromptChannel {
    /// A part of the system layer, not a prompt sent into a turn.
    pub fn in_system_layer(self) -> bool {
        matches!(
            self,
            PromptChannel::Collaboration
                | PromptChannel::History
                | PromptChannel::Instructions
                | PromptChannel::AboutYou
        )
    }

    /// It starts a turn: neither a part of the system layer nor pushed into a turn already running.
    pub fn opens_turn(self) -> bool {
        !self.in_system_layer() && self != PromptChannel::Board
    }

    /// The channel `session.prompt` data names, if it names one Janus knows.
    pub fn of(d: &serde_json::Value) -> Option<PromptChannel> {
        d["channel"].as_str().and_then(PromptChannel::parse)
    }
}

impl PromptChannel {
    /// A prompt in the lead's session: a slash command starts a goal, anything else follows up.
    pub fn of_lead_prompt(prompt: &str) -> PromptChannel {
        if crate::session::goal_settle::starts_goal(prompt) { PromptChannel::Goal } else { PromptChannel::Followup }
    }

    pub fn label(self) -> &'static str {
        match self {
            PromptChannel::Goal => "向负责人发送目标提示",
            PromptChannel::Followup => "向负责人发送继续提示",
            PromptChannel::Board => "把看板上需要处理的消息推给负责人",
            PromptChannel::GoalCheck => "问负责人目标是否已经完成",
            PromptChannel::Resume => "告诉负责人编排器重启过，接着推进目标",
            PromptChannel::Crew => "告诉它队伍来了，由它当负责人",
            PromptChannel::Fix => "提醒 Agent 交结果",
            // Recorded by `record_system`, which names them by what it put in.
            PromptChannel::Collaboration
            | PromptChannel::History
            | PromptChannel::Instructions
            | PromptChannel::AboutYou => "向 Agent 注入系统层",
        }
    }
}

wire_enum! {
    /// How a sent message goes into a session: `pending` on the message as it is sent
    /// (`user.message`), then how a session took it (`message.routed`, `data.delivery`).
    pub enum Delivery {
        /// Sent; no session has taken it yet.
        Pending = "pending",
        /// Joined the running turn.
        Steer = "steer",
        /// Waits for the running turn to end.
        Queued = "queued",
        /// Stopped the running turn and goes in right after it.
        Interrupt = "interrupt",
        /// A turn of its own.
        Prompt = "prompt",
        /// Left for the agent's next session.
        Next = "next",
    }
}

impl Delivery {
    /// How it went in, in words, for the record.
    pub fn label(self) -> &'static str {
        match self {
            Delivery::Pending => "发出，还没有会话接手",
            Delivery::Steer => "插入到正在进行的这一轮",
            Delivery::Queued => "排队：这一轮结束后发送",
            Delivery::Interrupt => "打断正在进行的这一轮，立即发送",
            Delivery::Prompt => "作为新的一轮发送",
            Delivery::Next => "留言：下次会话开始时带给它",
        }
    }

    /// Whether a message that went in this way reached the agent in that turn, so a resumed run
    /// does not send it again.
    pub fn reached_turn(self) -> bool {
        matches!(self, Delivery::Steer | Delivery::Prompt)
    }
}
