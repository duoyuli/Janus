//! Connecting an account, signing one in again, or changing what one reads: a sign-in under way
//! (`Pending`) kept in memory, never in the database, until the person finishes it. It is
//! reached, signed in and its tools listed before anything is saved; cancelled or left half an
//! hour, it is gone with whatever it held.

use super::oauth::{self, Store};
use super::{
    Connector, Login, McpLogin, Preset, Secrets, ToolInfo, Transport, Use, WAIT, Way, apple, call, check_server_url,
    fault_of, mail,
};
use crate::Source;
use crate::Steward;
use anyhow::{Context, Result, bail};
use janus_base::lang::Lang;
use janus_base::problem::{Problem, account};
use janus_base::tr;
use janus_base::util::{new_id, now_ms};
use janus_base::wire_enum;
use janus_base::zh;
use janus_library::mcp::client::Backend;
use janus_library::mcp::era::Era;
use janus_library::mcp::web::Refused;
use rmcp::transport::auth::AuthorizationManager;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// How long a sign-in under way is kept, and how long its OAuth `state` is good for.
const PENDING_MS: i64 = 30 * 60 * 1000;
const STATE_MS: i64 = 10 * 60 * 1000;

wire_enum! {
    /// Where signing in stands, as the sheet shows it (`Stage::signed`).
    pub enum Signed {
        /// It has to: a token, a password, the browser, or macOS's question.
        Needed = "needed",
        /// The browser is open; Janus waits for it to come back.
        Waiting = "waiting",
        /// Signed in and reached, or nothing to sign in with.
        Done = "done",
    }
}

/// What reaching `c`'s server failed with, as the person can act on it.
fn reach_failed(e: &anyhow::Error, c: &Connector, l: Lang) -> Problem {
    let raw = format!("{e:#}");
    account::failed(&raw, &c.preset.name(l), l).unwrap_or_else(|| Problem::of_error(e, l))
}

/// Where a sign-in under way stands, each stage with what only it has. It changes only through
/// `enter`; only a sign-in that `Reached` its server can be saved.
enum Stage {
    /// It has to sign in: a token, a password, the browser, or macOS's question; `error` says why
    /// the last try did not go (signing in, or reaching the server after).
    Needed { error: Option<Problem> },
    /// macOS said Janus may not read the app: the person allows it in System Settings.
    Denied,
    /// The browser is open: `auth` waits for it to come back with `state`, given out at `since`.
    Browser { auth: Arc<AuthorizationManager>, state: String, since: i64 },
    /// Signed in and the server reached: the tools it listed and what it said of itself (its
    /// title and what it is for); `auth`, the browser sign-in it was reached with.
    Reached { tools: Vec<ToolInfo>, server: (String, String), auth: Option<Arc<AuthorizationManager>> },
}

impl Stage {
    fn signed(&self) -> Signed {
        match self {
            Stage::Needed { .. } | Stage::Denied => Signed::Needed,
            Stage::Browser { .. } => Signed::Waiting,
            Stage::Reached { .. } => Signed::Done,
        }
    }

    /// The browser sign-in to reach the server with: the one waiting for the browser (it just
    /// came back), or the one it was reached with.
    fn auth(&self) -> Option<Arc<AuthorizationManager>> {
        match self {
            Stage::Browser { auth, .. } => Some(auth.clone()),
            Stage::Reached { auth, .. } => auth.clone(),
            Stage::Needed { .. } | Stage::Denied => None,
        }
    }

    /// A stage with nothing reached: none of the server's tools, nothing it said.
    fn reached_nothing(auth: Option<Arc<AuthorizationManager>>) -> Stage {
        Stage::Reached { tools: vec![], server: Default::default(), auth }
    }
}

/// A sign-in under way.
pub(crate) struct Pending {
    /// The source it signs in again or changes; none for a new one.
    source: Option<String>,
    connector: Connector,
    secrets: Arc<Mutex<Secrets>>,
    /// What the server said when it refused, for finding where to sign in; kept whatever the
    /// stage, as the server's word.
    challenge: Option<String>,
    stage: Stage,
    at: i64,
}

/// Move sign-in `flow` (`p`) to stage `next`: the one way a stage changes. The OAuth `state` a
/// browser stage gives out is waited for in `states` from when the stage begins, and no longer
/// once it ends.
fn enter(states: &Mutex<HashMap<String, String>>, flow: &str, p: &mut Pending, next: Stage) {
    let mut states = states.lock().unwrap();
    if let Stage::Browser { state, .. } = &p.stage {
        states.remove(state);
    }
    if let Stage::Browser { state, .. } = &next {
        states.insert(state.clone(), flow.to_string());
    }
    p.stage = next;
}

