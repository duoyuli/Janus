//! The kinds of agent (Agent 类型): what an agent runs on, and everything Janus does differently for
//! each kind. The rest of Janus asks an `AgentKind` what to do instead of matching on it, so a difference between Codex,
//! Claude Code and Pi is written down once, here.

use crate::base::wire::wire_enum;
use anyhow::{Result, anyhow};
use serde_json::{Value, json};

wire_enum! {
    /// What an agent runs on (its kind): Codex or Claude Code, each started through its official runtime,
    /// or Pi, started through `pi-acp` and Janus's launcher (docs/decisions/20261202-pi_runtime.md).
    pub enum AgentKind {
        Codex = "codex",
        Claude = "claude",
        Pi = "pi",
    }
}

wire_enum! {
    /// Where a member's system layer reaches the model: Janus's instructions for the session and
    /// the person's standing rules. They hold for the whole session and outrank the task text, so
    /// they go in the system layer wherever the agent offers one (`session.prompt`, `data.via`).
    // @project-doc docs/interfaces/20261031-acp_integration.md#standing_instructions
    pub enum InstructionChannel {
        /// Claude Code: `session/new` / `session/load` `_meta.systemPrompt.append`. Pi: its
        /// `--append-system-prompt`, which Janus's launcher adds (`AgentKind::launch_opening`).
        System = "system",
        /// Codex: `developer_instructions` in the runtime's `CODEX_CONFIG`.
        Developer = "developer",
    }
}

/// How a folder fits an agent's session records (`AgentKind::fits`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    No,
    /// Empty: it could be this agent's, before any session.
    Empty,
    /// Laid out as this agent keeps its records.
    Records,
}

impl AgentKind {
    /// The kind an agent's `kind` names.
    pub fn of(kind: &str) -> Result<AgentKind> {
        AgentKind::parse(kind).ok_or_else(|| anyhow!("不支持的 Agent 类型：{kind}"))
    }

