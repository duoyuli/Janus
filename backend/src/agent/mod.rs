//! Agents: the stored record, saving and deleting them, their isolated homes and
//! secrets, and the sandboxed command and environment a session of one runs with.

pub(crate) mod acp;
pub(crate) mod action;
pub(crate) mod agent_kind;
pub(crate) mod agent_records;
pub(crate) mod catalog;
pub(crate) mod checks;
pub(crate) mod environment;
pub(crate) mod holding;
pub(crate) mod host_env;
pub(crate) mod local_config;
pub(crate) mod record;
pub(crate) mod run;
pub(crate) mod runtime_view;
pub(crate) mod runtimes;
pub(crate) mod session;
pub(crate) mod solo;
pub(crate) mod tools;
pub mod view;

use crate::agent::acp::client::AgentSpec;
use crate::agent::catalog::override_env;
use crate::agent::catalog::parse_env;
use crate::agent::environment::{private_env_value, protect_claude_env, read_secrets};
use crate::agent::local_config::import_local;
use crate::agent::local_config::local_source;
use crate::app::App;
use crate::base::util::expand_home;
use crate::base::util::now_ms;
use crate::employee::Employee;
use crate::employee::session_options::*;
use crate::setup::*;
use crate::store::db::ConfigKind;
use crate::store::db::Setting;
use anyhow::Context;
use anyhow::Result;
use anyhow::anyhow;
use anyhow::bail;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

crate::base::wire::wire_enum! {
    /// How an agent signs in to its model: the ids of the catalog's sign-in methods (`kinds`).
    /// Copying this machine's setup, a ChatGPT account (Codex), a Claude subscription's OAuth token,
    /// or a custom API (a key for Codex, environment lines for Claude Code and Pi).
    pub(crate) enum AuthMethod {
        Import = "import",
        Chatgpt = "chatgpt",
        Oauth = "oauth",
        Apikey = "apikey",
    }
}

crate::base::wire::wire_enum! {
    /// The wire format of Pi's custom API (`api`): which of Pi's API implementations talks to the
    /// endpoint, and where its model list is (`janus-pi-gateway.mjs`).
    pub(crate) enum ModelApi {
        OpenaiCompletions = "openai-completions",
        AnthropicMessages = "anthropic-messages",
        OpenaiResponses = "openai-responses",
    }
}

crate::base::wire::wire_enum! {
    /// The stored `status` of an agent's check; `AgentCheck` is what it reads as.
    enum CheckStatus {
        Unchecked = "unchecked",
        Checking = "checking",
        Ok = "ok",
        Error = "error",
    }
}

/// Where an agent's configuration check is. Stored as the agent's `status` (with
/// `checkStartedAt`, `error` and `errorLog`), read and written only through `Agent::check`
/// and `set_check`, so a check never reads as running without its start or as failed without its
/// reason, and a passing check leaves no old error behind.
// @project-doc docs/domains/20261031-agents_and_employees.md#agent_check
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AgentCheck {
    Unchecked,
    Checking { started: i64 },
    Ok,
    Error { error: String, log: String },
}

