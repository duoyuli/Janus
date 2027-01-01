//! Agents: the stored record, saving and deleting them, their isolated homes and
//! secrets, the sandboxed command and environment a session of one runs with, their runtimes, and
//! what their sessions used and cost (`usage`). The service holds one `Agents`, which keeps this
//! part's state and waits; the parts above reach the agents through it.

pub mod agent_records;
pub mod api;
pub mod catalog;
pub mod computer_use;
pub mod env_text;
pub mod environment;
pub mod feedback;
pub(crate) mod host_env;
pub mod kinds;
pub mod local_config;
pub mod login;
pub mod plan_mode;
pub mod quota;
pub mod runtimes;
pub mod sandbox;
pub mod session_options;
pub mod session_records;
pub mod shape;
pub mod sign_in;
pub mod testkit;
pub mod usage;

use crate::catalog::parse_env;
use crate::catalog::{FieldKey, FieldType};
use crate::environment::write_secrets;
use crate::environment::{is_api_key, private_env_value, protect_env, read_secrets};
use crate::kinds::{Account, AgentKind};
use crate::local_config::Before;
use crate::local_config::Imported;
use crate::local_config::forget_import;
use crate::local_config::import_files;
use crate::local_config::import_local;
use crate::local_config::local_source;
use crate::session_options::mark_defaults;
use anyhow::Context;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use janus_base::lang::Lang;
use janus_base::paths::Written;
use janus_base::process::Start;
use janus_base::util::check_id;
use janus_base::util::expand_home;
use janus_base::util::now_ms;
use janus_kernel::Kernel;
use janus_kernel::told::Happened;
use janus_store::ConfigKind;
use janus_store::Setting;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

/// How the agents part is set up, built by the composition root from the settings.
pub struct AgentsConfig {
    /// How long after start the runtimes are first checked for a newer version
    /// (`runtimes::FIRST_CHECK_AFTER`).
    pub runtime_check_after: std::time::Duration,
    /// Where the program that operates this computer comes from (`computer_use`).
    pub computer_use: computer_use::Source,
    /// macOS's program for the keychain (`security`), which removes what an agent's sign-in left there.
    pub security: String,
}

/// The agents part, as the service holds it: the kernel it stands on, its waits, and its state
/// in types of its own, whose insides only this part reaches.
pub struct Agents {
    pub k: Arc<Kernel>,
    pub cfg: AgentsConfig,
    /// What each runtime's install or update is doing, and the newest versions known (`runtimes`).
    pub(crate) runtime_state: runtimes::RuntimeState,
    /// Getting the program that operates this computer, and how it went in sessions (`computer_use`).
    pub(crate) computer_use: computer_use::State,
    /// One mirror of the person's home into a sandbox at a time (`host_env`).
    pub(crate) host_mirror: host_env::HostMirror,
    /// One agent saved at a time (`save_agent`).
    pub(crate) agent_saves: AgentSaves,
    /// The account logins under way (`login`).
    pub logins: login::Logins,
    /// Which account each agent is on, for what it reports of its quota (`quota::account`).
    pub(crate) accounts: quota::account::Accounts,
    /// The model prices in use (`usage::prices`).
    pub(crate) prices: usage::prices::PriceBook,
}

impl Agents {
    /// The agents part over `k`, nothing in progress.
    pub fn new(k: Arc<Kernel>, cfg: AgentsConfig) -> Arc<Agents> {
        Arc::new(Agents {
            k,
            cfg,
            runtime_state: Default::default(),
            computer_use: Default::default(),
            host_mirror: Default::default(),
            agent_saves: Default::default(),
            logins: Default::default(),
            accounts: Default::default(),
            prices: Default::default(),
        })
    }
}

janus_base::wire_enum! {
    /// How an agent signs in to its model: the ids of the catalog's sign-in methods (`kinds`).
    /// Copying this machine's setup, an account signed in to in the browser (Codex's is ChatGPT's), a
    /// Claude subscription's OAuth token, or a custom API (an address and a key for Codex and Pi,
    /// environment lines for Claude Code and OpenCode).
    pub enum AuthMethod {
        Import = "import",
        Chatgpt = "chatgpt",
        Account = "account",
        Oauth = "oauth",
        Apikey = "apikey",
    }
}

janus_base::wire_enum! {
    /// The wire format of Pi's custom API (`api`): which of Pi's API implementations talks to the
    /// endpoint, and where its model list is (`janus-pi-gateway.mjs`).
    pub enum ModelApi {
        OpenaiCompletions = "openai-completions",
        AnthropicMessages = "anthropic-messages",
        OpenaiResponses = "openai-responses",
    }
}

janus_base::wire_enum! {
    /// The stored `status` of an agent's check; `AgentCheck` is what it reads as.
    enum CheckStatus {
        Unchecked = "unchecked",
        Checking = "checking",
        Ok = "ok",
        /// Passed a check whose findings an older Janus read (data version 112): it works as
        /// passed and is checked again in the background on start (`check_outdated_agents`).
        Outdated = "outdated",
        Error = "error",
    }
}

janus_base::wire_enum! {
    /// Where an agent stands for the person, in the order they clear it: signing in, then the
    /// check of its configuration (`AgentCheck`). The agent's card shows it as one pill.
    pub enum AgentPhase {
        LoggingIn = "logging_in",
        LoggedOut = "logged_out",
        Unchecked = "unchecked",
        Checking = "checking",
        Ok = "ok",
        Error = "error",
    }
}

impl AgentPhase {
    /// The agent card's status pill.
    pub fn pill(self, l: Lang) -> janus_base::pill::Pill {
        use janus_base::pill::Tone;
        let (zh, en, tone) = match self {
            AgentPhase::LoggingIn => ("等待登录", "Waiting for sign-in", Tone::Amber),
            AgentPhase::LoggedOut => ("未登录", "Signed out", Tone::Amber),
            AgentPhase::Unchecked => ("未检查", "Not checked", Tone::Gray),
            AgentPhase::Checking => ("检查中…", "Checking…", Tone::Blue),
            AgentPhase::Ok => ("可用", "Ready", Tone::Green),
            AgentPhase::Error => ("失败", "Failed", Tone::Red),
        };
        janus_base::pill::Pill { text: l.pick(zh, en).into(), tone }
    }

    /// What keeps an agent from being used, read after its name (「Codex」还没检查过); `None` once
    /// it can be.
    pub fn lacks(self, l: Lang) -> Option<&'static str> {
        let (zh, en) = match self {
            AgentPhase::LoggingIn => ("正在等待登录", "is waiting for sign-in"),
            AgentPhase::LoggedOut => ("还没登录", "isn't signed in"),
            AgentPhase::Unchecked => ("还没检查过", "hasn't been checked yet"),
            AgentPhase::Checking => ("正在检查", "is being checked"),
            AgentPhase::Error => ("还没通过检查", "hasn't passed its check"),
            AgentPhase::Ok => return None,
        };
        Some(l.pick(zh, en))
    }
}

/// Where an agent's configuration check is. Stored as the agent's `status` (with
/// `checkStartedAt`, `error` and `errorLog`), read and written only through `Agent::check`
/// and `set_check`, so a check never reads as running without its start or as failed without its
/// reason, and a passing check leaves no old error behind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentCheck {
    Unchecked,
    Checking { started: i64 },
    Ok,
    Error { error: String, log: String },
}

