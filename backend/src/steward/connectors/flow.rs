//! Connecting an account, signing one in again, or changing what one reads: a sign-in under way
//! (`Pending`) kept in memory, never in the database, until the person finishes it. It is
//! reached, signed in and its tools listed before anything is saved; cancelled or left half an
//! hour, it is gone with whatever it held.
// @project-doc docs/domains/20261206-steward_sources.md#connectors

use super::oauth::{self, Store};
use super::{
    Connector, Login, Preset, Read, Secrets, ToolInfo, Transport, Use, WAIT, apple, call, check_server_url, fault_of,
    mail,
};
use crate::lang::{Lang, tr};
use crate::orchestrator::App;
use crate::orchestrator::mcp_client::{Backend, Refused};
use crate::steward::{Source, SourceKind};
use crate::util::{new_id, now_ms};
use crate::wire::wire_enum;
use anyhow::{Context, Result, bail};
use rmcp::transport::auth::AuthorizationManager;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// How long a sign-in under way is kept, and how long its OAuth `state` is good for.
const PENDING_MS: i64 = 30 * 60 * 1000;
const STATE_MS: i64 = 10 * 60 * 1000;

wire_enum! {
    /// Where signing in stands.
    pub enum Signed {
        /// It has to: a token, a password, the browser, or macOS's question.
        Needed = "needed",
        /// The browser is open; Janus waits for it to come back.
        Waiting = "waiting",
        /// Signed in, or nothing to sign in with.
        Done = "done",
    }
}

/// A sign-in under way.
pub(crate) struct Pending {
    /// The source it signs in again or changes; none for a new one.
    source: Option<String>,
    connector: Connector,
    secrets: Arc<Mutex<Secrets>>,
    /// What the server said when it refused, for finding where to sign in.
    challenge: Option<String>,
    signed: Signed,
    /// The OAuth manager waiting for the browser, and the `state` it waits for and since when.
    auth: Option<Arc<AuthorizationManager>>,
    state: Option<(String, i64)>,
    tools: Vec<ToolInfo>,
    /// What the server said of itself: its title and what it is for.
    server: (String, String),
    /// macOS said Janus may not read the app: the person allows it in System Settings.
    denied: bool,
    error: Option<String>,
    at: i64,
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

/// What the person chose of a connector: its name, what it reads, whether only titles, the tools
/// turned on and how it is used.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ConnectChoice {
    pub name: Option<String>,
    pub reads: Option<Vec<Read>>,
    pub titles_only: Option<bool>,
    pub tools: Option<Vec<String>>,
    pub uses: Option<Use>,
}

/// How reaching a server went, for the sign-in's view.
enum Reached {
    In { tools: Vec<ToolInfo>, server: (String, String), account: String, me: Vec<String>, transport: Transport },
    Refused { challenge: Option<String>, status: u16 },
}

