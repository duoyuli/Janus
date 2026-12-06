//! The steward's connectors: the person's accounts it reads. GitHub and Notion are presets on
//! their makers' own MCP servers, signed in through the browser (GitHub with Janus's own OAuth
//! app, Notion registering one); Gmail is read over IMAP with the person's address and an app
//! password (`mail`); Calendar, Reminders and Notes on this Mac are read by `janus-apple` once
//! macOS allowed it (`apple`); the person can add any other MCP server reached over Streamable
//! HTTP or SSE. Nothing else runs on this Mac for them.
//!
//! - Only the tools a server marks read-only (`readOnlyHint`) can be turned on; the others are
//!   locked, and every call is checked against the source's list again.
//! - A preset collects by its recipe (`recipes`): items like any source's, through the rules of
//!   what is never read (`privacy`); what is skipped stays here as a title and a reason.
//! - Any connector can be looked into while the steward answers the person (`lookup`).
//! - The sign-in (a header's value, an app password, an OAuth client and its tokens) is in its own file
//!   under Janus home (`Layout::steward_source_secrets`); access tokens only in memory. OAuth is
//!   rmcp's (`oauth`), its callback on the loopback listener only.
// @project-doc docs/domains/20261202-steward.md#connectors

use super::Source;
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::orchestrator::mcp_client::{Backend, Refused};
use crate::wire::wire_enum;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod apple;
mod flow;
pub(crate) mod lookup;
mod mail;
mod oauth;
mod recipes;
mod view;

pub use flow::{ConnectAsk, ConnectChoice};
pub(crate) use oauth::callback_page;
pub(crate) use recipes::Why;
pub use view::{AllowAsk, PrivacyAsk};

/// How long reaching a server and one call to it may take.
const WAIT: Duration = Duration::from_secs(30);
/// What the GitHub preset asks its server for: only what it reads, and nothing that writes.
const GITHUB_TOOLSETS: &str = "context,notifications,issues,pull_requests,repos";
/// What the GitHub preset asks GitHub for: reading notifications, and nothing that writes.
const GITHUB_SCOPES: &[&str] = &["notifications"];
/// Gmail's IMAP server.
const GMAIL_IMAP: &str = "imaps://imap.gmail.com:993";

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
    /// How a connector's server is reached.
    #[derive(Default)]
    pub enum Transport {
        /// MCP over Streamable HTTP.
        #[default]
        Http = "http",
        /// MCP over the older SSE transport.
        Sse = "sse",
        /// A mail server over IMAP (`mail`): no tools, only its preset's recipe.
        Imap = "imap",
        /// An app on this Mac, through `janus-apple` (`apple`): no tools, only its preset's recipe.
        Apple = "apple",
    }
}

wire_enum! {
    /// How a connector signs in.
    pub enum Login {
        /// It asks for nothing.
        None = "none",
        /// A token or another value in one header (`Connector::header`).
        Token = "token",
        /// OAuth, through the person's browser (`oauth`).
        Oauth = "oauth",
        /// An address and an app password, for a mail server (`Connector::account`, `Secrets::password`).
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
        /// It also collects from it on its own, by its preset's recipe.
        Collect = "collect",
    }
}