janus_base::wire_enum! {
    /// Where an account login is: stored as the agent's `login.state`, with when it changed. One a
    /// restart cut off reads as `Failed`, and the next login starts afresh.
    pub enum LoginState {
        Running = "running",
        Done = "done",
        Failed = "failed",
        /// Not finished in the browser within `login::LOGIN_WAIT`.
        Timeout = "timeout",
        /// Stopped by the person.
        Cancelled = "cancelled",
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Login {
    state: LoginState,
    at: i64,
    /// Why it failed, in Janus's words: nothing the login program printed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// One step of a check as it is recorded: its name (`运行组件`, `启动命令`, `凭据`, `启动 Agent`,
/// `打开会话`, `试运行`; a record left by an older Janus may name a step it no longer takes),
/// whether it passed (`None` while it runs) and what it found.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CheckStep {
    pub step: String,
    pub ok: Option<bool>,
    pub detail: String,
}

/// An agent, as stored (`configs` kind `agent`). Its secrets (an API key, a
/// token, private environment values) are in its secrets file (`Layout::agent_secrets`), never
/// here; a private variable is here by name only.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    pub id: String,
    /// What it runs on, which is also its kind in the catalog (`kinds`); it never changes.
    pub kind: AgentKind,
    pub name: String,
    pub auth: AuthMethod,
    /// The path of its command (`codex`, `claude`) the person chose; empty for the one its runtime
    /// bundles (`configured_command`).
    pub command_path: String,
    /// Standing instructions for every session on it.
    pub prompt: String,
    pub created_at: i64,
    status: CheckStatus,
    /// The reason and the log tail of a failed check; null otherwise.
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_log: Option<String>,
    /// The plain fields of the sign-in methods (the catalog's `fields` that are not `secret`):
    /// where "复制本机配置" copies from, and the custom API's endpoint (Codex, Pi), with Pi's wire
    /// format and default model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api: Option<ModelApi>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Its own environment variables; `None` for a private value, kept in its secrets file
    /// (`environment::protect_env`).
    pub env: BTreeMap<String, Option<String>>,
    /// The names of the credential variables "复制本机配置" found in the person's shell; their
    /// values are secrets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported_env: Option<Vec<String>>,
    /// When the latest check started; kept after it ends, to tell its late writes apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    check_started_at: Option<i64>,
    /// The latest check's steps so far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<Vec<CheckStep>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<i64>,
    /// What the agent said it is in the last passing check's ACP handshake.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_info: Option<Value>,
    /// The session options the last passing check read (`session_options`): what employees choose from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Value>,
    /// The last passing check's reply to its trial prompt, clipped and redacted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    login: Option<Login>,
    /// The Agent its members run on once its quota is out, without asking the person; empty: ask
    /// them (`quota`).
    pub stand_in: String,
    /// When it was found out of quota, until it answers again or the person says it is back
    /// (`quota`). Until when, if the Agent said so, is with its report (`quota::account::Refused`).
    pub out_of_quota_at: Option<i64>,
    /// When a session on it was refused for its sign-in, until it answers again, a check passes or it
    /// is signed in anew (`sign_in`): its credentials are still there, but no good any more.
    pub signed_out_at: Option<i64>,
    /// Janus started the latest check itself, after an upgrade (`check_outdated_agents`): nobody
    /// was there to see how it ended.
    pub checked_by_janus: bool,
}

impl Setting for Agent {
    const KIND: ConfigKind = ConfigKind::Agent;
    fn id(&self) -> &str {
        &self.id
    }
}

impl Agent {
    /// An agent just saved: not checked yet, nothing found about it.
    fn new(id: String, kind: AgentKind, name: String, auth: AuthMethod, created_at: i64) -> Agent {
        Agent {
            id,
            kind,
            name,
            auth,
            command_path: String::new(),
            prompt: String::new(),
            created_at,
            status: CheckStatus::Unchecked,
            error: None,
            error_log: None,
            source: None,
            base_url: None,
            api: None,
            model: None,
            env: BTreeMap::new(),
            imported_env: None,
            check_started_at: None,
            check: None,
            checked_at: None,
            elapsed_ms: None,
            agent_info: None,
            options: None,
            reply: None,
            login: None,
            stand_in: String::new(),
            out_of_quota_at: None,
            signed_out_at: None,
            checked_by_janus: false,
        }
    }

    pub fn check_state(&self) -> AgentCheck {
        match self.status {
            CheckStatus::Unchecked => AgentCheck::Unchecked,
            CheckStatus::Checking => AgentCheck::Checking { started: self.check_started_at.unwrap_or_default() },
            CheckStatus::Ok | CheckStatus::Outdated => AgentCheck::Ok,
            CheckStatus::Error => AgentCheck::Error {
                error: self.error.clone().unwrap_or_default(),
                log: self.error_log.clone().unwrap_or_default(),
            },
        }
    }

    pub fn set_check(&mut self, to: AgentCheck) {
        let to_ok = to == AgentCheck::Ok;
        self.status = match to {
            AgentCheck::Unchecked => CheckStatus::Unchecked,
            AgentCheck::Checking { .. } => CheckStatus::Checking,
            AgentCheck::Ok => CheckStatus::Ok,
            AgentCheck::Error { .. } => CheckStatus::Error,
        };
        (self.error, self.error_log) = match &to {
            AgentCheck::Error { error, log } => (Some(error.clone()), Some(log.clone())),
            _ => (None, None),
        };
        // The start of the latest check stays after it ends: a late write from an older check, which
        // started at another time, is told apart by it (`Check::owns`).
        if let AgentCheck::Checking { started } = to {
            self.check_started_at = Some(started);
        }
        // A check passes on the Agent's reply to its trial prompt.
        if to_ok && self.out_of_quota_at < self.check_started_at {
            self.out_of_quota_at = None;
        }
        if to_ok && self.signed_out_at < self.check_started_at {
            self.signed_out_at = None;
        }
    }

    /// Whether it passed a check an older Janus made, to be checked again (`CheckStatus::Outdated`).
    pub fn outdated(&self) -> bool {
        self.status == CheckStatus::Outdated
    }

    /// When the latest check started, if one ever did.
    pub fn check_started_at(&self) -> Option<i64> {
        self.check_started_at
    }

    /// Where its account login is; `None` before any.
    pub fn login_state(&self) -> Option<LoginState> {
        self.login.as_ref().map(|l| l.state)
    }

    /// A login that started at `started` is under way.
    pub fn login_started(&mut self, started: i64) {
        self.login = Some(Login { state: LoginState::Running, at: started, error: None });
    }

    /// Its login is over, `error` saying why when it failed.
    pub fn login_over(&mut self, to: LoginState, error: Option<String>) {
        if to == LoginState::Done {
            self.signed_out_at = None;
        }
        self.login = Some(Login { state: to, at: now_ms(), error });
    }

    /// How Janus drives this agent's account login itself, if it does (`Profile::account_login`).
    pub fn account_login(&self) -> Option<&'static kinds::AccountLogin> {
        self.kind.profile().account_login(self.auth)
    }

    /// One value for the UI to switch on, instead of combining `status` with `login` and
    /// `loggedIn` (whether the account's credentials are in its home). The order is the order a
    /// person has to clear them: log in, then test the configuration.
    pub fn phase(&self, logged_in: bool) -> AgentPhase {
        if self.login_state() == Some(LoginState::Running) {
            AgentPhase::LoggingIn
        } else if self.account_login().is_some() && !logged_in {
            AgentPhase::LoggedOut
        } else {
            match self.status {
                CheckStatus::Unchecked => AgentPhase::Unchecked,
                CheckStatus::Checking => AgentPhase::Checking,
                CheckStatus::Ok | CheckStatus::Outdated => AgentPhase::Ok,
                CheckStatus::Error => AgentPhase::Error,
            }
        }
    }

    /// The session controls the agent declared in its last passing check; none before one.
    pub fn controls(&self) -> &[Value] {
        self.options.as_ref().and_then(|o| o["controls"].as_array()).map(Vec::as_slice).unwrap_or_default()
    }

    /// The path of its command the person chose for this agent, if any. The built-in runtimes ship
    /// their own CLI, so an empty value means "use the bundled one" rather than "look on PATH".
    /// `~` in it is the `person`'s home.
    pub fn configured_command(&self, person: &Path) -> Option<String> {
        let path = self.command_path.trim();
        (!path.is_empty()).then(|| expand_home(path, person).written())
    }

    /// Set a plain field of its sign-in method (`kinds`, a field that is not `secret`).
    fn set_field(&mut self, key: FieldKey, value: &str) -> Result<()> {
        let slot = match key {
            FieldKey::Source => &mut self.source,
            FieldKey::BaseUrl => &mut self.base_url,
            FieldKey::Model => &mut self.model,
            FieldKey::Api => {
                self.api = Some(ModelApi::parse(value).with_context(|| format!("不认识的接口格式：{value}"))?);
                return Ok(());
            }
            FieldKey::ApiKey | FieldKey::Token => bail!("{key} 是凭据，不存在 Agent 的记录里"),
        };
        *slot = Some(value.to_string());
        Ok(())
    }
}

/// `Agents::logged_in`, for what reads the Agents over the kernel alone.
fn logged_in(k: &Kernel, c: &Agent) -> Option<bool> {
    c.account_login().map(|login| match login.account {
        Account::Own(signed_in) => signed_in(&k.cfg.layout.agent_config(&c.id)),
        Account::Shared { .. } => mac_signed_in(k, c.kind),
    })
}

