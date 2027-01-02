//! The steward's connectors: the person's accounts it reads. GitHub and Notion are presets on
//! their makers' own MCP servers, signed in through the browser (GitHub with Janus's own OAuth
//! app, Notion registering one); Gmail is read over IMAP with the person's address and an app
//! password (`mail`); Calendar, Reminders and Notes on this Mac are read by `janus-apple` once
//! macOS allowed it (`apple`); the person can add any other MCP server reached over Streamable
//! HTTP or SSE. Nothing else runs on this Mac for them.
//!
//! - Only the tools a server marks read-only (`readOnlyHint`) can be turned on; the others are
//!   locked, and every call is checked against the source's list again.
//! - An account (GitHub, Gmail, Notion, a server the person added) is collected by an agent of
//!   its own (`collect`): it reads with the account's read-only tools, keeps what the person
//!   wants as items and says why it left the rest; an app on this Mac by fixed rules (`apple`).
//! - Any connector can be looked into while the steward answers the person (`lookup`).
//! - The sign-in (a header's value, an app password, an OAuth client and its tokens) is in its own file
//!   under Janus home (`Layout::steward_source_secrets`). OAuth is
//!   rmcp's (`oauth`), its callback on the loopback listener only.

#[cfg(test)]
pub(crate) mod connect_tests;
#[cfg(test)]
mod restart_tests;
use crate::Source;
use crate::Steward;
use crate::sources::Pace;
use crate::store::Check;
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::tr;
use janus_base::wire_enum;
use janus_base::zh;
use janus_kernel::when::Try;
use janus_library::mcp::client::Backend;
use janus_library::mcp::era::Era;
use janus_library::mcp::open::Opening;
use janus_library::mcp::web::Refused;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod apple;
pub(crate) mod collect;
mod flow;
mod github;
pub(crate) mod lookup;
mod mail;
mod oauth;
mod proof;
mod view;
pub(crate) use view::connector_problem;

use crate::store::StewardDb;
pub use flow::{ConnectAsk, ConnectChoice};
pub(crate) use oauth::callback_page;
pub use view::{CollectKindAsk, PrivacyAsk};

/// How long reaching a server and one call to it may take.
const WAIT: Duration = Duration::from_secs(30);
/// What the GitHub preset asks its server for: only what it reads, and nothing that writes.
const GITHUB_TOOLSETS: &str = "context,notifications,issues,pull_requests,repos";
/// What the GitHub preset asks GitHub for: reading notifications, and nothing that writes.
const GITHUB_SCOPES: &[&str] = &["notifications"];
/// Gmail's IMAP server.
const GMAIL_IMAP: &str = "imaps://imap.gmail.com:993";
/// How far back the first collection goes.
pub(crate) const FIRST_MS: i64 = 7 * 24 * 3600 * 1000;

wire_enum! {
    /// Which connector a source is: a preset, or a server the person added.
    pub enum Preset {
        Github = "github",
        Gmail = "gmail",
        Notion = "notion",
        /// Calendar, Reminders and Notes on this Mac (`apple`).
        Calendar = "calendar",
        Reminders = "reminders",
        Notes = "notes",
        Custom = "custom",
    }
}

wire_enum! {
    /// How an MCP server answers.
    pub enum Transport {
        /// Streamable HTTP.
        Http = "http",
        /// The older SSE transport.
        Sse = "sse",
    }
}

/// How a connector is reached and signs in, each way with its own code: an MCP server through
/// Janus's MCP client, a mail server over IMAP (`mail`, Janus's own read-only tools, signed in
/// with an address and an app password), an app on this Mac through `janus-apple` (`apple`, read
/// by fixed rules, allowed by macOS). A preset's way is its own (`Preset::way`) but for how an
/// MCP preset signs in, which a token may take over; a server the person added keeps the
/// transport it answered on.
#[derive(Clone, Debug, PartialEq)]
pub enum Way {
    Mcp {
        transport: Transport,
        login: McpLogin,
        /// How it speaks MCP, once it was reached (`Steward::note_era`); none for SSE.
        era: Option<Era>,
    },
    Mail,
    Apple,
}

/// How an MCP server signs in.
#[derive(Clone, Debug, PartialEq)]
pub enum McpLogin {
    /// It asks for nothing.
    None,
    /// A token or another value in one header: `Authorization` takes `Bearer <token>`.
    Token { header: String },
    /// OAuth, through the person's browser (`oauth`).
    Oauth,
}

wire_enum! {
    /// How a connector signs in, as the sign-in's view says it (`Connector::login`).
    pub enum Login {
        /// It asks for nothing.
        None = "none",
        /// A token or another value in one header (`McpLogin::Token`).
        Token = "token",
        /// OAuth, through the person's browser (`oauth`).
        Oauth = "oauth",
        /// An address and an app password, for a mail server (`Connector::account`, `Secrets::Password`).
        Password = "password",
        /// macOS asks the person whether Janus may read the app; nothing is kept to sign in with.
        System = "system",
    }
}

wire_enum! {
    /// What the steward does with a connector.
    pub enum Use {
        /// It only looks things up in it while answering.
        Lookup = "lookup",
        /// It also collects from it on its own: what the person wants, by an agent for an
        /// account (`collect`), by fixed rules for an app on this Mac (`apple`).
        Collect = "collect",
    }
}

wire_enum! {
    /// How often a connector is collected. An account's collection is a run of its agent, which
    /// calls the model, so the person picks how often on its card; an app on this Mac is read by
    /// fixed rules at its preset's (`Preset::default_every`).
    pub enum CollectEvery {
        Minutes5 = "5m",
        Minutes15 = "15m",
        Minutes30 = "30m",
        Hour = "1h",
        Hours2 = "2h",
        Hours4 = "4h",
    }
}

