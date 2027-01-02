//! What a kind of agent is, as facts (`Profile`): every field must be given, so a new kind answers
//! each of them, and what follows from them is derived here once instead of answered again by
//! each kind.

use super::Driver;
use super::refusal::{NotReopened, Refusal};
use crate::AuthMethod;
use crate::catalog::Kind;
use crate::runtimes::RuntimeDef;
use crate::session_records::SessionReader;
use crate::usage::Tokens;
use anyhow::{Result, bail};
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::zh;
use janus_model::session::compaction::CompactionState;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Everything Janus knows about a kind of agent that is not code of its own; the code is its
/// `driver`. Optional behaviors are fields too: whether a kind has one is itself a fact Janus reads
/// (a kind that takes its opening at launch, one whose records the steward reads).
// @project-doc docs/interfaces/20261031-acp_integration.md#kinds_differ
pub struct Profile {
    // ---- Who it is
    /// Its entry in the "Add Agent" dialog: name, look, and ways to sign in.
    pub catalog: Kind,
    /// The runtime that starts it: its npm package, or the versions Janus fixed. Its `name` is the
    /// agent's name where the person reads it.
    // @project-doc docs/architecture/20261031-runtimes.md#catalog
    pub runtime: &'static RuntimeDef,
    /// What the person's own agent is started with in a terminal: how one installed on this Mac is found.
    pub command: &'static str,
    /// Where the person's own agent keeps its setup on this machine: what 「复制本机配置」 copies
    /// from unless another folder is chosen.
    pub home: &'static str,
    /// Where its setup is in the person's home folder, `home` among it. Hidden from every agent by
    /// default (`host_env::default_hidden`), in the list the person can change.
    pub host_paths: &'static [&'static str],
    /// What else of the home folder is never linked into the HOME of an agent of this kind, and is
    /// not on the list: what it reads and writes outside its config folder (sign-in, sessions,
    /// state, caches), which must not be the person's own, and other agents' settings it loads by
    /// itself. Every other agent still gets it. Where its installer puts the program is not here:
    /// left out, an update run by an agent would point the person's command into a sandbox.
    pub never_linked: &'static [&'static str],
    /// The code Janus runs for it.
    pub driver: &'static dyn Driver,

    // ---- How its process starts
    /// How the agent is pointed at its isolated config directory instead of the person's own.
    pub config_dir: ConfigDir,
    /// The variable that runs a CLI chosen on the agent instead of the one its runtime bundles;
    /// none for a kind that always runs the version installed with its runtime.
    pub command_var: Option<&'static str>,
    /// Defaults the agent's own variables can replace or unset (`KEY=`).
    pub default_env: &'static [(&'static str, &'static str)],
    /// Variables every session of it gets, whatever its sign-in: settings Janus relies on (its own
    /// updater off, background work kept in the turn).
    pub fixed_env: &'static [(&'static str, &'static str)],
    /// The variable its custom API's key (`apiKey`) goes in, for a kind that reads one.
    pub api_key_var: Option<&'static str>,

    // ---- How it signs in
    /// The account login Janus drives in the browser through the runtime's bundled CLI.
    pub account_login: Option<AccountLogin>,
    /// What a setup copied from this Mac is made of in the agent's config directory.
    pub copied: Copied,
    /// What its custom API (`AuthMethod::Apikey`) needs filled in before it is checked.
    pub api_check: ApiCheck,

    // ---- Its sessions
    /// The permission mode a session starts in when its employee leaves the mode open, so goals
    /// run without stopping for approvals; empty for a kind without permission modes.
    pub default_mode: &'static str,
    /// The settings a session starts with for a permission mode, on top of the mode the runtime
    /// is told (`session/set_config_option`): each mode and its settings.
    pub mode_settings: &'static [(&'static str, &'static [(&'static str, &'static str)])],
    /// Whether its sessions list permission modes over ACP.
    pub lists_modes: bool,
    /// The permission modes a session takes only as it opens: all of them for a kind that lists none over
    /// ACP, beside the listed ones for one that does (`lists_modes`); empty for a kind without any.
    pub opening_modes: &'static [OpeningMode],
    /// Whether a session takes `plan` as its mode (`session/set_mode`) though it lists no modes.
    pub plan_unlisted: bool,
    /// The plan a request of it hands over from its plan mode; none for a kind that asks nothing of its plan.
    pub plan_review: Option<PlanRead>,
    /// What the person should know before they rely on its plan mode, for one that does not keep every change
    /// back. Said where they pick it (`plan_mode::note`).
    pub plan_note: Option<fn(Lang) -> &'static str>,
    /// Its `/goal`, which a lead drives a goal with; a kind without one, or whose lead Janus could
    /// not follow, collaborates, chats and watches, and never leads.
    pub goal: Option<Goal>,
    /// Its plan, for one that writes it with a tool of its own rather than ACP's `plan` update.
    pub plan_call: Option<PlanCall>,
    /// How it tells of the agents it hands work to by itself; `None` for a kind that has none.
    pub subagents: Option<&'static super::subagents::Subagents>,
    /// What an update says of a model request the agent is trying again by itself, for one that reports
    /// it.
    pub retrying: Option<fn(&Value) -> Option<Retrying>>,
    /// What a notification (its method and params) says of the agent making room in its context, for one that
    /// says it apart from ACP's `compaction_update`.
    pub compaction: Option<fn(&str, &Value) -> Option<CompactionSaid>>,
    /// Why the turn failed, from an update before its end, for one that ends a turn its model never
    /// answered as if it had.
    pub turn_failed: Option<fn(&Value) -> Option<String>>,
    /// What a notification (its method and params) says of the tokens used, for one that says it apart from
    /// ACP's `token_usage`.
    pub tokens_said: Option<fn(&str, &Value) -> Option<Said>>,
    /// What a `session/prompt` response says of its turn's usage, for one that says it apart from ACP's
    /// `usage`.
    pub turn_usage: Option<fn(&Value) -> Option<TurnUsage>>,
    /// Whether all an agent said in a turn is its notice that the account has to be verified first, for
    /// one that ends such a turn as if it had answered.
    pub account_notice: Option<fn(&str) -> bool>,
    /// How it runs commands in the background, for one that does. Only a chat of the person's lets it
    /// (`Conversant::keeps_background`).
    pub background: Option<super::background::Background>,
    /// How Janus's instructions reach its system layer.
    pub instructions: InstructionChannel,
    /// For a kind that takes a session's opening (its MCP servers, skills and system layer) when
    /// its process starts rather than in `session/new`: the variable it goes in and its value,
    /// from the session's `_meta` and MCP servers. An opening that has to point at a file writes it
    /// in the agent's temp folder.
    pub launch_opening: Option<LaunchOpening>,
    /// What its sessions list Janus's own server as, by the record they are of; `None` where that is
    /// `janus`. For a kind that asks before a tool by one name made of its server's and its own: another
    /// server's tool could come to the same name as one of Janus's (`janus_settle` and
    /// `questions`, `janus` and `settle_questions`), so the server gets a name no other can begin with.
    pub own_server: Option<fn(&str) -> String>,
    /// The tool it calls MCP tools with, for a kind whose request to run one says in its input which server and
    /// tool it goes to. Only such a request lets Janus tell its own tools and answer by itself
    /// (`janus_session::calls::asks_for_own`): `None` for a kind that never asks for them, or whose requests
    /// carry what its model wrote, which may say anything.
    pub asks_mcp_with: Option<&'static str>,
    /// The runtime runs `/goal` only in a workspace it trusts, recorded in its own config, so
    /// Janus records the trust in the agent's isolated config first.
    pub trusts_workspaces: bool,
    /// What an error it answers `session/resume` or `session/load` with means.
    pub refuses: fn(&Refusal) -> NotReopened,
    /// It goes back into a session whose record is gone as if nothing was missing, so its word that it did is
    /// not enough (`agent_records::missing`).
    pub reopens_gone: bool,
    /// `session/load` takes a session on in another folder than the one it ran in. Off for one
    /// that refuses, stays in the old folder (Pi) or was not tried.
    pub loads_elsewhere: bool,
    /// How its session is taken back to before the person's last message (`Rewind`); none: what it read
    /// stays with it, and their next message says what they took back.
    pub rewind: Option<Rewind>,
    /// `session/load` answers with the session's options, so the loaded session can be switched to
    /// another model or effort (`configure_session`). Off for one that was not tried.
    pub loads_with_options: bool,
    /// A loaded session is told of the skills it is given now: one added, changed or taken out since
    /// it ran. Off for one that takes them when it is made (Codex), or was not tried.
    pub loads_new_skills: bool,
    /// A loaded session is told of the library's servers it is given now. Off for one that keeps what
    /// it was told of the router (Claude Code), or was not tried.
    pub loads_new_servers: bool,
    /// When a session reaches HTTP MCP servers, the board's and the library router's.
    pub http_mcp: HttpMcp,

    /// The kind can operate this computer through OpenAI's program for it, which Janus then gets and
    /// hands its sessions: where a version of its runtime has the folder with the agent's own
    /// command, which the program needs. None for a kind that cannot.
    pub computer_use: Option<fn(&Path) -> Option<PathBuf>>,
    /// For a kind whose runtime reports how much of its account's quota is used and when it resets
    /// (`quota/status`): the pool the account's own windows are in, the others being of single
    /// models. None for a kind whose runtime does not.
    pub plan_pool: Option<&'static str>,

    // ---- Its bundle of skills
    /// Where it reads a bundle's skills, relative to the bundle.
    pub skills_dir: &'static str,
    /// Whether the bundle is a Claude Code plugin, which needs its manifest
    /// (`.claude-plugin/plugin.json`).
    pub bundle_is_plugin: bool,

    // ---- Its records
    /// The records of its sessions the steward reads; `None` for one that
    /// keeps them otherwise (a database).
    pub records: Option<Records>,
    /// The folders in its config directory where it keeps something of each session: what is
    /// removed with a session (`agent_records::forget`).
    pub session_dirs: &'static [&'static str],
    /// Its folder in there for each directory its sessions worked in; `None` for one that keeps no such
    /// folders.
    pub session_folders: Option<SessionFolders>,
}