/// Reach `c` with `headers` and list its tools; a custom server is tried over Streamable HTTP
/// first, then SSE. A refusal to sign in comes back as such, not as an error.
async fn reach_and_list(app: &App, c: &Connector, headers: Vec<(String, String)>) -> Result<Reached> {
    let tries: &[Transport] = if c.preset == Preset::Custom {
        &[Transport::Http, Transport::Sse]
    } else {
        std::slice::from_ref(&c.transport)
    };
    let mut first: Option<anyhow::Error> = None;
    for &t in tries {
        let mut c = c.clone();
        c.transport = t;
        match app.reach(&c, headers.clone()).await {
            Ok(b) => {
                let listed = b.tools(WAIT).await;
                let said = b.said.lock().unwrap().clone();
                let (account, me) = who(&b, &c).await;
                b.stop();
                let tools = listed?.iter().filter_map(ToolInfo::of).collect();
                return Ok(Reached::In { tools, server: (said.title, said.says), account, me, transport: t });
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

impl App {
    /// Drop sign-ins left too long, and their states.
    fn sweep_pending(&self) {
        let now = now_ms();
        let st = &self.steward.connectors;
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
                let s = self.db.get::<Source>(id)?.context("没有这个信息源")?;
                let c = s.connector.clone().context("这个信息源不是连接的账号")?;
                (Some(id.clone()), c, self.connector_secrets(id)?)
            }
            None => {
                let preset = ask.preset.context("要选连接哪一种")?;
                self.refuse_second(preset)?;
                let url = if preset == Preset::Custom { custom_url(&ask)? } else { preset.url(&self.cfg) };
                let c = Connector {
                    preset,
                    url,
                    transport: preset.transport(),
                    login: preset.login(),
                    header: "Authorization".into(),
                    uses: if preset == Preset::Custom { Use::Lookup } else { Use::Collect },
                    tools: vec![],
                    known: vec![],
                    read_only: vec![],
                    account: String::new(),
                    me: vec![],
                    reads: preset.default_reads(),
                    titles_only: false,
                    both: vec![],
                    signed_at: 0,
                };
                let mut c = c;
                let secrets = custom_secrets(&ask)?;
                // A pasted config that names a header signs in with it.
                if let Some(h) = secrets.headers.keys().next() {
                    c.login = Login::Token;
                    c.header = h.clone();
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
            signed: Signed::Needed,
            auth: None,
            state: None,
            tools: vec![],
            server: Default::default(),
            denied: false,
            error: None,
            at: now_ms(),
        };
        self.steward.connectors.pending.lock().unwrap().insert(flow.clone(), pending);
        self.connect_update(&flow, ask).await
    }

    /// Go on with sign-in `flow`: take a token or a mail address and its app password, and reach
    /// the server again with what it has; or ask macOS whether Janus may read an app on this Mac
    /// (when the person asked, or a source of one is opened again). Its view comes back.
    pub async fn connect_update(self: &Arc<Self>, flow: &str, ask: ConnectAsk) -> Result<Value> {
        let (c, secrets, ready) = {
            let mut all = self.steward.connectors.pending.lock().unwrap();
            let p = all.get_mut(flow).context("这次连接已经过期了，重新开始")?;
            let mut s = p.secrets.lock().unwrap();
            if let Some(t) = ask.token.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                let header = ask.header.as_deref().map(str::trim).filter(|h| !h.is_empty()).unwrap_or("Authorization");
                let value = if header.eq_ignore_ascii_case("authorization") && !t.contains(' ') {
                    format!("Bearer {t}")
                } else {
                    t.to_string()
                };
                reqwest::header::HeaderName::from_bytes(header.as_bytes())
                    .map_err(|_| anyhow::anyhow!("header 名不对：{header}"))?;
                s.headers = [(header.to_string(), value)].into();
                p.connector.login = Login::Token;
                p.connector.header = header.to_string();
                p.signed = Signed::Needed;
            }
            if let (Some(address), Some(password)) = (&ask.address, &ask.password) {
                // Google shows an app password in groups of four.
                let password: String = password.chars().filter(|c| !c.is_whitespace()).collect();
                let address = address.trim();
                if !address.contains('@') || password.is_empty() {
                    bail!("先填邮箱地址和应用专用密码");
                }
                p.connector.account = address.to_string();
                s.password = password;
                p.signed = Signed::Needed;
            }
            // OAuth is reached once the browser came back; a token, a password or nothing, right
            // away; macOS is asked when the person said so.
            let ready = match p.connector.login {
                Login::Oauth => p.signed == Signed::Done || p.source.is_some(),
                Login::Token => !s.headers.is_empty(),
                Login::Password => !s.password.is_empty(),
                Login::None => true,
                Login::System => ask.allow == Some(true) || p.source.is_some(),
            };
            (p.connector.clone(), s.clone(), ready)
        };
        if ready && c.login == Login::System {
            self.connect_allow(flow, c.preset).await;
        } else if ready {
            self.connect_reach(flow, &c, &secrets).await;
        }
        self.connect_view(flow)
    }

    /// Ask macOS whether Janus may read `preset`'s app for sign-in `flow` (it asks the person the
    /// first time only), and note what it said.
    async fn connect_allow(&self, flow: &str, preset: Preset) {
        let allowed = apple::allow(self, preset).await;
        let l = self.language();
        let mut all = self.steward.connectors.pending.lock().unwrap();
        let Some(p) = all.get_mut(flow) else { return };
        p.denied = matches!(&allowed, Err(e) if e.downcast_ref::<apple::Denied>().is_some());
        match allowed {
            Ok(()) => {
                p.connector.account = tr!(l, "这台 Mac", "This Mac");
                p.signed = Signed::Done;
                p.error = None;
            }
            Err(_) if p.denied => {
                p.signed = Signed::Needed;
                p.error = Some(tr!(
                    l,
                    "macOS 没有允许 Janus 读{}，它只问一次。要改的话到 {}里打开，回来再点「再检查一次」。",
                    "macOS didn’t allow Janus to read {}, and it asks only once. Turn it on in {}, then come back and check again.",
                    preset.name(l),
                    preset.revoke_where(l)
                ));
            }
            Err(e) => {
                p.signed = Signed::Needed;
                p.error = Some(format!("{e:#}"));
            }
        }
    }

    /// Reach the server of sign-in `flow` with what it holds, and note how it went.
    async fn connect_reach(&self, flow: &str, c: &Connector, secrets: &Secrets) {
        if c.transport == Transport::Imap {
            let a = mail::Account { url: &c.url, address: &c.account, password: &secrets.password };
            let checked = mail::check(&a).await;
            let l = self.language();
            let mut all = self.steward.connectors.pending.lock().unwrap();
            let Some(p) = all.get_mut(flow) else { return };
            match checked {
                Ok(()) => {
                    p.connector.me = vec![c.account.clone()];
                    p.signed = Signed::Done;
                    p.error = None;
                }
                Err(e) => {
                    p.signed = Signed::Needed;
                    p.error = Some(if e.downcast_ref::<mail::Refused>().is_some() {
                        tr!(
                            l,
                            "Gmail 不认这个邮箱和密码。要填的是 16 位的应用专用密码，不是 Google 账号的登录密码。",
                            "Gmail refused this address and password. Use the 16-letter app password, not your Google Account password."
                        )
                    } else {
                        format!("{e:#}")
                    });
                }
            }
            return;
        }
        let access = match c.login {
            Login::Oauth => {
                let (auth, again) = {
                    let all = self.steward.connectors.pending.lock().unwrap();
                    let p = all.get(flow);
                    (p.and_then(|p| p.auth.clone()), p.and_then(|p| p.source.clone()))
                };
                match auth {
                    Some(m) => m.get_access_token().await.map(Some).map_err(anyhow::Error::from),
                    // A source signing in again first tries the sign-in it has.
                    None => match again {
                        Some(id) => {
                            self.steward.connectors.drop_source(&id);
                            self.access_token(&id, c, secrets).await.map(Some)
                        }
                        None => Ok(None),
                    },
                }
            }
            _ => Ok(None),
        };
        let reached = match access {
            Ok(access) => reach_and_list(self, c, Self::connector_headers(c, secrets, access)).await,
            Err(e) if fault_of(&e) == super::Fault::Login => Ok(Reached::Refused { challenge: None, status: 401 }),
            Err(e) => Err(e),
        };
        let offers = match &reached {
            Ok(Reached::Refused { challenge, .. }) if c.preset == Preset::Custom && c.login != Login::Token => {
                oauth::offers_oauth(c, challenge.as_deref()).await
            }
            _ => false,
        };
        let l = self.language();
        let mut all = self.steward.connectors.pending.lock().unwrap();
        let Some(p) = all.get_mut(flow) else { return };
        match reached {
            Ok(Reached::In { tools, server, account, me, transport }) => {
                p.tools = tools;
                p.server = server;
                p.connector.account = account;
                p.connector.me = me;
                p.connector.transport = transport;
                p.signed = Signed::Done;
                p.error = None;
            }
            Ok(Reached::Refused { challenge, status }) => {
                p.signed = Signed::Needed;
                p.challenge = challenge;
                if offers {
                    p.connector.login = Login::Oauth;
                } else if p.connector.preset == Preset::Custom && p.connector.login == Login::None {
                    p.connector.login = Login::Token;
                }
                p.error = match (p.connector.login, status) {
                    (Login::Token, _) if !p.secrets.lock().unwrap().headers.is_empty() => Some(tr!(
                        l,
                        "服务器不认这个令牌：可能填错了、过期了，或者权限不够。",
                        "The server refused this token: it may be wrong, expired, or lack access."
                    )),
                    (Login::Oauth, _) if p.source.is_some() && p.auth.is_none() => None,
                    (_, 403) => Some(tr!(l, "服务器拒绝了：权限不够。", "The server refused: not enough access.")),
                    _ => None,
                };
            }
            Err(e) => p.error = Some(format!("{e:#}")),
        }
    }

    /// Open the server's sign-in page for `flow`: the link the app opens in the browser.
    pub async fn connect_login(&self, flow: &str) -> Result<Value> {
        let (c, secrets, challenge) = {
            let all = self.steward.connectors.pending.lock().unwrap();
            let p = all.get(flow).context("这次连接已经过期了，重新开始")?;
            if p.connector.login != Login::Oauth {
                bail!("这个服务器不用在浏览器里登录");
            }
            (p.connector.clone(), p.secrets.clone(), p.challenge.clone())
        };
        let store = Store { secrets, file: None };
        let (m, url, state) = oauth::begin(&c, challenge.as_deref(), store, &self.oauth_redirect()).await?;
        let st = &self.steward.connectors;
        let mut all = st.pending.lock().unwrap();
        let p = all.get_mut(flow).context("这次连接已经过期了，重新开始")?;
        if let Some((old, _)) = p.state.take() {
            st.states.lock().unwrap().remove(&old);
        }
        p.auth = Some(Arc::new(m));
        p.state = Some((state.clone(), now_ms()));
        p.signed = Signed::Waiting;
        p.error = None;
        st.states.lock().unwrap().insert(state, flow.to_string());
        drop(all);
        self.steward_changed();
        Ok(json!({ "url": url }))
    }

    /// The browser came back with `code` for `state` (and the issuer, `iss`, when the server
    /// names it): a state Janus gave out, within its ten minutes, taken once; the code exchanged
    /// with PKCE, then the server reached. Whether it went.
    pub async fn oauth_callback(&self, code: &str, state: &str, iss: Option<&str>) -> bool {
        let Some(flow) = self.steward.connectors.states.lock().unwrap().remove(state) else { return false };
        let auth = {
            let mut all = self.steward.connectors.pending.lock().unwrap();
            let Some(p) = all.get_mut(&flow) else { return false };
            let fresh = p.state.as_ref().is_some_and(|(s, at)| s == state && now_ms() - at < STATE_MS);
            p.state = None;
            if !fresh {
                p.signed = Signed::Needed;
                return false;
            }
            p.auth.clone()
        };
        let Some(m) = auth else { return false };
        let exchanged = m.exchange_code_for_token_with_issuer(code, state, iss).await;
        let (c, secrets) = {
            let mut all = self.steward.connectors.pending.lock().unwrap();
            let Some(p) = all.get_mut(&flow) else { return false };
            if let Err(e) = &exchanged {
                p.signed = Signed::Needed;
                p.error = Some(format!("{e}"));
            } else {
                p.signed = Signed::Done;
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
        let l = self.language();
        let all = self.steward.connectors.pending.lock().unwrap();
        let p = all.get(flow).context("这次连接已经过期了，重新开始")?;
        let c = &p.connector;
        let host = reqwest::Url::parse(&c.url).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
        let locked = p.tools.iter().filter(|t| !t.read_only).count();
        let signed_line = (p.signed == Signed::Done).then(|| match c.preset {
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
        let transport = match c.transport {
            Transport::Http => "Streamable HTTP",
            Transport::Sse => "SSE",
            Transport::Imap => "IMAP",
            Transport::Apple => "macOS",
        };
        let mut checks = vec![];
        if c.preset == Preset::Custom && (p.signed == Signed::Done || p.challenge.is_some() || c.login != Login::None) {
            if p.signed == Signed::Done {
                checks.push(json!({ "ok": true, "line": tr!(l, "连上了 · {transport}", "Connected · {transport}") }));
            }
            if !p.server.0.is_empty() || !p.server.1.is_empty() {
                let said = [p.server.0.as_str(), p.server.1.as_str()]
                    .iter()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(l.pick("，", ", "));
                checks.push(json!({ "ok": true, "line": tr!(l, "服务器：{said}", "Server: {said}") }));
            }
            match c.login {
                Login::Oauth => checks.push(json!({ "ok": false, "line": l.pick("要登录：支持 OAuth，Janus 会自动注册一个客户端", "Sign-in needed: it supports OAuth; Janus registers a client itself") })),
                Login::Token => checks.push(json!({ "ok": false, "line": l.pick("要登录：没有 OAuth，填一个 header 的值", "Sign-in needed: no OAuth, give a header’s value") })),
                Login::None | Login::Password | Login::System => {}
            }
            if p.signed == Signed::Done {
                checks.push(json!({ "ok": true, "line": tr!(l, "提供 {} 个工具，{} 个标了只读", "{} tools, {} marked read-only", p.tools.len(), p.tools.len() - locked) }));
            }
        }
        Ok(json!({
            "flow": flow,
            "source": p.source,
            "preset": c.preset,
            "login": c.login,
            "signed": p.signed,
            "signedLine": signed_line,
            "account": c.account,
            "loginLine": (c.login == Login::Oauth).then(|| {
                let to = if c.preset == Preset::Custom { host.clone() } else { c.preset.name(l) };
                tr!(l, "在浏览器里登录 {to}", "Sign in to {to} in the browser")
            }),
            "allow": (c.login == Login::System).then(|| json!({
                "line": if p.denied { tr!(l, "再检查一次", "Check again") } else { tr!(l, "允许 Janus 读{}…", "Allow Janus to read {}…", c.preset.name(l)) },
                "lead": tr!(l, "读{}要 macOS 允许。点下面的按钮，macOS 会弹出对话框，在那里点「允许」。", "Reading {} takes macOS’s permission. Click below, then Allow in the dialog macOS shows.", c.preset.name(l)),
                "note": (c.preset == Preset::Notes).then(|| tr!(l, "macOS 的对话框会说「控制“备忘录”」，这是它对所有应用的统一说法。Janus 只读，读的时候「备忘录」会在后台打开。", "macOS’s dialog says “control Notes”, as it does for any app. Janus only reads; Notes opens in the background while it does.")),
                "waiting": tr!(l, "等你在 macOS 的对话框里选择…", "Waiting for your answer in macOS’s dialog…"),
                "settings": p.denied.then(|| json!({ "line": tr!(l, "打开系统设置", "Open System Settings"), "url": apple::settings_url(c.preset) })),
            })),
            "url": c.url,
            "checks": checks,
            "passesThrough": (c.preset == Preset::Custom).then(|| tr!(l, "数据原本不在这个服务里：你的问题和它返回的内容会经过 {host}。", "This service holds data from elsewhere: your questions and what it returns pass through {host}.")),
            "tools": p.tools.iter().map(|t| json!({
                "name": t.name,
                "description": t.description,
                "readOnly": t.read_only,
                "on": t.read_only && (c.tools.is_empty() && p.source.is_none() || c.tools.contains(&t.name)),
            })).collect::<Vec<_>>(),
            "lockedLine": (locked > 0).then(|| tr!(l, "另有 {locked} 个工具会改东西或没说是不是只读，管家不能用", "{locked} more tools change things or don’t say they only read; the steward can’t use them")),
            "reads": super::view::read_options(c, l),
            "titlesOnly": c.titles_only,
            "uses": c.uses,
            "name": p.source.as_ref().and_then(|id| self.db.get::<Source>(id).ok().flatten()).map(|s| s.label(l))
                .unwrap_or_else(|| default_name(c, &p.server.0, &host, l)),
            "error": p.error,
        }))
    }

    /// Sign-in `flow` as the person chose it, without saving: the connector it would be.
    fn chosen(
        &self,
        flow: &str,
        choice: &ConnectChoice,
    ) -> Result<(Option<String>, Connector, Secrets, Vec<ToolInfo>)> {
        let all = self.steward.connectors.pending.lock().unwrap();
        let p = all.get(flow).context("这次连接已经过期了，重新开始")?;
        if p.signed != Signed::Done {
            bail!("还没有连上：先登录");
        }
        let mut c = p.connector.clone();
        if let Some(reads) = &choice.reads {
            c.reads = c.preset.reads().iter().copied().filter(|r| reads.contains(r)).collect();
        }
        if let Some(t) = choice.titles_only {
            c.titles_only = t;
        }
        if let Some(u) = choice.uses {
            if u == Use::Collect && c.preset == Preset::Custom {
                bail!("自己加的服务器暂时只能在回答时查");
            }
            c.uses = u;
        }
        let read_only: Vec<String> = p.tools.iter().filter(|t| t.read_only).map(|t| t.name.clone()).collect();
        if let Some(tools) = &choice.tools {
            if let Some(bad) = tools.iter().find(|t| !read_only.contains(t)) {
                bail!("工具 {bad} 没有标只读，管家不能用");
            }
            c.tools = tools.clone();
        } else if c.tools.is_empty() && p.source.is_none() {
            c.tools = read_only.clone();
        }
        c.tools.retain(|t| read_only.contains(t));
        c.known = p.tools.iter().map(|t| t.name.clone()).collect();
        c.read_only = read_only;
        Ok((p.source.clone(), c, p.secrets.lock().unwrap().clone(), p.tools.clone()))
    }

    /// What collecting would bring in, as the person set it, over the last seven days: how many
    /// would come in, how many would be skipped and why, and a few that would come in.
    pub async fn connect_preview(self: &Arc<Self>, flow: &str, choice: ConnectChoice) -> Result<Value> {
        let (source, c, secrets, _) = self.chosen(flow, &choice)?;
        if c.uses != Use::Collect {
            bail!("只在回答时查的连接器不收东西，没有预览");
        }
        let auth = self.steward.connectors.pending.lock().unwrap().get(flow).and_then(|p| p.auth.clone());
        let access = match (c.login, auth) {
            (Login::Oauth, Some(m)) => Some(m.get_access_token().await?),
            _ => None,
        };
        let id = source.unwrap_or_default();
        let found =
            self.gather_signed(&id, &c, &secrets, access, &Source::draft(&id), super::recipes::Span::Preview).await?;
        self.preview_view(&c, found)
    }

    /// Save sign-in `flow` as the person chose it: a new source, or the one it signed in again or
    /// changed. A preset is collected at once, the first time a week back.
    pub fn connect_finish(self: &Arc<Self>, flow: &str, choice: ConnectChoice) -> Result<Value> {
        let (source, mut c, secrets, tools) = self.chosen(flow, &choice)?;
        let l = self.language();
        let id = {
            let _acting = self.steward.acting.lock().unwrap();
            c.signed_at = now_ms();
            match &source {
                Some(id) => {
                    let mut s = self.db.get::<Source>(id)?.context("这个信息源已经删了")?;
                    if let Some(name) = choice.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                        s.name = given_name(&c, name, l);
                    }
                    s.connector = Some(c.clone());
                    if c.login != Login::System {
                        self.save_connector_secrets(id, &secrets)?;
                    }
                    self.db.replace_granted(&s, now_ms())?;
                    id.clone()
                }
                None => {
                    self.refuse_second(c.preset)?;
                    let host = reqwest::Url::parse(&c.url)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_string))
                        .unwrap_or_default();
                    let said = self
                        .steward
                        .connectors
                        .pending
                        .lock()
                        .unwrap()
                        .get(flow)
                        .map(|p| p.server.0.clone())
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
                        kind: SourceKind::Connector,
                        name,
                        enabled: true,
                        path: String::new(),
                        records: vec![],
                        janus: vec![],
                        apps: vec![],
                        connector: Some(c.clone()),
                        created_at: now_ms(),
                    };
                    // macOS keeps an app's permission: nothing to keep to sign in with.
                    if c.login != Login::System {
                        self.save_connector_secrets(&s.id, &secrets)?;
                    }
                    self.db.put_granted(&s, now_ms())?;
                    s.id
                }
            }
        };
        let st = &self.steward.connectors;
        if let Some(p) = st.pending.lock().unwrap().remove(flow)
            && let Some((state, _)) = p.state
        {
            st.states.lock().unwrap().remove(&state);
        }
        st.drop_source(&id);
        st.tools.lock().unwrap().insert(id.clone(), tools);
        self.steward.collected.lock().unwrap().remove(&id);
        self.steward_changed();
        if c.uses == Use::Collect {
            let app = self.clone();
            let first = id.clone();
            tokio::spawn(async move {
                let collected = app.collect_steward_one(&first).await;
                crate::config::logged(collected, "connector first collection");
            });
        }
        Ok(json!({ "id": id }))
    }

    /// Give sign-in `flow` up: nothing it held is kept.
    pub fn connect_cancel(&self, flow: &str) -> Value {
        let st = &self.steward.connectors;
        if let Some(p) = st.pending.lock().unwrap().remove(flow)
            && let Some((state, _)) = p.state
        {
            st.states.lock().unwrap().remove(&state);
        }
        json!({ "ok": true })
    }
}

/// A connector's name until the person gives one: its preset's, or what a custom server calls
/// itself, or its host.
fn default_name(c: &Connector, said: &str, host: &str, l: Lang) -> String {
    match c.preset {
        Preset::Custom if !said.is_empty() => crate::text::one_line(said, 30),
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
        let (found, warnings) = crate::library::mcp::parse_config(config)?;
        let remote = found.iter().find(|f| !matches!(f.server, crate::library::McpServer::Stdio { .. }));
        return match remote {
            Some(f) => match &f.server {
                crate::library::McpServer::Http { url, .. } | crate::library::McpServer::Sse { url, .. } => {
                    Ok(check_server_url(url)?.to_string())
                }
                crate::library::McpServer::Stdio { .. } => unreachable!("filtered above"),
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
    let mut s = Secrets::default();
    if let Some(config) = ask.config.as_deref().filter(|c| !c.trim().is_empty())
        && let Ok((found, _)) = crate::library::mcp::parse_config(config)
        && let Some(f) = found.iter().find(|f| !matches!(f.server, crate::library::McpServer::Stdio { .. }))
    {
        s.headers = f.values.headers.clone();
    }
    Ok(s)
}

impl Source {
    /// A source not saved yet, to preview what a sign-in under way would collect.
    fn draft(id: &str) -> Source {
        Source {
            id: id.to_string(),
            kind: SourceKind::Connector,
            name: String::new(),
            enabled: true,
            path: String::new(),
            records: vec![],
            janus: vec![],
            apps: vec![],
            connector: None,
            created_at: 0,
        }
    }
}
