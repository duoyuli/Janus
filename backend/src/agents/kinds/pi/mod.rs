//! Pi, started through `pi-acp` and Janus's launcher (docs/decisions/20261202-pi_runtime.md).
//! `pi-acp` takes no MCP server and no `_meta`, so a session's opening goes to Pi when its
//! process starts, through Janus's launcher and extension.

use super::{Driver, InstructionChannel, RecordLayout};
use crate::agents::{Agent, AuthMethod, ModelApi};
use serde_json::{Value, json};

pub(super) struct Pi;

/// The variable Janus's launcher reads a session's opening from (`launch_opening`).
const PI_LAUNCH_VAR: &str = "JANUS_PI_LAUNCH";

/// The variable Janus's launcher reads Pi's custom API from (`launch_env`).
pub(crate) const PI_PROVIDER_VAR: &str = "JANUS_PI_PROVIDER";

impl Driver for Pi {
    fn product_name(&self) -> &'static str {
        "Pi"
    }

    fn config_dir_var(&self) -> &'static str {
        "PI_CODING_AGENT_DIR"
    }

    /// None: Pi always runs the version installed with its runtime, the one Janus tested.
    fn command_var(&self) -> Option<&'static str> {
        None
    }

    fn default_env(&self) -> Vec<(&'static str, &'static str)> {
        vec![]
    }

    /// A custom API reaches Janus's launcher, which takes it out of the environment and hands it
    /// to Janus's extension: that asks the endpoint for its models.
    // @project-doc docs/interfaces/20261031-acp_integration.md#pi_gateway
    fn launch_env(&self, agent: &Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        if agent.auth != AuthMethod::Apikey {
            return vec![];
        }
        let provider = json!({
            "api": agent.api.unwrap_or(ModelApi::OpenaiCompletions).as_str(),
            "baseUrl": agent.base_url.as_deref().unwrap_or_default(),
            "apiKey": secret("apiKey"),
            "model": agent.model.as_deref().unwrap_or_default(),
        });
        vec![(PI_PROVIDER_VAR, provider.to_string())]
    }

    /// Its built-in providers read their keys from the environment.
    fn env_holds_secrets(&self) -> bool {
        true
    }

    /// None: Pi has no permission modes, it never asks.
    fn default_mode(&self) -> &'static str {
        ""
    }

    fn mode_settings(&self, _mode: &str) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    /// Pi has no `/goal`.
    fn can_lead(&self) -> bool {
        false
    }

    /// Its `--append-system-prompt`, which Janus's launcher adds.
    fn instruction_channel(&self) -> InstructionChannel {
        InstructionChannel::System
    }

    /// `system` goes to the launcher with the rest of the opening (`launch_opening`).
    fn open_meta(&self, meta: &mut Value, system: Option<&str>) {
        if let Some(text) = system {
            meta["pi"]["system"] = json!(text);
        }
    }

    fn trusts_workspaces(&self) -> bool {
        false
    }

    // @project-doc docs/interfaces/20261031-acp_integration.md#pi_launch
    fn opens_at_launch(&self) -> bool {
        true
    }

    /// The system layer, the skill folders and the MCP servers, as Janus's launcher reads them.
    fn launch_opening(&self, meta: &Value, mcp_servers: &[Value]) -> Option<(&'static str, String)> {
        let pi = &meta["pi"];
        let launch = json!({ "system": pi["system"], "skills": pi["skills"], "mcpServers": mcp_servers });
        Some((PI_LAUNCH_VAR, launch.to_string()))
    }

    /// Always: Janus's extension registers them with Pi's own MCP support, whatever `pi-acp`
    /// declares.
    fn takes_http_mcp(&self, _caps: &Value) -> bool {
        true
    }

    /// Pi takes the folder with `--skill`.
    fn skills_dir(&self) -> &'static str {
        "skills"
    }

    fn bundle_is_plugin(&self) -> bool {
        false
    }

    fn bundle_meta(&self, path: &str) -> Value {
        json!({ "pi": { "skills": [format!("{path}/{}", self.skills_dir())] } })
    }

    fn user_config_dir(&self) -> &'static str {
        "~/.pi/agent"
    }

    /// One folder per project.
    fn session_records(&self) -> RecordLayout {
        RecordLayout { dir: "sessions", depth: 1, by_year: false, prefix: "" }
    }
}
