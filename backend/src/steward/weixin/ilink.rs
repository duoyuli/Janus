//! Tencent's iLink Bot API, the way `@tencent-weixin/openclaw-weixin` 2.4.10 speaks it (its
//! `docs/protocol_zh_CN.md` and `src/api/api.ts`): HTTPS and JSON, long polls started from here.
//! Only what the steward needs: binding by QR code, receiving, fetching a picture sent to it,
//! sending text, typing, and the start and stop notices. No token, context token, confirmation
//! code, picture address or key ever goes into an error: errors drop the URL (`without_url`),
//! and nothing here logs a request.
// @project-doc docs/domains/20261206-steward_weixin.md#weixin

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
/// How much longer than the server's long poll a poll waits for its answer.
const POLL_MARGIN: Duration = Duration::from_secs(5);
const API_TIMEOUT: Duration = Duration::from_secs(15);
const LIGHT_TIMEOUT: Duration = Duration::from_secs(10);
/// What iLink answers when the bot's token is no longer good.
pub const STALE_TOKEN: i64 = -14;
/// The longest text sent as one message: openclaw-weixin's `textChunkLimit`.
pub const TEXT_MAX: usize = 4000;
/// Where pictures are fetched from when a message names no full address (openclaw-weixin's
/// `CDN_BASE_URL`).
const CDN: &str = "https://novac2c.cdn.weixin.qq.com/c2c";
/// How long fetching one picture may take.
const PICTURE_TIMEOUT: Duration = Duration::from_secs(30);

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

/// Whether a picture may be fetched from `url`: as `address_ok`, but its query is what names
/// the picture, so one is allowed.
fn picture_ok(url: &str, start: &str) -> bool {
    let Ok(mut u) = reqwest::Url::parse(url) else { return false };
    u.set_query(None);
    address_ok(u.as_str(), start)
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
    /// The pictures in it, to fetch when it is answered.
    pub pictures: Vec<Media>,
}

/// Where a picture of a message is and the key it is encrypted with. Never written down, logged
/// or shown: `Debug` names nothing of it.
#[derive(Clone)]
pub struct Media {
    url: String,
    key: Option<[u8; 16]>,
}

impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Media(..)")
    }
}

impl Media {
    /// The picture of an `image_item`, as openclaw-weixin finds it: the full address, else the
    /// CDN's with the encrypted query; the key from `aeskey` (hex), else `media.aes_key` (base64
    /// of the 16 bytes, or of their hex). None without an address; no key means not encrypted.
    fn of(item: &Value) -> Option<Media> {
        let media = &item["media"];
        let url = match (media["full_url"].as_str(), media["encrypt_query_param"].as_str()) {
            (Some(u), _) if !u.is_empty() => u.to_string(),
            (_, Some(q)) if !q.is_empty() => format!("{CDN}/download?encrypted_query_param={}", encoded(q)),
            _ => return None,
        };
        let hex = |s: &str| -> Option<[u8; 16]> {
            if s.len() != 32 {
                return None;
            }
            let mut out = [0u8; 16];
            for (i, b) in out.iter_mut().enumerate() {
                *b = u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()?;
            }
            Some(out)
        };
        let key = item["aeskey"].as_str().filter(|k| !k.is_empty()).and_then(hex).or_else(|| {
            let raw = base64::engine::general_purpose::STANDARD.decode(media["aes_key"].as_str()?).ok()?;
            match raw.len() {
                16 => raw.try_into().ok(),
                32 => hex(std::str::from_utf8(&raw).ok()?),
                _ => None,
            }
        });
        Some(Media { url, key })
    }
}