    /// The permission mode a session starts in when its employee leaves the mode open: Codex's Full
    /// access and Claude Code's Bypass permissions, so goals run without stopping for approvals.
    /// Pi has no permission modes: it never asks.
    // @project-doc docs/domains/20261031-agents_and_employees.md#permission_modes
    pub fn default_mode(self) -> &'static str {
        match self {
            AgentKind::Codex => "agent-full-access",
            AgentKind::Claude => "bypassPermissions",
            AgentKind::Pi => "",
        }
    }

    /// Whether a member on this runtime can lead a goal: the lead drives a goal with the agent's
    /// own `/goal`, which only Codex and Claude Code run. Any other runtime only collaborates and
    /// chats.
    // @project-doc docs/domains/20261031-agents_and_employees.md#lead_capable
    pub fn can_lead(self) -> bool {
        match self {
            AgentKind::Codex | AgentKind::Claude => true,
            AgentKind::Pi => false,
        }
    }

    /// The settings a session's agent starts with for permission mode `mode`, on top of the mode
    /// the runtime is told (`session/set_config_option`). Codex's runtime applies a mode only to
    /// the prompts it sends; `/goal`, and the turns Codex continues a goal with, run under the
    /// thread's own approval and sandbox settings, which come from its config (`CODEX_CONFIG`)
    /// and otherwise default to asking and to a workspace-write sandbox. So the thread starts with the
    /// settings of the member's mode, one of the presets Codex's runtime declares. Claude Code
    /// applies its mode to the whole session and needs none.
    // @project-doc docs/domains/20261031-agents_and_employees.md#permission_modes
    pub fn mode_settings(self, mode: &str) -> &'static [(&'static str, &'static str)] {
        match self {
            AgentKind::Codex => match mode {
                "read-only" => &[("approval_policy", "on-request"), ("sandbox_mode", "read-only")],
                "workspace-write" => &[("approval_policy", "on-request"), ("sandbox_mode", "workspace-write")],
                "agent" => &[
                    ("approval_policy", "on-request"),
                    ("approvals_reviewer", "auto_review"),
                    ("sandbox_mode", "workspace-write"),
                ],
                "agent-full-access" => &[("approval_policy", "never"), ("sandbox_mode", "danger-full-access")],
                _ => &[],
            },
            AgentKind::Claude | AgentKind::Pi => &[],
        }
    }

    /// The variable that points the agent at its isolated config directory instead of the
    /// person's own `~/.codex` or `~/.claude`.
    // @project-doc docs/operations/20261031-security.md#agent_isolation
    pub fn config_dir_var(self) -> &'static str {
        match self {
            AgentKind::Codex => "CODEX_HOME",
            AgentKind::Claude => "CLAUDE_CONFIG_DIR",
            AgentKind::Pi => "PI_CODING_AGENT_DIR",
        }
    }

    /// Where the person's own agent keeps its setup on this machine: what 「复制本机配置」 copies
    /// from unless another folder is chosen.
    pub fn user_config_dir(self) -> &'static str {
        match self {
            AgentKind::Codex => "~/.codex",
            AgentKind::Claude => "~/.claude",
            AgentKind::Pi => "~/.pi/agent",
        }
    }

    /// The agent's name where the person reads it: the steward's session items and folders.
    pub fn product_name(self) -> &'static str {
        match self {
            AgentKind::Codex => "Codex",
            AgentKind::Claude => "Claude Code",
            AgentKind::Pi => "Pi",
        }
    }

    /// Where, inside its config directory (`user_config_dir` or a profile's), the agent keeps the
    /// records of the person's sessions, and how many folders deep the record files are below it:
    /// Claude Code and Pi one folder per project, Codex by year, month and day.
    // @project-doc docs/domains/20261206-steward_sources.md#sources
    pub fn session_records(self) -> (&'static str, u8) {
        match self {
            AgentKind::Codex => ("sessions", 4),
            AgentKind::Claude => ("projects", 1),
            AgentKind::Pi => ("sessions", 1),
        }
    }

    /// The folder in the home folder that is all this agent's (`.codex`, `.claude`, `.pi`): its
    /// config folder, or for Pi the one above it.
    pub fn home_folder(self) -> &'static str {
        let dir = self.user_config_dir().trim_start_matches("~/");
        dir.split('/').next().unwrap_or(dir)
    }

    /// Where this agent's session records could be, from a folder the person picked: the records
    /// folder itself, inside the agent's config folder or a profile's (`projects`, `sessions`), and
    /// for Pi also inside its own root (`~/.pi`, whose config folder is `agent`). Only those that
    /// exist.
    // @project-doc docs/domains/20261206-steward_sources.md#sources
    pub fn records_from(self, picked: &std::path::Path) -> Vec<std::path::PathBuf> {
        let (name, _) = self.session_records();
        let mut places = vec![picked.join(name)];
        match self {
            AgentKind::Pi => places.push(picked.join("agent").join(name)),
            AgentKind::Codex | AgentKind::Claude => {}
        }
        if picked.file_name().is_some_and(|n| n == name) {
            places.push(picked.to_path_buf());
        }
        places.into_iter().filter(|p| p.is_dir()).collect()
    }

    /// How a folder fits this agent's records: Codex keeps them by year (`2026/…`), Claude Code
    /// and Pi one folder per project. An empty folder could be any agent's; one with only files
    /// (Claude Code's own `sessions`) is none's.
    pub fn fits(self, records: &std::path::Path) -> Fit {
        let Ok(entries) = std::fs::read_dir(records) else { return Fit::No };
        let names: Vec<(String, bool)> = entries
            .flatten()
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path().is_dir()))
            .filter(|(n, _)| !n.starts_with('.'))
            .collect();
        if names.is_empty() {
            return Fit::Empty;
        }
        let by_year = |n: &str| n.len() == 4 && n.chars().all(|c| c.is_ascii_digit());
        let yearly = match self {
            AgentKind::Codex => true,
            AgentKind::Claude | AgentKind::Pi => false,
        };
        let laid_out = names.iter().any(|(n, dir)| *dir && yearly == by_year(n));
        if laid_out { Fit::Records } else { Fit::No }
    }

    /// Whether file `name` in this agent's records folder is a session's record: a `.jsonl`, for
    /// Codex one named `rollout-…`.
    pub fn is_session_record(self, name: &str) -> bool {
        name.ends_with(".jsonl")
            && match self {
                AgentKind::Codex => name.starts_with("rollout-"),
                AgentKind::Claude | AgentKind::Pi => true,
            }
    }

    /// The variable that runs a CLI chosen on the agent instead of the one its runtime bundles.
    /// Pi always runs the version installed with its runtime, the one Janus tested.
    pub fn command_var(self) -> Option<&'static str> {
        match self {
            AgentKind::Codex => Some("CODEX_PATH"),
            AgentKind::Claude => Some("CLAUDE_CODE_EXECUTABLE"),
            AgentKind::Pi => None,
        }
    }

    /// Defaults the agent's own variables can replace or unset (`KEY=`).
    // @project-doc docs/interfaces/20261031-acp_integration.md#request_timeout
    pub fn default_env(self) -> Vec<(&'static str, &'static str)> {
        match self {
            AgentKind::Codex | AgentKind::Pi => vec![],
            // Claude Code waits 10 minutes for a model response by default. A gateway that took
            // the request and never answers would hold the session that long before a retry.
            AgentKind::Claude => vec![("API_TIMEOUT_MS", "120000")],
        }
    }

    /// The variables this runtime's sessions get on top of the isolation: the credentials of the
    /// agent's sign-in method (`secret` reads one of its saved secrets) and the settings Janus
    /// relies on.
    pub fn launch_env(self, agent: &super::Agent, secret: impl Fn(&str) -> String) -> Vec<(&'static str, String)> {
        let mut env = vec![];
        match self {
            AgentKind::Codex => {
                if agent.auth == super::AuthMethod::Apikey {
                    env.push(("OPENAI_API_KEY", secret("apiKey")));
                    let base_url = agent.base_url.as_deref().unwrap_or_default();
                    if !base_url.is_empty() {
                        let provider = json!({
                            "model_provider": "janus",
                            "model_providers": { "janus": { "name": "Janus gateway", "base_url": base_url, "env_key": "OPENAI_API_KEY", "wire_api": "responses", "requires_openai_auth": false } }
                        });
                        env.push(("CODEX_CONFIG", provider.to_string()));
                        env.push(("MODEL_PROVIDER", "janus".into()));
                    }
                }
            }
            AgentKind::Claude => {
                // Janus reads a returned turn as the agent's answer. A command or subagent Claude
                // Code sends to the background would end the turn before the work is done.
                // @project-doc docs/interfaces/20261031-acp_integration.md#background_tasks
                env.push(("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1".into()));
                // Its own memory would be kept per working directory, and every run and chat has
                // its own: what a run learns goes to the team memory instead.
                // @project-doc docs/domains/20261123-team_memory.md#native_memory
                env.push(("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1".into()));
                if agent.auth == super::AuthMethod::Oauth {
                    env.push(("CLAUDE_CODE_OAUTH_TOKEN", secret("token")));
                }
            }
            // A custom API reaches Janus's launcher, which takes it out of the environment and
            // hands it to Janus's extension: that asks the endpoint for its models.
            // @project-doc docs/interfaces/20261031-acp_integration.md#pi_gateway
            AgentKind::Pi => {
                if agent.auth == super::AuthMethod::Apikey {
                    let provider = json!({
                        "api": agent.api.unwrap_or(super::ModelApi::OpenaiCompletions).as_str(),
                        "baseUrl": agent.base_url.as_deref().unwrap_or_default(),
                        "apiKey": secret("apiKey"),
                        "model": agent.model.as_deref().unwrap_or_default(),
                    });
                    env.push((Self::PI_PROVIDER_VAR, provider.to_string()));
                }
            }
        }
        env
    }

    /// Whether the agent's own environment variables may carry credentials (Claude Code's custom
    /// API is set as environment lines), so the ones that are not plainly settings are kept with
    /// the secrets instead of in the stored agent.
    pub fn env_holds_secrets(self) -> bool {
        match self {
            AgentKind::Claude | AgentKind::Pi => true,
            AgentKind::Codex => false,
        }
    }

    /// How Janus's instructions reach this runtime's system layer.
    pub fn instruction_channel(self) -> InstructionChannel {
        match self {
            AgentKind::Claude | AgentKind::Pi => InstructionChannel::System,
            AgentKind::Codex => InstructionChannel::Developer,
        }
    }

    /// Where the runtime reads a bundle's skills, relative to the bundle: Claude Code loads the
    /// bundle as a local plugin, Codex reads `.agents/skills` under each additional root, Pi takes
    /// the folder with `--skill`.
    pub fn skills_dir(self) -> &'static str {
        match self {
            AgentKind::Claude | AgentKind::Pi => "skills",
            AgentKind::Codex => ".agents/skills",
        }
    }

    /// The bundle is a Claude Code plugin, which needs its manifest (`.claude-plugin/plugin.json`).
    pub fn bundle_is_plugin(self) -> bool {
        match self {
            AgentKind::Claude => true,
            AgentKind::Codex | AgentKind::Pi => false,
        }
    }

    /// The `_meta` of `session/new` that has the runtime load a bundle of skills at `path`.
    pub fn bundle_meta(self, path: &str) -> Value {
        match self {
            AgentKind::Claude => {
                json!({ "claudeCode": { "options": { "plugins": [{ "type": "local", "path": path }] } } })
            }
            AgentKind::Codex => json!({ "additionalRoots": [path] }),
            AgentKind::Pi => json!({ "pi": { "skills": [format!("{path}/{}", self.skills_dir())] } }),
        }
    }

    /// What a session of this runtime is opened with on top of its resources: Claude Code is told
    /// that Janus's own board tools need no approval, and takes `system` (Janus's instructions for
    /// the session, when its channel is the system prompt) appended to its own system prompt.
    pub fn open_meta(self, meta: &mut Value, system: Option<&str>) {
        match self {
            AgentKind::Pi => {
                if let Some(text) = system {
                    meta["pi"]["system"] = json!(text);
                }
                return;
            }
            AgentKind::Codex => return,
            AgentKind::Claude => {}
        }
        // Janus's own board tools only read and write this run's board; in its default mode
        // Claude Code would ask the person every time a collaborator posts progress. Codex reads
        // the tools' read-only annotations for the same effect. Nothing else changes what the
        // employee's mode allows.
        meta["claudeCode"]["options"]["settings"] = json!({ "permissions": { "allow": ["mcp__janus"] } });
        if let Some(text) = system {
            // Appended to Claude Code's own system prompt, never replacing it.
            meta["systemPrompt"] = json!({ "append": text });
        }
    }

    /// The runtime runs `/goal` only in a workspace it trusts, recorded in its own config
    /// (Claude Code), so Janus records the trust in the agent's isolated config first.
    pub fn trusts_workspaces(self) -> bool {
        match self {
            AgentKind::Claude => true,
            AgentKind::Codex | AgentKind::Pi => false,
        }
    }

    /// Whether a session's opening (its MCP servers, skills and system layer) goes to the agent
    /// when its process starts rather than in `session/new`: `pi-acp` takes no MCP server and no
    /// `_meta`, so Janus's launcher hands them to Pi itself (`launch_opening`).
    // @project-doc docs/interfaces/20261031-acp_integration.md#pi_launch
    pub fn opens_at_launch(self) -> bool {
        match self {
            AgentKind::Pi => true,
            AgentKind::Codex | AgentKind::Claude => false,
        }
    }

    /// Whether the system layer goes into the agent's process when it starts (Codex's developer
    /// instructions, Pi's launcher), so a session reopened with other instructions needs a new
    /// process.
    pub fn system_at_launch(self) -> bool {
        self.instruction_channel() == InstructionChannel::Developer || self.opens_at_launch()
    }

    /// Whether a session of this runtime reaches HTTP MCP servers, the board's and the library
    /// router's: what the agent declared in `initialize` (`caps`), or for Pi what Janus's
    /// extension registers with Pi's own MCP support whatever `pi-acp` declares.
    pub fn takes_http_mcp(self, caps: &Value) -> bool {
        match self {
            AgentKind::Pi => true,
            AgentKind::Codex | AgentKind::Claude => caps["mcpCapabilities"]["http"] == true,
        }
    }

    /// The variable Janus's launcher reads a session's opening from (`launch_opening`).
    pub const PI_LAUNCH_VAR: &'static str = "JANUS_PI_LAUNCH";

    /// The variable Janus's launcher reads Pi's custom API from (`launch_env`).
    pub const PI_PROVIDER_VAR: &'static str = "JANUS_PI_PROVIDER";

    /// A session's opening for an agent that takes it at launch (`opens_at_launch`), as Janus's
    /// launcher reads it: the system layer, the skill folders and the MCP servers in ACP's shape.
    pub fn launch_opening(self, meta: &Value, mcp_servers: &[Value]) -> Option<(&'static str, String)> {
        if !self.opens_at_launch() {
            return None;
        }
        let pi = &meta["pi"];
        let launch = json!({ "system": pi["system"], "skills": pi["skills"], "mcpServers": mcp_servers });
        Some((Self::PI_LAUNCH_VAR, launch.to_string()))
    }
}
