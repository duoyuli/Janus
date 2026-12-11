//! Claude Code, started through its official ACP runtime (`claude-agent-acp`).

use super::{Driver, InstructionChannel, RecordLayout};
use crate::agents::{Agent, AuthMethod};
use serde_json::{Value, json};

pub(super) struct Claude;

impl Driver for Claude {
    fn product_name(&self) -> &'static str {
        "Claude Code"
    }

    fn config_dir_var(&self) -> &'static str {
        "CLAUDE_CONFIG_DIR"
    }

    fn command_var(&self) -> Option<&'static str> {
        Some("CLAUDE_CODE_EXECUTABLE")
    }

    /// Claude Code waits 10 minutes for a model response by default. A gateway that took the
    /// request and never answers would hold the session that long before a retry.
    fn default_env(&self) -> Vec<(&'static str, &'static str)> {
        vec![("API_TIMEOUT_MS", "120000")]
    }

    fn launch_env(&self, agent: &Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        // Janus reads a returned turn as the agent's answer. A command or subagent Claude Code
        // sends to the background would end the turn before the work is done.
        // @project-doc docs/interfaces/20261031-acp_integration.md#background_tasks
        let mut env = vec![("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1".into())];
        // Its own memory would be kept per working directory, and every run and chat has its
        // own: what a run learns goes to the team memory instead.
        // @project-doc docs/domains/20261123-team_memory.md#native_memory
        env.push(("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1".into()));
        if agent.auth == AuthMethod::Oauth {
            env.push(("CLAUDE_CODE_OAUTH_TOKEN", secret("token")));
        }
        env
    }

    /// Its custom API is set as environment lines.
    fn env_holds_secrets(&self) -> bool {
        true
    }

    /// Bypass permissions.
    fn default_mode(&self) -> &'static str {
        "bypassPermissions"
    }

    /// None: Claude Code applies its mode to the whole session.
    fn mode_settings(&self, _mode: &str) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    fn can_lead(&self) -> bool {
        true
    }

    fn instruction_channel(&self) -> InstructionChannel {
        InstructionChannel::System
    }

    /// Janus's own board tools need no approval, and `system` is appended to Claude Code's own
    /// system prompt.
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        // Janus's own board tools only read and write this run's board; in its default mode
        // Claude Code would ask the person every time a collaborator posts progress. Nothing
        // else changes what the employee's mode allows.
        meta["claudeCode"]["options"]["settings"] = json!({ "permissions": { "allow": ["mcp__janus"] } });
        if let Some(text) = system {
            // Appended to Claude Code's own system prompt, never replacing it.
            meta["systemPrompt"] = json!({ "append": text });
        }
    }

    /// It runs `/goal` only in a workspace its config trusts.
    fn trusts_workspaces(&self) -> bool {
        true
    }

    fn opens_at_launch(&self) -> bool {
        false
    }

    fn launch_opening(&self, _meta: &Value, _mcp_servers: &[Value]) -> Option<(&'static str, String)> {
        None
    }

    fn takes_http_mcp(&self, caps: &Value) -> bool {
        caps["mcpCapabilities"]["http"] == true
    }

    /// Claude Code loads the bundle as a local plugin.
    fn skills_dir(&self) -> &'static str {
        "skills"
    }

    fn bundle_is_plugin(&self) -> bool {
        true
    }

    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "claudeCode": { "options": { "plugins": [{ "type": "local", "path": path }] } } })
    }

    fn user_config_dir(&self) -> &'static str {
        "~/.claude"
    }

    /// One folder per project.
    fn session_records(&self) -> RecordLayout {
        RecordLayout { dir: "projects", depth: 1, by_year: false, prefix: "" }
    }
}
