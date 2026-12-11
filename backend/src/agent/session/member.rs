//! Who a session's agent is: the digital employee as its holder was created with it.

use crate::agent::agent_kind::AgentKind;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub id: String,
    pub name: String,
    pub duty: String,
    /// The agent it runs on (`configs` kind `agent`), and its name then.
    pub agent: String,
    pub agent_name: String,
    pub lead: bool,
    pub color: String,
    pub initials: String,
    /// Model and reasoning effort chosen on the employee; applied with session/set_config_option.
    pub model: String,
    pub effort: String,
    /// Session controls the employee chose from what its agent declares (permission mode, plan, ...),
    /// by control id. Applied to every session this member opens.
    pub session: Value,
    /// The permission mode in the agent's own words, e.g. "Full access", shown in the run's audit
    /// view; Janus itself does not check it.
    pub permission: String,
    /// Codex, Claude Code or Pi: what its agent runs.
    pub kind: AgentKind,
    /// The agent's custom prompt, appended to every prompt this member receives.
    pub prompt: String,
    /// The employee's instructions.
    pub employee_prompt: String,
    /// The library items the employee uses, as they were when the run started. Skills are copied into
    /// the member's bundle (`RecordDirs::bundle`); MCP values are read when a session opens and never
    /// appear here.
    pub resources: Vec<crate::library::Resource>,
    /// The digital employee it was made from (`configs` kind `employee`).
    pub employee: String,
    /// Whether the employee may propose digital employees, as it was when the run started: a chat
    /// with such a member gets `propose_employees`.
    pub propose_employees: bool,
}