/// Whether the one account agents of `kind` have on this Mac (`Account::Shared`) is signed in: by the
/// person's own agent, or through Janus.
fn mac_signed_in(k: &Kernel, kind: AgentKind) -> bool {
    match kind.profile().account_login.as_ref().map(|l| &l.account) {
        Some(Account::Shared { marker, .. }) => {
            k.cfg.host_home.join(marker).is_file() || k.cfg.layout.shared_sign_in(kind.as_str()).is_file()
        }
        Some(Account::Own(_)) | None => false,
    }
}

/// Saving or changing an agent, one at a time: a new agent's id is chosen and written before the next save
/// looks for a free one (`Agents::save_agent`), and a save and a sign-in that starts or ends never write
/// over each other's half of the record (`Agents::one_at_a_time`).
#[derive(Default)]
pub(crate) struct AgentSaves(std::sync::Mutex<()>);

/// An agent as the editor sends it (`POST /api/setup/agents`): what the person sets,
/// including the secrets of its sign-in method, which are stored apart. The editor may send the
/// whole agent it is editing; what is not here is ignored. The `janus` command reads the
/// agent it changes into one and sends it back (`janus agent set`).
#[derive(Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentInput {
    /// The agent being edited; empty for a new one.
    pub id: String,
    /// The id the person chose for a new agent; empty to make one up from its kind and name.
    pub new_id: String,
    pub kind: String,
    pub name: String,
    /// A sign-in method of the kind; another value takes the kind's first.
    pub auth: String,
    pub command_path: String,
    pub prompt: String,
    /// The environment as the editor's text (`parse_env`).
    pub env_text: String,
    pub source: String,
    pub base_url: String,
    pub api: String,
    pub model: String,
    pub api_key: String,
    pub token: String,
    /// The Agent to use once this one's quota is out, empty to ask; none keeps what is set.
    pub stand_in: Option<String>,
}

impl AgentInput {
    /// The value the person gave a field of the sign-in method (`kinds`).
    fn field(&self, key: FieldKey) -> &str {
        match key {
            FieldKey::Source => &self.source,
            FieldKey::BaseUrl => &self.base_url,
            FieldKey::Api => &self.api,
            FieldKey::Model => &self.model,
            FieldKey::ApiKey => &self.api_key,
            FieldKey::Token => &self.token,
        }
        .trim()
    }

    /// Give a field of the sign-in method a value.
    pub fn set(&mut self, key: FieldKey, value: String) {
        *match key {
            FieldKey::Source => &mut self.source,
            FieldKey::BaseUrl => &mut self.base_url,
            FieldKey::Api => &mut self.api,
            FieldKey::Model => &mut self.model,
            FieldKey::ApiKey => &mut self.api_key,
            FieldKey::Token => &mut self.token,
        } = value;
    }
}

/// An agent as the setup screens see it: the record with what is found beside it, never a
/// secret value.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentView {
    #[serde(flatten)]
    pub agent: Agent,
    /// The names of what its secrets file holds.
    secrets_set: Vec<String>,
    /// Its configuration directory.
    home: PathBuf,
    /// For an account login, whether the account's credentials are in its home.
    #[serde(skip_serializing_if = "Option::is_none")]
    logged_in: Option<bool>,
    /// The maker's page to sign in on, while its login is under way (`login::sign_in_page`).
    #[serde(skip_serializing_if = "Option::is_none")]
    login_link: Option<String>,
    pub phase: AgentPhase,
    /// How it stands with operating this Mac, which the setup puts in words
    /// (`computer_use::view::line`); none for a kind that cannot.
    #[serde(skip)]
    pub computer_use: Option<computer_use::Standing>,
    /// What it reported of its account's quota, which the setup puts in words (`quota::view::shown`).
    #[serde(skip)]
    pub quota: Option<quota::account::Standing>,
    /// Its session options with each control's `default` (`mark_defaults`) and the effort each
    /// model offers (`effortFor`, by model, the default model's under ""; once checked). Always
    /// there: before the first passing check its `controls` is null, which the summary reads as
    /// not loaded.
    pub options: Value,
}

impl Agents {
    /// What Janus keeps for one agent (`Layout::agent`): its configuration directory and HOME.
    pub(crate) fn agent_dir(&self, id: &str) -> PathBuf {
        self.k.cfg.layout.agent(id)
    }

    /// The agent's configuration directory (`CODEX_HOME`, `CLAUDE_CONFIG_DIR`).
    pub fn agent_config(&self, id: &str) -> PathBuf {
        self.k.cfg.layout.agent_config(id)
    }

    /// For an account login, whether the account's credentials are in its home; `None` for an
    /// agent that does not log in through Janus.
    pub fn logged_in(&self, c: &Agent) -> Option<bool> {
        logged_in(&self.k, c)
    }

    /// Whether the one account agents of `kind` have on this Mac is signed in; false for a kind whose
    /// agents each have their own.
    pub fn mac_signed_in(&self, kind: AgentKind) -> bool {
        mac_signed_in(&self.k, kind)
    }