impl CollectEvery {
    pub fn minutes(self) -> i64 {
        match self {
            CollectEvery::Minutes5 => 5,
            CollectEvery::Minutes15 => 15,
            CollectEvery::Minutes30 => 30,
            CollectEvery::Hour => 60,
            CollectEvery::Hours2 => 120,
            CollectEvery::Hours4 => 240,
        }
    }

    pub fn millis(self) -> i64 {
        self.minutes() * 60 * 1000
    }

    /// How it reads in a sentence: 「每 5 分钟」, "every 5 minutes".
    pub fn words(self, l: Lang) -> String {
        match self.minutes() {
            60 => tr!(l, "每小时", "every hour"),
            m if m % 60 == 0 => {
                let h = m / 60;
                tr!(l, "每 {h} 小时", "every {h} hours")
            }
            m => tr!(l, "每 {m} 分钟", "every {m} minutes"),
        }
    }

    /// How it reads as a choice on its own: 「每 5 分钟」, "Every 5 minutes".
    pub fn label(self, l: Lang) -> String {
        janus_base::text::capitalized(&self.words(l))
    }
}

wire_enum! {
    /// What went wrong when a connector was last reached.
    pub enum Fault {
        /// Its sign-in is gone or was refused: the person signs in again.
        Login = "login",
        /// It answered, but would not give what was asked (a scope, a plan's limit).
        Limited = "limited",
        /// It could not be reached.
        Down = "down",
    }
}

/// A connector source's server, how it signs in and what it reads (`Source::connector`). Stored
/// as `ConnectorRow`: of its way, only what its preset does not say.
// @project-doc docs/domains/20261206-steward_sources.md#connectors
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(into = "ConnectorRow", try_from = "ConnectorRow")]
pub struct Connector {
    pub preset: Preset,
    pub url: String,
    pub way: Way,
    pub uses: Use,
    /// The tools the person turned on: read-only ones only.
    pub tools: Vec<String>,
    /// Every tool the server listed when the person last chose, to tell them of new ones.
    pub known: Vec<String>,
    /// Those the server marked read-only then.
    pub read_only: Vec<String>,
    /// Who it is signed in as, in the service's words (`@login`, an address, a name); a mail
    /// server's address signs in with it.
    pub account: String,
    /// What else the service says the person is: their name, address, login.
    pub me: Vec<String>,
    /// What the person wants collected from an account, in their words: what its collection is
    /// told to keep (`collect`). An app on this Mac reads by fixed rules, and has none.
    pub want: String,
    /// When the person last signed in.
    pub signed_at: i64,
    /// How often it is collected: what the person picked for an account, its preset's for an app
    /// on this Mac (not stored).
    pub every: CollectEvery,
}

/// A connector as stored: its preset's way is not, only an MCP server's sign-in (`login`, with
/// a token's `header`) and the transport of a server the person added.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectorRow {
    preset: Preset,
    url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transport: Option<Transport>,
    /// Any MCP server's, once it was reached: none says it was not yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    era: Option<Era>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    login: Option<Login>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    header: String,
    uses: Use,
    tools: Vec<String>,
    known: Vec<String>,
    read_only: Vec<String>,
    account: String,
    me: Vec<String>,
    want: String,
    signed_at: i64,
    /// An account's; an app on this Mac has its preset's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    every: Option<CollectEvery>,
}

impl TryFrom<ConnectorRow> for Connector {
    type Error = String;
    fn try_from(r: ConnectorRow) -> std::result::Result<Connector, String> {
        let way = match r.preset.way() {
            Way::Mcp { transport, .. } => Way::Mcp {
                transport: match r.preset {
                    Preset::Custom => r.transport.ok_or("a server the person added with no transport")?,
                    _ => transport,
                },
                login: match r.login {
                    Some(Login::None) => McpLogin::None,
                    Some(Login::Token) => McpLogin::Token { header: r.header },
                    Some(Login::Oauth) => McpLogin::Oauth,
                    other => return Err(format!("an MCP server signing in by {other:?}")),
                },
                era: r.era,
            },
            way => way,
        };
        let every = match (r.preset.is_account(), r.every) {
            (true, Some(every)) => every,
            (false, None) => r.preset.default_every(),
            (true, None) => return Err("an account with no interval".into()),
            (false, Some(_)) => return Err("an app on this Mac with an interval of its own".into()),
        };
        Ok(Connector {
            preset: r.preset,
            url: r.url,
            way,
            uses: r.uses,
            tools: r.tools,
            known: r.known,
            read_only: r.read_only,
            account: r.account,
            me: r.me,
            want: r.want,
            signed_at: r.signed_at,
            every,
        })
    }
}

impl From<Connector> for ConnectorRow {
    fn from(c: Connector) -> ConnectorRow {
        let login = c.login();
        let (transport, era, header) = match c.way {
            Way::Mcp { transport, login, era } => (
                (c.preset == Preset::Custom).then_some(transport),
                era,
                match login {
                    McpLogin::Token { header } => header,
                    McpLogin::None | McpLogin::Oauth => String::new(),
                },
            ),
            Way::Mail | Way::Apple => (None, None, String::new()),
        };
        ConnectorRow {
            preset: c.preset,
            url: c.url,
            transport,
            era,
            login: matches!(login, Login::None | Login::Token | Login::Oauth).then_some(login),
            header,
            uses: c.uses,
            tools: c.tools,
            known: c.known,
            read_only: c.read_only,
            account: c.account,
            me: c.me,
            want: c.want,
            signed_at: c.signed_at,
            every: c.preset.is_account().then_some(c.every),
        }
    }
}

impl Connector {
    /// How it signs in, as the sign-in's view and its sign-in file say it.
    pub fn login(&self) -> Login {
        match &self.way {
            Way::Mcp { login: McpLogin::None, .. } => Login::None,
            Way::Mcp { login: McpLogin::Token { .. }, .. } => Login::Token,
            Way::Mcp { login: McpLogin::Oauth, .. } => Login::Oauth,
            Way::Mail => Login::Password,
            Way::Apple => Login::System,
        }
    }

