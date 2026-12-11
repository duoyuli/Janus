//! The kinds of agent (Agent 类型) and their drivers: what an agent runs on, and everything Janus
//! does differently for each kind (docs/decisions/20261211-agent_drivers.md).
//!
//! Each kind is a module here implementing `Driver`; `AgentKind::driver` is the one place
//! that names every kind. The rest of Janus asks `kind.driver()` instead of matching on the kind,
//! so what each kind does differently is written down once, in that kind's module,
//! and a new kind is a new module whose every answer the compiler asks for.

mod antigravity;
mod claude;
mod codex;
mod grok;
mod opencode;
mod pi;

use crate::base::wire::wire_enum;
use anyhow::{Result, anyhow};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[cfg(test)]
pub(crate) use pi::PI_PROVIDER_VAR;

wire_enum! {
    /// What an agent runs on (its kind): Codex or Claude Code, each started through its official runtime;
    /// Pi, started through `pi-acp` and Janus's launcher (docs/decisions/20261202-pi_runtime.md);
    /// or OpenCode, Antigravity and Grok, whose own programs serve ACP
    /// (docs/decisions/20261211-opencode_and_antigravity.md, docs/decisions/20261211-grok.md).
    pub enum AgentKind {
        Codex = "codex",
        Claude = "claude",
        Pi = "pi",
        Opencode = "opencode",
        Antigravity = "antigravity",
        Grok = "grok",
    }
}

impl AgentKind {
    /// The kind an agent's `kind` names.
    pub fn of(kind: &str) -> Result<AgentKind> {
        AgentKind::parse(kind).ok_or_else(|| anyhow!("不支持的 Agent 类型：{kind}"))
    }

    /// What Janus does for an agent of this kind: the one place that tells the kinds apart.
    pub fn driver(self) -> &'static dyn Driver {
        match self {
            AgentKind::Codex => &codex::Codex,
            AgentKind::Claude => &claude::Claude,
            AgentKind::Pi => &pi::Pi,
            AgentKind::Opencode => &opencode::Opencode,
            AgentKind::Antigravity => &antigravity::Antigravity,
            AgentKind::Grok => &grok::Grok,
        }
    }
}

wire_enum! {
    /// Where a member's system layer reaches the model: Janus's instructions for the session and
    /// the person's standing rules. They hold for the whole session and outrank the task text, so
    /// they go in the system layer wherever the agent offers one (`session.prompt`, `data.via`).
    // @project-doc docs/interfaces/20261031-acp_integration.md#standing_instructions
    pub enum InstructionChannel {
        /// Claude Code: `session/new` / `session/load` `_meta.systemPrompt.append`. Pi: its
        /// `--append-system-prompt`, which Janus's launcher adds (`Driver::launch_opening`).
        System = "system",
        /// Codex: `developer_instructions` in the runtime's `CODEX_CONFIG`.
        Developer = "developer",
    }
}

/// The update of an ACP `session/update` notification, which every kind sends.
pub(crate) fn acp_update<'a>(method: &str, params: &'a Value) -> Option<&'a Value> {
    (method == "session/update").then(|| &params["update"])
}

/// How a folder fits an agent's session records (`fits`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    No,
    /// Empty: it could be this agent's, before any session.
    Empty,
    /// Laid out as this agent keeps its records.
    Records,
}

/// How an agent keeps the records of its sessions inside its config directory.
// @project-doc docs/domains/20261206-steward_sources.md#sources
pub struct RecordLayout {
    /// The folder the records are in (`projects`, `sessions`).
    pub dir: &'static str,
    /// How many folders deep the record files are below it.
    pub depth: u8,
    /// Laid out by year, month and day (`2026/12/11/…`) rather than one folder per project.
    pub by_year: bool,
    /// What a record's file name starts with, when not every `.jsonl` there is one.
    pub prefix: &'static str,
}