/// Sign-in `flow` as the person chose it: the source it signs in again or changes, the connector
/// it would be with its sign-in, what its server listed and what it calls itself.
struct Chosen {
    source: Option<String>,
    connector: Connector,
    secrets: Secrets,
    tools: Vec<ToolInfo>,
    said: String,
}

/// What the app sends to begin or go on with a sign-in: a preset, or a source to sign in again or
/// change; a custom server's address or pasted config; a token and the header it goes in; a mail
/// address and its app password; that macOS be asked whether Janus may read an app on this Mac.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConnectAsk {
    pub preset: Option<Preset>,
    pub source: Option<String>,
    pub url: Option<String>,
    pub config: Option<String>,
    pub token: Option<String>,
    pub header: Option<String>,
    pub address: Option<String>,
    pub password: Option<String>,
    pub allow: Option<bool>,
}

/// What the person chose of a connector: its name, what they want collected from an account, the
/// tools turned on and how it is used.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConnectChoice {
    pub name: Option<String>,
    pub want: Option<String>,
    pub tools: Option<Vec<String>>,
    pub uses: Option<Use>,
}

/// How reaching a server went, for the sign-in's view.
enum Reached {
    In {
        tools: Vec<ToolInfo>,
        server: (String, String),
        account: String,
        me: Vec<String>,
        transport: Transport,
        era: Option<Era>,
    },
    Refused {
        challenge: Option<String>,
        status: u16,
    },
}

/// Reach `c` with `headers` and list its tools; a custom server is tried over Streamable HTTP
/// first, then SSE. A refusal to sign in comes back as such, not as an error.
async fn reach_and_list(app: &Steward, c: &Connector, headers: Vec<(String, String)>) -> Result<Reached> {
    let Way::Mcp { transport, era, .. } = &c.way else {
        bail!(zh!("{} 不是 MCP 服务器", c.preset.name(app.k.language())))
    };
    let tries: &[Transport] =
        if c.preset == Preset::Custom { &[Transport::Http, Transport::Sse] } else { std::slice::from_ref(transport) };
    let mut first: Option<anyhow::Error> = None;
    for &t in tries {
        match app.reach(&c.url, t, *era, headers.clone()).await {
            Ok(b) => {
                let listed = b.tools(WAIT).await;
                let said = b.introduction(WAIT).await;
                let (account, me) = who(&b, c).await;
                b.stop();
                let tools = listed?.iter().filter_map(ToolInfo::of).collect();
                return Ok(Reached::In {
                    tools,
                    server: (said.title, said.says),
                    account,
                    me,
                    transport: t,
                    era: b.era(),
                });
            }
            Err(e) => {
                if let Some(r) = e.downcast_ref::<Refused>()
                    && matches!(r.status, 401 | 403)
                {
                    return Ok(Reached::Refused { challenge: r.challenge.clone(), status: r.status });
                }
                first.get_or_insert(e);
            }
        }
    }
    Err(first.unwrap_or_else(|| anyhow::anyhow!("连不上服务器")))
}

