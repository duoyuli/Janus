//! Feishu's and Lark's open platform over HTTPS, as the steward needs it: the app's token, sending,
//! pictures and files, a reaction, and the address of the long connection. Two platforms with one API and
//! nothing in common otherwise (`Site`); an app is on one of them, and its secret goes to no other.
//!
//! No secret, token, address with a ticket in it, or word of the person's goes into an error: errors
//! name the step and the platform's code, and leave out what it says with it.

use crate::channels::{Giving, Taking, Unfetched};
use anyhow::{Context, Result, bail};
use reqwest::{Method, StatusCode, Url};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// The release of `@larksuiteoapi/node-sdk` whose long connection and registration Janus speaks.
pub(super) const PROTOCOL: &str = "node-sdk 1.77.0";
const API_TIMEOUT: Duration = Duration::from_secs(15);
/// The largest answer read, a picture's or a file's aside.
const ANSWER_MAX: usize = 1 << 20;
/// A token is renewed this long before it ends: the platform gives a new one from half an hour before.
const TOKEN_MARGIN: Duration = Duration::from_secs(5 * 60);
/// The longest a limit is waited out within one call, whatever the platform asks for.
const LIMIT_WAIT_MAX: u64 = 60;

/// Which of the two platforms an app is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Site {
    Feishu,
    Lark,
}

impl Site {
    const ALL: [Site; 2] = [Site::Feishu, Site::Lark];

    /// The domain everything of the platform is under.
    fn domain(self) -> &'static str {
        match self {
            Site::Feishu => "feishu.cn",
            Site::Lark => "larksuite.com",
        }
    }
}

/// Where the platforms are: their own addresses, or one stand-in on this machine for both (Lark's
/// under `/lark`), in tests.
#[derive(Clone)]
pub(super) struct Places {
    stand_in: Option<Url>,
}

impl Places {
    /// `stand_in`: empty for the platforms' own (`JANUS_FEISHU_URL`).
    pub(super) fn new(stand_in: &str) -> Result<Places> {
        if stand_in.is_empty() {
            return Ok(Places { stand_in: None });
        }
        let url = Url::parse(stand_in).context("JANUS_FEISHU_URL 不是网址")?;
        if url.scheme() != "http" || !url.host_str().is_some_and(local) {
            bail!("JANUS_FEISHU_URL 只能是本机的替身服务器");
        }
        Ok(Places { stand_in: Some(url) })
    }

    fn at(&self, site: Site, sub: &str) -> String {
        match (&self.stand_in, site) {
            (None, _) => format!("https://{sub}.{}", site.domain()),
            (Some(u), Site::Feishu) => u.as_str().trim_end_matches('/').to_string(),
            (Some(u), Site::Lark) => format!("{}/lark", u.as_str().trim_end_matches('/')),
        }
    }

    /// Where the platform's API is: what a connection keeps.
    pub(super) fn open(&self, site: Site) -> String {
        self.at(site, "open")
    }

    /// Where an app is registered by scanning.
    pub(super) fn accounts(&self, site: Site) -> String {
        self.at(site, "accounts")
    }

    /// The platform whose API is at `base`, and no other address.
    pub(super) fn site(&self, base: &str) -> Option<Site> {
        Site::ALL.into_iter().find(|s| self.open(*s) == base)
    }

    /// Whether `url`, which `site` gave, is one of its own over TLS (`scheme` with an `s`), or the
    /// stand-in's. Its query is not looked at: it may hold what lets Janus in.
    fn own(&self, site: Site, url: &Url, tls: &str, plain: &str) -> bool {
        if !url.username().is_empty() || url.password().is_some() {
            return false;
        }
        let Some(host) = url.host_str() else { return false };
        match &self.stand_in {
            Some(_) => url.scheme() == plain && local(host),
            None => {
                let domain = site.domain();
                let under = host.strip_suffix(domain).is_some_and(|sub| sub.is_empty() || sub.ends_with('.'));
                url.scheme() == tls && url.port().is_none() && under
            }
        }
    }

    /// The address of the long connection `site` gave, as the HTTP request that opens it.
    pub(super) fn socket(&self, site: Site, url: &str) -> Option<Url> {
        let mut url = Url::parse(url).ok().filter(|u| self.own(site, u, "wss", "ws"))?;
        let http = if url.scheme() == "wss" { "https" } else { "http" };
        url.set_scheme(http).ok()?;
        Some(url)
    }