/// How an agent takes its own session back to before a prompt: what it read and said since is out of the
/// session, and the files it changed stay as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rewind {
    /// To the cursor it gives for each prompt (`_session/rewind`), when it declares `sessionRewind`.
    Cursor,
    /// To one of the points it lists (`_x.ai/rewind/*`).
    Points,
    /// By going on in a fork made after an earlier message (`session/fork`), when it declares one.
    Fork,
}

/// Where an agent keeps a folder for each directory its sessions worked in, which stays, empty, when the
/// sessions in it are gone.
pub struct SessionFolders {
    /// Where they are, in its config directory.
    pub dir: &'static str,
    /// Whether folder `name` is that of directory `path` (as `Written` writes it), or of one below it.
    pub within: fn(name: &str, path: &str) -> bool,
}

janus_base::wire_enum! {
    /// Where Janus puts a session's standing instructions: the employee's instructions, project
    /// context and the person's standing rules. They hold for the whole session and outrank the
    /// task text, so they go in the system layer wherever the agent offers one (`session.prompt`,
    /// `data.via`).
    pub enum InstructionChannel {
        /// The system prompt, through the session's `_meta` (Claude Code's
        /// `systemPrompt.append`) or the opening at launch (Pi's launcher).
        System = "system",
        /// Codex: `developer_instructions` in the runtime's `CODEX_CONFIG`.
        Developer = "developer",
    }
}