/// How an agent is pointed at its isolated config directory (`Driver::config_dir`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigDir {
    /// An environment variable naming it (`CODEX_HOME`, `CLAUDE_CONFIG_DIR`).
    Var(&'static str),
    /// A command-line option followed by it, after the runtime's arguments (Antigravity's
    /// `--gemini-dir`), for an agent that reads no variable for it.
    Flag(&'static str),
}

/// How Janus ends a lead's goal (`Driver::goal_clear`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoalClear {
    /// The goal extension's `_session/goal` with `action: "clear"`.
    Method,
    /// A prompt of its own: the agent's `/goal` command that clears the goal.
    Command(&'static str),
}

/// An account login Janus drives (`Driver::account_login`).
pub struct AccountLogin {
    /// The arguments of the runtime's entry that start it; the CLI opens the browser itself.
    pub args: &'static [&'static str],
    /// The file in the agent's config directory that holds the account's credentials once done.
    pub credentials: &'static str,
}

/// What a line of a session record says (`Driver::record_line`).
#[derive(Default)]
pub struct RecordLine<'a> {
    /// The folder the session ran in.
    pub cwd: Option<&'a str>,
    /// What the person said: a string, or a list of parts.
    pub said: Option<&'a Value>,
}

/// Everything Janus needs each kind of agent to answer. No answer has a default: a new kind
/// answers every one of them.
pub trait Driver: Sync {
    // ---- Who it is

    /// The agent's name where the person reads it: the steward's session items and folders.
    fn product_name(&self) -> &'static str;

    /// Its entry in the "Add Agent" dialog: name, look, and ways to sign in.
    // @project-doc docs/domains/20261031-agents_and_employees.md#providers
    fn catalog(&self) -> super::catalog::Kind;

    /// The runtime that starts it: its npm package, or the versions Janus fixed.
    // @project-doc docs/architecture/20261031-runtimes.md#catalog
    fn runtime(&self) -> &'static super::runtimes::RuntimeDef;

    // ---- How its process starts

    /// How the agent is pointed at its isolated config directory instead of the person's own
    /// `~/.codex` or `~/.claude`.
    // @project-doc docs/operations/20261031-security.md#agent_isolation
    fn config_dir(&self) -> ConfigDir;

    /// The variable that runs a CLI chosen on the agent instead of the one its runtime bundles;
    /// none for a kind that always runs the version installed with its runtime.
    fn command_var(&self) -> Option<&'static str>;

    /// Defaults the agent's own variables can replace or unset (`KEY=`).
    // @project-doc docs/interfaces/20261031-acp_integration.md#request_timeout
    fn default_env(&self) -> Vec<(&'static str, &'static str)>;

    /// The variables this runtime's sessions get on top of the isolation: the credentials of the
    /// agent's sign-in method (`secret` reads one of its saved secrets) and the settings Janus
    /// relies on.
    fn launch_env(&self, agent: &super::Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)>;

    /// Bring the agent's isolated config directory `config` in line with how it signs in, before
    /// its process starts: settings Janus owns there, never resources or instructions.
    // @project-doc docs/operations/20261031-security.md#agent_isolation
    fn prepare_config(&self, agent: &super::Agent, config: &Path) -> Result<()>;

    /// Whether the agent's own environment variables may carry credentials (Claude Code's custom
    /// API is set as environment lines), so the ones that are not plainly settings are kept with
    /// the secrets instead of in the stored agent.
    fn env_holds_secrets(&self) -> bool;

    // ---- How it signs in

    /// How Janus signs the agent in to its account for sign-in method `auth`, in the browser,
    /// through the runtime's bundled CLI; `None` when the method needs no login by Janus.
    fn account_login(&self, auth: super::AuthMethod) -> Option<AccountLogin>;

    /// Whether what the custom API needs (`AuthMethod::Apikey`) is filled in, checked without
    /// launching the agent: whether it is, and what to say. `has` tells whether a secret is saved.
    fn api_check(&self, agent: &super::Agent, has: &dyn Fn(&str) -> bool) -> (bool, String);

    // ---- Its sessions

    /// The permission mode a session starts in when its employee leaves the mode open, so goals
    /// run without stopping for approvals; empty for a kind without permission modes.
    // @project-doc docs/domains/20261031-agents_and_employees.md#permission_modes
    fn default_mode(&self) -> &'static str;

    /// The settings a session's agent starts with for permission mode `mode`, on top of the mode
    /// the runtime is told (`session/set_config_option`).
    // @project-doc docs/domains/20261031-agents_and_employees.md#permission_modes
    fn mode_settings(&self, mode: &str) -> &'static [(&'static str, &'static str)];