/// Who the server says signed in, and what else the person is there: GitHub's login, Notion's
/// name and workspace; a custom server's host.
async fn who(b: &Backend, c: &Connector) -> (String, Vec<String>) {
    let host = reqwest::Url::parse(&c.url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
    match c.preset {
        Preset::Github => match call(b, "get_me", json!({})).await {
            Ok(v) => {
                let login = v["login"].as_str().unwrap_or_default().to_string();
                let mut me = vec![login.clone()];
                me.extend(["name", "email"].iter().filter_map(|k| v[*k].as_str().map(str::to_string)));
                me.retain(|m| !m.is_empty());
                (if login.is_empty() { host } else { format!("@{login}") }, me)
            }
            Err(_) => (host, vec![]),
        },
        Preset::Notion => match call(b, "notion-get-self", json!({})).await {
            Ok(v) => {
                let name = v["user"]["name"].as_str().unwrap_or_default().to_string();
                let space = v["workspace"]["name"].as_str().unwrap_or_default();
                let mut me = vec![name.clone()];
                me.extend(v["user"]["email"].as_str().map(str::to_string));
                me.retain(|m| !m.is_empty());
                let account = [name.as_str(), space].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>();
                (if account.is_empty() { host } else { account.join(" · ") }, me)
            }
            Err(_) => (host, vec![]),
        },
        Preset::Gmail | Preset::Custom | Preset::Calendar | Preset::Reminders | Preset::Notes => (host, vec![]),
    }
}

impl Steward {
    /// Drop sign-ins left too long, and their states.
    fn sweep_pending(&self) {
        let now = now_ms();
        let st = &self.state.connectors;
        st.pending.lock().unwrap().retain(|_, p| now - p.at < PENDING_MS);
        let pending = st.pending.lock().unwrap();
        st.states.lock().unwrap().retain(|_, flow| pending.contains_key(flow));
    }

    /// Begin a sign-in: a preset's, a custom server's, or a source's again; it is reached as far
    /// as it can be before signing in. Its view comes back.
    pub async fn connect_begin(self: &Arc<Self>, ask: ConnectAsk) -> Result<Value> {
        self.sweep_pending();
        let (source, connector, secrets) = match &ask.source {
            Some(id) => {
                let s = self.k.db.get::<Source>(id)?.context("没有这个信息源")?;
                let c = s.connector().cloned().context("这个信息源不是连接的账号")?;
                let secrets = self.connector_secrets(id, c.login())?;
                (Some(id.clone()), c, secrets)
            }
            None => {
                let preset = ask.preset.context("要选连接哪一种")?;
                self.refuse_missing_or_second(preset)?;
                let url = if preset == Preset::Custom { custom_url(&ask)? } else { preset.url(&self.cfg) };
                let c = Connector {
                    preset,
                    url,
                    way: preset.way(),
                    uses: if preset == Preset::Custom { Use::Lookup } else { Use::Collect },
                    tools: vec![],
                    known: vec![],
                    read_only: vec![],
                    account: String::new(),
                    me: vec![],
                    want: preset.default_want(self.k.language()),
                    signed_at: 0,
                    every: preset.default_every(),
                };
                let mut c = c;
                let secrets = custom_secrets(&ask)?;
                // A pasted config that names a header signs in with it.
                if let Some(h) = secrets.headers().and_then(|h| h.keys().next()) {
                    c.sign_in_by(McpLogin::Token { header: h.clone() });
                }
                (None, c, secrets)
            }
        };
        let flow = new_id("f");
        let pending = Pending {
            source,
            connector,
            secrets: Arc::new(Mutex::new(secrets)),
            challenge: None,
            stage: Stage::Needed { error: None },
            at: now_ms(),
        };
        self.state.connectors.pending.lock().unwrap().insert(flow.clone(), pending);
        self.connect_update(&flow, ask).await
    }

    /// Go on with sign-in `flow`: take a token or a mail address and its app password, and reach
    /// the server again with what it has; or ask macOS whether Janus may read an app on this Mac
    /// (when the person asked, or a source of one is opened again). Its view comes back.
    pub async fn connect_update(self: &Arc<Self>, flow: &str, ask: ConnectAsk) -> Result<Value> {
        let (c, secrets, ready) = {
            let st = &self.state.connectors;
            let mut all = st.pending.lock().unwrap();
            let p = all.get_mut(flow).context("这次连接已经过期了，重新开始")?;
            let secrets = p.secrets.clone();
            let mut s = secrets.lock().unwrap();
            if let Some(t) = ask.token.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                if !matches!(p.connector.way, Way::Mcp { .. }) {
                    bail!("这个连接不用令牌登录");
                }
                let header = ask.header.as_deref().map(str::trim).filter(|h| !h.is_empty()).unwrap_or("Authorization");
                let value = if header.eq_ignore_ascii_case("authorization") && !t.contains(' ') {
                    format!("Bearer {t}")
                } else {
                    t.to_string()
                };
                reqwest::header::HeaderName::from_bytes(header.as_bytes())
                    .map_err(|_| anyhow::anyhow!("header 名不对：{header}"))?;
                *s = Secrets::Token([(header.to_string(), value)].into());
                p.connector.sign_in_by(McpLogin::Token { header: header.to_string() });
                enter(&st.states, flow, p, Stage::Needed { error: None });
            }
            if let (Some(address), Some(password)) = (&ask.address, &ask.password) {
                if p.connector.way != Way::Mail {
                    bail!("这个连接不用邮箱和密码登录");
                }
                // Google shows an app password in groups of four.
                let password: String = password.chars().filter(|c| !c.is_whitespace()).collect();
                let address = address.trim();
                if address.is_empty() || password.is_empty() {
                    bail!("先填邮箱地址和应用专用密码");
                }
                if !address.contains('@') {
                    bail!("邮箱地址不对：要像 name@gmail.com 这样");
                }
                p.connector.account = address.to_string();
                *s = Secrets::Password(password);
                enter(&st.states, flow, p, Stage::Needed { error: None });
            }
            // OAuth is reached once the browser came back; a token, a password or nothing, right
            // away; macOS is asked when the person said so.
            let ready = match p.connector.login() {
                Login::Oauth => matches!(p.stage, Stage::Reached { .. }) || p.source.is_some(),
                login @ (Login::Token | Login::Password | Login::None) => s.signed(login),
                Login::System => ask.allow == Some(true) || p.source.is_some(),
            };
            (p.connector.clone(), s.clone(), ready)
        };
        if ready {
            match &c.way {
                Way::Apple => self.connect_allow(flow, c.preset).await,
                Way::Mail => self.connect_check_mail(flow, &c, &secrets).await,
                Way::Mcp { .. } => self.connect_reach(flow, &c, &secrets).await,
            }
        }
        self.connect_view(flow)
    }

    /// Ask macOS whether Janus may read `preset`'s app for sign-in `flow` (it asks the person the
    /// first time only), and note what it said.
    async fn connect_allow(&self, flow: &str, preset: Preset) {
        let allowed = apple::allow(self, preset).await;
        let l = self.k.language();
        let st = &self.state.connectors;
        let mut all = st.pending.lock().unwrap();
        let Some(p) = all.get_mut(flow) else { return };
        let next = match allowed {
            Ok(()) => {
                p.connector.account = tr!(l, "这台 Mac", "This Mac");
                Stage::reached_nothing(None)
            }
            Err(e) if e.downcast_ref::<apple::Denied>().is_some() => Stage::Denied,
            Err(e) => Stage::Needed { error: Some(Problem::of_error(&e, l)) },
        };
        enter(&st.states, flow, p, next);
    }

    /// Sign in to the mail server of sign-in `flow` with the address and app password it holds,
    /// and note how it went.
    async fn connect_check_mail(&self, flow: &str, c: &Connector, secrets: &Secrets) {
        let a = mail::Account { url: &c.url, address: &c.account, password: secrets.password() };
        let checked = mail::check(&a).await;
        let l = self.k.language();
        let st = &self.state.connectors;
        let mut all = st.pending.lock().unwrap();
        let Some(p) = all.get_mut(flow) else { return };
        let next = match checked {
            Ok(()) => {
                p.connector.me = vec![c.account.clone()];
                Stage::reached_nothing(None)
            }
            Err(e) => Stage::Needed {
                error: Some(if e.downcast_ref::<mail::Refused>().is_some() {
                    account::mail_refused(&c.preset.name(l), l)
                } else {
                    reach_failed(&e, c, l)
                }),
            },
        };
        enter(&st.states, flow, p, next);
    }

    /// Reach the MCP server of sign-in `flow` with what it holds, and note how it went.
    async fn connect_reach(&self, flow: &str, c: &Connector, secrets: &Secrets) {
        // The browser sign-in it reaches with, if it signs in in the browser.
        let (auth, again) = {
            let all = self.state.connectors.pending.lock().unwrap();
            let p = all.get(flow).filter(|_| c.login() == Login::Oauth);
            (p.and_then(|p| p.stage.auth()), p.and_then(|p| p.source.clone()))
        };
        let access = match (&auth, again) {
            (Some(m), _) => m.get_access_token().await.map(Some).map_err(anyhow::Error::from),
            // A source signing in again first tries the sign-in it has.
            (None, Some(id)) => {
                self.state.connectors.drop_source(&id);
                self.access_token(&id, c, secrets).await.map(Some)
            }
            (None, None) => Ok(None),
        };
        let reached = match access {
            Ok(access) => reach_and_list(self, c, Self::connector_headers(c, secrets, access)).await,
            Err(e) if fault_of(&e) == super::Fault::Login => Ok(Reached::Refused { challenge: None, status: 401 }),
            Err(e) => Err(e),
        };
        let offers = match &reached {
            Ok(Reached::Refused { challenge, .. }) if c.preset == Preset::Custom && c.login() != Login::Token => {
                oauth::offers_oauth(c, challenge.as_deref()).await
            }
            _ => false,
        };
        let l = self.k.language();
        let st = &self.state.connectors;
        let mut all = st.pending.lock().unwrap();
        let Some(p) = all.get_mut(flow) else { return };
        let next = match reached {
            Ok(Reached::In { tools, server, account, me, transport, era }) => {
                p.connector.account = account;
                p.connector.me = me;
                if let Way::Mcp { transport: t, era: e, .. } = &mut p.connector.way {
                    *t = transport;
                    *e = era;
                }
                Stage::Reached { tools, server, auth }
            }
            Ok(Reached::Refused { challenge, status }) => {
                p.challenge = challenge;
                if offers {
                    p.connector.sign_in_by(McpLogin::Oauth);
                } else if p.connector.preset == Preset::Custom && p.connector.login() == Login::None {
                    p.connector.sign_in_by(McpLogin::Token { header: "Authorization".into() });
                }
                let error = match (p.connector.login(), status) {
                    (Login::Token, _) if p.secrets.lock().unwrap().signed(Login::Token) => Some(Problem::user(
                        l.pick("服务器不认这个令牌", "The server refused this token"),
                        l.pick(
                            "可能填错了、过期了或者权限不够。到服务的网站上重新生成一个令牌，粘贴后再试。",
                            "It may be wrong, expired, or lack access. Make a new token on the service's site, paste it, and try again.",
                        ),
                    )),
                    (Login::Oauth, _) if p.source.is_some() && auth.is_none() => None,
                    (_, 403) => Some(Problem::user(
                        l.pick("服务器拒绝了：权限不够", "The server refused: not enough access"),
                        l.pick(
                            "重新登录时把要的权限都勾上；用令牌的话，换一个有读取权限的令牌。",
                            "Sign in again and grant every permission asked; with a token, use one that can read.",
                        ),
                    )),
                    _ => None,
                };
                Stage::Needed { error }
            }
            // Signed in or not, a server not reached is not connected: it is tried again.
            Err(e) => Stage::Needed { error: Some(reach_failed(&e, c, l)) },
        };
        enter(&st.states, flow, p, next);
    }

    /// Open the server's sign-in page for `flow`: the link the app opens in the browser.
    pub async fn connect_login(&self, flow: &str) -> Result<Value> {
        let (c, secrets, challenge) = {
            let all = self.state.connectors.pending.lock().unwrap();
            let p = all.get(flow).context("这次连接已经过期了，重新开始")?;
            if p.connector.login() != Login::Oauth {
                bail!("这个服务器不用在浏览器里登录");
            }
            (p.connector.clone(), p.secrets.clone(), p.challenge.clone())
        };
        let store = Store { secrets, file: None };
        let (m, url, state) = oauth::begin(
            &c,
            challenge.as_deref(),
            store,
            &self.oauth_redirect(),
            self.cfg.github_secret,
            self.k.language(),
        )
        .await?;
        let st = &self.state.connectors;
        let mut all = st.pending.lock().unwrap();
        let p = all.get_mut(flow).context("这次连接已经过期了，重新开始")?;
        enter(&st.states, flow, p, Stage::Browser { auth: Arc::new(m), state, since: now_ms() });
        drop(all);
        self.steward_changed();
        Ok(json!({ "url": url }))
    }

    /// The browser came back with `code` for `state` (and the issuer, `iss`, when the server
    /// names it): a state Janus gave out, within its ten minutes, taken once; the code exchanged
    /// with PKCE, then the server reached. Whether it went.
    pub async fn oauth_callback(&self, code: &str, state: &str, iss: Option<&str>) -> bool {
        let st = &self.state.connectors;
        let Some(flow) = st.states.lock().unwrap().remove(state) else { return false };
        let auth = {
            let mut all = st.pending.lock().unwrap();
            let Some(p) = all.get_mut(&flow) else { return false };
            match &p.stage {
                Stage::Browser { auth, state: s, since } if s == state && now_ms() - since < STATE_MS => auth.clone(),
                _ => {
                    enter(&st.states, &flow, p, Stage::Needed { error: None });
                    return false;
                }
            }
        };
        // Still waiting for the browser while the code is exchanged; reached next, it is done.
        let exchanged = auth.exchange_code_for_token_with_issuer(code, state, iss).await;
        let (c, secrets) = {
            let mut all = st.pending.lock().unwrap();
            let Some(p) = all.get_mut(&flow) else { return false };
            if let Err(e) = &exchanged {
                let l = self.k.language();
                let raw = e.to_string();
                let error = account::failed(&raw, &p.connector.preset.name(l), l).unwrap_or_else(|| {
                    Problem::unknown(
                        l.pick("浏览器里的登录没有完成", "The sign-in in the browser didn't finish"),
                        &raw,
                        l,
                    )
                });
                enter(&st.states, &flow, p, Stage::Needed { error: Some(error) });
            }
            (p.connector.clone(), p.secrets.lock().unwrap().clone())
        };
        if exchanged.is_ok() {
            self.connect_reach(&flow, &c, &secrets).await;
        }
        self.steward_changed();
        exchanged.is_ok()
    }

    /// How sign-in `flow` stands, for the sheet.
    pub fn connect_view(&self, flow: &str) -> Result<Value> {
        let l = self.k.language();
        let all = self.state.connectors.pending.lock().unwrap();
        let p = all.get(flow).context("这次连接已经过期了，重新开始")?;
        let c = &p.connector;
        let host = reqwest::Url::parse(&c.url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
        let signed = p.stage.signed();
        let done = signed == Signed::Done;
        let denied = matches!(p.stage, Stage::Denied);
        // What the server listed and said of itself, once it is reached.
        let (tools, server) = match &p.stage {
            Stage::Reached { tools, server, .. } => (tools.as_slice(), (server.0.as_str(), server.1.as_str())),
            _ => (&[][..], ("", "")),
        };
        let locked = tools.iter().filter(|t| !t.read_only).count();
        let signed_line = done.then(|| match c.preset {
            Preset::Github => tr!(
                l,
                "已连上 {} · 只读通知，只开只读的工具",
                "Connected as {} · reads notifications, read-only tools only",
                c.account
            ),
            Preset::Gmail => {
                tr!(l, "已连上 {} · 只读邮件，不改任何东西", "Connected as {} · reads mail, changes nothing", c.account)
            }
            p if p.on_this_mac() => {
                tr!(l, "macOS 已允许 · 只读{}，不改任何东西", "macOS allowed it · reads {}, changes nothing", p.name(l))
            }
            _ => tr!(l, "已连上 {}", "Connected: {}", c.account),
        });
        let transport = match &c.way {
            Way::Mcp { transport: Transport::Http, .. } => "Streamable HTTP",
            Way::Mcp { transport: Transport::Sse, .. } => "SSE",
            Way::Mail => "IMAP",
            Way::Apple => "macOS",
        };
        let mut checks = vec![];
        if c.preset == Preset::Custom && (done || p.challenge.is_some() || c.login() != Login::None) {
            if done {
                checks.push(json!({ "ok": true, "line": tr!(l, "连上了 · {transport}", "Connected · {transport}") }));
            }
            if !server.0.is_empty() || !server.1.is_empty() {
                let said = [server.0, server.1]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(l.pick("，", ", "));
                checks.push(json!({ "ok": true, "line": tr!(l, "服务器：{said}", "Server: {said}") }));
            }
            match c.login() {
                Login::Oauth => checks.push(json!({ "ok": false, "line": l.pick("要登录：支持 OAuth，Janus 会自动注册一个客户端", "Sign-in needed: it supports OAuth; Janus registers a client itself") })),
                Login::Token => checks.push(json!({ "ok": false, "line": l.pick("要登录：没有 OAuth，填一个 header 的值", "Sign-in needed: no OAuth, give a header’s value") })),
                Login::None | Login::Password | Login::System => {}
            }
            if done {
                checks.push(json!({ "ok": true, "line": tr!(l, "提供 {} 个工具，{} 个标了只读", "{} tools, {} marked read-only", tools.len(), tools.len() - locked) }));
            }
        }
        let saved = p.source.as_ref().and_then(|id| self.k.db.get::<Source>(id).ok().flatten()).map(|s| s.label(l));
        Ok(json!({
            "flow": flow,
            "source": p.source,
            "preset": c.preset,
            "login": c.login(),
            "signed": signed,
            "signedLine": signed_line,
            "account": c.account,
            "loginLine": (c.login() == Login::Oauth).then(|| {
                let to = if c.preset == Preset::Custom { host.clone() } else { c.preset.name(l) };
                tr!(l, "在浏览器里登录 {to}", "Sign in to {to} in the browser")
            }),
            "allow": (c.way == Way::Apple).then(|| json!({
                "line": if denied { tr!(l, "再检查一次", "Check again") } else { tr!(l, "允许 Janus 读{}…", "Allow Janus to read {}…", c.preset.name(l)) },
                "lead": tr!(l, "读{}要 macOS 允许。点下面的按钮，macOS 会弹出对话框，在那里点「允许」。", "Reading {} takes macOS’s permission. Click below, then Allow in the dialog macOS shows.", c.preset.name(l)),
                "note": (c.preset == Preset::Notes).then(|| tr!(l, "macOS 的对话框会说「控制“备忘录”」，这是它对所有应用的统一说法。Janus 只读，读的时候「备忘录」会在后台打开。", "macOS’s dialog says “control Notes”, as it does for any app. Janus only reads; Notes opens in the background while it does.")),
                "waiting": tr!(l, "等你在 macOS 的对话框里选择…", "Waiting for your answer in macOS’s dialog…"),
                "settings": denied.then(|| json!({ "line": tr!(l, "打开系统设置", "Open System Settings"), "url": apple::settings_url(c.preset) })),
            })),
            "url": c.url,
            "checks": checks,
            "passesThrough": (c.preset == Preset::Custom).then(|| tr!(l, "数据原本不在这个服务里：你的问题和它返回的内容会经过 {host}。", "This service holds data from elsewhere: your questions and what it returns pass through {host}.")),
            "tools": tools.iter().map(|t| json!({
                "name": t.name,
                "description": t.description,
                "readOnly": t.read_only,
                "on": t.read_only && (c.tools.is_empty() && p.source.is_none() || c.tools.contains(&t.name)),
            })).collect::<Vec<_>>(),
            "lockedLine": (locked > 0).then(|| tr!(l, "另有 {locked} 个工具会改东西或没说是不是只读，管家不能用", "{locked} more tools change things or don’t say they only read; the steward can’t use them")),
            "want": c.preset.is_account().then(|| super::view::want_view(c, l)),
            "uses": c.uses,
            "name": saved.clone().unwrap_or_else(|| default_name(c, server.0, &host, l)),
            // An account connected before, opened again: the sheet names it instead of adding one.
            "title": saved.map(|name| tr!(l, "修改「{name}」", "Change “{name}”")),
            "problem": match &p.stage {
                Stage::Needed { error } => error.clone(),
                Stage::Denied => Some(Problem::user(
                    tr!(l, "macOS 没有允许 Janus 读{}", "macOS didn’t allow Janus to read {}", c.preset.name(l)),
                    tr!(
                        l,
                        "macOS 只问一次。到 {}里打开，回来再点「再检查一次」。",
                        "macOS asks only once. Turn it on in {}, then come back and check again.",
                        c.preset.revoke_where(l)
                    ),
                )),
                Stage::Browser { .. } | Stage::Reached { .. } => None,
            },
        }))
    }

    /// Sign-in `flow` as the person chose it, without saving: the connector it would be. Only a
    /// sign-in that reached its server has one.
    fn chosen(&self, flow: &str, choice: &ConnectChoice) -> Result<Chosen> {
        let all = self.state.connectors.pending.lock().unwrap();
        let p = all.get(flow).context("这次连接已经过期了，重新开始")?;
        let Stage::Reached { tools, server, .. } = &p.stage else { bail!("还没有连上：先登录") };
        let mut c = p.connector.clone();
        if let Some(want) = &choice.want {
            c.want = super::checked_want(want)?;
        }
        if c.want.is_empty() {
            c.want = c.preset.default_want(self.k.language());
        }
        if let Some(u) = choice.uses {
            c.uses = u;
        }
        let read_only: Vec<String> = tools.iter().filter(|t| t.read_only).map(|t| t.name.clone()).collect();
        if let Some(tools) = &choice.tools {
            if let Some(bad) = tools.iter().find(|t| !read_only.contains(t)) {
                bail!("工具 {bad} 没有标只读，管家不能用");
            }
            c.tools = tools.clone();
        } else if c.tools.is_empty() && p.source.is_none() {
            c.tools = read_only.clone();
        }
        c.tools.retain(|t| read_only.contains(t));
        c.known = tools.iter().map(|t| t.name.clone()).collect();
        c.read_only = read_only;
        Ok(Chosen {
            source: p.source.clone(),
            connector: c,
            secrets: p.secrets.lock().unwrap().clone(),
            tools: tools.clone(),
            said: server.0.clone(),
        })
    }

    /// What collecting would bring in, as the person set it, over the last seven days: an app on
    /// this Mac read by its rules; an account by one run of the collection agent, which calls the
    /// model. Nothing is kept.
    pub async fn connect_preview(self: &Arc<Self>, flow: &str, choice: ConnectChoice) -> Result<Value> {
        let Chosen { connector: c, secrets, .. } = self.chosen(flow, &choice)?;
        if c.uses != Use::Collect {
            bail!("只查不收的连接不收东西，没有预览");
        }
        if c.way == Way::Apple {
            let items = apple::gather(self, "", c.preset, now_ms() - super::FIRST_MS).await?;
            return self.preview_view(&c, &items, &[]);
        }
        let auth = self.state.connectors.pending.lock().unwrap().get(flow).and_then(|p| p.stage.auth());
        let access = match (c.login(), auth) {
            (Login::Oauth, Some(m)) => Some(m.get_access_token().await?),
            _ => None,
        };
        let (kept, skipped) = self.collect_preview(c.clone(), secrets, access).await?;
        self.preview_view(&c, &kept, &skipped)
    }

    /// Save sign-in `flow` as the person chose it: a new source, or the one it signed in again or
    /// changed. A preset is collected at once, the first time a week back.
    pub fn connect_finish(self: &Arc<Self>, flow: &str, choice: ConnectChoice) -> Result<Value> {
        let Chosen { source, connector: mut c, secrets, tools, said } = self.chosen(flow, &choice)?;
        let l = self.k.language();
        let id = {
            let _acting = self.state.acting.lock().unwrap();
            c.signed_at = now_ms();
            match &source {
                Some(id) => {
                    let mut s = self.k.db.get::<Source>(id)?.context("这个信息源已经删了")?;
                    if let Some(name) = choice.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                        s.name = given_name(&c, name, l);
                    }
                    s.reads = crate::Reads::Connector(c.clone());
                    if c.way != Way::Apple {
                        self.save_connector_secrets(id, &secrets)?;
                    }
                    self.k.db.replace(&s, now_ms())?;
                    id.clone()
                }
                None => {
                    self.refuse_missing_or_second(c.preset)?;
                    let host = reqwest::Url::parse(&c.url)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_string))
                        .unwrap_or_default();
                    let name = choice
                        .name
                        .as_deref()
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| default_name(&c, &said, &host, l));
                    let name = given_name(&c, &name, l);
                    let s = Source {
                        id: new_id("s"),
                        name,
                        enabled: true,
                        reads: crate::Reads::Connector(c.clone()),
                        created_at: now_ms(),
                    };
                    // macOS keeps an app's permission: nothing to keep to sign in with.
                    if c.way != Way::Apple {
                        self.save_connector_secrets(&s.id, &secrets)?;
                    }
                    self.k.db.put(&s, now_ms())?;
                    s.id
                }
            }
        };
        let st = &self.state.connectors;
        st.drop_flow(flow);
        st.drop_source(&id);
        st.tools.lock().unwrap().insert(id.clone(), tools);
        self.forget_collected(Some(&id))?;
        self.steward_changed();
        if c.uses == Use::Collect {
            self.collect_first(&id);
        }
        Ok(json!({ "id": id }))
    }

    /// Give sign-in `flow` up: nothing it held is kept.
    pub fn connect_cancel(&self, flow: &str) -> Value {
        self.state.connectors.drop_flow(flow);
        json!({ "ok": true })
    }
}