/// A session's opening given at launch: the variable it goes in and its value.
pub type LaunchOpening = fn(&Launch<'_>) -> Result<(&'static str, String)>;

/// What a session opens with, for an agent that takes it when its process starts.
pub struct Launch<'a> {
    pub meta: &'a Value,
    /// In ACP's shape.
    pub mcp_servers: &'a [Value],
    /// The name Janus's own server has among them (`AgentKind::own_server`).
    pub own_server: &'a str,
    /// The agent's temp folder.
    pub scratch: &'a Path,
}

/// The plan a session update carries as a call of the agent's own plan tool, as ACP's `plan` update;
/// `None` for any other update.
pub type PlanCall = fn(&Value) -> Option<Value>;

/// The plan the request `method` with these params hands over; `None` for any other request.
pub type PlanRead = fn(&str, &Value) -> Option<super::PlanReview>;

/// A permission mode a session is opened in and keeps (`Profile::opening_modes`).
pub struct OpeningMode {
    pub value: &'static str,
    /// By the agent's own name for it.
    pub name: &'static str,
    /// What it lets the agent do, in Chinese and English.
    pub says: (&'static str, &'static str),
    /// What the `_meta` of `session/new` and `session/load` says to open in it.
    pub meta: &'static [(&'static str, bool)],
    /// What the process of a session in it starts with, after its other arguments.
    pub args: &'static [&'static str],
}