    /// Sign an MCP server in by `login` from now on; another way's sign-in is its own.
    fn sign_in_by(&mut self, to: McpLogin) {
        if let Way::Mcp { login, .. } = &mut self.way {
            *login = to;
        }
    }
}

impl Preset {
    pub fn name(self, l: Lang) -> String {
        match self {
            Preset::Github => "GitHub".into(),
            Preset::Gmail => "Gmail".into(),
            Preset::Notion => "Notion".into(),
            Preset::Calendar => tr!(l, "日历", "Calendar"),
            Preset::Reminders => tr!(l, "提醒事项", "Reminders"),
            Preset::Notes => tr!(l, "备忘录", "Notes"),
            Preset::Custom => tr!(l, "远程 MCP 服务器", "Remote MCP server"),
        }
    }

    /// Its server: the maker's own, or the tests' (`JANUS_CONNECTORS_URL`, `JANUS_MAIL_URL`).
    fn url(self, cfg: &crate::StewardConfig) -> String {
        // The tests' stand-in for every MCP preset, when there is one.
        let stand_in = (!cfg.connectors_url.is_empty())
            .then(|| format!("{}/{}", cfg.connectors_url.trim_end_matches('/'), self.as_str()));
        match self {
            Preset::Calendar | Preset::Reminders | Preset::Notes => String::new(),
            Preset::Gmail => {
                if cfg.mail_url.is_empty() {
                    GMAIL_IMAP.into()
                } else {
                    cfg.mail_url.clone()
                }
            }
            Preset::Github => stand_in.unwrap_or_else(|| "https://api.githubcopilot.com/mcp/".into()),
            Preset::Notion => stand_in.unwrap_or_else(|| "https://mcp.notion.com/mcp".into()),
            Preset::Custom => stand_in.unwrap_or_default(),
        }
    }

    /// Whether it is an app on this Mac, read by `janus-apple`.
    pub fn on_this_mac(self) -> bool {
        match self {
            Preset::Calendar | Preset::Reminders | Preset::Notes => true,
            Preset::Github | Preset::Gmail | Preset::Notion | Preset::Custom => false,
        }
    }

    /// Its way, as a sign-in begins: a server the person added is tried over Streamable HTTP
    /// first and asks for nothing until it refuses.
    fn way(self) -> Way {
        match self {
            Preset::Gmail => Way::Mail,
            Preset::Calendar | Preset::Reminders | Preset::Notes => Way::Apple,
            Preset::Github | Preset::Notion => {
                Way::Mcp { transport: Transport::Http, login: McpLogin::Oauth, era: None }
            }
            Preset::Custom => Way::Mcp { transport: Transport::Http, login: McpLogin::None, era: None },
        }
    }

    /// How often it is collected: always, for an app on this Mac (Notes, whose app is opened for
    /// it, less often); until the person picks another, for an account.
    pub fn default_every(self) -> CollectEvery {
        match self {
            Preset::Github | Preset::Gmail | Preset::Calendar | Preset::Reminders => CollectEvery::Minutes5,
            Preset::Notion | Preset::Notes | Preset::Custom => CollectEvery::Minutes15,
        }
    }

    /// Whether it is an account a collection agent reads (`collect`), not an app on this Mac.
    pub fn is_account(self) -> bool {
        !self.on_this_mac()
    }

    /// What a new connector of it collects until the person says otherwise.
    pub fn default_want(self, l: Lang) -> String {
        match self {
            Preset::Github => tr!(
                l,
                "提到我的、请我审的 PR、指派给我的，以及我参与的讨论有新回复。机器人提的依赖更新和 CI 成功的通知不收，CI 失败的要收。",
                "Mentions of me, pull requests I'm asked to review, what is assigned to me, and new replies in threads I take part in. Not dependency updates from bots, nor CI that passed; CI failures yes."
            ),
            Preset::Gmail => tr!(
                l,
                "收件箱「主要」里别人写给我的邮件，以及我发出的邮件。推广、社交和订阅的通讯不收；已经连上的 GitHub、Notion 发来的通知邮件不收。",
                "Mail people wrote to me in the Primary inbox, and mail I sent. Not promotions, social or newsletters; not the notification mail of GitHub or Notion when they are connected."
            ),
            Preset::Notion => tr!(
                l,
                "我最近看过或改过的页。空页和模板不收。",
                "Pages I recently viewed or edited. Not empty pages or templates."
            ),
            Preset::Custom => tr!(
                l,
                "和我有关、需要我知道或跟进的新内容。",
                "What is new and concerns me: what I should know or follow up."
            ),
            Preset::Calendar | Preset::Reminders | Preset::Notes => String::new(),
        }
    }

    /// The scopes it asks for over OAuth; none lets the server's metadata say.
    fn scopes(self) -> &'static [&'static str] {
        match self {
            Preset::Github => GITHUB_SCOPES,
            _ => &[],
        }
    }

    /// Where the person takes back what they granted, for removing it.
    pub fn revoke_where(self, l: Lang) -> String {
        match self {
            Preset::Github => tr!(
                l,
                "GitHub 的「设置 › 应用 › 已授权的 OAuth 应用」",
                "GitHub’s Settings › Applications › Authorized OAuth Apps"
            ),
            Preset::Gmail => tr!(l, "Google 账号的「应用专用密码」", "your Google Account’s App passwords"),
            Preset::Notion => tr!(l, "Notion 的「设置 › 我的连接」", "Notion’s Settings › My connections"),
            Preset::Calendar => tr!(
                l,
                "macOS 的「系统设置 › 隐私与安全性 › 日历」",
                "macOS’s System Settings › Privacy & Security › Calendars"
            ),
            Preset::Reminders => tr!(
                l,
                "macOS 的「系统设置 › 隐私与安全性 › 提醒事项」",
                "macOS’s System Settings › Privacy & Security › Reminders"
            ),
            Preset::Notes => tr!(
                l,
                "macOS 的「系统设置 › 隐私与安全性 › 自动化 › Janus」",
                "macOS’s System Settings › Privacy & Security › Automation › Janus"
            ),
            Preset::Custom => tr!(l, "这个服务的账号设置", "this service’s account settings"),
        }
    }
}