crate::base::wire::wire_enum! {
    /// Where an account login (Codex with ChatGPT) is: stored as the agent's `login.state`,
    /// with when it changed. A login cut off by a timeout or a restart reads as `Failed`/`Timeout`,
    /// and the next login starts afresh.
    pub(crate) enum LoginState {
        Running = "running",
        Done = "done",
        Failed = "failed",
        Timeout = "timeout",
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Login {
    state: LoginState,
    at: i64,
}

/// One step of a check as it is recorded: its name (`运行组件`, `启动命令`, `凭据`, `启动 Agent`,
/// `打开会话`, `试运行`; a record left by an older Janus may name a step it no longer takes),
/// whether it passed (`None` while it runs) and what it found.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(crate) struct CheckStep {
    pub step: String,
    pub ok: Option<bool>,
    pub detail: String,
}

/// An agent, as stored (`configs` kind `agent`). Its secrets (an API key, a
/// token, private environment values) are in its secrets file (`Layout::agent_secrets`), never
/// here; a private variable is here by name only.
// @project-doc docs/architecture/20261031-data_model.md#sqlite_tables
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
    /// (`AgentKind::env_holds_secrets`).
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
        }
    }

    pub(crate) fn check_state(&self) -> AgentCheck {
        match self.status {
            CheckStatus::Unchecked => AgentCheck::Unchecked,
            CheckStatus::Checking => AgentCheck::Checking { started: self.check_started_at.unwrap_or_default() },
            CheckStatus::Ok => AgentCheck::Ok,
            CheckStatus::Error => AgentCheck::Error {
                error: self.error.clone().unwrap_or_default(),
                log: self.error_log.clone().unwrap_or_default(),
            },
        }
    }

    pub(crate) fn set_check(&mut self, to: AgentCheck) {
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
    }

    /// When the latest check started, if one ever did.
    pub(crate) fn check_started_at(&self) -> Option<i64> {
        self.check_started_at
    }

    /// Where its account login is; `None` before any.
    pub(crate) fn login_state(&self) -> Option<LoginState> {
        self.login.as_ref().map(|l| l.state)
    }

    pub(crate) fn set_login(&mut self, to: LoginState) {
        self.login = Some(Login { state: to, at: now_ms() });
    }

    /// Whether Janus drives this agent's account login itself: Codex with a ChatGPT account, which
    /// keeps its credentials in `<home>/auth.json`.
    pub(crate) fn account_login(&self) -> bool {
        match self.kind {
            AgentKind::Codex => self.auth == AuthMethod::Chatgpt,
            AgentKind::Claude | AgentKind::Pi => false,
        }
    }

    /// One value for the UI to switch on, instead of combining `status` with `login` and
    /// `loggedIn` (whether the account's credentials are in its home). The order is the order a
    /// person has to clear them: log in, then test the configuration.
    pub(crate) fn phase(&self, logged_in: bool) -> AgentPhase {
        if self.login_state() == Some(LoginState::Running) {
            AgentPhase::LoggingIn
        } else if self.account_login() && !logged_in {
            AgentPhase::LoggedOut
        } else {
            match self.status {
                CheckStatus::Unchecked => AgentPhase::Unchecked,
                CheckStatus::Checking => AgentPhase::Checking,
                CheckStatus::Ok => AgentPhase::Ok,
                CheckStatus::Error => AgentPhase::Error,
            }
        }
    }

    /// The session controls the agent declared in its last passing check; none before one.
    pub(crate) fn controls(&self) -> &[Value] {
        self.options.as_ref().and_then(|o| o["controls"].as_array()).map(Vec::as_slice).unwrap_or_default()
    }

    /// The path of its command the person chose for this agent, if any. The built-in runtimes ship
    /// their own CLI, so an empty value means "use the bundled one" rather than "look on PATH".
    /// `~` in it is the `person`'s home.
    pub(crate) fn configured_command(&self, person: &Path) -> Option<String> {
        let path = self.command_path.trim();
        (!path.is_empty()).then(|| expand_home(path, person).to_string_lossy().into_owned())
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
    pub(crate) fn set(&mut self, key: FieldKey, value: String) {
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
struct AgentView {
    #[serde(flatten)]
    agent: Agent,
    /// The names of what its secrets file holds.
    secrets_set: Vec<String>,
    /// Its configuration directory.
    home: PathBuf,
    /// For an account login, whether the account's credentials are in its home.
    #[serde(skip_serializing_if = "Option::is_none")]
    logged_in: Option<bool>,
    /// The tail of its login command's output, once it has logged in.
    #[serde(skip_serializing_if = "Option::is_none")]
    login_log: Option<String>,
    phase: AgentPhase,
    /// Its session options with each control's `default` (`mark_defaults`). Always there: before
    /// the first passing check its `controls` is null, which the summary reads as not loaded.
    options: Value,
}

impl App {
    /// What Janus keeps for one agent (`Layout::agent`): its configuration directory and HOME.
    pub(crate) fn agent_dir(&self, id: &str) -> PathBuf {
        self.cfg.layout.agent(id)
    }

    /// The agent's configuration directory (`CODEX_HOME`, `CLAUDE_CONFIG_DIR`).
    pub(crate) fn agent_config(&self, id: &str) -> PathBuf {
        self.cfg.layout.agent_config(id)
    }

    /// For an account login, whether the account's credentials are in its home; `None` for an
    /// agent that does not log in through Janus.
    pub(crate) fn logged_in(&self, c: &Agent) -> Option<bool> {
        c.account_login().then(|| self.agent_config(&c.id).join("auth.json").exists())
    }

    pub(crate) fn redact(&self, id: &str, text: &str) -> String {
        let mut out = text.to_string();
        let Ok(secrets) = read_secrets(&self.cfg.layout.agent_secrets(id)) else { return "<secret>".into() };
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
        out
    }

    /// Remove what the agent itself kept of these sessions in its configuration directory
    /// (`agent_records::forget`).
    // @project-doc docs/interfaces/20261206-http_api_runs.md#run_delete
    pub(crate) fn forget_sessions(&self, id: &str, sessions: &std::collections::HashSet<String>) -> Result<()> {
        check_id(id)?;
        crate::agent::agent_records::forget(&self.agent_config(id), sessions);
        Ok(())
    }

    /// Every variable of the agent's environment with its value, private ones read from its secrets
    /// file, for the editor to show and edit (`GET /api/agents/{id}/env`, local app only).
    /// Everywhere else a private value is only its name.
    pub fn agent_env(&self, id: &str) -> Result<Value> {
        let c = self.agent(id)?;
        let secrets = read_secrets(&self.cfg.layout.agent_secrets(id))?;
        let env: BTreeMap<&String, &str> = c
            .env
            .iter()
            .map(|(k, v)| (k, v.as_deref().or_else(|| private_env_value(&secrets, k)).unwrap_or_default()))
            .collect();
        Ok(json!({ "env": env }))
    }

    pub fn agent(&self, id: &str) -> Result<Agent> {
        self.db.get::<Agent>(id)?.ok_or_else(|| anyhow!("Agent {id} 不存在"))
    }

    /// Agents as the UI sees them (`AgentView`): the record plus derived state, never
    /// secret values.
    pub fn agents(&self) -> Result<Vec<Value>> {
        let mut out = vec![];
        for mut agent in self.db.list::<Agent>()? {
            let id = agent.id.clone();
            let secrets = read_secrets(&self.cfg.layout.agent_secrets(&id))?;
            let home = self.agent_config(&id);
            let logged_in = self.logged_in(&agent);
            let login_log = agent.login_state().is_some().then(|| {
                self.redact(&id, &crate::base::util::file_tail(&self.cfg.layout.agent_logs(&id).join("login.log"), 12))
            });
            let mut options = agent.options.take().unwrap_or_default();
            mark_defaults(&mut options, agent.kind);
            out.push(json!(AgentView {
                secrets_set: secrets.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default(),
                home,
                phase: agent.phase(logged_in == Some(true)),
                logged_in,
                login_log,
                options,
                agent,
            }));
        }
        Ok(out)
    }

    pub fn save_agent(&self, input: &AgentInput) -> Result<Agent> {
        let kind =
            AgentKind::parse(input.kind.trim()).ok_or_else(|| anyhow!("不支持的 Agent 类型：{}", input.kind.trim()))?;
        let desc = kind_of(kind);
        let auth_desc = desc.auth(input.auth.trim());
        let auth = auth_desc.id;
        // Editing keeps its id; a new agent gets a readable one that also names its folder.
        let id = match input.id.trim() {
            "" => match input.new_id.trim() {
                "" => self.suggest_agent_id(kind.as_str(), input.name.trim())?,
                wanted => {
                    check_id(wanted)?;
                    if self.agent_id_taken(wanted)? {
                        bail!("ID「{wanted}」已被占用，换一个");
                    }
                    wanted.to_string()
                }
            },
            id => {
                check_id(id)?;
                id.to_string()
            }
        };
        let prev = self.db.get::<Agent>(&id)?;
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
        let secrets_file = self.cfg.layout.agent_secrets(&id);
        let mut secrets = read_secrets(&secrets_file)?;
        let mut env = parse_env(&input.env_text, |name| {
            if kind.env_holds_secrets() { private_env_value(&secrets, name) } else { None }
        })?;
        // The custom API's key and an `ANTHROPIC_API_KEY` line would share one private slot
        // (`private_env_value`).
        let custom_api = match kind {
            AgentKind::Pi => auth == AuthMethod::Apikey,
            AgentKind::Codex | AgentKind::Claude => false,
        };
        if custom_api && env.contains_key("ANTHROPIC_API_KEY") {
            bail!("自定义 API 已经有 API Key，环境变量里不要再写 ANTHROPIC_API_KEY");
        }
        // A saved agent is checked again before it runs (`start_check`).
        let created = prev.map_or_else(now_ms, |p| p.created_at);
        let mut config = Agent::new(id.clone(), kind, name, auth, created);
        config.command_path = input.command_path.trim().to_string();
        config.prompt = input.prompt.trim().to_string();

        // Plain fields are stored as config; secret fields go to the agent's own directory.
        for f in &auth_desc.fields {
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

        if kind.env_holds_secrets() {
            protect_claude_env(&mut env, &mut secrets);
        }
        config.env = env;
        let home = self.agent_config(&id);
        std::fs::create_dir_all(&home)?;
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        }
        if let Some(env) = self.prepare_home(&config, &home)? {
            config.imported_env = Some(env.keys().cloned().collect());
            secrets["importedEnv"] = Value::Object(env);
        }
        write_secrets(&secrets_file, &secrets)?;
        self.put_agent(&config)?;
        Ok(config)
    }

    /// Write an agent's record and tell the app it changed: a check or a login moves on in
    /// the background, and the app reads the agent again when it hears.
    pub(crate) fn put_agent(&self, c: &Agent) -> Result<()> {
        self.db.put(c, now_ms())?;
        let _ = self.changes.send(crate::app::Change::Agents(c.id.clone()));
        Ok(())
    }

    /// "复制本机配置": copy the agent's own setup into its isolated home. Returns the credential
    /// variables found in the person's shell, which are stored as secrets.
    pub(crate) fn prepare_home(&self, c: &Agent, home: &Path) -> Result<Option<serde_json::Map<String, Value>>> {
        if c.auth != AuthMethod::Import {
            return Ok(None);
        }
        let src = local_source(c.kind, c.source.as_deref().unwrap_or_default(), &self.cfg.host_home);
        let (copied, env) = import_local(c.kind, &src, home, &self.cfg.host_home)?;
        if copied.is_empty() && env.is_empty() {
            bail!("在 {} 和你的 shell 环境中都没有找到可以复制的配置", src.display());
        }
        Ok(Some(env))
    }

    /// Whether an agent has `id`, or a folder already goes by it.
    fn agent_id_taken(&self, id: &str) -> Result<bool> {
        Ok(self.db.get_config(ConfigKind::Agent, id)?.is_some() || self.agent_dir(id).exists())
    }

    /// `codex`, then `codex-magpie` (from the name) or `codex-2`: short, readable, unique.
    pub fn suggest_agent_id(&self, kind: &str, name: &str) -> Result<String> {
        let taken = |id: &str| self.agent_id_taken(id);
        let base = crate::base::text::slug(kind, 32).unwrap_or_else(|| "agent".into());
        if !taken(&base)? {
            return Ok(base);
        }
        if let Some(n) = crate::base::text::slug(name, 32).filter(|n| n != &base) {
            let id = if n.starts_with(&base) { n } else { format!("{base}-{n}") };
            if check_id(&id).is_ok() && !taken(&id)? {
                return Ok(id);
            }
        }
        (2..1000).map(|i| format!("{base}-{i}")).find(|id| !taken(id).unwrap_or(true)).context("没有可用的 ID")
    }

    /// Deleting an agent unbinds the employees that used it; only a run at work keeps it alive.
    pub fn delete_agent(&self, id: &str) -> Result<()> {
        // The id names the paths removed below.
        check_id(id)?;
        // A run holds the agent while it works or keeps a session open; one that was stopped
        // and has none left does not, though it stays in memory until the service restarts.
        let uses = |members: &[crate::agent::session::Member]| members.iter().any(|m| m.agent == id);
        let busy = self.runs.all().iter().any(|r| uses(&r.hub.members) && r.holds_agents())
            || self.solos.all().iter().any(|s| uses(&s.hub.members) && s.holds_agents());
        if busy {
            bail!("有正在运行的子任务在使用这个 Agent，请等它结束或取消后再删除");
        }
        // The employees bound to it come out as an employee saved without an agent: nothing chosen for one.
        for employee in self.db.list::<Employee>()?.into_iter().filter(|employee| employee.agent == id) {
            let unbound = Employee {
                agent: String::new(),
                model: String::new(),
                effort: String::new(),
                session: json!({}),
                ..employee
            };
            self.put_employee(&unbound)?;
        }
        self.db.delete_config(ConfigKind::Agent, id)?;
        for path in self.cfg.layout.agent_paths(id) {
            crate::base::layout::remove(&path);
        }
        Ok(())
    }

    /// How to start this agent's ACP process, with its isolated home and credentials.
    // @project-doc docs/operations/20261031-security.md#agent_isolation
    // @project-doc docs/interfaces/20261031-configuration.md#agent_env
    pub fn spec_for(&self, id: &str) -> Result<AgentSpec> {
        let c = self.agent(id)?;
        let s = read_secrets(&self.cfg.layout.agent_secrets(id))?;
        let secret = |k: &str| s[k].as_str().unwrap_or("").to_string();
        let home = self.agent_config(id).to_string_lossy().to_string();
        // Sandbox first, then the runtime's defaults and the variables configured on this agent
        // (an empty value unsets one), then its isolation and credentials, so nothing the user
        // typed can point the agent back at the host's own directories.
        // @project-doc docs/domains/20261031-agents_and_employees.md#agent_env
        let kind = c.kind;
        let mut env = self.sandbox_env(id)?;
        env.extend(kind.default_env().into_iter().map(|(k, v)| (k.to_string(), v.to_string())));
        for (k, v) in c.env.iter().filter(|(k, _)| !is_sandbox_var(k)) {
            let value = v
                .as_deref()
                .or_else(|| private_env_value(&s, k))
                .with_context(|| format!("请在环境变量中重新填写 {k}"))?;
            override_env(&mut env, k, value);
        }
        for (k, v) in s["importedEnv"].as_object().into_iter().flatten().filter(|(k, _)| !is_sandbox_var(k)) {
            override_env(&mut env, k, v.as_str().unwrap_or(""));
        }
        env.push((kind.config_dir_var().to_string(), home));
        // The runtime bundles the agent's CLI. A path chosen on the agent overrides it.
        if let (Some(b), Some(var)) = (c.configured_command(&self.cfg.host_home), kind.command_var()) {
            env.push((var.to_string(), b));
        }
        env.extend(kind.launch_env(&c, secret).into_iter().map(|(k, v)| (k.to_string(), v)));
        let (entry, version) = self.runtime_entry(kind.as_str())?;
        env.extend(self.runtime_env(kind.as_str(), &entry));
        Ok(AgentSpec {
            id: id.to_string(),
            kind,
            name: c.name.clone(),
            program: self.cfg.node.clone(),
            args: vec![entry.to_string_lossy().to_string()],
            env,
            pin: Some(version),
        })
    }

    /// A fresh user environment for one agent: its own HOME, XDG directories and temp dir
    /// (`Layout::agent_sandbox`), so any lookup of `~/...` lands in the sandbox instead of the host.
    pub fn sandbox_env(&self, id: &str) -> Result<Vec<(String, String)>> {
        let sandbox = self.cfg.layout.agent_sandbox(id);
        let mut env = sandbox_vars(&sandbox)?;
        // The person's home folder, but what is hidden (sign-ins, tool settings).
        self.link_host(&sandbox)?;
        env.push(("JANUS_AGENT_ID".into(), id.to_string()));
        Ok(env)
    }
}

/// A fresh user environment in `sandbox`: HOME and the XDG directories under its home, its temp
/// dir, and from the host only the few variables in `HOST_ENV`. Each agent gets one; so does each
/// MCP server the router runs.
// @project-doc docs/operations/20261031-security.md#agent_isolation
pub(crate) fn sandbox_vars(sandbox: &crate::base::layout::Sandbox) -> Result<Vec<(String, String)>> {
    let root = sandbox.home.clone();
    let paths = [
        ("HOME", root.clone()),
        ("XDG_CONFIG_HOME", root.join(".config")),
        ("XDG_DATA_HOME", root.join(".local/share")),
        ("XDG_STATE_HOME", root.join(".local/state")),
        ("XDG_CACHE_HOME", root.join(".cache")),
        ("TMPDIR", sandbox.tmp.clone()),
    ];
    let mut env: Vec<(String, String)> =
        HOST_ENV.iter().filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v))).collect();
    for (k, p) in paths {
        std::fs::create_dir_all(&p)?;
        env.push((k.to_string(), p.to_string_lossy().to_string()));
    }
    Ok(env)
}