/// What an agent says was used, while it works.
pub enum Said {
    /// One model call, by model where the agent names it.
    Call(Option<String>, Tokens),
    /// The turn so far.
    Turn(Tokens),
    /// The session so far, by model, subagents included.
    Session(Vec<(String, Tokens)>),
}

/// What an agent says a turn used, as it ends.
pub struct TurnUsage {
    /// By model; one without a name where the agent gives none.
    pub models: Vec<(String, Tokens)>,
    /// `{ amount, currency }` of this turn alone.
    pub cost: Option<Value>,
}

/// A model request that failed and that the agent is trying again by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Retrying {
    /// Which try it is, in the agent's words (`Reconnecting... 2/5`).
    pub step: String,
    /// Why the request failed; the step again when the agent does not say.
    pub reason: String,
}

/// What an agent says of a compaction of its context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompactionSaid {
    /// Which one; none for an agent that names none of them.
    pub id: Option<String>,
    pub state: CompactionState,
    /// The tokens in the context before it and after.
    pub before: Option<i64>,
    pub after: Option<i64>,
    pub error: Option<String>,
}

/// How an agent is pointed at its isolated config directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigDir {
    /// An environment variable naming it (`CODEX_HOME`, `CLAUDE_CONFIG_DIR`).
    Var(&'static str),
    /// A command-line option followed by it, after the runtime's arguments (Antigravity's
    /// `--gemini-dir`), for an agent that reads no variable for it.
    Flag(&'static str),
}

/// An account login Janus drives, by the agent's own program. Claude Code's, Grok's and
/// Antigravity's were written from the programs' help and source, not tried with a real account.
// @project-doc docs/decisions/20261223-agent_runtimes.md#sign_in
pub struct AccountLogin {
    /// The sign-in method it is for.
    pub auth: AuthMethod,
    /// The arguments of the runtime's entry that start it; the CLI opens the browser itself.
    pub args: &'static [&'static str],
    /// Whose the account is, and how Janus tells that it is signed in.
    pub account: Account,
    /// What the CLI keeps of the sign-in, given the agent's config directory: removed once the agent
    /// no longer signs in this way, where it would go on using the account in place of the new way.
    pub keeps: fn(&Path) -> Kept,
    /// How the maker's sign-in pages begin, up to where only the maker decides what follows: the only
    /// address the person is shown (`login::sign_in_page`), for a browser that did not open. Empty
    /// where the page the CLI prints ends with a code to type back in, which Janus does not take.
    pub pages: &'static [&'static str],
}