/// Whose a connector's server is reached and read for: a saved source's, by its id (what the
/// server lists is noted for it, its OAuth token comes from its sign-in file, what it kept is read
/// back), or a preview's in a sign-in flow, before there is a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReadFor {
    Source(String),
    Preview,
}

impl ReadFor {
    /// The source's id; none in a preview.
    pub(crate) fn source(&self) -> Option<&str> {
        match self {
            ReadFor::Source(id) => Some(id),
            ReadFor::Preview => None,
        }
    }
}

/// What a connector signs in with, kept in its sign-in file (`Layout::steward_source_secrets`,
/// `0600`; `SecretsFile`), never in the database, a log or any route's answer: what its way of
/// signing in takes, nothing of another way.
#[derive(Clone, Default)]
pub(crate) enum Secrets {
    /// Nothing: it asks for nothing, macOS allows it, or it is not signed in yet.
    #[default]
    Nothing,
    /// The headers a token login's requests carry, by name.
    Token(BTreeMap<String, String>),
    /// A mail server's app password, for `Connector::account`.
    Password(String),
    Oauth(Box<OauthSecrets>),
}

/// What an OAuth sign-in keeps: the client registered for Janus on the server (DCR; a preset's
/// own is Janus's, `oauth::client`), and the tokens and what they were granted, as rmcp keeps
/// them, once signed in.
#[derive(Clone, Default)]
pub(crate) struct OauthSecrets {
    pub client_id: String,
    pub client_secret: String,
    pub credentials: Option<rmcp::transport::auth::StoredCredentials>,
}

/// A sign-in file: each way's fields side by side, only the one way's filled.
#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SecretsFile {
    #[serde(default)]
    headers: BTreeMap<String, String>,
    #[serde(default)]
    password: String,
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    client_secret: String,
    #[serde(default)]
    credentials: Option<rmcp::transport::auth::StoredCredentials>,
}

impl Secrets {
    /// What file `f` holds for a connector signing in by `login`: what another way left in it
    /// (one signed in otherwise before) is not taken.
    fn of_file(f: SecretsFile, login: Login) -> Secrets {
        match login {
            Login::Token if !f.headers.is_empty() => Secrets::Token(f.headers),
            Login::Password if !f.password.is_empty() => Secrets::Password(f.password),
            Login::Oauth => Secrets::Oauth(Box::new(OauthSecrets {
                client_id: f.client_id,
                client_secret: f.client_secret,
                credentials: f.credentials,
            })),
            _ => Secrets::Nothing,
        }
    }

    fn file(&self) -> SecretsFile {
        match self.clone() {
            Secrets::Nothing => SecretsFile::default(),
            Secrets::Token(headers) => SecretsFile { headers, ..Default::default() },
            Secrets::Password(password) => SecretsFile { password, ..Default::default() },
            Secrets::Oauth(o) => SecretsFile {
                client_id: o.client_id,
                client_secret: o.client_secret,
                credentials: o.credentials,
                ..Default::default()
            },
        }
    }

    /// As the file holds them, for rmcp's store (`oauth::Store`).
    pub(crate) fn to_vec(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(&self.file())
    }

    /// Whether it holds what `login` signs in with.
    pub(crate) fn signed(&self, login: Login) -> bool {
        match (login, self) {
            (Login::None | Login::System, _) => true,
            (Login::Token, Secrets::Token(h)) => !h.is_empty(),
            (Login::Oauth, Secrets::Oauth(o)) => o.credentials.is_some(),
            (Login::Password, Secrets::Password(p)) => !p.is_empty(),
            _ => false,
        }
    }

    /// The headers a token login's requests carry; none for another way.
    pub(crate) fn headers(&self) -> Option<&BTreeMap<String, String>> {
        match self {
            Secrets::Token(h) => Some(h),
            _ => None,
        }
    }

    /// A mail server's app password; empty for another way.
    pub(crate) fn password(&self) -> &str {
        match self {
            Secrets::Password(p) => p,
            _ => "",
        }
    }

    /// What OAuth keeps; an OAuth sign-in from now on when it was another way.
    pub(crate) fn oauth_mut(&mut self) -> &mut OauthSecrets {
        if !matches!(self, Secrets::Oauth(_)) {
            *self = Secrets::Oauth(Box::default());
        }
        match self {
            Secrets::Oauth(o) => o,
            _ => unreachable!("made OAuth just above"),
        }
    }

    /// What OAuth keeps, when it signs in by OAuth.
    pub(crate) fn oauth(&self) -> Option<&OauthSecrets> {
        match self {
            Secrets::Oauth(o) => Some(o),
            _ => None,
        }
    }
}

/// A tool a server listed: its name, what it says it does, and whether it says it only reads.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ToolInfo {
    pub name: String,
    pub description: String,
    pub read_only: bool,
    #[serde(skip)]
    pub schema: Value,
}

impl ToolInfo {
    fn of(t: &Value) -> Option<ToolInfo> {
        Some(ToolInfo {
            name: t["name"].as_str()?.to_string(),
            description: janus_base::text::one_line(t["description"].as_str().unwrap_or_default(), 200),
            read_only: t["annotations"]["readOnlyHint"].as_bool() == Some(true),
            schema: t["inputSchema"].clone(),
        })
    }
}