    /// The page `site` gave for the person to open on their phone.
    pub(super) fn page(&self, site: Site, url: &str) -> Option<Url> {
        Url::parse(url).ok().filter(|u| self.own(site, u, "https", "http"))
    }
}

fn local(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "[::1]")
}

/// An app of the person's: where it is, and what it signs in with.
#[derive(Clone)]
pub(super) struct App {
    pub base: String,
    pub id: String,
    pub secret: String,
}

/// Why a call came to nothing.
#[derive(Debug)]
pub(super) enum Trouble {
    /// There is no such app, or the id and secret do not go together.
    Stale(i64),
    /// The app may do nothing for now: turned off, not published, or its secret was changed. The person
    /// puts it right on the platform.
    Off(i64),
    /// Too much was asked; again after this long.
    Limited(Duration),
    /// The platform does not take it, whenever it is tried: its code.
    Refused(i64),
    /// The app was not given what it takes to do it: the person gives it on the platform.
    NotAllowed(i64),
    /// It could not be reached, or answered nothing that can be read.
    Away(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Trouble::Stale(code) => write!(f, "应用凭据不对，错误码 {code}"),
            Trouble::Off(code) => write!(f, "应用现在不能用，错误码 {code}"),
            Trouble::Limited(wait) => write!(f, "发得太快，{} 秒后再试", wait.as_secs()),
            Trouble::Refused(code) => write!(f, "错误码 {code}"),
            Trouble::NotAllowed(code) => write!(f, "应用没有这个权限，错误码 {code}"),
            Trouble::Away(why) => f.write_str(why),
        }
    }
}

/// The codes for an id or secret that is wrong, and for an app that is turned off, not installed or has
/// another secret by now (开放平台「通用错误码」).
const STALE: [i64; 2] = [20002, 99991543];
const OFF: [i64; 3] = [10014, 99991662, 99991673];
/// An id that is none, when the token is asked for; a wrong parameter of any other call.
const NO_SUCH_APP: i64 = 10003;
/// The token is not good (any more): a new one is asked for, once.
const TOKEN_GONE: [i64; 6] = [99991661, 99991663, 99991664, 99991665, 99991668, 99991671];
/// Too much asked at once, of sending too; or the try before, under the same id, is still on its way
/// (230049), and asked again a moment later says what became of it.
const LIMITED: [i64; 6] = [230020, 99991400, 11232, 11233, 11247, 230049];

/// The app was not given a permission the call takes (开放平台「通用错误码」).
const NO_PERMISSION: i64 = 99991672;

/// A file of a message larger than what is given in one piece (`im-v1/message-resource/get`).
const FETCHED_TOO_BIG: i64 = 234037;

/// What `code` in an answer with `status` means; none when it is an answer.
fn trouble(status: StatusCode, code: Option<i64>, reset: Option<u64>) -> Option<Trouble> {
    let limited = status == StatusCode::TOO_MANY_REQUESTS || code.is_some_and(|c| LIMITED.contains(&c));
    match code {
        _ if limited => Some(Trouble::Limited(Duration::from_secs(reset.unwrap_or(1).clamp(1, LIMIT_WAIT_MAX)))),
        Some(0) if status.is_success() => None,
        Some(c) if STALE.contains(&c) => Some(Trouble::Stale(c)),
        Some(c) if OFF.contains(&c) => Some(Trouble::Off(c)),
        Some(NO_PERMISSION) => Some(Trouble::NotAllowed(NO_PERMISSION)),
        Some(c) if c != 0 && !status.is_server_error() => Some(Trouble::Refused(c)),
        _ => Some(Trouble::Away(format!("返回 HTTP {}", status.as_u16()))),
    }
}

/// The seconds until a limit ends, when an answer says.
fn reset_of(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    headers.get("x-ogw-ratelimit-reset")?.to_str().ok()?.parse().ok()
}

/// The app's token, as long as it is good: in memory only.
struct Token {
    app: String,
    secret: String,
    value: String,
    until: Instant,
}

/// The HTTP clients everything goes through: TLS 1.2 or later, no redirect followed, and the system's
/// proxy, but for a stand-in, which is on this computer.
struct Clients {
    calls: reqwest::Client,
    /// What the long connection is opened with: HTTP/1.1, which alone can be upgraded.
    upgrades: reqwest::Client,
}