/// What a copied setup ("复制本机配置") is made of, beside the sign-in it may bring
/// (`AccountLogin::keeps`). An import takes no more than this (`import_local`), and an agent that signs in
/// another way is left none of it (`forget_import`): it would go on reaching the endpoint, the key or the
/// model it was copied with.
pub struct Copied {
    /// Its settings files, JSON or TOML by their extension, each with the keys that say how to reach a
    /// model. Whatever else is in one is not the setup's, and stays.
    pub settings: &'static [(&'static str, &'static [&'static str])],
    /// The files that are the setup's as a whole.
    pub files: &'static [&'static str],
}

/// Whose account a login signs in to.
pub enum Account {
    /// The agent's own: whether one with this config directory is signed in, from what the CLI
    /// leaves there.
    Own(fn(&Path) -> bool),
    /// This Mac's, one for every agent of the kind: signing one in changes who all of them are, so
    /// the person confirms it first (`Sessions::start_login`).
    Shared {
        /// The file in the person's home folder that says their own agent is signed in; a sign-in
        /// through Janus is on record in `Layout::shared_sign_in`.
        marker: &'static str,
        /// The kind's other sign-in methods that use the same account.
        with: &'static [AuthMethod],
    },
}

/// What an account login leaves behind: files, and items of the login keychain by service name, each
/// of one agent only.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub files: Vec<PathBuf>,
    pub keychain: Vec<String>,
}

/// What a custom API needs filled in, checked without launching the agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApiCheck {
    /// An API key.
    Key,
    /// A Base URL and an API key.
    BaseUrlAndKey,
    /// Nothing Janus can check: it is set as environment lines, which the trial run checks.
    Env,
}

/// How a kind's `/goal` behaves in ACP.
// @project-doc docs/interfaces/20261031-acp_integration.md#turns
pub struct Goal {
    /// Where its state is reported, `{ objective, status }` or null once cleared: in a
    /// `session_info_update`, at this path under its `_meta`. Janus ends one the lead confirmed is done
    /// with the goal extension's `_session/goal`.
    pub report: &'static [&'static str],
    /// How its lead waits for the board.
    pub board_wait: BoardWait,
}

/// How a kind's lead waits for its board between subtasks: no turn of its own until something
/// happens. Only a lead's process gets what this needs; its collaborators and chats start as before.
pub struct BoardWait {
    /// The longest one `wait` call holds, within what the agent lets an MCP call last.
    pub limit_secs: u64,
    /// Variables only a lead's process starts with: what lets an MCP call last `limit_secs`.
    pub env: &'static [(&'static str, &'static str)],
    /// Settings only a lead's process starts with in its config (`CODEX_CONFIG`), a dotted key
    /// naming a nested one.
    pub config: &'static [(&'static str, &'static str)],
    /// What its lead does instead of holding a `wait` call while nothing needs it.
    pub native: NativeWait,
}

impl BoardWait {
    /// A `wait` that holds 50 seconds: within the 60 seconds an agent whose limit Janus has not
    /// measured may give an MCP call.
    pub const SHORT: BoardWait = BoardWait { limit_secs: 50, env: &[], config: &[], native: NativeWait::Hold };
}

/// How a lead waits for its board without a turn: `wait` tells it how once, and holds the call
/// when it is called again before the lead did anything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeWait {
    /// It holds the `wait` call: a lead whose own way does not work now (`Run::lead_waits_by`).
    Hold,
    /// Its own `sleep` tool, which a steered message ends (Codex). The lead is asleep while that
    /// call is out; under a runtime that does not report it (codex-acp before 2.17), from having
    /// been told to sleep until it does anything else.
    Sleep,
    /// Claude Code's Monitor on the run's events file (`RecordDirs::lead_events`), after which it
    /// ends its turn: a line Janus writes there starts a turn of its own. Only while its goal is
    /// active; otherwise the turn's end is its report, and it is held (`Run::lead_waits_by`).
    Monitor,
}

/// When a session reaches HTTP MCP servers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpMcp {
    /// When the agent declares it in `initialize`.
    Declared,
    /// Always: they reach it at launch, through Janus's own launcher (Pi).
    Always,
}