/// What the connectors keep in memory.
#[derive(Default)]
pub(crate) struct ConnectorState {
    /// The sign-ins and changes under way, by their id (`flow`).
    pending: Mutex<HashMap<String, flow::Pending>>,
    /// The OAuth `state` each sign-in under way waits for, to its id: taken once.
    states: Mutex<HashMap<String, String>>,
    /// Each OAuth source's rmcp manager, which refreshes its access token.
    auth: Mutex<HashMap<String, Arc<rmcp::transport::auth::AuthorizationManager>>>,
    /// What each source's server listed last, for the tools the steward may call.
    tools: Mutex<HashMap<String, Vec<ToolInfo>>>,
}

impl ConnectorState {
    /// Forget everything: the steward is forgotten.
    pub(crate) fn clear(&self) {
        self.pending.lock().unwrap().clear();
        self.states.lock().unwrap().clear();
        self.auth.lock().unwrap().clear();
        self.tools.lock().unwrap().clear();
    }

    /// Forget what is kept of one source: its sign-in or server changed, or it is gone.
    pub(crate) fn drop_source(&self, id: &str) {
        self.auth.lock().unwrap().remove(id);
        self.tools.lock().unwrap().remove(id);
    }
}

/// What an error from a server or its sign-in means for the person.
pub(crate) fn fault_of(e: &anyhow::Error) -> Fault {
    use rmcp::transport::auth::AuthError;
    if e.downcast_ref::<mail::Refused>().is_some() || e.downcast_ref::<apple::Denied>().is_some() {
        return Fault::Login;
    }
    if let Some(r) = e.downcast_ref::<Refused>() {
        return match r.status {
            401 => Fault::Login,
            403 => Fault::Limited,
            _ => Fault::Down,
        };
    }
    match e.downcast_ref::<AuthError>() {
        Some(
            AuthError::AuthorizationRequired
            | AuthError::TokenRefreshRejected(_)
            | AuthError::TokenExpired
            | AuthError::InvalidTokenType(_),
        ) => Fault::Login,
        Some(AuthError::InsufficientScope { .. }) => Fault::Limited,
        _ => Fault::Down,
    }
}

/// The longest a connector's 「想收什么」 may be.
const WANT_MAX: usize = 1000;

/// What the person wants collected from an account, as they wrote it: not too long.
pub(crate) fn checked_want(want: &str) -> Result<String> {
    let want = want.trim();
    if want.chars().count() > WANT_MAX {
        bail!("「想收什么」太长了：最多 {WANT_MAX} 个字");
    }
    Ok(want.to_string())
}