    /// Whether a member on this runtime can lead a goal: the lead drives a goal with the agent's
    /// own `/goal`. A kind without it only collaborates and chats.
    // @project-doc docs/domains/20261031-agents_and_employees.md#lead_capable
    fn can_lead(&self) -> bool;

    /// The state of its `/goal` in a session update (`update`): `{ objective, status }`, or null
    /// once cleared; `None` when the update reports none, or the kind reports no goal.
    // @project-doc docs/interfaces/20261031-acp_integration.md#goal_status
    fn goal_report<'a>(&self, update: &'a Value) -> Option<&'a Value>;

    /// Whether its `/goal` is a command whose turn returns at once, the goal worked on after it
    /// and none of that work reaching the client. Janus follows it with a prompt to carry on: that
    /// turn joins the work and returns only once the goal settles.
    // @project-doc docs/interfaces/20261031-acp_integration.md#goal_status
    fn goal_after_turn(&self) -> bool;

    /// The session update a notification from the agent carries: ACP's `session/update`
    /// (`acp_update`), or one the kind reports in an extension of its own (Grok's goal).
    // @project-doc docs/interfaces/20261031-acp_integration.md#goal_status
    fn session_update<'a>(&self, method: &str, params: &'a Value) -> Option<&'a Value>;

    /// How Janus ends its goal once the lead confirms it is done.
    // @project-doc docs/interfaces/20261031-acp_integration.md#goal_status
    fn goal_clear(&self) -> GoalClear;

    /// How Janus's instructions reach this runtime's system layer.
    fn instruction_channel(&self) -> InstructionChannel;

    /// What a session of this runtime is opened with on top of its resources (`_meta` of
    /// `session/new`), given `system`: Janus's instructions for the session, when its channel is
    /// the system prompt.
    fn open_meta(&self, meta: &mut Value, system: Option<&str>);

    /// The runtime runs `/goal` only in a workspace it trusts, recorded in its own config, so
    /// Janus records the trust in the agent's isolated config first.
    fn trusts_workspaces(&self) -> bool;

    /// Whether a session's opening (its MCP servers, skills and system layer) goes to the agent
    /// when its process starts rather than in `session/new` (`launch_opening`).
    // @project-doc docs/interfaces/20261031-acp_integration.md#pi_launch
    fn opens_at_launch(&self) -> bool;

    /// A session's opening for an agent that takes it at launch (`opens_at_launch`): the variable
    /// it goes in, and its value, from the session's `_meta` and MCP servers in ACP's shape.
    /// `scratch` is the agent's temp folder, for an opening that has to point at a file.
    fn launch_opening(
        &self,
        meta: &Value,
        mcp_servers: &[Value],
        scratch: &Path,
    ) -> Result<Option<(&'static str, String)>>;

    /// Whether a session of this runtime reaches HTTP MCP servers, the board's and the library
    /// router's, given what the agent declared in `initialize` (`caps`).
    fn takes_http_mcp(&self, caps: &Value) -> bool;

    // ---- Its bundle of skills

    /// Where the runtime reads a bundle's skills, relative to the bundle.
    fn skills_dir(&self) -> &'static str;

    /// Whether the bundle is a Claude Code plugin, which needs its manifest
    /// (`.claude-plugin/plugin.json`).
    fn bundle_is_plugin(&self) -> bool;

    /// The `_meta` of `session/new` that has the runtime load a bundle of skills at `path`.
    fn bundle_meta(&self, path: &str) -> Value;

    // ---- The person's own setup and records

    /// Where the person's own agent keeps its setup on this machine: what 「复制本机配置」 copies
    /// from unless another folder is chosen.
    fn user_config_dir(&self) -> &'static str;

    /// What 「复制本机配置」 copies from folder `src` (`~` is the `person`'s home): each file and
    /// what it holds, never a secret.
    // @project-doc docs/operations/20261031-security.md#local_config_import
    fn import_plan(&self, src: &Path, person: &Path) -> Vec<(String, String)>;

    /// What to write for planned file `file` instead of a plain copy; `None` copies it as it is.
    fn import_file(&self, src: &Path, file: &str) -> Result<Option<Vec<u8>>>;

    /// Cut the copied files in the agent's `home` down to how to reach a model.
    fn tidy_import(&self, home: &Path, person: &Path) -> Result<()>;

    /// The environment variables that carry its credentials or endpoint when it is not signed in
    /// through its own store, read from the person's shell on import (`src` is the folder copied).
    fn credential_vars(&self, src: &Path) -> Vec<String>;

    /// How the agent keeps its sessions' records inside its config directory, as files of one
    /// JSON object per line; `None` for one that keeps them otherwise (a database), which the
    /// steward does not read.
    fn session_records(&self) -> Option<RecordLayout>;

    /// The folders in its config directory where it keeps something of each session: what is
    /// removed with a session (`agent_records::forget`).
    fn session_dirs(&self) -> &'static [&'static str];

    /// How its records add up to the tokens a session used; `None` when Janus takes the usage its
    /// runtime reports instead.
    // @project-doc docs/interfaces/20261031-events.md#usage_records
    fn usage_records(&self) -> Option<Box<dyn super::agent_records::UsageRecords>>;

    /// What one line of a session record says: where the session ran, or what the person said.
    // @project-doc docs/domains/20261206-steward_sources.md#sources
    fn record_line<'a>(&self, line: &'a Value) -> RecordLine<'a>;
}