/// How an agent keeps the records of its sessions in its config directory, as files of one JSON
/// object per line.
pub struct Records {
    pub layout: RecordLayout,
    /// What one line of a record says: where the session ran, or what the person said. What the
    /// steward's looks over what came in are made of.
    pub line: for<'a> fn(&'a Value) -> RecordLine<'a>,
    /// Reads all a session's records say, for the sessions the steward keeps; `true` for going on from
    /// the middle of them.
    pub reader: fn(bool) -> Box<dyn SessionReader>,
    /// Whether a session goes on under another agent of the kind once its record is in that one's
    /// config directory (`agent_records::carry`); tried with real accounts.
    pub carries: bool,
}

/// Where an agent's session records are inside its config directory.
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

/// What a line of a session record says.
#[derive(Default)]
pub struct RecordLine<'a> {
    /// The folder the session ran in.
    pub cwd: Option<&'a str>,
    /// What the person said: a string, or a list of parts.
    pub said: Option<&'a Value>,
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

impl Goal {
    /// The state of the goal in session update `u`; `None` when it reports none.
    pub fn report<'a>(&self, u: &'a Value) -> Option<&'a Value> {
        if u["sessionUpdate"] != "session_info_update" {
            return None;
        }
        self.report.iter().try_fold(&u["_meta"], |v, k| v.get(k))
    }
}

