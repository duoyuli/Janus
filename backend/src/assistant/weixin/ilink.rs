//! Tencent's iLink Bot API, the way `@tencent-weixin/openclaw-weixin` 2.4.10 speaks it (its
//! `docs/protocol_zh_CN.md` and `src/api/api.ts`): HTTPS and JSON, long polls started from here.
//! Only what the assistant needs: binding by QR code, receiving, sending text, typing, and the
//! start and stop notices. No token, context token or confirmation code ever goes into an error:
//! errors drop the URL (`without_url`), and nothing here logs a request.
// @project-doc docs/domains/20261202-assistant.md#weixin

use anyhow::{Context, Result, bail};
use base64::Engine;
use serde_json::{Value, json};
use std::time::Duration;

/// The openclaw-weixin release whose protocol Janus speaks; its first three parts lead
/// `channel_version`, and it is what `iLink-App-ClientVersion` encodes.
pub const PROTOCOL: &str = "2.4.10";
/// `PROTOCOL` as `0x00MMNNPP`.
const CLIENT_VERSION: u32 = (2 << 16) | (4 << 8) | 10;
const APP_ID: &str = "bot";
/// The kind of bot a code is asked for (openclaw-weixin's `DEFAULT_ILINK_BOT_TYPE`).
const BOT_TYPE: &str = "3";
/// How long a long poll (the binding's status, new messages) is waited for at most.
pub const LONG_POLL: Duration = Duration::from_secs(35);
const API_TIMEOUT: Duration = Duration::from_secs(15);
const LIGHT_TIMEOUT: Duration = Duration::from_secs(10);
/// What iLink answers when the bot's token is no longer good.
pub const STALE_TOKEN: i64 = -14;
/// The longest text sent as one message: openclaw-weixin's `textChunkLimit`.
pub const TEXT_MAX: usize = 4000;

/// `base_info.channel_version`: the protocol, then which host speaks it.
fn channel_version() -> String {
    format!("{PROTOCOL}/janus-{}", crate::VERSION)
}

/// Whether `url` may be talked to, when Janus starts from `start` (`JANUS_WEIXIN_URL`): an
/// HTTPS address of Tencent's (under `qq.com`) or on `start`'s own host, with no user, query or
/// fragment. Plain HTTP only to this machine, and only when `start` itself is such a stand-in.
pub fn address_ok(url: &str, start: &str) -> bool {
    let (Ok(u), Ok(s)) = (reqwest::Url::parse(url), reqwest::Url::parse(start)) else { return false };
    if !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some() {
        return false;
    }
    let Some(host) = u.host_str() else { return false };
    let local = |h: &str| matches!(h, "127.0.0.1" | "localhost" | "[::1]");
    match u.scheme() {
        "https" => host == "qq.com" || host.ends_with(".qq.com") || Some(host) == s.host_str(),
        "http" => s.scheme() == "http" && s.host_str().is_some_and(local) && local(host),
        _ => false,
    }
}

/// `s` as a URL's query value: letters, digits and `-._~` as they are, every other byte `%xx`.
fn encoded(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{}", crate::util::hex(&[b])),
        })
        .collect()
}

/// A message iLink delivered.
#[derive(Clone, Debug)]
pub struct Incoming {
    /// What names it among the messages seen: its `message_id` written out exactly (a 64-bit
    /// number), else who sent it at which millisecond; none when it has neither.
    pub key: Option<String>,
    pub from: String,
    /// `message_type`: 1 for a person's message, 2 for a bot's.
    pub kind: i64,
    /// When it was sent (`create_time_ms`), else when it came.
    pub at: i64,
    /// What a reply to it carries (`context_token`).
    pub context: String,
    /// Its words: a text's, or a voice message's transcript; none for a picture, file or video.
    pub text: Option<String>,
}

impl Incoming {
    pub(super) fn of(v: &Value) -> Incoming {
        let from = v["from_user_id"].as_str().unwrap_or_default().to_string();
        let sent = v["create_time_ms"].as_i64();
        let key = match &v["message_id"] {
            Value::Number(n) => Some(n.to_string()),
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            _ => sent.map(|at| format!("{from}@{at}")),
        };
        let items = v["item_list"].as_array().cloned().unwrap_or_default();
        let text = items.iter().find_map(|it| match it["type"].as_i64() {
            Some(1) => it["text_item"]["text"].as_str().map(str::to_string),
            Some(3) => it["voice_item"]["text"].as_str().filter(|t| !t.trim().is_empty()).map(str::to_string),
            _ => None,
        });
        Incoming {
            key,
            from,
            kind: v["message_type"].as_i64().unwrap_or(0),
            at: sent.unwrap_or_else(crate::util::now_ms),
            context: v["context_token"].as_str().unwrap_or_default().to_string(),
            text,
        }
    }
}