/// What follows from a driver's answers, the same for every kind.
impl dyn Driver {
    /// The variable that points it at its isolated config directory, for an agent that reads one.
    pub fn config_dir_var(&self) -> Option<&'static str> {
        match self.config_dir() {
            ConfigDir::Var(var) => Some(var),
            ConfigDir::Flag(_) => None,
        }
    }

    /// Whether the system layer goes into the agent's process when it starts (Codex's developer
    /// instructions, Pi's launcher), so a session reopened with other instructions needs a new
    /// process.
    pub fn system_at_launch(&self) -> bool {
        self.instruction_channel() == InstructionChannel::Developer || self.opens_at_launch()
    }

    /// The folder in the home folder that is all this agent's (`.codex`, `.claude`, `.pi`): its
    /// config folder, or the one above it.
    pub fn home_folder(&self) -> &'static str {
        let dir = self.user_config_dir().trim_start_matches("~/");
        dir.split('/').next().unwrap_or(dir)
    }

    /// Where this agent's session records could be, from a folder the person picked: the records
    /// folder itself, inside the agent's config folder or a profile's, and inside its home folder
    /// when the config folder is below it (Pi's `~/.pi/agent`). Only those that exist.
    // @project-doc docs/domains/20261206-steward_sources.md#sources
    pub fn records_from(&self, picked: &Path) -> Vec<PathBuf> {
        let Some(records) = self.session_records() else { return vec![] };
        let name = records.dir;
        let mut places = vec![picked.join(name)];
        let below_home = self.user_config_dir().trim_start_matches("~/").split_once('/').map(|(_, sub)| sub);
        if let Some(sub) = below_home {
            places.push(picked.join(sub).join(name));
        }
        if picked.file_name().is_some_and(|n| n == name) {
            places.push(picked.to_path_buf());
        }
        places.into_iter().filter(|p| p.is_dir()).collect()
    }

    /// How a folder fits this agent's records: by year (`2026/…`) or one folder per project. An
    /// empty folder could be any agent's; one with only files (Claude Code's own `sessions`) is
    /// none's.
    pub fn fits(&self, records: &Path) -> Fit {
        let Some(yearly) = self.session_records().map(|r| r.by_year) else { return Fit::No };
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
        let laid_out = names.iter().any(|(n, dir)| *dir && yearly == by_year(n));
        if laid_out { Fit::Records } else { Fit::No }
    }

    /// Whether the steward can read this agent's session records (`session_records`).
    pub fn keeps_records(&self) -> bool {
        self.session_records().is_some()
    }

    /// Whether file `name` in this agent's records folder is a session's record.
    pub fn is_session_record(&self, name: &str) -> bool {
        name.ends_with(".jsonl") && self.session_records().is_some_and(|r| name.starts_with(r.prefix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A runtime is installed, found and shown by its id, which is the kind of agent it starts.
    #[test]
    fn each_kind_runs_its_own_runtime() {
        for kind in AgentKind::ALL {
            let runtime = kind.driver().runtime();
            assert_eq!(runtime.id, kind.as_str());
            assert_eq!(runtime.name, kind.driver().product_name(), "{kind:?}");
        }
    }
}