/// What follows from a profile, the same for every kind.
impl Profile {
    /// The agent's name where the person reads it: the steward's session items and folders.
    pub fn name(&self) -> &'static str {
        self.runtime.name
    }

    /// Whether a member of this kind can lead a goal: Janus follows the lead through the agent's `/goal`.
    // @project-doc docs/domains/20261031-agents_and_employees.md#lead_capable
    pub fn can_lead(&self) -> bool {
        self.goal.is_some()
    }

    /// The variable that points it at its isolated config directory, for an agent that reads one.
    pub fn config_dir_var(&self) -> Option<&'static str> {
        match self.config_dir {
            ConfigDir::Var(var) => Some(var),
            ConfigDir::Flag(_) => None,
        }
    }

    /// Whether an agent that signs in by `auth` uses the one account its kind has on this Mac
    /// (`Account::Shared`).
    pub fn shares_account(&self, auth: AuthMethod) -> bool {
        self.account_login.as_ref().is_some_and(|l| match l.account {
            Account::Own(_) => false,
            Account::Shared { with, .. } => l.auth == auth || with.contains(&auth),
        })
    }

    /// The account login Janus drives for sign-in method `auth`.
    pub fn account_login(&self, auth: AuthMethod) -> Option<&AccountLogin> {
        self.account_login.as_ref().filter(|l| l.auth == auth)
    }

    /// Whether what its custom API needs is filled in: whether it is, and what to say. `has` tells
    /// whether a secret is saved.
    pub fn api_check(&self, agent: &crate::Agent, has: &dyn Fn(&str) -> bool) -> (bool, String) {
        let base_url = agent.base_url.as_deref().unwrap_or_default();
        match self.api_check {
            ApiCheck::Env => (true, zh!("由 {} 在试运行时验证环境变量", self.name())),
            ApiCheck::BaseUrlAndKey if base_url.is_empty() => (false, "没有填写 Base URL".into()),
            _ if !has("apiKey") => (false, "没有填写 API Key".into()),
            ApiCheck::BaseUrlAndKey => (true, "已保存 Base URL 和 API Key".into()),
            ApiCheck::Key => (true, "已保存 API Key".into()),
        }
    }

    /// Fails when `said`, all an agent said in a turn, is no reply but its notice that the account has
    /// to be verified (`account_notice`).
    pub fn answered(&self, said: &str) -> Result<()> {
        if self.account_notice.is_some_and(|is| is(said)) {
            bail!(zh!("{} 没有回复，只提示账号需要验证：{}", self.name(), said.trim()));
        }
        Ok(())
    }

    /// The one of its `opening_modes` a session opens in given the control values `chosen` for it. When they
    /// name none of them it is the kind's default, or none for a kind that lists modes: the session is then in
    /// one of those, and never in one that asks for less because nothing says so.
    pub fn opening_mode(&self, chosen: &Value) -> Option<&'static OpeningMode> {
        let named = |v: &str| self.opening_modes.iter().find(|m| m.value == v);
        let named_by_default = || named(self.default_mode).filter(|_| !self.lists_modes);
        chosen["mode"].as_str().and_then(named).or_else(named_by_default)
    }

    /// Whether a mode left open is another than any its sessions list: a mode chosen among the listed ones
    /// must then not be lost, or the session would run in one that asks for less.
    pub fn defaults_beside_listed(&self) -> bool {
        self.lists_modes && self.opening_modes.iter().any(|m| m.value == self.default_mode)
    }

    /// The settings a session starts with for permission mode `mode`.
    pub fn mode_settings(&self, mode: &str) -> &'static [(&'static str, &'static str)] {
        self.mode_settings.iter().find(|(m, _)| *m == mode).map_or(&[], |(_, s)| s)
    }

    /// Whether a session's opening goes to the agent when its process starts.
    pub fn opens_at_launch(&self) -> bool {
        self.launch_opening.is_some()
    }

    /// Whether the system layer goes into the agent's process when it starts (Codex's developer
    /// instructions, an opening at launch), so a session reopened with other instructions needs a
    /// new process.
    pub fn system_at_launch(&self) -> bool {
        self.instructions == InstructionChannel::Developer || self.opens_at_launch()
    }

    /// Whether a session reaches HTTP MCP servers, given what the agent declared in `initialize`.
    pub fn takes_http_mcp(&self, caps: &Value) -> bool {
        match self.http_mcp {
            HttpMcp::Declared => caps["mcpCapabilities"]["http"] == true,
            HttpMcp::Always => true,
        }
    }

    /// The folder in the home folder that is all this agent's (`.codex`, `.claude`, `.pi`): its
    /// config folder, or the one above it.
    pub fn home_folder(&self) -> &'static str {
        let dir = self.home.trim_start_matches("~/");
        dir.split('/').next().unwrap_or(dir)
    }

    /// Whether the steward can read this agent's session records.
    pub fn keeps_records(&self) -> bool {
        self.records.is_some()
    }

    /// Whether file `name` in this agent's records folder is a session's record.
    pub fn is_session_record(&self, name: &str) -> bool {
        name.ends_with(".jsonl") && self.records.as_ref().is_some_and(|r| name.starts_with(r.layout.prefix))
    }

    /// Where this agent's session records could be, from a folder the person picked: the records
    /// folder itself, inside the agent's config folder or a profile's, and inside its home folder
    /// when the config folder is below it (Pi's `~/.pi/agent`). Only those that exist.
    pub fn records_from(&self, picked: &Path) -> Vec<PathBuf> {
        let Some(records) = &self.records else { return vec![] };
        let name = records.layout.dir;
        let mut places = vec![picked.join(name)];
        let below_home = self.home.trim_start_matches("~/").split_once('/').map(|(_, sub)| sub);
        if let Some(sub) = below_home {
            places.push(picked.at(sub).join(name));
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
        let Some(yearly) = self.records.as_ref().map(|r| r.layout.by_year) else { return Fit::No };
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

    /// The variables a session gets on top of the isolation: the fixed ones, its custom API's key
    /// and what its driver adds for the sign-in (`secret` reads one of its saved secrets).
    pub fn launch_env(&self, agent: &crate::Agent, secret: &dyn Fn(&str) -> String) -> Vec<(&'static str, String)> {
        let mut env: Vec<(&'static str, String)> = self.fixed_env.iter().map(|(k, v)| (*k, v.to_string())).collect();
        if let (AuthMethod::Apikey, Some(var)) = (agent.auth, self.api_key_var) {
            env.push((var, secret("apiKey")));
        }
        env.extend(self.driver.sign_in_env(agent, secret));
        env
    }
}