/// The error in an answer of iLink's: `ret` or `errcode` when either is not 0, the stale token
/// (`STALE_TOKEN`) first when either says so.
fn error_of(v: &Value) -> Option<i64> {
    let code = |k: &str| v[k].as_i64().filter(|n| *n != 0);
    let (ret, errcode) = (code("ret"), code("errcode"));
    if ret == Some(STALE_TOKEN) || errcode == Some(STALE_TOKEN) { Some(STALE_TOKEN) } else { ret.or(errcode) }
}

/// What a poll for new messages brought.
#[derive(Debug, Default)]
pub struct Updates {
    /// `error_of` the answer.
    pub error: Option<i64>,
    pub messages: Vec<Incoming>,
    /// The cursor to send next; empty keeps the last.
    pub cursor: String,
    /// How long the next poll may wait, as iLink suggests.
    pub next_wait: Option<Duration>,
}

/// The HTTP client every call goes through, and where binding starts (`address_ok`).
#[derive(Clone)]
pub struct Ilink {
    http: reqwest::Client,
    start: String,
}

impl Ilink {
    pub fn new(start: &str) -> Result<Ilink> {
        let http = reqwest::Client::builder()
            .min_tls_version(reqwest::tls::Version::TLS_1_2)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Ilink { http, start: start.trim_end_matches('/').to_string() })
    }

    /// Where binding starts.
    pub fn start(&self) -> &str {
        &self.start
    }

    /// Whether `url` may be talked to (`address_ok`).
    pub fn allows(&self, url: &str) -> bool {
        address_ok(url, &self.start)
    }

    fn url(&self, base: &str, path: &str) -> Result<String> {
        if !self.allows(base) {
            bail!("微信给的接口地址不是腾讯的 HTTPS 地址，不连接");
        }
        Ok(format!("{}/{path}", base.trim_end_matches('/')))
    }

    /// The headers of every call: the app's (`iLink-App-Id`, `iLink-App-ClientVersion`).
    fn app_headers(rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        rb.header("iLink-App-Id", APP_ID).header("iLink-App-ClientVersion", CLIENT_VERSION.to_string())
    }

    /// POST `body` to `path` under `base`, with the bot's token when given (and then
    /// `base_info`); none when it timed out.
    async fn post(
        &self,
        base: &str,
        path: &str,
        token: Option<&str>,
        mut body: Value,
        wait: Duration,
    ) -> Result<Option<Value>> {
        let uin = u32::from_be_bytes(crate::util::random_bytes::<4>()?);
        let mut rb = Self::app_headers(self.http.post(self.url(base, path)?))
            .timeout(wait)
            .header("Content-Type", "application/json")
            .header("AuthorizationType", "ilink_bot_token")
            .header("X-WECHAT-UIN", base64::engine::general_purpose::STANDARD.encode(uin.to_string()));
        if let Some(t) = token {
            rb = rb.header("Authorization", format!("Bearer {t}"));
            body["base_info"] =
                json!({ "channel_version": channel_version(), "bot_agent": format!("Janus/{}", crate::VERSION) });
        }
        Self::read(rb.body(body.to_string()).send().await, path).await
    }

    async fn read(sent: reqwest::Result<reqwest::Response>, what: &str) -> Result<Option<Value>> {
        let res = match sent {
            Err(e) if e.is_timeout() => return Ok(None),
            Err(e) => return Err(e.without_url()).with_context(|| format!("连不上微信（{what}）")),
            Ok(r) => r,
        };
        let status = res.status();
        let bytes = match res.bytes().await {
            Err(e) if e.is_timeout() => return Ok(None),
            r => r.map_err(reqwest::Error::without_url).with_context(|| format!("读不到微信的回答（{what}）"))?,
        };
        if !status.is_success() {
            bail!("微信返回 HTTP {}（{what}）", status.as_u16());
        }
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(Some(json!({})));
        }
        Ok(Some(serde_json::from_slice(&bytes).with_context(|| format!("微信返回的不是 JSON（{what}）"))?))
    }

    /// A new code to scan: what is polled for its status (`qrcode`), and what the app draws
    /// (`qrcode_img_content`).
    pub async fn qrcode(&self, base: &str) -> Result<(String, String)> {
        let v = self
            .post(
                base,
                &format!("ilink/bot/get_bot_qrcode?bot_type={BOT_TYPE}"),
                None,
                json!({ "local_token_list": [] }),
                API_TIMEOUT,
            )
            .await?
            .context("微信没有及时给出二维码")?;
        let code = v["qrcode"].as_str().filter(|s| !s.is_empty()).context("微信没有给出二维码")?;
        let content = v["qrcode_img_content"].as_str().filter(|s| !s.is_empty()).context("微信没有给出二维码的内容")?;
        Ok((code.to_string(), content.to_string()))
    }

    /// Where the binding of `qrcode` stands, long-polled; with `code`, the number the person typed
    /// goes along. A timeout or any failure reads as `wait`, as openclaw-weixin does.
    pub async fn qrcode_status(&self, base: &str, qrcode: &str, code: Option<&str>) -> Value {
        let mut path = format!("ilink/bot/get_qrcode_status?qrcode={}", encoded(qrcode));
        if let Some(c) = code {
            path.push_str(&format!("&verify_code={}", encoded(c)));
        }
        let Ok(url) = self.url(base, &path) else { return json!({ "status": "wait" }) };
        let rb = Self::app_headers(self.http.get(url)).timeout(LONG_POLL);
        match Self::read(rb.send().await, "get_qrcode_status").await {
            Ok(Some(v)) if v["status"].is_string() => v,
            _ => json!({ "status": "wait" }),
        }
    }

    /// New messages after `cursor`, long-polled for at most `wait`; none when the poll timed out
    /// or the answer was empty.
    pub async fn updates(&self, base: &str, token: &str, cursor: &str, wait: Duration) -> Result<Option<Updates>> {
        let Some(v) =
            self.post(base, "ilink/bot/getupdates", Some(token), json!({ "get_updates_buf": cursor }), wait).await?
        else {
            return Ok(None);
        };
        // An empty answer says nothing, about messages or the token: as if the poll timed out.
        if v.as_object().is_none_or(|o| o.is_empty()) {
            return Ok(None);
        }
        Ok(Some(Updates {
            error: error_of(&v),
            messages: v["msgs"].as_array().map(|m| m.iter().map(Incoming::of).collect()).unwrap_or_default(),
            cursor: v["get_updates_buf"].as_str().unwrap_or_default().to_string(),
            next_wait: v["longpolling_timeout_ms"].as_u64().filter(|ms| *ms > 0).map(Duration::from_millis),
        }))
    }

    /// Send `text` to `to` as one message, replying in `context`; `client_id` names it, the same
    /// on every try of it. Its error (`error_of`), none when it went.
    pub async fn send_text(
        &self,
        base: &str,
        token: &str,
        to: &str,
        context: &str,
        client_id: &str,
        text: &str,
    ) -> Result<Option<i64>> {
        let body = json!({ "msg": {
            "from_user_id": "",
            "to_user_id": to,
            "client_id": client_id,
            "message_type": 2,
            "message_state": 2,
            "context_token": context,
            "item_list": [{ "type": 1, "text_item": { "text": text } }],
        }});
        let v = self
            .post(base, "ilink/bot/sendmessage", Some(token), body, API_TIMEOUT)
            .await?
            .context("微信没有及时收下回答")?;
        Ok(error_of(&v))
    }

    /// The ticket that lets `user` see "typing", if iLink gives one.
    pub async fn typing_ticket(&self, base: &str, token: &str, user: &str, context: &str) -> Option<String> {
        let body = json!({ "ilink_user_id": user, "context_token": context });
        let v = self.post(base, "ilink/bot/getconfig", Some(token), body, LIGHT_TIMEOUT).await.ok()??;
        (v["ret"].as_i64().unwrap_or(0) == 0).then(|| v["typing_ticket"].as_str().map(str::to_string)).flatten()
    }

    /// Show `user` that the bot is typing (`on`), or stop showing it. Failures do not matter.
    pub async fn typing(&self, base: &str, token: &str, user: &str, ticket: &str, on: bool) {
        let body = json!({ "ilink_user_id": user, "typing_ticket": ticket, "status": if on { 1 } else { 2 } });
        let _ = self.post(base, "ilink/bot/sendtyping", Some(token), body, LIGHT_TIMEOUT).await;
    }

    /// Tell iLink this host starts (`start`) or stops receiving; whether it took it.
    pub async fn notify(&self, base: &str, token: &str, start: bool) -> bool {
        let path = if start { "ilink/bot/msg/notifystart" } else { "ilink/bot/msg/notifystop" };
        matches!(self.post(base, path, Some(token), json!({}), LIGHT_TIMEOUT).await, Ok(Some(v)) if v["ret"].as_i64().unwrap_or(0) == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_client_version_is_the_protocol_encoded() {
        let parts: Vec<u32> = PROTOCOL.split('.').map(|p| p.parse().unwrap()).collect();
        assert_eq!(CLIENT_VERSION, (parts[0] << 16) | (parts[1] << 8) | parts[2]);
        assert!(channel_version().starts_with("2.4.10/janus-"));
    }

    #[test]
    fn only_tencents_https_is_talked_to_and_plain_http_only_to_a_stand_in() {
        let real = "https://ilinkai.weixin.qq.com";
        assert!(address_ok("https://ilinkai.weixin.qq.com", real));
        assert!(address_ok("https://redirect.weixin.qq.com/", real));
        assert!(!address_ok("https://evil.test", real));
        assert!(!address_ok("https://qq.com.evil.test", real));
        assert!(!address_ok("https://a@ilinkai.weixin.qq.com", real));
        assert!(!address_ok("https://ilinkai.weixin.qq.com/?x=1", real));
        assert!(!address_ok("http://ilinkai.weixin.qq.com", real));
        // A release never talks plain HTTP, not even to this machine.
        assert!(!address_ok("http://127.0.0.1:4567", real));
        let stand_in = "http://127.0.0.1:4567";
        assert!(address_ok("http://127.0.0.1:4567", stand_in));
        assert!(address_ok("http://localhost:80/x", stand_in));
        assert!(!address_ok("http://127.0.0.1.evil.test", stand_in));
        assert!(!address_ok("http://10.0.0.1", stand_in));
        assert!(!address_ok("ftp://127.0.0.1", stand_in));
        // Another start of the person's choosing is trusted, as its own host.
        assert!(address_ok("https://ilink.example.com/x", "https://ilink.example.com"));
    }

    #[test]
    fn a_stale_token_is_read_in_either_field() {
        assert_eq!(error_of(&json!({ "ret": 0 })), None);
        assert_eq!(error_of(&json!({ "ret": -1, "errcode": -14 })), Some(STALE_TOKEN));
        assert_eq!(error_of(&json!({ "ret": -14, "errcode": -2 })), Some(STALE_TOKEN));
        assert_eq!(error_of(&json!({ "errcode": -2 })), Some(-2));
    }

    #[tokio::test]
    async fn a_failed_call_names_neither_the_token_nor_the_address() {
        let ilink = Ilink::new("http://127.0.0.1:9").unwrap();
        let e = ilink.send_text("http://127.0.0.1:9", "tok-secret", "me", "ctx-secret", "id", "hi").await.unwrap_err();
        let e = format!("{e:#}");
        assert!(!e.contains("tok-secret") && !e.contains("ctx-secret") && !e.contains("127.0.0.1"), "{e}");
    }

    #[test]
    fn a_message_id_is_kept_exactly_and_a_voice_message_reads_as_its_transcript() {
        let m = Incoming::of(
            &serde_json::from_str(
                r#"{"message_id": 18446744073709551615, "from_user_id": "u", "message_type": 1, "create_time_ms": 5,
                "context_token": "c", "item_list": [{"type": 3, "voice_item": {"text": "到家了"}}]}"#,
            )
            .unwrap(),
        );
        assert_eq!(m.key.as_deref(), Some("18446744073709551615"));
        assert_eq!(m.text.as_deref(), Some("到家了"));
        let pic = Incoming::of(&json!({ "message_id": 1, "item_list": [{ "type": 2 }] }));
        assert_eq!(pic.text, None);
        // Without an id: who sent it when, or nothing at all to go by.
        let m = Incoming::of(&json!({ "from_user_id": "u", "create_time_ms": 5 }));
        assert_eq!(m.key.as_deref(), Some("u@5"));
        assert_eq!(Incoming::of(&json!({ "from_user_id": "u" })).key, None);
    }
}