impl Clients {
    fn new(stand_in: bool) -> Result<Clients> {
        let client = || {
            let c = reqwest::Client::builder()
                .min_tls_version(reqwest::tls::Version::TLS_1_2)
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(format!("Janus/{}", janus_base::config::version()));
            if stand_in { c.no_proxy() } else { c }
        };
        Ok(Clients { calls: client().build()?, upgrades: client().http1_only().build()? })
    }
}

#[derive(Clone)]
pub(super) struct Api {
    pub places: Places,
    /// Made again once the platform is out of reach: what proxy the system uses is read as they are made.
    clients: Arc<Mutex<Clients>>,
    token: Arc<tokio::sync::Mutex<Option<Token>>>,
}

impl Api {
    pub(super) fn new(stand_in: &str) -> Result<Api> {
        let places = Places::new(stand_in)?;
        let clients = Clients::new(places.stand_in.is_some())?;
        Ok(Api { places, clients: Arc::new(Mutex::new(clients)), token: Arc::default() })
    }

    fn http(&self) -> reqwest::Client {
        self.clients.lock().unwrap().calls.clone()
    }

    pub(super) fn upgrades(&self) -> reqwest::Client {
        self.clients.lock().unwrap().upgrades.clone()
    }

    /// The platform could not be reached: the next try goes by what proxy the system has then.
    pub(super) fn unreached(&self) {
        if let Ok(new) = Clients::new(self.places.stand_in.is_some()) {
            *self.clients.lock().unwrap() = new;
        }
    }

    /// The answer to `req`, at most `max` bytes of it: its status, the seconds until a limit ends, its body.
    async fn answer(&self, req: reqwest::RequestBuilder, max: usize) -> Result<(StatusCode, Option<u64>, Vec<u8>)> {
        let failed = |e: reqwest::Error| {
            self.unreached();
            anyhow::anyhow!(if e.is_timeout() { "没有及时回答" } else { "连不上" })
        };
        let mut res = req.send().await.map_err(failed)?;
        let reset = reset_of(res.headers());
        let mut body = vec![];
        while let Some(chunk) = res.chunk().await.map_err(failed)? {
            body.extend_from_slice(&chunk);
            if body.len() > max {
                bail!("返回的内容太大");
            }
        }
        Ok((res.status(), reset, body))
    }

    /// Send `req` and read its answer: the platform's `code` with it, or why there is none.
    async fn ask(&self, req: reqwest::RequestBuilder, what: &str) -> Result<Value, Trouble> {
        let (status, reset, body) = self
            .answer(req.timeout(API_TIMEOUT), ANSWER_MAX)
            .await
            .map_err(|e| Trouble::Away(format!("{what}：{e}")))?;
        Self::read(status, reset, &body, what)
    }

    fn read(status: StatusCode, reset: Option<u64>, body: &[u8], what: &str) -> Result<Value, Trouble> {
        let v: Option<Value> = serde_json::from_slice(body).ok();
        match trouble(status, v.as_ref().and_then(|v| v["code"].as_i64()), reset) {
            None => Ok(v.unwrap_or_default()),
            Some(Trouble::Away(why)) => Err(Trouble::Away(format!("{what}：{why}"))),
            Some(t) => Err(t),
        }
    }

    /// The whole of an answer, whatever its status: what registration says with HTTP 400 too.
    pub(super) async fn form(&self, url: String, fields: &[(&str, &str)], what: &str) -> Result<Value> {
        let body = Url::parse_with_params("http://form.invalid", fields)?.query().unwrap_or_default().to_string();
        let req = self.http().post(url).header("Content-Type", "application/x-www-form-urlencoded").body(body);
        let (status, _, body) =
            self.answer(req.timeout(API_TIMEOUT), ANSWER_MAX).await.with_context(|| what.to_string())?;
        serde_json::from_slice(&body).ok().with_context(|| format!("{what}：返回 HTTP {}", status.as_u16()))
    }

    /// POST `body` to `path` of `base` without a token: what an app signs in with is in the body.
    pub(super) async fn sign_in(&self, base: &str, path: &str, body: &Value, what: &str) -> Result<Value, Trouble> {
        if self.places.site(base).is_none() {
            return Err(Trouble::Away("接口地址不是飞书或 Lark 的".into()));
        }
        let req = self.http().post(format!("{base}{path}")).header("locale", "zh");
        self.ask(json_body(req, body), what).await
    }