/// Undo AES-128-ECB with PKCS7 padding, as the CDN keeps pictures; an error when the length or
/// the padding is wrong (a wrong key, mostly).
pub fn decrypt(data: &[u8], key: &[u8; 16]) -> Result<Vec<u8>> {
    use aes::cipher::{BlockDecrypt, KeyInit, generic_array::GenericArray};
    if data.is_empty() || !data.len().is_multiple_of(16) {
        bail!("解密失败");
    }
    let cipher = aes::Aes128::new(GenericArray::from_slice(key));
    let mut out = data.to_vec();
    for block in out.as_chunks_mut::<16>().0 {
        cipher.decrypt_block(GenericArray::from_mut_slice(block.as_mut_slice()));
    }
    let pad = *out.last().unwrap_or(&0) as usize;
    if !(1..=16).contains(&pad) || out[out.len() - pad..].iter().any(|&b| b as usize != pad) {
        bail!("解密失败");
    }
    out.truncate(out.len() - pad);
    Ok(out)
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
        let pictures = items
            .iter()
            .filter(|it| it["type"].as_i64() == Some(2))
            .filter_map(|it| Media::of(&it["image_item"]))
            .take(crate::attachments::MAX_IMAGES)
            .collect();
        Incoming {
            key,
            from,
            kind: v["message_type"].as_i64().unwrap_or(0),
            at: sent.unwrap_or_else(crate::util::now_ms),
            context: v["context_token"].as_str().unwrap_or_default().to_string(),
            text,
            pictures,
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

    /// Fetch a picture of a message and decrypt it: only from Tencent's addresses
    /// (`picture_ok`), no redirect followed, at most the largest picture taken and a block of
    /// padding. Errors say which step failed, never where from.
    pub async fn picture(&self, m: &Media) -> Result<Vec<u8>> {
        if !picture_ok(&m.url, &self.start) {
            bail!("地址不是微信的");
        }
        let max = crate::attachments::MAX_IMAGE_BYTES + 16;
        let fetch = async {
            let mut res =
                self.http.get(&m.url).send().await.ok().filter(|r| r.status().is_success()).context("下载失败")?;
            let mut data = vec![];
            while let Some(chunk) = res.chunk().await.ok().context("下载失败")? {
                data.extend_from_slice(&chunk);
                if data.len() > max {
                    bail!("图片太大");
                }
            }
            Ok(data)
        };
        let data = tokio::time::timeout(PICTURE_TIMEOUT, fetch).await.ok().context("下载超时")??;
        match &m.key {
            Some(key) => decrypt(&data, key),
            None => Ok(data),
        }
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

    /// New messages after `cursor`, long-polled for `wait` (the server's) and a little more, so its
    /// answer at the end of the poll (saying the token is good) arrives; none when the poll timed
    /// out or the answer was empty.
    pub async fn updates(&self, base: &str, token: &str, cursor: &str, wait: Duration) -> Result<Option<Updates>> {
        let wait = wait + POLL_MARGIN;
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

    #[test]
    fn a_picture_is_found_with_its_key_written_any_of_the_ways_and_never_shown() {
        let key = *b"0123456789abcdef";
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let hex = crate::util::hex(&key);
        let of = |item: Value| Media::of(&item);
        // `aeskey` (hex) first; else `media.aes_key`, base64 of the bytes or of their hex.
        let m = of(
            json!({ "aeskey": hex, "media": { "full_url": "https://a.qq.com/x?p=1", "aes_key": b64(b"fedcba9876543210") } }),
        );
        assert_eq!(m.as_ref().map(|m| (m.url.as_str(), m.key)), Some(("https://a.qq.com/x?p=1", Some(key))));
        assert_eq!(of(json!({ "media": { "full_url": "u", "aes_key": b64(&key) } })).unwrap().key, Some(key));
        assert_eq!(of(json!({ "media": { "full_url": "u", "aes_key": b64(hex.as_bytes()) } })).unwrap().key, Some(key));
        assert_eq!(of(json!({ "media": { "full_url": "u", "aes_key": b64(b"short") } })).unwrap().key, None);
        // No full address: the CDN's, with the encrypted query as it is named there.
        let m = of(json!({ "media": { "encrypt_query_param": "a b/c" } })).unwrap();
        assert_eq!(m.url, "https://novac2c.cdn.weixin.qq.com/c2c/download?encrypted_query_param=a%20b%2fc");
        assert!(of(json!({ "media": {} })).is_none(), "nothing to fetch");
        assert_eq!(format!("{m:?}"), "Media(..)", "where it is never shows");
        let m = Incoming::of(
            &json!({ "item_list": [{ "type": 2, "image_item": { "media": { "full_url": "u" } } }, { "type": 2, "image_item": {} }] }),
        );
        assert_eq!((m.text, m.pictures.len()), (None, 1));
    }

    #[test]
    fn pictures_come_only_from_tencent_and_decrypt_only_with_their_key() {
        let start = "https://ilinkai.weixin.qq.com";
        assert!(picture_ok("https://novac2c.cdn.weixin.qq.com/c2c/download?encrypted_query_param=x", start));
        assert!(!picture_ok("https://example.com/c2c/download?encrypted_query_param=x", start));
        assert!(!picture_ok("http://novac2c.cdn.weixin.qq.com/c2c/download?x=1", start), "not over plain HTTP");
        assert!(!picture_ok("https://u:p@novac2c.cdn.weixin.qq.com/x", start));
        assert!(!picture_ok("http://127.0.0.1:9/x?y=1", start), "the loopback only for a stand-in");
        assert!(picture_ok("http://127.0.0.1:9/x?y=1", "http://127.0.0.1:9"));

        use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
        let key = *b"0123456789abcdef";
        let mut block = *b"hello\x0b\x0b\x0b\x0b\x0b\x0b\x0b\x0b\x0b\x0b\x0b";
        aes::Aes128::new(GenericArray::from_slice(&key)).encrypt_block(GenericArray::from_mut_slice(&mut block));
        assert_eq!(decrypt(&block, &key).unwrap(), b"hello");
        assert!(decrypt(&block, b"fedcba9876543210").is_err(), "a wrong key leaves no good padding");
        assert!(decrypt(&block[..15], &key).is_err() && decrypt(&[], &key).is_err());
    }
}