/// A connector's name until the person gives one: its preset's, or what a custom server calls
/// itself, or its host.
fn default_name(c: &Connector, said: &str, host: &str, l: Lang) -> String {
    match c.preset {
        Preset::Custom if !said.is_empty() => janus_base::text::one_line(said, 30),
        Preset::Custom if !host.is_empty() => host.to_string(),
        p => p.name(l),
    }
}

/// The name to keep for a connector called `name`: none when it is its service's own (the
/// source's `label` says it, in the language of the day).
fn given_name(c: &Connector, name: &str, l: Lang) -> String {
    if c.preset != Preset::Custom && name == c.preset.name(l) { String::new() } else { name.to_string() }
}

/// A custom server's address: given, or the one remote server of a pasted config. A server the
/// config starts with a command is refused: only remote ones are supported.
fn custom_url(ask: &ConnectAsk) -> Result<String> {
    if let Some(config) = ask.config.as_deref().filter(|c| !c.trim().is_empty()) {
        let (found, warnings) = janus_library::mcp::parse_config(config)?;
        let remote = found.iter().find(|f| !matches!(f.server, janus_library::McpServer::Stdio { .. }));
        return match remote {
            Some(f) => match &f.server {
                janus_library::McpServer::Http { url, .. } | janus_library::McpServer::Sse { url, .. } => {
                    Ok(check_server_url(url)?.to_string())
                }
                janus_library::McpServer::Stdio { .. } => unreachable!("filtered above"),
            },
            None if !found.is_empty() => bail!("这是用命令在本机启动的服务器，暂时只支持远程服务器（http、sse）"),
            None => bail!("配置里没有能用的服务器：{}", warnings.join("；")),
        };
    }
    let url = ask.url.as_deref().map(str::trim).filter(|u| !u.is_empty()).context("先填服务器地址")?;
    Ok(check_server_url(url)?.to_string())
}

/// The headers a pasted config names for its server: its sign-in, kept as a token login's.
fn custom_secrets(ask: &ConnectAsk) -> Result<Secrets> {
    if let Some(config) = ask.config.as_deref().filter(|c| !c.trim().is_empty())
        && let Ok((found, _)) = janus_library::mcp::parse_config(config)
        && let Some(f) = found.iter().find(|f| !matches!(f.server, janus_library::McpServer::Stdio { .. }))
        && !f.values.headers.is_empty()
    {
        return Ok(Secrets::Token(f.values.headers.clone()));
    }
    Ok(Secrets::Nothing)
}

impl super::ConnectorState {
    /// Forget sign-in `flow`, with the OAuth `state` it may wait for.
    fn drop_flow(&self, flow: &str) {
        let mut all = self.pending.lock().unwrap();
        if let Some(mut p) = all.remove(flow) {
            enter(&self.states, flow, &mut p, Stage::Needed { error: None });
        }
    }
}