    /// The app's token, asked for when there is none good or the one there is `gone`.
    pub(super) async fn token(&self, app: &App, gone: Option<&str>) -> Result<String, Trouble> {
        // Held while asking: who comes meanwhile takes the same one.
        let mut kept = self.token.lock().await;
        if let Some(t) = &*kept
            && (t.app == app.id && t.secret == app.secret && t.until > Instant::now())
            && Some(t.value.as_str()) != gone
        {
            return Ok(t.value.clone());
        }
        let v = self
            .sign_in(
                &app.base,
                "/open-apis/auth/v3/tenant_access_token/internal",
                &json!({ "app_id": app.id, "app_secret": app.secret }),
                "取应用凭据",
            )
            .await
            .map_err(|t| if let Trouble::Refused(NO_SUCH_APP) = t { Trouble::Stale(NO_SUCH_APP) } else { t })?;
        let value = v["tenant_access_token"]
            .as_str()
            .filter(|t| !t.is_empty())
            .ok_or_else(|| Trouble::Away("没有给出应用凭据".into()))?
            .to_string();
        let lasts = Duration::from_secs(v["expire"].as_u64().unwrap_or(0).min(24 * 3600));
        let until = Instant::now() + lasts.saturating_sub(TOKEN_MARGIN);
        *kept = Some(Token { app: app.id.clone(), secret: app.secret.clone(), value: value.clone(), until });
        Ok(value)
    }

    /// Ask for a new token whatever there is: whether the app's id and secret still do.
    pub(super) async fn new_token(&self, app: &App) -> Result<(), Trouble> {
        let now = self.token.lock().await.as_ref().map(|t| t.value.clone());
        self.token(app, now.as_deref()).await.map(drop)
    }

    /// Call `path` as the app.
    pub(super) async fn call(
        &self,
        app: &App,
        method: Method,
        path: &str,
        body: Option<&Value>,
        what: &str,
    ) -> Result<Value, Trouble> {
        let method = &method;
        self.as_app(app, |token| async move {
            let mut req = self.http().request(method.clone(), format!("{}{path}", app.base)).bearer_auth(&token);
            if let Some(b) = body {
                req = json_body(req, b);
            }
            self.ask(req, what).await
        })
        .await
    }

    /// Put `file` on the platform at `path`, as the file `field` of a form with `fields`.
    pub(super) async fn upload(
        &self,
        app: &App,
        path: &str,
        fields: &[(&str, &str)],
        field: &str,
        file: &Giving<'_>,
    ) -> Result<Value, Trouble> {
        const WHAT: &str = "上传文件";
        let away = |e: anyhow::Error| Trouble::Away(format!("{WHAT}：{e:#}"));
        self.as_app(app, |token| async move {
            let req = self.http().post(format!("{}{path}", app.base)).bearer_auth(&token);
            let said = file.sent(file.put_in_form(req, fields, field).map_err(away)?).await.map_err(|e| {
                self.unreached();
                away(e)
            })?;
            Self::read(said.status, reset_of(&said.headers), &said.body, WHAT)
        })
        .await
    }

    /// `ask` as the app, with a new token once if the one there was is not good any more.
    async fn as_app<F>(&self, app: &App, mut ask: impl FnMut(String) -> F) -> Result<Value, Trouble>
    where
        F: Future<Output = Result<Value, Trouble>>,
    {
        let mut gone: Option<String> = None;
        loop {
            let token = self.token(app, gone.as_deref()).await?;
            match ask(token.clone()).await {
                Err(Trouble::Refused(c)) if TOKEN_GONE.contains(&c) => {
                    if gone.is_some() {
                        return Err(Trouble::Off(c));
                    }
                    gone = Some(token);
                }
                r => return r,
            }
        }
    }

    /// Fetch `what` (`<message>/resources/<key>?type=…`), a picture or a file of a message, into `into`. With a new
    /// token once, as `call`: after sleep the one there is may be over though `Token::until`, whose clock stood
    /// still, is not.
    pub(super) async fn fetch(&self, app: &App, what: &str, into: &mut Taking<'_>) -> Result<(), Unfetched> {
        let mut gone: Option<String> = None;
        loop {
            let token = self.token(app, gone.as_deref()).await.map_err(|t| anyhow::anyhow!("{t}"))?;
            let req = self.http().get(format!("{}/open-apis/im/v1/messages/{what}", app.base)).bearer_auth(&token);
            let sent = tokio::time::timeout(API_TIMEOUT, req.send()).await.ok().context("下载超时")?;
            let res = sent.ok().context("下载失败")?;
            let status = res.status();
            if status.is_success() {
                return into.pour(res, 0, |into, bytes| into.take(bytes)).await;
            }
            let said = tokio::time::timeout(API_TIMEOUT, res.bytes()).await.ok().and_then(Result::ok);
            let said = said.filter(|b| b.len() <= ANSWER_MAX).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            match said.and_then(|v| v["code"].as_i64()) {
                Some(code) if gone.is_none() && TOKEN_GONE.contains(&code) => gone = Some(token),
                Some(FETCHED_TOO_BIG) => return Err(Unfetched::TooBig),
                code => {
                    let code = code.unwrap_or(i64::from(status.as_u16()));
                    return Err(anyhow::anyhow!("下载失败（{code}）").into());
                }
            }
        }
    }
}