/// The only variables an agent inherits from the host: enough to find executables, render text and
/// reach the person's ssh-agent. Everything else (HOME, XDG_*, credentials, proxies, Git and agent
/// settings) is set by Janus or absent; the person's sign-ins reach it through its HOME (`host_env`).
pub(crate) const HOST_ENV: &[&str] =
    &["PATH", "LANG", "LC_ALL", "LC_CTYPE", "LC_MESSAGES", "TERM", "USER", "LOGNAME", "SHELL", "TZ", "SSH_AUTH_SOCK"];

/// Variables that only Janus may set; an agent's own environment settings cannot override them:
/// the sandbox's folders, and every agent's config folder (`AgentKind::config_dir_var`), so none can
/// be pointed back at the person's own.
pub(crate) fn is_sandbox_var(k: &str) -> bool {
    matches!(k, "HOME" | "XDG_CONFIG_HOME" | "XDG_DATA_HOME" | "XDG_STATE_HOME" | "XDG_CACHE_HOME" | "TMPDIR" | "PATH")
        || AgentKind::ALL.iter().any(|r| r.config_dir_var() == k)
        || k.starts_with("JANUS_")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Agents as Janus wrote them while it kept them as JSON (`tests/fixtures/agents.json`):
    /// every sign-in method of every kind, private variables by name, a check running, failed
    /// (with a step an older Janus took) and passed, and a login running and done.
    fn written_as_json() -> Vec<Value> {
        serde_json::from_str(include_str!("../../tests/fixtures/agents.json")).unwrap()
    }

    /// The record reads into `Agent` and writes back as the same JSON, so the app and the web
    /// client, which read it by key, see what they saw before.
    #[test]
    fn a_stored_agent_writes_back_as_it_was_read() {
        let stored = written_as_json();
        let auths: std::collections::BTreeSet<(String, String)> =
            stored.iter().map(|c| (str_of(c, "kind").to_string(), str_of(c, "auth").to_string())).collect();
        assert_eq!(auths.len(), 8, "every sign-in method of every kind: {auths:?}");
        for c in stored {
            let typed: Agent = serde_json::from_value(c.clone()).unwrap();
            assert_eq!(json!(typed), c, "{} changed on the way through", c["id"]);
            assert!(crate::store::data_shape::check(ConfigKind::Agent, &json!(typed)).is_empty());
        }
        // A record from before a check wrote its reason reads, the reason empty.
        let old = json!({ "id": "claude", "kind": "claude", "name": "Claude", "auth": "apikey",
            "commandPath": "", "prompt": "", "env": {}, "status": "unchecked", "createdAt": 1 });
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
        let dir = crate::base::scratch::dir("the_setup_screens_read_the_record_with_its_phase");
        let app = crate::app::test_app(&dir);
        let stored = written_as_json();
        for c in &stored {
            app.db.put_config(ConfigKind::Agent, str_of(c, "id"), c, 1).unwrap();
        }
        let views = app.agents().unwrap();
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
        assert_eq!((chatgpt["loggedIn"].clone(), chatgpt["loginLog"].clone()), (json!(false), json!("")));
        assert!(views[1].get("loggedIn").is_none() && views[1].get("loginLog").is_none(), "no account, no login");
    }

    /// Every field the catalog's sign-in methods ask for is one the editor can send and, unless it
    /// is a secret, one the record keeps.
    #[test]
    fn every_sign_in_field_has_a_place() {
        let mut agent: Agent = input(crate::setup::test_agent("x", "codex", json!({})));
        for base in AgentKind::ALL {
            for auth in kind_of(*base).auths {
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
        let dir = crate::base::scratch::dir("a_new_agent_gets_a_short_id_no_one_has");
        let app = crate::app::test_app(&dir);
        let suggest = |kind: &str, name: &str| app.suggest_agent_id(kind, name).unwrap();
        assert_eq!(suggest("codex", "Magpie"), "codex");
        assert_eq!(suggest("", ""), "agent");
        let mut stored = written_as_json().into_iter().find(|c| c["kind"] == "codex").unwrap();
        stored["id"] = json!("codex");
        app.db.put_config(ConfigKind::Agent, "codex", &stored, 1).unwrap();
        assert_eq!(suggest("codex", "Magpie"), "codex-magpie");
        assert_eq!(suggest("codex", "Codex Work"), "codex-work");
        assert_eq!(suggest("codex", "codex"), "codex-2");
        assert_eq!(suggest("codex", ""), "codex-2");
        std::fs::create_dir_all(app.agent_dir("codex-magpie")).unwrap();
        assert_eq!(suggest("codex", "Magpie"), "codex-2");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