    /// Held while an agent's record is read, changed and written back, so nothing else writes it meanwhile.
    pub fn one_at_a_time(&self) -> std::sync::MutexGuard<'_, ()> {
        self.agent_saves.0.lock().unwrap()
    }

    /// Agent `id` signed this Mac in to the account its kind shares: put it on record, and give the
    /// other agents on that account, to be checked again. They are someone else from now on: their
    /// quota, a check under way and how their own last sign-in ended say nothing any more. Called
    /// under `one_at_a_time`.
    pub fn signed_mac_in(&self, id: &str, kind: AgentKind) -> Result<Vec<String>> {
        let record = self.k.cfg.layout.shared_sign_in(kind.as_str());
        std::fs::create_dir_all(record.parent().context("no folder")?)?;
        std::fs::write(&record, b"")?;
        let others = self.k.db.list::<Agent>()?.into_iter();
        let mut ids = vec![];
        for mut other in others.filter(|a| a.kind == kind && a.id != id && kind.profile().shares_account(a.auth)) {
            self.forget_quota(&other.id)?;
            other.login = None;
            other.set_check(AgentCheck::Unchecked);
            self.put_agent(&other)?;
            ids.push(other.id);
        }
        Ok(ids)
    }

    /// `text` without what agent `id` signs in with, and without what looks like a key of any other: one
    /// copied from this Mac is in the agent's own files.
    pub fn redact(&self, id: &str, text: &str) -> String {
        let mut out = text.to_string();
        let Ok(secrets) = read_secrets(&self.k.cfg.layout.agent_secrets(id)) else { return "<secret>".into() };
        let mut values: Vec<_> = secrets
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
            .flat_map(|v| {
                v.as_str()
                    .into_iter()
                    .chain(v.as_object().into_iter().flat_map(|m| m.values().filter_map(Value::as_str)))
            })
            .filter(|s| !s.is_empty())
            .collect();
        values.sort_unstable_by_key(|v| std::cmp::Reverse(v.len()));
        for value in values {
            out = out.replace(value, "<secret>");
        }
        feedback::tokens(&out)
    }

    /// Remove what any agent kept of these sessions in its configuration directory
    /// (`agent_records::forget`): a session that moved to another account left its record with the
    /// one before too.
    pub fn forget_sessions(&self, sessions: &std::collections::HashSet<String>) -> Result<()> {
        for agent in self.k.db.list::<Agent>()? {
            crate::agent_records::forget(&self.agent_config(&agent.id), sessions);
        }
        Ok(())
    }

    /// Remove the empty folders any agent kept for sessions that worked in `dir`, a directory in Janus
    /// home that is going (`agent_records::forget_dir`).
    pub fn forget_dir(&self, dir: &std::path::Path) -> Result<()> {
        for agent in self.k.db.list::<Agent>()? {
            crate::agent_records::forget_dir(&self.agent_config(&agent.id), self.k.cfg.layout.home(), dir);
        }
        Ok(())
    }

    /// Before anything runs: remove what agents still keep of sessions that are over, because Janus
    /// stopped before it could or was too old to: those of configuration checks, and the empty folders
    /// of directories in `work/`.
    pub fn clear_leftovers(&self) -> Result<()> {
        let layout = &self.k.cfg.layout;
        for agent in self.k.db.list::<Agent>()? {
            let config = self.agent_config(&agent.id);
            crate::agent_records::forget_checks(&config, layout.home(), &layout.agent_check(&agent.id));
            crate::agent_records::forget_dir(&config, layout.home(), &layout.work());
        }
        Ok(())
    }

    /// Every variable of the agent's environment with its value, private ones read from its secrets
    /// file, for the editor to show and edit (`GET /api/agents/{id}/env`, local app only).
    /// Everywhere else a private value is only its name.
    pub fn agent_env(&self, id: &str) -> Result<Value> {
        let c = self.agent(id)?;
        let secrets = read_secrets(&self.k.cfg.layout.agent_secrets(id))?;
        let env: BTreeMap<&String, &str> = c
            .env
            .iter()
            .map(|(k, v)| (k, v.as_deref().or_else(|| private_env_value(c.kind, &secrets, k)).unwrap_or_default()))
            .collect();
        Ok(json!({ "env": env }))
    }

    pub fn agent(&self, id: &str) -> Result<Agent> {
        self.k.db.get::<Agent>(id)?.ok_or_else(|| anyhow!("Agent {id} 不存在"))
    }

    /// Agents as the UI sees them (`AgentView`): the record plus derived state, never
    /// secret values.
    pub fn agents(&self) -> Result<Vec<AgentView>> {
        let mut out = vec![];
        let clock = self.k.clock();
        for mut agent in self.k.db.list::<Agent>()? {
            let id = agent.id.clone();
            let secrets = read_secrets(&self.k.cfg.layout.agent_secrets(&id))?;
            let home = self.agent_config(&id);
            let logged_in = self.logged_in(&agent);
            let mut options = agent.options.take().unwrap_or_default();
            mark_defaults(&mut options, agent.kind);
            if !options["controls"].is_null() {
                options["effortFor"] = crate::session_options::efforts_for(&options);
            }
            out.push(AgentView {
                secrets_set: secrets.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default(),
                home,
                phase: agent.phase(logged_in == Some(true)),
                computer_use: self.computer_use_standing(&agent),
                quota: self.k.db.get::<quota::account::AgentQuota>(&id)?.map(|quota| quota::account::Standing {
                    quota,
                    clock: janus_base::text::Clock { now: clock.now, zone: clock.zone.clone() },
                }),
                logged_in,
                login_link: self.logins.link(&id),
                options,
                agent,
            });
        }
        Ok(out)
    }

    /// Save an agent from its editor: one whose `id` names an agent edits it; any other is new, its
    /// id checked free and written while no other save can take the same one.
    pub fn save_agent(&self, input: &AgentInput) -> Result<Agent> {
        let _one_at_a_time = self.one_at_a_time();
        let kind =
            AgentKind::parse(input.kind.trim()).ok_or_else(|| anyhow!("不支持的 Agent 类型：{}", input.kind.trim()))?;
        let desc = &kind.profile().catalog;
        let auth_desc = desc.auth(input.auth.trim());
        let auth = auth_desc.id;
        // Editing keeps its id. A new agent gets the id asked for (`newId`, or an `id` no agent has)
        // if no agent or folder goes by it, else a readable one that also names its folder.
        let editing =
            !input.id.trim().is_empty() && self.k.db.get_config(ConfigKind::Agent, input.id.trim())?.is_some();
        let id = match (editing, input.id.trim(), input.new_id.trim()) {
            (true, id, _) => id.to_string(),
            (false, "", "") => self.suggest_agent_id(kind.as_str(), input.name.trim())?,
            (false, id, new) => {
                let wanted = if id.is_empty() { new } else { id };
                check_id(wanted)?;
                if self.agent_id_taken(wanted)? {
                    bail!("ID「{wanted}」已被占用，换一个");
                }
                wanted.to_string()
            }
        };
        let prev = self.k.db.get::<Agent>(&id)?;
        if let Some(p) = &prev
            && p.kind != kind
        {
            bail!("不能修改已有 Agent 的类型");
        }
        let name = match input.name.trim() {
            "" => desc.name.to_string(),
            n => n.to_string(),
        };
        let dir = self.agent_dir(&id);
        let secrets_file = self.k.cfg.layout.agent_secrets(&id);
        let mut secrets = read_secrets(&secrets_file)?;
        let mut env = parse_env(&input.env_text, |name| private_env_value(kind, &secrets, name))?;
        // A sign-in method's API key and this line would share one place (`is_api_key`).
        let api_key_field = auth_desc.fields.iter().any(|f| f.key == FieldKey::ApiKey);
        if api_key_field && env.keys().any(|name| is_api_key(kind, name)) {
            bail!("自定义 API 已经有 API Key，环境变量里不要再写 ANTHROPIC_API_KEY");
        }
        // A saved agent is checked again before it runs (`start_check`).
        let created = prev.as_ref().map_or_else(now_ms, |p| p.created_at);
        let mut config = Agent::new(id.clone(), kind, name, auth, created);
        // A login under way goes on when it is still how the agent signs in.
        if let Some(p) = prev.as_ref().filter(|p| p.auth == auth && self.logins.running(&id)) {
            config.login = p.login.clone();
        }
        if let Some(p) = &prev {
            (config.stand_in, config.out_of_quota_at) = (p.stand_in.clone(), p.out_of_quota_at);
        }
        if let Some(to) = &input.stand_in {
            config.stand_in = self.checked_stand_in(&id, to)?;
        }
        config.command_path = input.command_path.trim().to_string();
        config.prompt = input.prompt.trim().to_string();

        // Plain fields are stored as config; secret fields go to the agent's own directory.
        for f in auth_desc.fields {
            let (key, value) = (f.key.as_str(), input.field(f.key));
            if f.ty == FieldType::Secret {
                if !value.is_empty() {
                    secrets[key] = json!(value);
                }
                if f.required && secrets[key].as_str().unwrap_or("").is_empty() {
                    bail!("请填写 {}", f.label);
                }
            } else {
                if f.required && value.is_empty() {
                    bail!("请填写 {}", f.label);
                }
                config.set_field(f.key, value)?;
            }
        }
        // Drop secrets the chosen auth method does not use, so switching methods leaves nothing behind.
        if let Some(map) = secrets.as_object_mut() {
            map.retain(|k, _| auth_desc.fields.iter().any(|f| f.key.as_str() == k && f.ty == FieldType::Secret));
        }

        protect_env(kind, &mut env, &mut secrets);
        config.env = env;
        let left = prev.as_ref().filter(|p| p.auth != auth);
        let home = self.agent_config(&id);
        std::fs::create_dir_all(&home)?;
        janus_base::sys::owner_only(&dir)?;
        let mut changes = import_files(kind, &home);
        if auth == AuthMethod::Import {
            // A setup copied brings its sign-in along, over the one the agent has.
            let src = self.setup_source(&config);
            let plan = kind.driver().import_plan(&src, &self.k.cfg.host_home);
            changes.extend(plan.into_iter().map(|(file, _)| home.join(file)));
        }
        changes.push(secrets_file.clone());
        let before = Before::of(changes)?;
        let mut save = || -> Result<Vec<String>> {
            // A copied setup goes: an endpoint, key or model of it would be used in place of the new way. Not
            // where that is the account the setup uses too.
            let same_account = matches!(
                config.account_login(),
                Some(kinds::AccountLogin { account: Account::Shared { with, .. }, .. }) if with.contains(&AuthMethod::Import)
            );
            if left.is_some_and(|p| p.auth == AuthMethod::Import) && !same_account {
                forget_import(kind, &home)?;
            }
            let mut copied = vec![];
            if let Some((files, env)) = self.prepare_home(&config, &home)? {
                config.imported_env = Some(env.keys().cloned().collect());
                secrets["importedEnv"] = Value::Object(env);
                copied = files;
            }
            write_secrets(&secrets_file, &secrets)?;
            // It may sign in as someone else now; its check, which comes next, reports anew.
            self.forget_quota(&id)?;
            self.put_agent(&config)?;
            Ok(copied)
        };
        let copied = match save() {
            Ok(copied) => copied,
            Err(err) => {
                before.put_back()?;
                return Err(err);
            }
        };
        // It is saved: only now may the way it signed in before go. A copied sign-in goes on being used by an
        // agent that signs in to that account now.
        if let Some(p) = left {
            self.logins.stop(&id);
            if config.account_login().is_none() {
                self.forget_login(p, &copied);
            }
        }
        Ok(config)
    }

    /// Remove the account sign-in `agent` has, its own or one copied with its setup
    /// (`AccountLogin::keeps`): it signs in another way now, or is deleted. The files `copied` into its
    /// config directory since are its new way. An item of the keychain that is not there is none to remove;
    /// one that could not be removed is said in the log, by name.
    fn forget_login(&self, agent: &Agent, copied: &[String]) {
        let login = agent.kind.profile().account_login.as_ref();
        let Some(login) = login.filter(|l| [l.auth, AuthMethod::Import].contains(&agent.auth)) else { return };
        let config = self.agent_config(&agent.id);
        let kept = (login.keeps)(&config);
        for file in kept.files.into_iter().filter(|f| copied.iter().all(|c| *f != config.join(c))) {
            janus_base::layout::remove(&file);
        }
        for item in kept.keychain.into_iter().filter(|_| self.k.cfg.features.keychain) {
            let done = std::process::Command::new(&self.cfg.security)
                .args(["delete-generic-password", "-s", &item])
                .start_output();
            // 44: no such item.
            if !done.as_ref().is_ok_and(|out| out.status.success() || out.status.code() == Some(44)) {
                janus_base::config::log(format!("agent {}: keychain item {item} was not removed", agent.id));
            }
        }
    }

    /// The program that signed `agent` in, as its record was then, is gone only now: whether the agent still
    /// signs in that way. If not, it was saved or deleted meanwhile, and what the program left after that
    /// is removed as well. Called under `one_at_a_time`.
    pub fn still_signs_in(&self, agent: &Agent) -> Result<bool> {
        let now = self.k.db.get::<Agent>(&agent.id)?;
        let still = now.as_ref().is_some_and(|a| a.auth == agent.auth && a.created_at == agent.created_at);
        if !still && !self.logins.running(&agent.id) {
            // Whatever it copied from this Mac has names of its own among these files, and is its new way.
            let copied = now.filter(|a| a.auth == AuthMethod::Import).map(|a| {
                let config = self.agent_config(&a.id);
                a.kind.driver().import_plan(&config, &self.k.cfg.host_home).into_iter().map(|(f, _)| f).collect()
            });
            self.forget_login(agent, &copied.unwrap_or_else(Vec::new));
        }
        Ok(still)
    }

    /// Write an agent's record and tell the app it changed: a check or a login moves on in
    /// the background, and the app reads the agent again when it hears.
    pub fn put_agent(&self, c: &Agent) -> Result<()> {
        self.k.db.put(c, now_ms())?;
        let _ = self.k.changes.send(janus_kernel::Change::Agents(c.id.clone()));
        Ok(())
    }

    /// The folder agent `c` copies its setup from.
    fn setup_source(&self, c: &Agent) -> PathBuf {
        local_source(c.kind, c.source.as_deref().unwrap_or_default(), &self.k.cfg.host_home)
    }

    /// "复制本机配置": copy the agent's own setup into its isolated home. Returns the files copied, and the
    /// credential variables found in the person's shell, which are stored as secrets.
    pub(crate) fn prepare_home(&self, c: &Agent, home: &Path) -> Result<Option<Imported>> {
        if c.auth != AuthMethod::Import {
            return Ok(None);
        }
        let src = self.setup_source(c);
        let (copied, env) = import_local(c.kind, &src, home, &self.k.cfg.host_home)?;
        if copied.is_empty() && env.is_empty() {
            bail!("在 {} 和你的 shell 环境中都没有找到可以复制的配置", src.display());
        }
        Ok(Some((copied, env)))
    }

    /// Whether an agent has `id`, or a folder already goes by it.
    // Taken and written under `agent_saves`: two new agents never get one id.
    fn agent_id_taken(&self, id: &str) -> Result<bool> {
        Ok(self.k.db.get_config(ConfigKind::Agent, id)?.is_some() || self.agent_dir(id).exists())
    }

    /// `codex`, then `codex-magpie` (from the name) or `codex-2`: short, readable, unique.
    pub fn suggest_agent_id(&self, kind: &str, name: &str) -> Result<String> {
        let taken = |id: &str| self.agent_id_taken(id);
        let base = janus_base::text::slug(kind, 32).unwrap_or_else(|| "agent".into());
        if !taken(&base)? {
            return Ok(base);
        }
        if let Some(n) = janus_base::text::slug(name, 32).filter(|n| n != &base) {
            let id = if n.starts_with(&base) { n } else { format!("{base}-{n}") };
            if check_id(&id).is_ok() && !taken(&id)? {
                return Ok(id);
            }
        }
        (2..1000).map(|i| format!("{base}-{i}")).find(|id| !taken(id).unwrap_or(true)).context("没有可用的 ID")
    }

    /// Delete an agent with everything Janus keeps for it, and tell what uses it
    /// (`Happened::AgentGone`: the employees bound to it are unbound). Whether a run still holds
    /// it is asked first, where runs and Solos are known (`Holding::delete_agent`).
    pub fn remove_agent(self: &Arc<Self>, id: &str) -> Result<()> {
        // The id names the paths removed below.
        check_id(id)?;
        {
            let _one_at_a_time = self.one_at_a_time();
            self.logins.stop(id);
            if let Some(agent) = self.k.db.get::<Agent>(id)? {
                self.forget_login(&agent, &[]);
            }
            self.k.db.delete_config(ConfigKind::Agent, id)?;
        }
        self.forget_quota(id)?;
        self.no_longer_stands_in(id)?;
        // Its copy of the program that operates this computer is never taken from under a running one.
        let running = self.computer_use_runs(id);
        for path in self.k.cfg.layout.agent_paths(id).into_iter().filter(|p| !running || *p != self.agent_dir(id)) {
            janus_base::layout::remove(&path);
        }
        if running {
            self.leave_computer_use(id);
        }
        self.k.tell(Happened::AgentGone(id));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use janus_base::testkit::input;
    use janus_base::util::str_of;

    /// Agents as Janus wrote them while it kept them as JSON (`testdata/agents.json`):
    /// every sign-in method of every kind, private variables by name, a check running, failed
    /// (with a step an older Janus took) and passed, and a login running and done.
    fn written_as_json() -> Vec<Value> {
        serde_json::from_str(include_str!("../../../testdata/agents.json")).unwrap()
    }

    /// The record reads into `Agent` and writes back as the same JSON, so the app, which
    /// reads it by key, sees what it saw before.
    #[test]
    fn a_stored_agent_writes_back_as_it_was_read() {
        let stored = written_as_json();
        let auths: std::collections::BTreeSet<(String, String)> =
            stored.iter().map(|c| (str_of(c, "kind").to_string(), str_of(c, "auth").to_string())).collect();
        assert_eq!(auths.len(), 8, "every sign-in method of every kind: {auths:?}");
        for c in stored {
            let typed: Agent = serde_json::from_value(c.clone()).unwrap();
            assert_eq!(json!(typed), c, "{} changed on the way through", c["id"]);
            assert!(crate::shape::check(ConfigKind::Agent, &json!(typed)).is_empty());
        }
        // A record from before a check wrote its reason reads, the reason empty.
        let old = json!({ "id": "claude", "kind": "claude", "name": "Claude", "auth": "apikey",
            "commandPath": "", "prompt": "", "env": {}, "status": "unchecked", "createdAt": 1,
            "standIn": "", "outOfQuotaAt": null, "signedOutAt": null, "checkedByJanus": false });
        let typed: Agent = serde_json::from_value(old).unwrap();
        let back = json!(typed);
        assert_eq!(
            (typed.check_state(), back["error"].clone(), back["errorLog"].clone()),
            (AgentCheck::Unchecked, Value::Null, Value::Null)
        );
    }

    /// What `GET /api/setup` and the app read of an agent: the record unchanged, plus what is
    /// found beside it and its phase; the session options carry each control's default, and are
    /// there before the first check with no controls read.
    #[test]
    fn the_setup_screens_read_the_record_with_its_phase() {
        let dir = janus_base::testkit::scratch::dir("the_setup_screens_read_the_record_with_its_phase");
        let app = crate::testkit::agents(&dir);
        let stored = written_as_json();
        for c in &stored {
            app.k.db.put_config(ConfigKind::Agent, str_of(c, "id"), c, 1).unwrap();
        }
        let views: Vec<Value> = app.agents().unwrap().iter().map(|v| json!(v)).collect();
        for (c, v) in stored.iter().zip(&views) {
            for (k, value) in c.as_object().unwrap().iter().filter(|(k, _)| *k != "options") {
                assert_eq!(&v[k], value, "{} {k}", c["id"]);
            }
            assert_eq!(v["home"], json!(app.agent_config(str_of(c, "id"))));
            assert_eq!(v["secretsSet"], json!([]));
            match c["options"]["controls"].as_array() {
                Some(controls) => {
                    assert_eq!(v["options"]["controls"].as_array().unwrap().len(), controls.len());
                    assert!(v["options"]["controls"].as_array().unwrap().iter().all(|x| !x["default"].is_null()));
                }
                None => assert_eq!(v["options"], json!({ "controls": null })),
            }
        }
        let phases: Vec<(&str, &str)> = views.iter().map(|v| (str_of(v, "id"), str_of(v, "phase"))).collect();
        assert_eq!(
            phases,
            [
                ("cx-chatgpt", "logging_in"),
                ("cx-api", "checking"),
                ("cx-import", "unchecked"),
                ("cc-oauth", "ok"),
                ("cc-api", "error"),
                ("cc-import", "unchecked"),
                ("pi-api", "unchecked"),
                ("pi-import", "unchecked"),
            ]
        );
        let chatgpt = &views[0];
        assert_eq!(chatgpt["loggedIn"], false);
        assert!(views[1].get("loggedIn").is_none(), "no account, no login");
    }

    /// Agents whose keychain is a stand-in that has nothing, and the file it writes what it was asked to.
    fn with_a_keychain(dir: &Path) -> (Arc<Agents>, PathBuf) {
        with_a_keychain_if(true, dir)
    }

    /// `with_a_keychain`, on a system that has none unless `there`.
    fn with_a_keychain_if(there: bool, dir: &Path) -> (Arc<Agents>, PathBuf) {
        let set = |c: &mut janus_kernel::Config| c.features.keychain = there;
        let k = crate::testkit::kernel_with(dir, crate::shape::check, Box::leak(Box::default()), set);
        let (security, asked) = (dir.join("security"), dir.join("asked"));
        std::fs::write(&security, format!("#!/bin/sh\necho \"$@\" >> '{}'\nexit 44\n", asked.display())).unwrap();
        janus_base::sys::make_executable(&security).unwrap();
        let security = security.written();
        (Agents::new(k, AgentsConfig { security, ..crate::testkit::agents_config() }), asked)
    }

    /// A save that is refused changes nothing: the sign-in under way goes on, and what the agent signs in
    /// with, in its files and in the keychain, is as it was.
    #[test]
    fn a_refused_save_keeps_the_sign_in() {
        let dir = janus_base::testkit::scratch::dir("a_refused_save_keeps_the_sign_in");
        let (app, asked) = with_a_keychain(&dir);
        let save = |body: Value| app.save_agent(&input(body));
        save(json!({ "id": "claude", "kind": "claude", "auth": "account" })).unwrap();
        let config = app.agent_config("claude");
        std::fs::write(config.join(".claude.json"), "mine").unwrap();
        std::fs::write(config.join(".credentials.json"), "mine").unwrap();
        app.logins.begin("claude", AgentKind::Claude, false);

        // Its last file is copied before the first turns out not to be readable.
        let source = dir.join("setup");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(source.join("settings.json"), "not JSON").unwrap();
        std::fs::write(source.join(".claude.json"), "{}").unwrap();
        for refused in [json!({ "auth": "import", "source": source }), json!({ "auth": "oauth" })] {
            let mut body = json!({ "id": "claude", "kind": "claude" });
            body.as_object_mut().unwrap().extend(refused.as_object().unwrap().clone());
            save(body).unwrap_err();
            assert_eq!(app.agent("claude").unwrap().auth, AuthMethod::Account);
            assert!(app.logins.running("claude"), "{refused}");
            for file in [".claude.json", ".credentials.json"] {
                assert_eq!(std::fs::read_to_string(config.join(file)).unwrap(), "mine", "{refused}: {file}");
            }
            assert!(!config.join("settings.json").exists() && !asked.exists(), "{refused}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Without a keychain a sign-in is forgotten with its files, and none is asked.
    #[test]
    fn without_a_keychain_only_the_files_go() {
        let dir = janus_base::testkit::scratch::dir("without_a_keychain_only_the_files_go");
        let (app, asked) = with_a_keychain_if(false, &dir);
        app.save_agent(&input(json!({ "id": "claude", "kind": "claude", "auth": "account" }))).unwrap();
        let file = app.agent_config("claude").join(".credentials.json");
        std::fs::write(&file, "mine").unwrap();
        app.save_agent(&input(json!({ "id": "claude", "kind": "claude", "auth": "oauth", "token": "t" }))).unwrap();
        assert!(!file.exists() && !asked.exists());
    }

    /// A setup of `kind` to copy, whose endpoint, key and model all say `gw`, and the ways to sign in that
    /// can take its place, each with the files of the setup it goes on with.
    fn a_setup(kind: AgentKind, at: &Path) -> &'static [(AuthMethod, &'static [&'static str])] {
        use AuthMethod::*;
        let toml = "model = \"gw\"\nmodel_provider = \"gw\"\nmodel_catalog_json = \"~/gw.json\"\n[model_providers.gw]\nbase_url = \"https://gw\"\n";
        type Setup = (&'static [(&'static str, &'static str)], &'static [(AuthMethod, &'static [&'static str])]);
        let (files, ways): Setup = match kind {
            // Its sign-in stays, for when it comes back to ChatGPT.
            AgentKind::Codex => (
                &[("config.toml", ""), ("auth.json", r#"{"OPENAI_API_KEY":"gw"}"#)],
                &[(Chatgpt, &["auth.json"]), (Apikey, &["auth.json"])],
            ),
            // A copied sign-in to the account goes on being used by an agent that signs in to it now.
            AgentKind::Claude => (
                &[
                    ("settings.json", r#"{"env":{"ANTHROPIC_BASE_URL":"https://gw"},"model":"gw"}"#),
                    (".claude.json", r#"{"oauthAccount":{"accountUuid":"gw"}}"#),
                    (".credentials.json", r#"{"token":"gw"}"#),
                ],
                &[(Account, &[".claude.json", ".credentials.json"]), (Oauth, &[]), (Apikey, &[])],
            ),
            AgentKind::Grok => (
                &[
                    ("config.toml", "[models]\ndefault = \"gw\"\n[model.gw]\nbase_url = \"https://gw\"\n"),
                    ("auth.json", r#"{"gw":{}}"#),
                ],
                &[(Account, &["auth.json"]), (Apikey, &[])],
            ),
            AgentKind::Pi => (
                &[
                    ("settings.json", r#"{"defaultProvider":"gw","defaultModel":"gw"}"#),
                    ("models.json", r#"{"providers":{"gw":{}}}"#),
                    ("auth.json", r#"{"gw":{"type":"api_key","key":"gw"}}"#),
                ],
                &[(Apikey, &[])],
            ),
            AgentKind::Opencode => (
                &[
                    ("opencode.json", r#"{"model":"gw/m","provider":{"gw":{}}}"#),
                    ("opencode.jsonc", r#"{"enabled_providers":["gw"]}"#),
                ],
                &[(Apikey, &[])],
            ),
            // The Google account is the same one either way.
            AgentKind::Antigravity => (
                &[("antigravity-cli/settings.json", r#"{"model":"gw"}"#)],
                &[(Account, &["antigravity-cli/settings.json"]), (Apikey, &[])],
            ),
        };
        for (file, body) in files {
            let body = if body.is_empty() { toml } else { body };
            janus_base::util::write_whole(&at.join(file), body.as_bytes()).unwrap();
        }
        ways
    }

    /// The files in the folder `at` and below it, by name, with what they say.
    fn files_of(at: &Path) -> std::collections::BTreeMap<String, String> {
        let mut found = std::collections::BTreeMap::new();
        let mut dirs = vec![at.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for path in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    let name = path.strip_prefix(at).unwrap().written();
                    found.insert(name, std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        found
    }

    /// An agent that had a copied setup and signs in any other way uses that way alone: the endpoint, the
    /// key and the model copied go, what else is in its settings stays. Saving it again takes nothing
    /// more, and going back copies the setup anew.
    #[test]
    fn a_new_way_to_sign_in_takes_the_place_of_a_copied_setup() {
        let dir = janus_base::testkit::scratch::dir("a_new_way_to_sign_in_takes_the_place_of_a_copied_setup");
        let (app, _) = with_a_keychain(&dir);
        std::fs::create_dir_all(&app.k.cfg.host_home).unwrap();
        std::fs::write(app.k.cfg.host_home.join("gw.json"), r#"{"models":["gw"]}"#).unwrap();
        for kind in AgentKind::ALL {
            let (id, source) = (kind.as_str(), dir.join("setups").join(kind.as_str()));
            let ways = a_setup(*kind, &source);
            let others: Vec<AuthMethod> =
                kind.profile().catalog.auths.iter().map(|a| a.id).filter(|a| *a != AuthMethod::Import).collect();
            assert_eq!(ways.iter().map(|(way, _)| *way).collect::<Vec<_>>(), others, "every other way of {id}");
            let save = |auth: AuthMethod| {
                app.save_agent(&input(json!({
                    "id": id, "kind": id, "auth": auth, "source": source, "apiKey": "k", "token": "t",
                    "api": "openai-completions", "baseUrl": "https://new", "envText": "NEW_KEY=k",
                })))
                .unwrap()
            };
            // The agent is there before its first save: an id is a new agent's otherwise.
            let stored = crate::testkit::test_agent(id, id, json!({ "auth": others[0] }));
            app.k.db.put_config(ConfigKind::Agent, id, &stored, 1).unwrap();
            let config = app.agent_config(id);
            for (way, goes_on) in ways {
                save(AuthMethod::Import);
                let copied = files_of(&config);
                assert!(
                    copied.len() >= files_of(&source).len() && copied.values().all(|t| t.contains("gw")),
                    "{copied:?}"
                );
                let settings: Vec<&str> = kind.profile().copied.settings.iter().map(|(f, _)| *f).collect();
                for file in &settings {
                    let (own, text) = (config.join(file), &copied[*file]);
                    let text = match file.ends_with(".toml") {
                        true => format!("{text}\n[own]\nkept = true\n"),
                        false => text.replacen('{', r#"{"own":true,"#, 1),
                    };
                    std::fs::write(own, text).unwrap();
                }

                save(*way);
                let now = files_of(&config);
                let gw: Vec<&str> = now.iter().filter(|(_, t)| t.contains("gw")).map(|(f, _)| f.as_str()).collect();
                assert_eq!(gw, *goes_on, "{id} by {way:?}: {now:?}");
                assert!(settings.iter().all(|f| now[*f].contains("own")), "{id} by {way:?}: {now:?}");
                save(*way);
                assert_eq!(files_of(&config), now, "{id}, saved as it was");

                save(AuthMethod::Import);
                assert_eq!(files_of(&config), copied, "{id}, copied again");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What an agent's settings say of its models is taken out only when it stops using a copied setup: a
    /// save that keeps the way it signs in, or that leaves a way other than a copy, leaves them alone.
    #[test]
    fn settings_no_copy_brought_are_left_alone() {
        let dir = janus_base::testkit::scratch::dir("settings_no_copy_brought_are_left_alone");
        let (app, _) = with_a_keychain(&dir);
        for (kind, file, from, to) in
            [("codex", "config.toml", "apikey", "chatgpt"), ("claude", "settings.json", "oauth", "apikey")]
        {
            let stored = crate::testkit::test_agent(kind, kind, json!({ "auth": from }));
            app.k.db.put_config(ConfigKind::Agent, kind, &stored, 1).unwrap();
            let file = app.agent_config(kind).join(file);
            let mine = if kind == "codex" { "model = \"mine\"\n" } else { r#"{"model":"mine"}"# };
            janus_base::util::write_whole(&file, mine.as_bytes()).unwrap();
            for auth in [from, to] {
                let body = json!({ "id": kind, "kind": kind, "auth": auth, "apiKey": "k", "token": "t" });
                app.save_agent(&input(body)).unwrap();
                assert_eq!(std::fs::read_to_string(&file).unwrap(), mine, "{kind} by {auth}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A save that is refused or fails, however late, leaves a copied setup as it was, with the keys
    /// copied from the shell.
    #[test]
    fn a_failed_save_keeps_the_copied_setup() {
        let dir = janus_base::testkit::scratch::dir("a_failed_save_keeps_the_copied_setup");
        let (app, asked) = with_a_keychain(&dir);
        let stored = |kind: &str| {
            let stored = crate::testkit::test_agent(kind, kind, json!({ "auth": "import" }));
            app.k.db.put_config(ConfigKind::Agent, kind, &stored, 1).unwrap();
            a_setup(AgentKind::of(kind).unwrap(), &app.agent_config(kind));
            write_secrets(&app.k.cfg.layout.agent_secrets(kind), &json!({ "importedEnv": { "KEY": "gw" } })).unwrap();
        };
        let kept = |kind: &str, body: Value| {
            let secrets = app.k.cfg.layout.agent_secrets(kind);
            let before = (files_of(&app.agent_config(kind)), std::fs::read_to_string(&secrets).unwrap());
            let mut given = json!({ "id": kind, "kind": kind });
            given.as_object_mut().unwrap().extend(body.as_object().unwrap().clone());
            let err = app.save_agent(&input(given)).unwrap_err();
            let after = (files_of(&app.agent_config(kind)), std::fs::read_to_string(&secrets).unwrap());
            assert_eq!(after, before, "{kind}: {err}");
            assert_eq!(app.agent(kind).unwrap().auth, AuthMethod::Import);
            err.to_string()
        };
        // Refused for what is missing.
        stored("claude");
        assert!(kept("claude", json!({ "auth": "oauth" })).contains("请填写"));

        // The record itself cannot be written, the last thing a save does.
        // A file that is not JSON is put back too.
        stored("pi");
        stored("opencode");
        std::fs::write(app.agent_config("opencode").join("opencode.jsonc"), "{ not JSON").unwrap();
        let full = "CREATE TRIGGER full BEFORE UPDATE ON configs
                    BEGIN SELECT RAISE(ABORT, 'no room'); END;";
        app.k.db.conn().execute_batch(full).unwrap();
        let pi = json!({ "auth": "apikey", "api": "openai-completions", "baseUrl": "https://new", "apiKey": "k" });
        let opencode = json!({ "auth": "apikey", "envText": "NEW_KEY=k" });
        for (kind, body) in [("claude", json!({ "auth": "oauth", "token": "t" })), ("pi", pi), ("opencode", opencode)] {
            assert!(kept(kind, body).contains("no room"), "{kind}");
        }
        assert!(!asked.exists(), "nor is the sign-in it brought asked to go");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same the other way round: an agent signed in to its account goes on being, when copying a setup
    /// in its place comes to nothing after the files were copied.
    #[test]
    fn a_failed_import_keeps_the_sign_in() {
        let dir = janus_base::testkit::scratch::dir("a_failed_import_keeps_the_sign_in");
        let (app, asked) = with_a_keychain(&dir);
        for (kind, auth) in [("codex", "chatgpt"), ("claude", "account"), ("grok", "account")] {
            let source = dir.join("setups").join(kind);
            a_setup(AgentKind::of(kind).unwrap(), &source);
            let stored = crate::testkit::test_agent(kind, kind, json!({ "auth": auth }));
            app.k.db.put_config(ConfigKind::Agent, kind, &stored, 1).unwrap();
            let config = app.agent_config(kind);
            for file in ["auth.json", ".credentials.json", ".claude.json"] {
                janus_base::util::write_whole(&config.join(file), br#"{"mine":{}}"#).unwrap();
            }
        }
        let full = "CREATE TRIGGER full BEFORE UPDATE ON configs
                    BEGIN SELECT RAISE(ABORT, 'no room'); END;";
        app.k.db.conn().execute_batch(full).unwrap();
        for kind in ["codex", "claude", "grok"] {
            let before = files_of(&app.agent_config(kind));
            let body = json!({ "id": kind, "kind": kind, "auth": "import", "source": dir.join("setups").join(kind) });
            let err = app.save_agent(&input(body)).unwrap_err().to_string();
            assert!(err.contains("no room"), "{kind}: {err}");
            assert_eq!(files_of(&app.agent_config(kind)), before, "{kind}");
        }
        assert!(!asked.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A settings file its program could not read, broken since it was copied, does not keep an agent from
    /// signing in another way: it goes whole, and one with comments is cut down as any other.
    #[test]
    fn a_broken_copied_setup_is_left_behind_too() {
        let dir = janus_base::testkit::scratch::dir("a_broken_copied_setup_is_left_behind_too");
        let (app, _) = with_a_keychain(&dir);
        let broken = [("codex", "config.toml"), ("claude", "settings.json"), ("opencode", "opencode.json")];
        for (kind, file) in broken {
            let stored = crate::testkit::test_agent(kind, kind, json!({ "auth": "import" }));
            app.k.db.put_config(ConfigKind::Agent, kind, &stored, 1).unwrap();
            let config = app.agent_config(kind);
            a_setup(AgentKind::of(kind).unwrap(), &config);
            std::fs::write(config.join(file), "{ gw broken").unwrap();
            let commented = "{\n  // mine\n  \"model\": \"gw/m\",\n  \"own\": [1,],\n}";
            if kind == "opencode" {
                std::fs::write(config.join("opencode.jsonc"), commented).unwrap();
            }
            let auth = if kind == "claude" { "oauth" } else { "apikey" };
            let body = json!({ "id": kind, "kind": kind, "auth": auth, "apiKey": "k", "token": "t", "envText": "K=k" });
            app.save_agent(&input(body)).unwrap_or_else(|e| panic!("{kind}: {e:#}"));
            assert!(!config.join(file).exists(), "{kind}");
            if kind == "opencode" {
                let left = std::fs::read_to_string(config.join("opencode.jsonc")).unwrap();
                assert_eq!(serde_json::from_str::<Value>(&left).unwrap(), json!({ "own": [1] }));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a sign-in program wrote while it was being stopped is removed once it is gone, when its agent
    /// signs in another way by then or is deleted; an agent that still signs in that way keeps it.
    #[cfg(target_os = "macos")]
    #[test]
    fn what_a_stopped_sign_in_leaves_late_is_removed() {
        let dir = janus_base::testkit::scratch::dir("what_a_stopped_sign_in_leaves_late_is_removed");
        let (app, asked) = with_a_keychain(&dir);
        let save = |auth: &str| {
            app.save_agent(&input(json!({ "id": "claude", "kind": "claude", "auth": auth, "token": "t" }))).unwrap()
        };
        let late = app.agent_config("claude").join(".credentials.json");
        let asked = || std::fs::read_to_string(&asked).unwrap_or_default().lines().count();
        let signed_in = save("account");
        std::fs::write(&late, "{}").unwrap();
        assert!(app.still_signs_in(&signed_in).unwrap() && late.exists());

        save("oauth");
        std::fs::write(&late, "{}").unwrap();
        let before = asked();
        assert!(!app.still_signs_in(&signed_in).unwrap());
        assert_eq!((late.exists(), asked() - before), (false, 3), "its file and its own items of the keychain");

        app.remove_agent("claude").unwrap();
        std::fs::create_dir_all(late.parent().unwrap()).unwrap();
        std::fs::write(&late, "{}").unwrap();
        assert!(!app.still_signs_in(&signed_in).unwrap() && !late.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An agent that no longer signs in to its account, saved with a key or deleted, leaves nothing of
    /// that sign-in to be used in place of the new way: not its files, nor its own items of the
    /// keychain. The person's own item, and an agent that signs in otherwise, are never touched.
    #[cfg(target_os = "macos")]
    #[test]
    fn an_account_left_is_forgotten() {
        let dir = janus_base::testkit::scratch::dir("an_account_left_is_forgotten");
        let (app, asked) = with_a_keychain(&dir);
        let removed = || std::fs::read_to_string(&asked).unwrap_or_default();
        let save = |kind: &str, auth: &str| {
            app.save_agent(&input(json!({ "id": kind, "kind": kind, "auth": auth, "apiKey": "k", "token": "t" })))
                .unwrap()
        };
        let signs_in = |kind: &str, file: &str, says: Value| {
            std::fs::write(app.agent_config(kind).join(file), says.to_string()).unwrap();
        };
        let account = json!({ "oauthAccount": { "accountUuid": "u" } });

        save("claude", "account");
        assert_eq!(app.logged_in(&app.agent("claude").unwrap()), Some(false));
        signs_in("claude", ".claude.json", json!({ "oauthAccount": null }));
        assert_eq!(app.logged_in(&app.agent("claude").unwrap()), Some(false), "a file that names no account");
        signs_in("claude", ".claude.json", account.clone());
        signs_in("claude", ".credentials.json", json!({}));
        assert_eq!(app.logged_in(&save("claude", "account")), Some(true), "saving it again keeps the sign-in");
        assert_eq!(removed(), "");
        save("claude", "oauth");
        assert!([".claude.json", ".credentials.json"].iter().all(|f| !app.agent_config("claude").join(f).exists()));
        let items: Vec<String> = removed().lines().map(str::to_owned).collect();
        assert_eq!(items.len(), 3, "{items:?}");
        assert!(
            items.iter().all(|l| l.starts_with("delete-generic-password -s Claude Code-credentials-")),
            "{items:?}"
        );
        save("claude", "apikey");
        app.remove_agent("claude").unwrap();
        assert_eq!(removed().lines().count(), 3, "it had no account any more");
        save("claude", "account");
        app.remove_agent("claude").unwrap();
        assert_eq!(removed().lines().count(), 6, "deleted while it signs in to one");

        save("grok", "account");
        signs_in("grok", "auth.json", json!({}));
        assert_eq!(app.logged_in(&app.agent("grok").unwrap()), Some(false));
        signs_in("grok", "auth.json", json!({ "https://auth.x.ai::c": {} }));
        assert_eq!(app.logged_in(&app.agent("grok").unwrap()), Some(true));
        save("grok", "apikey");
        assert!(!app.agent_config("grok").join("auth.json").exists(), "Grok would use it before the key");
        save("codex", "chatgpt");
        signs_in("codex", "auth.json", json!({}));
        save("codex", "apikey");
        assert!(app.agent_config("codex").join("auth.json").exists(), "as it was: it is there to come back to");
        assert_eq!(removed().lines().count(), 6, "nothing of theirs is in the keychain");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every field the catalog's sign-in methods ask for is one the editor can send and, unless it
    /// is a secret, one the record keeps.
    #[test]
    fn every_sign_in_field_has_a_place() {
        let mut agent: Agent = input(crate::testkit::test_agent("x", "codex", json!({})));
        for base in AgentKind::ALL {
            for auth in base.profile().catalog.auths {
                for f in auth.fields {
                    let key = f.key;
                    if f.ty == FieldType::Secret {
                        assert!(agent.set_field(key, "v").is_err(), "a secret is not on the record: {key}");
                    } else {
                        // A choice takes one of its options.
                        let v = f.options.first().map_or("v", |o| o.0);
                        agent.set_field(key, v).unwrap();
                        assert_eq!(json!(agent)[key.as_str()], v, "the record's {key}");
                    }
                }
            }
        }
    }

    /// A new agent is named for its kind, then for its kind and name, then numbered, never taking
    /// an id an agent or a leftover folder already has.
    #[test]
    fn a_new_agent_gets_a_short_id_no_one_has() {
        let dir = janus_base::testkit::scratch::dir("a_new_agent_gets_a_short_id_no_one_has");
        let app = crate::testkit::agents(&dir);
        let suggest = |kind: &str, name: &str| app.suggest_agent_id(kind, name).unwrap();
        assert_eq!(suggest("codex", "Magpie"), "codex");
        assert_eq!(suggest("", ""), "agent");
        let mut stored = written_as_json().into_iter().find(|c| c["kind"] == "codex").unwrap();
        stored["id"] = json!("codex");
        app.k.db.put_config(ConfigKind::Agent, "codex", &stored, 1).unwrap();
        assert_eq!(suggest("codex", "Magpie"), "codex-magpie");
        assert_eq!(suggest("codex", "Codex Work"), "codex-work");
        assert_eq!(suggest("codex", "codex"), "codex-2");
        assert_eq!(suggest("codex", ""), "codex-2");
        std::fs::create_dir_all(app.agent_dir("codex-magpie")).unwrap();
        assert_eq!(suggest("codex", "Magpie"), "codex-2");
        // An id no agent has, given as if editing, is a new agent's: a folder by it means taken.
        let save = |body: Value| app.save_agent(&janus_base::testkit::input(body));
        let new = json!({ "id": "codex-magpie", "kind": "codex", "auth": "apikey", "apiKey": "k" });
        assert!(save(new).unwrap_err().to_string().contains("已被占用"), "the left-over folder is not taken over");
        // New agents saved at once each get an id of their own.
        let ids: Vec<String> = std::thread::scope(|s| {
            let saving: Vec<_> = (0..4)
                .map(|_| s.spawn(|| save(json!({ "kind": "claude", "auth": "apikey", "apiKey": "k" })).unwrap().id))
                .collect();
            saving.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let unique: std::collections::HashSet<&String> = ids.iter().collect();
        assert_eq!(unique.len(), 4, "{ids:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