fn json_body(req: reqwest::RequestBuilder, body: &Value) -> reqwest::RequestBuilder {
    req.header("Content-Type", "application/json; charset=utf-8").body(body.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_platforms_own_addresses_are_talked_to() {
        let p = Places::new("").unwrap();
        assert_eq!(p.open(Site::Feishu), "https://open.feishu.cn");
        assert_eq!(p.accounts(Site::Lark), "https://accounts.larksuite.com");
        assert_eq!(p.site("https://open.larksuite.com"), Some(Site::Lark));
        for other in ["https://open.feishu.cn.evil.test", "http://open.feishu.cn", "https://evil.test", ""] {
            assert_eq!(p.site(other), None, "{other}");
        }
        let ok = |site, url: &str| p.socket(site, url).is_some();
        assert!(ok(Site::Feishu, "wss://msg-frontier.feishu.cn/ws/v2?ticket=t&service_id=1"));
        assert!(ok(Site::Lark, "wss://msg-frontier.larksuite.com/ws/v2"));
        for other in [
            "wss://msg-frontier.larksuite.com/ws/v2",
            "ws://msg-frontier.feishu.cn/ws",
            "https://msg-frontier.feishu.cn/ws",
            "wss://evilfeishu.cn/ws",
            "wss://feishu.cn.evil.test/ws",
            "wss://a@msg-frontier.feishu.cn/ws",
            "wss://msg-frontier.feishu.cn:8443/ws",
            "ws://127.0.0.1:1/ws",
            "wss://127.0.0.1/ws",
            "not an address",
        ] {
            assert!(!ok(Site::Feishu, other), "{other}");
        }
        assert!(p.page(Site::Feishu, "https://open.feishu.cn/page/launcher?user_code=A").is_some());
        assert!(p.page(Site::Feishu, "https://evil.test/page").is_none());
        assert!(p.page(Site::Feishu, "javascript:alert(1)").is_none());
    }

    #[test]
    fn a_stand_in_is_on_this_machine_and_then_nothing_else_is_reached() {
        for other in ["https://127.0.0.1:1", "http://10.0.0.1", "http://feishu.cn", "x"] {
            assert!(Places::new(other).is_err(), "{other}");
        }
        let p = Places::new("http://127.0.0.1:4567").unwrap();
        assert_eq!(p.open(Site::Feishu), "http://127.0.0.1:4567");
        assert_eq!(p.site("http://127.0.0.1:4567/lark"), Some(Site::Lark));
        assert!(p.socket(Site::Feishu, "ws://127.0.0.1:4567/ws").is_some());
        assert!(p.socket(Site::Feishu, "wss://msg-frontier.feishu.cn/ws").is_none());
    }

    #[test]
    fn what_the_platform_says_is_told_apart() {
        let of = |status: u16, code, reset| trouble(StatusCode::from_u16(status).unwrap(), code, reset);
        assert!(of(200, Some(0), None).is_none());
        assert!(matches!(of(400, Some(99991400), Some(52)), Some(Trouble::Limited(d)) if d.as_secs() == 52));
        assert!(matches!(of(429, None, Some(9999)), Some(Trouble::Limited(d)) if d.as_secs() == LIMIT_WAIT_MAX));
        assert!(matches!(of(400, Some(20002), None), Some(Trouble::Stale(20002))));
        assert!(matches!(of(400, Some(10014), None), Some(Trouble::Off(10014))));
        assert!(matches!(of(400, Some(230001), None), Some(Trouble::Refused(230001))));
        assert!(matches!(of(502, None, None), Some(Trouble::Away(_))));
        assert!(matches!(of(200, None, None), Some(Trouble::Away(_))), "not the platform's answer");
    }
}