wire_enum! {
    /// What a preset collects, or leaves aside, each one the person turns on or off.
    pub enum Read {
        // GitHub's notifications, by why they came.
        Mentions = "mentions",
        Reviews = "reviews",
        Assigned = "assigned",
        Participating = "participating",
        Watching = "watching",
        /// Dependency updates opened by bots (Dependabot, Renovate) are skipped.
        SkipBots = "skip_bots",
        /// CI notifications are skipped, but for failures.
        SkipCi = "skip_ci",
        // Gmail's inbox categories, and what the person sent.
        Primary = "primary",
        Sent = "sent",
        Social = "social",
        Promotions = "promotions",
        Updates = "updates",
        Forums = "forums",
        // Notion's pages.
        Recent = "recent",
        Favorites = "favorites",
        /// Empty pages and templates are skipped.
        SkipEmpty = "skip_empty",
        // Calendar's events, but invitations declined and calendars subscribed to.
        Events = "events",
        SkipDeclined = "skip_declined",
        SkipSubscribed = "skip_subscribed",
        // Reminders open, and those done lately.
        Todo = "todo",
        Done = "done",
        // Notes changed lately, but empty ones.
        Edited = "edited",
        SkipBlank = "skip_blank",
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

/// A connector source's server, how it signs in and what it reads (`Source::connector`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connector {
    pub preset: Preset,
    pub url: String,
    pub transport: Transport,
    pub login: Login,
    /// The header a token goes in, for `Login::Token`: `Authorization` takes `Bearer <token>`.
    pub header: String,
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
    /// What its preset collects.
    pub reads: Vec<Read>,
    /// Keep only who sent it and its title, no text.
    pub titles_only: bool,
    /// The connectors whose own notifications it collects too, though they come from there
    /// already (Gmail and GitHub's mail).
    pub both: Vec<Preset>,
    /// When the person last signed in.
    pub signed_at: i64,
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
    fn url(self, cfg: &crate::orchestrator::Config) -> String {
        if self.on_this_mac() {
            return String::new();
        }
        if self == Preset::Gmail {
            return if cfg.mail_url.is_empty() { GMAIL_IMAP.into() } else { cfg.mail_url.clone() };
        }
        if !cfg.connectors_url.is_empty() {
            return format!("{}/{}", cfg.connectors_url.trim_end_matches('/'), self.as_str());
        }
        match self {
            Preset::Github => "https://api.githubcopilot.com/mcp/".into(),
            Preset::Notion => "https://mcp.notion.com/mcp".into(),
            _ => String::new(),
        }
    }

    /// Whether it is an app on this Mac, read by `janus-apple`.
    pub fn on_this_mac(self) -> bool {
        matches!(self, Preset::Calendar | Preset::Reminders | Preset::Notes)
    }

    fn login(self) -> Login {
        match self {
            Preset::Gmail => Login::Password,
            Preset::Custom => Login::None,
            Preset::Github | Preset::Notion => Login::Oauth,
            Preset::Calendar | Preset::Reminders | Preset::Notes => Login::System,
        }
    }

    fn transport(self) -> Transport {
        match self {
            Preset::Gmail => Transport::Imap,
            Preset::Calendar | Preset::Reminders | Preset::Notes => Transport::Apple,
            _ => Transport::Http,
        }
    }

    /// How often it is collected: Notes, whose app is opened for it, less often.
    pub fn every(self) -> Duration {
        match self {
            Preset::Github | Preset::Gmail | Preset::Calendar | Preset::Reminders => Duration::from_secs(5 * 60),
            Preset::Notion | Preset::Notes | Preset::Custom => Duration::from_secs(15 * 60),
        }
    }

    /// What the person can turn on or off, in the order the sheet lists them; and what is on at
    /// first. A custom server collects nothing.
    pub fn reads(self) -> &'static [Read] {
        use Read::*;
        match self {
            Preset::Github => &[Mentions, Reviews, Assigned, Participating, Watching, SkipBots, SkipCi],
            Preset::Gmail => &[Primary, Sent, Social, Promotions, Updates, Forums],
            Preset::Notion => &[Recent, Favorites, SkipEmpty],
            Preset::Calendar => &[Events, SkipDeclined, SkipSubscribed],
            Preset::Reminders => &[Todo, Done],
            Preset::Notes => &[Edited, SkipBlank],
            Preset::Custom => &[],
        }
    }

    pub fn default_reads(self) -> Vec<Read> {
        use Read::*;
        match self {
            Preset::Github => vec![Mentions, Reviews, Assigned, Participating, SkipBots, SkipCi],
            Preset::Gmail => vec![Primary, Sent],
            Preset::Notion => vec![Recent, SkipEmpty],
            Preset::Calendar => vec![Events, SkipDeclined, SkipSubscribed],
            Preset::Reminders => vec![Todo, Done],
            Preset::Notes => vec![Edited, SkipBlank],
            Preset::Custom => vec![],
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

impl Read {
    /// Whether turning it on leaves something aside rather than reading it.
    pub fn skips(self) -> bool {
        matches!(
            self,
            Read::SkipBots
                | Read::SkipCi
                | Read::SkipEmpty
                | Read::SkipDeclined
                | Read::SkipSubscribed
                | Read::SkipBlank
        )
    }

    pub fn label(self, l: Lang) -> String {
        match self {
            Read::Mentions => tr!(l, "提到我", "Mentions of me"),
            Read::Reviews => tr!(l, "请我审的 PR", "Reviews requested of me"),
            Read::Assigned => tr!(l, "指派给我的", "Assigned to me"),
            Read::Participating => tr!(l, "我参与的讨论有新回复", "Threads I take part in"),
            Read::Watching => tr!(l, "我关注的仓库的所有动态", "Everything in repositories I watch"),
            Read::SkipBots => tr!(l, "机器人提的依赖更新", "Dependency updates from bots"),
            Read::SkipCi => tr!(l, "CI 成功的通知", "CI notifications that passed"),
            Read::Primary => tr!(l, "收件箱「主要」", "Inbox: Primary"),
            Read::Sent => tr!(l, "我发出的邮件", "Mail I sent"),
            Read::Social => tr!(l, "社交", "Social"),
            Read::Promotions => tr!(l, "推广", "Promotions"),
            Read::Updates => tr!(l, "动态", "Updates"),
            Read::Forums => tr!(l, "论坛", "Forums"),
            Read::Recent => tr!(l, "我最近看过或改过的页", "Pages I recently viewed or edited"),
            Read::Favorites => tr!(l, "我收藏的页", "My favorite pages"),
            Read::SkipEmpty => tr!(l, "空页和模板", "Empty pages and templates"),
            Read::Events => tr!(l, "日程：过去一天和之后两周", "Events: the last day and the next two weeks"),
            Read::SkipDeclined => tr!(l, "我拒绝了的邀请", "Invitations I declined"),
            Read::SkipSubscribed => tr!(l, "订阅的日历、生日和节假日", "Subscribed calendars, birthdays and holidays"),
            Read::Todo => tr!(l, "没完成的提醒", "Open reminders"),
            Read::Done => tr!(l, "最近 7 天完成的", "Done in the last 7 days"),
            Read::Edited => tr!(l, "最近改过的备忘录", "Notes changed lately"),
            Read::SkipBlank => tr!(l, "空的备忘录", "Empty notes"),
        }
    }

    pub fn sub(self, l: Lang) -> String {
        match self {
            Read::Watching => tr!(l, "很多，一般不需要", "A lot; rarely needed"),
            Read::SkipBots => tr!(l, "Dependabot、Renovate 等", "Dependabot, Renovate and the like"),
            Read::SkipCi => tr!(l, "失败的照收", "Failures are still read"),
            Read::Sent => tr!(l, "帮管家知道你答应过什么", "So the steward knows what you promised"),
            Read::Updates => tr!(l, "账单、订单、通知类", "Bills, orders, notices"),
            Read::SkipSubscribed => tr!(l, "比如节假日、体育赛程", "Such as public holidays or fixtures"),
            Read::Done => tr!(l, "帮管家知道哪些事已经办完", "So the steward knows what is done"),
            _ => String::new(),
        }
    }
}

/// What a connector's sign-in file holds (`Layout::steward_source_secrets`, `0600`): never in
/// the database, a log or any route's answer.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Secrets {
    /// The headers its requests carry, by name (a token login's).
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// A mail server's app password, for `Connector::account`.
    #[serde(default)]
    pub password: String,
    /// The OAuth client registered for Janus on the server (DCR); a preset's own is Janus's
    /// (`oauth::client`).
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
    /// The OAuth tokens and what they were granted, as rmcp keeps them.
    #[serde(default)]
    pub credentials: Option<rmcp::transport::auth::StoredCredentials>,
}

impl Secrets {
    /// Whether it holds what `login` signs in with.
    pub(crate) fn signed(&self, login: Login) -> bool {
        match login {
            Login::None => true,
            Login::Token => !self.headers.is_empty(),
            Login::Oauth => self.credentials.is_some(),
            Login::Password => !self.password.is_empty(),
            Login::System => true,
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
            description: crate::text::one_line(t["description"].as_str().unwrap_or_default(), 200),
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
    /// The sources being collected now.
    busy: Mutex<HashSet<String>>,
    /// What each source's server listed last, for the tools the steward may call.
    tools: Mutex<HashMap<String, Vec<ToolInfo>>>,
    /// The sources the wake under way looked into.
    pub(crate) looked: Mutex<Vec<crate::db::Looked>>,
}

impl ConnectorState {
    /// Forget everything: the steward is forgotten.
    pub(crate) fn clear(&self) {
        self.pending.lock().unwrap().clear();
        self.states.lock().unwrap().clear();
        self.auth.lock().unwrap().clear();
        self.tools.lock().unwrap().clear();
        self.looked.lock().unwrap().clear();
    }

    /// Forget what is kept of one source: its sign-in or server changed, or it is gone.
    pub(crate) fn drop_source(&self, id: &str) {
        self.auth.lock().unwrap().remove(id);
        self.tools.lock().unwrap().remove(id);
    }
}

/// While a source is collected: the next collection of it waits for none and skips it.
struct Busy<'a>(&'a ConnectorState, String);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.busy.lock().unwrap().remove(&self.1);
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
    let r = b.request("tools/call", json!({ "name": name, "arguments": args }), WAIT).await?;
    let text: Vec<&str> = r["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect();
    let text = text.join("\n");
    if r["isError"].as_bool() == Some(true) {
        bail!("{name}：{}", crate::text::one_line(&text, 300));
    }
    if let Some(s) = r.get("structuredContent").filter(|v| v.is_object() || v.is_array()) {
        return Ok(s.clone());
    }
    Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

impl App {
    /// Where OAuth sends the person's browser back: the loopback listener's callback.
    pub(crate) fn oauth_redirect(&self) -> String {
        let port = self.cfg.addr.rsplit(':').next().unwrap_or("7878");
        format!("http://127.0.0.1:{port}/oauth/steward/callback")
    }

    /// A connector source's sign-in; empty when it has none saved.
    pub(crate) fn connector_secrets(&self, id: &str) -> Result<Secrets> {
        match std::fs::read(self.cfg.layout.steward_source_secrets(id)) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("连接器的登录文件读不懂"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Secrets::default()),
            Err(e) => Err(e.into()),
        }
    }

    pub(crate) fn save_connector_secrets(&self, id: &str, s: &Secrets) -> Result<()> {
        crate::util::write_private(&self.cfg.layout.steward_source_secrets(id), &serde_json::to_vec(s)?)
    }

    /// Reach a connector's server with `headers` and initialize it.
    async fn reach(&self, c: &Connector, headers: Vec<(String, String)>) -> Result<Arc<Backend>> {
        let keys: Vec<String> = headers.iter().map(|(k, _)| k.clone()).collect();
        let server = match c.transport {
            Transport::Http => crate::library::McpServer::Http { url: c.url.clone(), header_keys: keys },
            Transport::Sse => crate::library::McpServer::Sse { url: c.url.clone(), header_keys: keys },
            Transport::Imap => bail!("这是邮件服务器，不是 MCP 服务器"),
            Transport::Apple => bail!("这是这台 Mac 上的应用，不是 MCP 服务器"),
        };
        let values = crate::library::McpValues { headers: headers.into_iter().collect(), ..Default::default() };
        let tmp = self.cfg.layout.steward_tmp();
        let sandbox = crate::layout::Sandbox { home: tmp.clone(), tmp: tmp.clone() };
        let log = self.cfg.layout.steward_log();
        Backend::start(&server, &values, &sandbox, &tmp, || crate::util::open_log(&log), WAIT).await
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
            None => h.extend(secrets.headers.iter().map(|(k, v)| (k.clone(), v.clone()))),
        }
        h
    }

    /// Reach source `id`'s server, signed in: with its token, or a fresh OAuth access token.
    pub(crate) async fn open_connector(&self, id: &str, c: &Connector) -> Result<Arc<Backend>> {
        self.open_signed(id, c, &self.connector_secrets(id)?, None).await
    }

    /// Reach `c`'s server signed in with `secrets` (and `access`, an OAuth access token already
    /// at hand), and note what it lists for source `id` when there is one.
    async fn open_signed(
        &self,
        id: &str,
        c: &Connector,
        secrets: &Secrets,
        access: Option<String>,
    ) -> Result<Arc<Backend>> {
        if matches!(c.transport, Transport::Imap | Transport::Apple) {
            bail!("{} 没有可查的工具", c.preset.name(self.language()));
        }
        let access = match (c.login, access) {
            (Login::Oauth, None) => Some(self.access_token(id, c, secrets).await?),
            (_, access) => access,
        };
        let b = self.reach(c, Self::connector_headers(c, secrets, access)).await?;
        if !id.is_empty()
            && let Ok(tools) = b.tools(WAIT).await
        {
            let tools: Vec<ToolInfo> = tools.iter().filter_map(ToolInfo::of).collect();
            self.steward.connectors.tools.lock().unwrap().insert(id.to_string(), tools);
        }
        Ok(b)
    }

    /// The connector sources, enabled or not.
    /// An app on this Mac is read by one source: a second would read the same events twice.
    fn refuse_second(&self, preset: Preset) -> Result<()> {
        if preset.on_this_mac() && self.connector_sources()?.iter().any(|(_, c)| c.preset == preset) {
            bail!("{}已经加过了：在它的卡片上改", preset.name(Lang::Zh));
        }
        Ok(())
    }

    pub(crate) fn connector_sources(&self) -> Result<Vec<(Source, Connector)>> {
        Ok(self
            .db
            .list::<Source>()?
            .into_iter()
            .filter_map(|s| {
                let c = s.connector.clone()?;
                Some((s, c))
            })
            .collect())
    }

    /// Who the person is, as their connected accounts say and as they added themselves, each once.
    pub(crate) fn steward_me(&self, settings: &super::Settings) -> Result<Vec<(String, Option<String>)>> {
        let mut out: Vec<(String, Option<String>)> = vec![];
        for (s, c) in self.connector_sources()? {
            for m in &c.me {
                if !out.iter().any(|(x, _)| x.eq_ignore_ascii_case(m)) {
                    out.push((m.clone(), Some(s.name.clone())));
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
    /// for the person to sign in again.
    pub fn sign_out_connector(&self, id: &str) -> Result<Value> {
        let source = self.db.get::<Source>(id)?.context("没有这个信息源")?;
        let c = source.connector.as_ref().context("这个信息源不是连接的账号")?;
        if c.login == Login::System {
            bail!("macOS 的授权在「系统设置 › 隐私与安全性」里收回，不用退出登录");
        }
        super::remove_kept(&self.cfg.layout.steward_source_secrets(id))?;
        self.steward.connectors.drop_source(id);
        self.steward.collected.lock().unwrap().insert(
            id.to_string(),
            super::sources::Collected { at: crate::util::now_ms(), error: None, fault: Some(Fault::Login) },
        );
        self.steward_changed();
        Ok(json!({ "ok": true }))
    }

    /// Collect connector source `id` when it is due (`every`, or now when `force`): run its
    /// preset's recipe from where the last collection got to, keep what the rules let through and
    /// note what they did not. None when it was not collected (not due, collecting already, paused,
    /// only looked into, consent withdrawn); how many items are new or changed otherwise.
    pub(crate) async fn collect_connector(self: &Arc<Self>, id: &str, force: bool) -> Result<Option<usize>> {
        let Some(source) = self.db.get::<Source>(id)?.filter(|s| s.enabled) else { return Ok(None) };
        let Some(c) = source.connector.clone().filter(|c| c.uses == Use::Collect) else { return Ok(None) };
        let settings = self.steward_settings()?;
        if settings.consented_at.is_none() {
            return Ok(None);
        }
        let last = self.steward.collected.lock().unwrap().get(id).map(|c| c.at);
        let gap = if force { 60_000 } else { c.preset.every().as_millis() as i64 };
        if last.is_some_and(|at| crate::util::now_ms() - at < gap) {
            return Ok(None);
        }
        if !self.steward.connectors.busy.lock().unwrap().insert(id.to_string()) {
            return Ok(None);
        }
        let _busy = Busy(&self.steward.connectors, id.to_string());
        let found =
            self.gather_signed(id, &c, &self.connector_secrets(id)?, None, &source, recipes::Span::Collect).await?;
        let new = self.keep_found(&source, &c, found)?;
        Ok(Some(new))
    }

    /// Run `c`'s recipe for `source`, signed in with `secrets` (and `access`, an OAuth access
    /// token already at hand): over IMAP, through `janus-apple`, or through its MCP server reached
    /// for it.
    pub(crate) async fn gather_signed(
        &self,
        id: &str,
        c: &Connector,
        secrets: &Secrets,
        access: Option<String>,
        source: &Source,
        span: recipes::Span,
    ) -> Result<Vec<recipes::Found>> {
        if c.transport == Transport::Imap {
            let a = mail::Account { url: &c.url, address: &c.account, password: &secrets.password };
            return recipes::gather(self, &recipes::Via::Mail(a), source, c, span).await;
        }
        if c.transport == Transport::Apple {
            return recipes::gather(self, &recipes::Via::Apple, source, c, span).await;
        }
        let b = self.open_signed(id, c, secrets, access).await?;
        let found = recipes::gather(self, &recipes::Via::Mcp(&b), source, c, span).await;
        b.stop();
        found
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
        let refused = |status| anyhow::Error::from(Refused::for_test(status));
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
        use std::os::unix::fs::PermissionsExt;
        let (app, _) = crate::steward::tests::ready("signout-stuck");
        let source = Source {
            id: "s-gmail".into(),
            kind: super::super::SourceKind::Connector,
            name: "Gmail".into(),
            enabled: true,
            path: String::new(),
            records: vec![],
            janus: vec![],
            apps: vec![],
            connector: Some(Connector::sample(Preset::Gmail)),
            created_at: 0,
        };
        app.db.put(&source, 0).unwrap();
        let file = app.cfg.layout.steward_source_secrets("s-gmail");
        let dir = file.parent().unwrap();
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(&file, "{}").unwrap();
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let refused = app.sign_out_connector("s-gmail");
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(refused.unwrap_err().to_string().contains("删不掉"));
        assert!(file.exists());
        app.sign_out_connector("s-gmail").unwrap();
        assert!(!file.exists());
        app.sign_out_connector("s-gmail").unwrap();
    }
}