/// Whether `url` is on this Mac: there, plain `http` may be used, and private addresses found by
/// OAuth discovery are allowed.
fn is_loopback(url: &reqwest::Url) -> bool {
    let host = url.host_str().unwrap_or_default().trim_start_matches('[').trim_end_matches(']');
    host == "localhost" || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// A server address the person gave: https, or http on this Mac; no user, password or fragment.
pub(crate) fn check_server_url(url: &str) -> Result<reqwest::Url> {
    let u = reqwest::Url::parse(url.trim()).map_err(|_| anyhow::anyhow!("这不是一个完整的地址，要以 https:// 开头"))?;
    match u.scheme() {
        "https" => {}
        "http" if is_loopback(&u) => {}
        "http" => bail!("要 https 地址，只有本机地址可以用 http"),
        _ => bail!("这不是一个完整的地址，要以 https:// 开头"),
    }
    if !u.username().is_empty() || u.password().is_some() || u.fragment().is_some() {
        bail!("地址里不能带用户名、密码或 #");
    }
    Ok(u)
}

/// The text a tool call answered: its structured content when it gave one, else its text parsed
/// as JSON when it is, else the text. A call the server says failed is an error.
pub(crate) async fn call(b: &Backend, name: &str, args: Value) -> Result<Value> {
    let r = b.call_tool(name, args, WAIT, std::future::pending()).await?;
    let text: Vec<&str> = r["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect();
    let text = text.join("\n");
    if r["isError"].as_bool() == Some(true) {
        bail!("{name}：{}", janus_base::text::one_line(&text, 300));
    }
    if let Some(s) = r.get("structuredContent").filter(|v| v.is_object() || v.is_array()) {
        return Ok(s.clone());
    }
    Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

impl Steward {
    /// Where OAuth sends the person's browser back: the loopback listener's callback.
    pub(crate) fn oauth_redirect(&self) -> String {
        let port = self.k.cfg.addr.rsplit(':').next().unwrap_or("7878");
        format!("http://127.0.0.1:{port}/oauth/steward/callback")
    }

    /// What connector source `id`, signing in by `login`, signs in with; nothing when it has
    /// none saved.
    pub(crate) fn connector_secrets(&self, id: &str, login: Login) -> Result<Secrets> {
        match std::fs::read(self.k.cfg.layout.steward_source_secrets(id)) {
            Ok(bytes) => {
                let f = serde_json::from_slice(&bytes).context("这个账号的登录文件读不懂，请重新登录")?;
                Ok(Secrets::of_file(f, login))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Secrets::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Whether connector source `id` has what signs it in by `login`.
    pub(crate) fn connector_signed(&self, id: &str, login: Login) -> bool {
        self.connector_secrets(id, login).is_ok_and(|x| x.signed(login))
    }

    pub(crate) fn save_connector_secrets(&self, id: &str, s: &Secrets) -> Result<()> {
        janus_base::util::write_private(&self.k.cfg.layout.steward_source_secrets(id), &s.to_vec()?)
    }

    /// Reach the MCP server at `url` over `transport` with `headers`, spoken to as it is `known` to
    /// be, or found out.
    async fn reach(
        &self,
        url: &str,
        transport: Transport,
        known: Option<Era>,
        headers: Vec<(String, String)>,
    ) -> Result<Arc<Backend>> {
        let keys: Vec<String> = headers.iter().map(|(k, _)| k.clone()).collect();
        let server = match transport {
            Transport::Http => janus_library::McpServer::Http { url: url.to_string(), header_keys: keys },
            Transport::Sse => janus_library::McpServer::Sse { url: url.to_string(), header_keys: keys },
        };
        let values = janus_library::McpValues { headers: headers.into_iter().collect(), ..Default::default() };
        let tmp = self.k.cfg.layout.steward_tmp();
        let sandbox = janus_base::layout::Sandbox::new(tmp.clone(), tmp.clone());
        let log = self.k.cfg.layout.steward_log();
        Backend::start(Opening {
            server: &server,
            values: &values,
            sandbox: &sandbox,
            cwd: &tmp,
            log: &|| janus_base::util::open_log(&log),
            known,
            wait: WAIT,
            lang: self.k.language(),
        })
        .await
    }

    /// Source `id`'s server at `url` turned out to speak MCP as `era`: kept with the connector, for
    /// the next time, unless it is at another address by now or gone.
    fn note_era(&self, id: &str, url: &str, era: Option<Era>) -> Result<()> {
        let _acting = self.state.acting.lock().unwrap();
        let Some(mut s) = self.k.db.get::<Source>(id)? else { return Ok(()) };
        let Some(c) = s.connector_mut().filter(|c| c.url == url) else { return Ok(()) };
        if let Way::Mcp { era: kept, .. } = &mut c.way
            && *kept != era
        {
            *kept = era;
            self.k.db.replace(&s, janus_base::util::now_ms())?;
        }
        Ok(())
    }

    /// The headers a connector's requests carry: its preset's own, then its token's or its OAuth
    /// access token.
    fn connector_headers(c: &Connector, secrets: &Secrets, access: Option<String>) -> Vec<(String, String)> {
        let mut h: Vec<(String, String)> = vec![];
        if c.preset == Preset::Github {
            h.push(("X-MCP-Readonly".into(), "true".into()));
            h.push(("X-MCP-Toolsets".into(), GITHUB_TOOLSETS.into()));
        }
        match access {
            Some(t) => h.push(("Authorization".into(), format!("Bearer {t}"))),
            None => h.extend(secrets.headers().into_iter().flatten().map(|(k, v)| (k.clone(), v.clone()))),
        }
        h
    }

    /// Reach source `id`'s server, signed in: with its token, or a fresh OAuth access token.
    pub(crate) async fn open_connector(&self, id: &str, c: &Connector) -> Result<Arc<Backend>> {
        self.open_signed(&ReadFor::Source(id.to_string()), c, &self.connector_secrets(id, c.login())?, None).await
    }

    /// Reach `c`'s server for `whose`, signed in with `secrets` (and `access`, an OAuth access
    /// token already at hand), and note what it lists for a source.
    async fn open_signed(
        &self,
        whose: &ReadFor,
        c: &Connector,
        secrets: &Secrets,
        access: Option<String>,
    ) -> Result<Arc<Backend>> {
        let Way::Mcp { transport, login, era } = &c.way else {
            bail!(zh!("{} 没有可查的工具", c.preset.name(self.k.language())));
        };
        let access = match (login, access, whose) {
            (McpLogin::Oauth, None, ReadFor::Source(id)) => Some(self.access_token(id, c, secrets).await?),
            (McpLogin::Oauth, None, ReadFor::Preview) => bail!("还没有登录"),
            (_, access, _) => access,
        };
        let b = self.reach(&c.url, *transport, *era, Self::connector_headers(c, secrets, access)).await?;
        if let ReadFor::Source(id) = whose
            && b.era() != *era
        {
            janus_base::config::logged(self.note_era(id, &c.url, b.era()), "keeping how a connector speaks MCP");
        }
        if let ReadFor::Source(id) = whose
            && let Ok(tools) = b.tools(WAIT).await
        {
            let tools: Vec<ToolInfo> = tools.iter().filter_map(ToolInfo::of).collect();
            self.state.connectors.tools.lock().unwrap().insert(id.clone(), tools);
        }
        Ok(b)
    }

    /// An app on this Mac is read where there are Apple's apps, and by one source: a second would read the
    /// same events twice.
    fn refuse_missing_or_second(&self, preset: Preset) -> Result<()> {
        if preset.on_this_mac() && !self.k.cfg.features.apple_apps {
            bail!(zh!("{}只能在 Mac 上连接", preset.name(Lang::Zh)));
        }
        if preset.on_this_mac() && self.connector_sources()?.iter().any(|(_, c)| c.preset == preset) {
            bail!(zh!("{}已经加过了：在它的卡片上改", preset.name(Lang::Zh)));
        }
        Ok(())
    }

    /// The connector sources, enabled or not.
    pub(crate) fn connector_sources(&self) -> Result<Vec<(Source, Connector)>> {
        Ok(self
            .k
            .db
            .list::<Source>()?
            .into_iter()
            .filter_map(|s| {
                let c = s.connector().cloned()?;
                Some((s, c))
            })
            .collect())
    }

    /// Who the person is, as their connected accounts say and as they added themselves, each once.
    pub(crate) fn steward_me(&self, settings: &crate::Settings) -> Result<Vec<(String, Option<String>)>> {
        let mut out: Vec<(String, Option<String>)> = vec![];
        for (s, c) in self.connector_sources()? {
            for m in &c.me {
                if !out.iter().any(|(x, _)| x.eq_ignore_ascii_case(m)) {
                    out.push((m.clone(), Some(s.label(self.k.language()))));
                }
            }
        }
        for m in &settings.me {
            if !out.iter().any(|(x, _)| x.eq_ignore_ascii_case(m)) {
                out.push((m.clone(), None));
            }
        }
        Ok(out)
    }

    /// Sign a connector source out: its sign-in file goes, what it collected stays, and it waits
    /// for the person to sign in again, not collected (its card says so from its sign-in).
    pub fn sign_out_connector(&self, id: &str) -> Result<Value> {
        let source = self.k.db.get::<Source>(id)?.context("没有这个信息源")?;
        let c = source.connector().context("这个信息源不是连接的账号")?;
        if c.way == Way::Apple {
            bail!("macOS 的授权在「系统设置 › 隐私与安全性」里收回，不用退出登录");
        }
        crate::remove_kept(&self.k.cfg.layout.steward_source_secrets(id))?;
        self.state.connectors.drop_source(id);
        self.forget_collected(Some(id))?;
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// The collection of connector `c` of source `id` to begin at `pace`, when it is due: its
    /// `every` since the last one that went well or that Janus began, one missed or failed made up
    /// for once as Janus is opened; or now but not twice in a minute, of which the person's own asking counts
    /// only one that went well.
    pub(crate) fn connector_due(&self, id: &str, c: &Connector, pace: Pace) -> Result<Option<Try>> {
        let now = janus_base::util::now_ms();
        let at_once = Try { slot: now, at: now, made_up: false };
        let check = || Ok::<_, anyhow::Error>(self.k.db.checks()?.remove(id));
        Ok(match pace {
            Pace::First => Some(at_once),
            // One that came to nothing is tried again when the person asks.
            Pace::Asked => check()?.and_then(|c| c.went).is_none_or(|at| now - at >= 60_000).then_some(at_once),
            Pace::Now => {
                let kept = check()?.map(|c| c.went.unwrap_or(0).max(c.tried.at));
                let last = self.state.collected.lock().unwrap().get(id).map(|c| c.at).max(kept);
                last.is_none_or(|at| now - at >= 60_000).then_some(at_once)
            }
            Pace::WhenDue => match check()? {
                Some(k) => {
                    let slot = self.next_check(c, &k);
                    self.k.opening.due(slot, k.went, Some(&k.tried))
                }
                None => Some(at_once),
            },
        })
    }

    /// When connector `c`, collected as `k` says, is collected again on its own.
    pub(crate) fn next_check(&self, c: &Connector, k: &Check) -> i64 {
        self.k.opening.slot_every(c.every.millis(), k.went, Some(&k.tried)).unwrap_or(k.tried.slot)
    }

    /// Collect source `id` now, in the background: once it is connected or switched to collecting,
    /// the first collection does not wait for its turn.
    pub(crate) fn collect_first(self: &Arc<Self>, id: &str) {
        janus_base::config::logged(self.forget_collected(Some(id)), "forgetting a connector's last collection");
        let (app, id) = (self.clone(), id.to_string());
        tokio::spawn(async move {
            let collected = app.collect_steward_one(&id).await;
            janus_base::config::logged(collected, "connector first collection");
        });
    }

    /// Collect an app on this Mac, source `id`, when it is due: read it by its fixed rules from
    /// where the last collection got to. None when it was not collected (not due, collecting
    /// already, paused, consent withdrawn); otherwise how it went, noted before the source is let
    /// go (`note_collected`), as `collect_accounts` does.
    pub(crate) async fn collect_apple(self: &Arc<Self>, id: &str, pace: Pace) -> Result<Option<(usize, bool)>> {
        let Some(source) = self.k.db.get::<Source>(id)?.filter(|s| s.enabled) else { return Ok(None) };
        let Some(c) = source.connector().cloned().filter(|c| c.uses == Use::Collect && c.way == Way::Apple) else {
            return Ok(None);
        };
        if self.steward_settings()?.consented_at.is_none() {
            return Ok(None);
        }
        let Some(due) = self.connector_due(id, &c, pace)? else { return Ok(None) };
        let Some(_busy) = self.state.sources.try_hold(id) else { return Ok(None) };
        self.note_collecting(id, pace, &due)?;
        let read = async {
            let now = janus_base::util::now_ms();
            let since = self.k.db.latest_item_at(id)?.map_or(now - FIRST_MS, |t| t.max(now - FIRST_MS));
            let items = apple::gather(self, id, c.preset, since).await?;
            self.k.db.keep_items(id, &items, &[])
        };
        self.note_collected(id, read.await.map(Some))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_addresses_are_https_or_on_this_mac() {
        assert!(check_server_url("https://kb.example.com/mcp").is_ok());
        assert!(check_server_url("http://127.0.0.1:9000/mcp").is_ok());
        assert!(check_server_url("http://localhost:9000/mcp").is_ok());
        assert!(check_server_url("http://kb.example.com/mcp").is_err());
        assert!(check_server_url("https://user:pw@kb.example.com/mcp").is_err());
        assert!(check_server_url("ftp://kb.example.com").is_err());
        assert!(check_server_url("kb.example.com").is_err());
    }

    #[test]
    fn only_tools_marked_read_only_count_as_such() {
        let t = |a: Value| ToolInfo::of(&json!({ "name": "x", "annotations": a })).unwrap().read_only;
        assert!(t(json!({ "readOnlyHint": true })));
        assert!(!t(json!({ "readOnlyHint": false })));
        assert!(!t(json!({})));
        assert!(!t(json!({ "readOnlyHint": "true" })));
    }

    #[test]
    fn a_refusal_tells_login_from_limit_from_down() {
        let refused = |status| anyhow::Error::from(janus_library::testkit::refused(status));
        assert_eq!(fault_of(&refused(401)), Fault::Login);
        assert_eq!(fault_of(&refused(403)), Fault::Limited);
        assert_eq!(fault_of(&refused(502)), Fault::Down);
        assert_eq!(fault_of(&refused(401).context("收 Gmail")), Fault::Login);
        assert_eq!(fault_of(&rmcp::transport::auth::AuthError::AuthorizationRequired.into()), Fault::Login);
        assert_eq!(fault_of(&anyhow::anyhow!("连不上服务器")), Fault::Down);
    }

    /// A sign-in that could not be removed is not said to be gone: signing out fails, the file
    /// stays, and signing out again once it can goes through; one gone already is fine.
    #[tokio::test]
    async fn a_sign_in_that_cannot_be_removed_is_not_said_gone() {
        let (app, _) = crate::tests::ready("signout-stuck");
        let source = Source {
            id: "s-gmail".into(),
            name: "Gmail".into(),
            enabled: true,
            reads: crate::Reads::Connector(Connector::sample(Preset::Gmail)),
            created_at: 0,
        };
        app.k.db.put(&source, 0).unwrap();
        let file = app.k.cfg.layout.steward_source_secrets("s-gmail");
        let dir = file.parent().unwrap();
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(&file, "{}").unwrap();
        janus_base::testkit::system::set_writable(dir, false);
        let refused = app.sign_out_connector("s-gmail");
        janus_base::testkit::system::set_writable(dir, true);
        assert!(refused.unwrap_err().to_string().contains("删不掉"));
        assert!(file.exists());
        app.sign_out_connector("s-gmail").unwrap();
        assert!(!file.exists());
        app.sign_out_connector("s-gmail").unwrap();
        // Signed out, it is said from its sign-in, the one place that says it: no collection is
        // kept for it, none is tried, and its card asks to sign in.
        assert!(!app.state.collected.lock().unwrap().contains_key("s-gmail"));
        assert!(app.collect_accounts(Some("s-gmail"), Pace::Now).await.unwrap().is_empty());
        let view = app.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
        let card = &view["sources"].as_array().unwrap().iter().find(|s| s["id"] == "s-gmail").unwrap()["connector"];
        assert_eq!(card["status"]["kind"], "login", "{card}");
    }

    /// A connector is stored with only what its preset does not say of its way, and read back
    /// as it was; an MCP server stored signing in by a mail password is refused.
    #[test]
    fn a_connector_stores_only_the_way_its_preset_does_not_say() {
        let stored = |c: &Connector| serde_json::to_value(c).unwrap();
        let mut github = Connector::sample(Preset::Github);
        assert_eq!((stored(&github).get("transport"), &stored(&github)["login"]), (None, &json!("oauth")));
        github.sign_in_by(McpLogin::Token { header: "X-Token".into() });
        assert_eq!(stored(&github)["header"], "X-Token");
        let gmail = Connector::sample(Preset::Gmail);
        let v = stored(&gmail);
        assert!(v.get("transport").is_none() && v.get("login").is_none() && v.get("header").is_none(), "{v}");
        let mut custom = Connector::sample(Preset::Custom);
        if let Way::Mcp { transport, .. } = &mut custom.way {
            *transport = Transport::Sse;
        }
        assert_eq!(stored(&custom)["transport"], "sse");
        for c in [github, gmail, custom] {
            assert_eq!(serde_json::from_value::<Connector>(stored(&c)).unwrap(), c);
        }
        let mut wrong = stored(&Connector::sample(Preset::Notion));
        wrong["login"] = json!("password");
        assert!(serde_json::from_value::<Connector>(wrong).is_err());
    }

    /// A sign-in file gives only what the connector's way signs in with: what another way left
    /// in it (signed in otherwise before) is neither taken nor written back.
    #[test]
    fn a_sign_in_file_gives_only_what_its_way_signs_in_with() {
        let file = || -> SecretsFile {
            serde_json::from_value(json!({ "headers": { "X-Token": "t" }, "password": "p", "clientId": "c" })).unwrap()
        };
        let token = Secrets::of_file(file(), Login::Token);
        assert!(token.signed(Login::Token) && !token.signed(Login::Oauth));
        assert_eq!(token.password(), "");
        let written: Value = serde_json::from_slice(&token.to_vec().unwrap()).unwrap();
        assert_eq!((&written["password"], &written["clientId"]), (&json!(""), &json!("")), "{written}");
        let oauth = Secrets::of_file(file(), Login::Oauth);
        assert!(oauth.headers().is_none() && !oauth.signed(Login::Oauth), "registered, not signed in yet");
        assert_eq!(oauth.oauth().unwrap().client_id, "c");
        assert_eq!(Secrets::of_file(file(), Login::Password).password(), "p");
        assert!(Secrets::of_file(SecretsFile::default(), Login::Token).headers().is_none());
        assert!(Secrets::Nothing.signed(Login::System) && !Secrets::Nothing.signed(Login::Password));
    }

    /// The pace is said, not read from which sources are asked for: on the minute's tick a
    /// connector waits for its `every`; asked now, it goes once a minute has passed.
    #[test]
    fn a_connector_is_due_at_the_pace_it_is_asked_at() {
        let (app, _) = crate::tests::ready("connector-pace");
        let c = Connector::sample(Preset::Gmail);
        let collected = |ago: i64| app.k.db.note_check_went("s", janus_base::util::now_ms() - ago).unwrap();
        let due = |pace| app.connector_due("s", &c, pace).unwrap().is_some();
        assert!(due(Pace::WhenDue));
        collected(2 * 60_000);
        assert!(!due(Pace::WhenDue));
        assert!(due(Pace::Now));
        collected(10_000);
        assert!(!due(Pace::Now) && !due(Pace::Asked));
        collected(2 * 60_000);
        let at = janus_base::util::now_ms();
        app.k.db.note_check("s", &Try { slot: at, at, made_up: false }).unwrap();
        assert!(!due(Pace::Now) && due(Pace::Asked), "the last came to nothing");
    }

    /// A preview reads for no source: an OAuth one not signed in yet is refused before anything
    /// is read from a sign-in file or noted under an empty id.
    #[tokio::test]
    async fn a_preview_reads_for_no_source() {
        let (app, _) = crate::tests::ready("connector-preview");
        let c = Connector::sample(Preset::Github);
        assert_eq!(c.login(), Login::Oauth);
        let Err(refused) = app.open_signed(&ReadFor::Preview, &c, &Secrets::default(), None).await else {
            panic!("a preview not signed in was reached")
        };
        assert!(refused.to_string().contains("还没有登录"), "{refused}");
        assert!(app.state.connectors.tools.lock().unwrap().is_empty());
        assert_eq!(ReadFor::Source("s".into()).source(), Some("s"));
        assert_eq!(ReadFor::Preview.source(), None);
    }
}
