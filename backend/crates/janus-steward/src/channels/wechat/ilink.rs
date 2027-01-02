//! Tencent's iLink Bot API, the way `@tencent-weixin/openclaw-weixin` 2.4.10 speaks it (its
//! `docs/protocol_zh_CN.md` and `src/api/api.ts`): HTTPS and JSON, long polls started from here.
//! Only what the steward needs: binding by QR code, receiving, fetching a picture or a file sent to it,
//! sending text and files, typing, and the start and stop notices. No token, context token, confirmation
//! code, picture address or key ever goes into an error: errors drop the URL (`without_url`),
//! and nothing here logs a request.

use crate::channels::{Attached, Giving, Incoming, Media, Taking, Unfetched, Unsent};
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

/// `base_info.channel_version`: the protocol, then which host speaks it.
fn channel_version() -> String {
    format!("{PROTOCOL}/janus-{}", janus_base::config::version())
}

/// Whether `url` may be talked to, when Janus starts from `start` (`JANUS_WECHAT_URL`): an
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

/// Whether a picture or a file may be fetched from `url`: as `address_ok`, but its query is what names
/// it, so one is allowed.
fn media_ok(url: &str, start: &str) -> bool {
    let Ok(mut u) = reqwest::Url::parse(url) else { return false };
    u.set_query(None);
    address_ok(u.as_str(), start)
}

/// `s` as a URL's query value: letters, digits and `-._~` as they are, every other byte `%xx`.
fn encoded(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{}", janus_base::util::hex(&[b])),
        })
        .collect()
}

/// The picture of an `image_item`, as openclaw-weixin finds it: the full address, else the
/// CDN's with the encrypted query; the key from `aeskey` (hex), else `media.aes_key` (base64
/// of the 16 bytes, or of their hex). None without an address; no key means not encrypted.
fn media_of(item: &Value) -> Option<Media> {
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
    Some(Media { at: url, key })
}

/// Undoes AES-128-ECB with PKCS7 padding, as the CDN keeps what is sent, as it comes: an error when the length or the
/// padding is wrong (a wrong key, mostly).
struct Unsealing {
    cipher: aes::Aes128,
    /// What is not yet given on: less than a block, or the block that may be the last.
    held: Vec<u8>,
}

impl Unsealing {
    fn new(key: &[u8; 16]) -> Unsealing {
        use aes::cipher::KeyInit;
        Unsealing { cipher: aes::Aes128::new(key.into()), held: vec![] }
    }

    /// What can be given on once `bytes` came too.
    fn more(&mut self, bytes: &[u8]) -> Vec<u8> {
        use aes::cipher::BlockCipherDecrypt;
        self.held.extend_from_slice(bytes);
        let whole = self.held.len().saturating_sub(1) / 16 * 16;
        let rest = self.held.split_off(whole);
        let mut out = std::mem::replace(&mut self.held, rest);
        for block in out.as_chunks_mut::<16>().0 {
            self.cipher.decrypt_block(block.into());
        }
        out
    }

    /// The last of it, without the padding.
    fn end(self) -> Result<Vec<u8>> {
        use aes::cipher::BlockCipherDecrypt;
        let Ok(mut last) = <[u8; 16]>::try_from(self.held.as_slice()) else { bail!("解密失败") };
        self.cipher.decrypt_block((&mut last).into());
        let pad = usize::from(last[15]);
        if !(1..=16).contains(&pad) || last[16 - pad..].iter().any(|&b| usize::from(b) != pad) {
            bail!("解密失败");
        }
        Ok(last[..16 - pad].to_vec())
    }
}

/// AES-128-ECB with PKCS7 padding, as the CDN takes what is sent, as it is read.
struct Sealing {
    cipher: aes::Aes128,
    /// Less than a block, not given on yet.
    held: Vec<u8>,
}

impl Sealing {
    fn new(key: &[u8; 16]) -> Sealing {
        use aes::cipher::KeyInit;
        Sealing { cipher: aes::Aes128::new(key.into()), held: vec![] }
    }

    /// How long `size` bytes are sealed.
    fn length(size: u64) -> u64 {
        (size / 16 + 1) * 16
    }

    /// What can be given on once `bytes` came too; all of it when they are the `last`.
    fn more(&mut self, bytes: &[u8], last: bool) -> Vec<u8> {
        use aes::cipher::BlockCipherEncrypt;
        self.held.extend_from_slice(bytes);
        if last {
            let pad = 16 - self.held.len() % 16;
            self.held.resize(self.held.len() + pad, pad as u8);
        }
        let rest = self.held.split_off(self.held.len() / 16 * 16);
        let mut out = std::mem::replace(&mut self.held, rest);
        for block in out.as_chunks_mut::<16>().0 {
            self.cipher.encrypt_block(block.into());
        }
        out
    }
}

/// A file or a video of a message, as openclaw-weixin finds it: one without its key cannot be read, and is not
/// fetched (`fetch_media` refuses an empty address).
fn attached(item: &Value, name: &str) -> Attached {
    let media = media_of(item).filter(|m| m.key.is_some());
    Attached {
        name: item["file_name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(name).to_string(),
        size: item["len"].as_str().and_then(|n| n.parse().ok()),
        media: media.unwrap_or(Media { at: String::new(), key: None }),
    }
}

/// A message iLink delivered. Its key is its `message_id` written out exactly (a 64-bit number),
/// else who sent it at which millisecond; its words are a text's, or a voice message's transcript.
pub(in crate::channels) fn incoming(v: &Value) -> Incoming {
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
        .filter_map(|it| media_of(&it["image_item"]))
        .take(janus_model::attachments::MAX_IMAGES)
        .collect();
    let files = items
        .iter()
        .filter_map(|it| match it["type"].as_i64() {
            Some(4) => Some(attached(&it["file_item"], "")),
            Some(5) => Some(attached(&it["video_item"], "video.mp4")),
            _ => None,
        })
        .collect();
    Incoming {
        key,
        // `message_type`: 1 for a person's message, 2 for a bot's.
        from: (v["message_type"].as_i64() == Some(1)).then_some(from),
        at: sent.unwrap_or_else(janus_base::util::now_ms),
        context: v["context_token"].as_str().unwrap_or_default().to_string(),
        text,
        // iLink does not say when a message was passed on.
        forwarded: None,
        pictures,
        files,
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

/// The MD5 of `file`, in hex: what the CDN checks it by.
async fn md5_of(file: &Giving<'_>) -> Result<String> {
    use md5::Digest;
    let mut from = file.open()?;
    let sum = tokio::task::spawn_blocking(move || -> std::io::Result<_> {
        let mut sum = md5::Md5::new();
        let mut piece = vec![0; 1 << 16];
        loop {
            match std::io::Read::read(&mut from, &mut piece)? {
                0 => return Ok(sum.finalize()),
                n => sum.update(&piece[..n]),
            }
        }
    });
    Ok(janus_base::util::hex(&sum.await??))
}

/// The HTTP client every call goes through, and where binding starts (`address_ok`).
// @project-doc docs/domains/20261206-steward_channels.md#wechat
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

    /// Fetch a picture or a file of a message into `into`, decrypted: only from Tencent's addresses
    /// (`media_ok`), no redirect followed. Errors say which step failed, never where from.
    pub async fn fetch_media(&self, m: &Media, into: &mut Taking<'_>) -> Result<(), Unfetched> {
        if !media_ok(&m.at, &self.start) {
            return Err(anyhow::anyhow!("地址不是微信的").into());
        }
        let sent = tokio::time::timeout(API_TIMEOUT, self.http.get(&m.at).send()).await.ok().context("下载超时")?;
        let res = sent.ok().filter(|r| r.status().is_success()).context("下载失败")?;
        let Some(key) = &m.key else { return into.pour(res, 0, |into, bytes| into.take(bytes)).await };
        let mut sealed = Unsealing::new(key);
        // Padded, it is up to a block longer.
        into.pour(res, 16, |into, bytes| into.take(&sealed.more(bytes))).await?;
        into.take(&sealed.end()?)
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
        let uin = u32::from_be_bytes(janus_base::util::random_bytes::<4>()?);
        let mut rb = Self::app_headers(self.http.post(self.url(base, path)?))
            .timeout(wait)
            .header("Content-Type", "application/json")
            .header("AuthorizationType", "ilink_bot_token")
            .header("X-WECHAT-UIN", base64::engine::general_purpose::STANDARD.encode(uin.to_string()));
        if let Some(t) = token {
            rb = rb.header("Authorization", format!("Bearer {t}"));
            body["base_info"] = json!({ "channel_version": channel_version(), "bot_agent": format!("Janus/{}", janus_base::config::version()) });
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
            messages: v["msgs"].as_array().map(|m| m.iter().map(incoming).collect()).unwrap_or_default(),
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
        self.send_item(base, token, to, context, client_id, json!({ "type": 1, "text_item": { "text": text } })).await
    }

    /// `send_text`, for a message that is `item`.
    async fn send_item(
        &self,
        base: &str,
        token: &str,
        to: &str,
        context: &str,
        client_id: &str,
        item: Value,
    ) -> Result<Option<i64>> {
        let body = json!({ "msg": {
            "from_user_id": "",
            "to_user_id": to,
            "client_id": client_id,
            "message_type": 2,
            "message_state": 2,
            "context_token": context,
            "item_list": [item],
        }});
        let v = self
            .post(base, "ilink/bot/sendmessage", Some(token), body, API_TIMEOUT)
            .await?
            .context("微信没有及时收下回答")?;
        Ok(error_of(&v))
    }

    /// Send `file` to `to` as `send_text` sends a text: put on the CDN sealed with a key of its own first, as
    /// openclaw-weixin's `src/cdn` does, and again on every try.
    pub async fn give(
        &self,
        base: &str,
        token: &str,
        to: &str,
        context: &str,
        client_id: &str,
        file: &Giving<'_>,
    ) -> Result<(), Unsent> {
        let failed = |e: anyhow::Error| Unsent::Failed(format!("{e:#}"));
        let answered = |error: Option<i64>| match error {
            None => Ok(()),
            Some(STALE_TOKEN) => Err(Unsent::Stale),
            Some(ret) => Err(Unsent::Refused(format!("ret {ret}"))),
        };
        let hex = janus_base::util::hex;
        let (picture, sealed) = (file.is_picture(), Sealing::length(file.size));
        let key = janus_base::util::random_bytes::<16>().map_err(failed)?;
        let name = hex(&janus_base::util::random_bytes::<16>().map_err(failed)?);
        let ask = json!({
            "filekey": name,
            "media_type": if picture { 1 } else { 3 },
            "to_user_id": to,
            "rawsize": file.size,
            "rawfilemd5": md5_of(file).await.map_err(failed)?,
            "filesize": sealed,
            "no_need_thumb": true,
            "aeskey": hex(&key),
        });
        let v = self
            .post(base, "ilink/bot/getuploadurl", Some(token), ask, API_TIMEOUT)
            .await
            .and_then(|v| v.context("微信没有及时给出上传地址"))
            .map_err(failed)?;
        answered(error_of(&v))?;
        let field = |k: &str| v[k].as_str().filter(|s| !s.is_empty());
        let at = match (field("upload_full_url"), field("upload_param")) {
            (Some(url), _) => url.to_string(),
            (None, Some(q)) => format!("{CDN}/upload?encrypted_query_param={}&filekey={name}", encoded(q)),
            (None, None) => return Err(failed(anyhow::anyhow!("微信没有给出上传地址"))),
        };
        if !media_ok(&at, &self.start) {
            return Err(Unsent::Refused("上传地址不是微信的".into()));
        }
        let mut sealing = Sealing::new(&key);
        let req = self.http.post(at).header("Content-Type", "application/octet-stream");
        let req = file.put(req, sealed, move |piece, last| sealing.more(piece, last)).map_err(failed)?;
        let said = file.sent(req).await.map_err(|e| failed(e.context("没传上去")))?;
        let http = || format!("微信返回 HTTP {}（上传）", said.status.as_u16());
        match said.status.as_u16() {
            200 => {}
            413 => return Err(Unsent::TooBig),
            400..=499 => return Err(Unsent::Refused(http())),
            _ => return Err(Unsent::Failed(http())),
        }
        let Some(param) = said.headers.get("x-encrypted-param").and_then(|h| h.to_str().ok()).filter(|p| !p.is_empty())
        else {
            return Err(failed(anyhow::anyhow!("微信收下了文件，但没有说怎么取")));
        };
        // The key as its hex, written in base64: as the plugin sends it.
        let key = base64::engine::general_purpose::STANDARD.encode(hex(&key));
        let media = json!({ "encrypt_query_param": param, "aes_key": key, "encrypt_type": 1 });
        let item = match picture {
            true => json!({ "type": 2, "image_item": { "media": media, "mid_size": sealed } }),
            false => {
                json!({ "type": 4, "file_item": { "media": media, "file_name": file.name, "len": file.size.to_string() } })
            }
        };
        answered(self.send_item(base, token, to, context, client_id, item).await.map_err(failed)?)
    }

    /// The ticket that lets `user` see "typing", if iLink gives one.
    pub async fn ticket(&self, base: &str, token: &str, user: &str, context: &str) -> Option<String> {
        let body = json!({ "ilink_user_id": user, "context_token": context });
        let v = self.post(base, "ilink/bot/getconfig", Some(token), body, LIGHT_TIMEOUT).await.ok()??;
        (v["ret"].as_i64().unwrap_or(0) == 0).then(|| v["typing_ticket"].as_str().map(str::to_string)).flatten()
    }

    /// Show `user` that the bot is typing (`on`), or stop showing it. Failures do not matter.
    pub async fn show_typing(&self, base: &str, token: &str, user: &str, ticket: &str, on: bool) {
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
        let m = incoming(
            &serde_json::from_str(
                r#"{"message_id": 18446744073709551615, "from_user_id": "u", "message_type": 1, "create_time_ms": 5,
                "context_token": "c", "item_list": [{"type": 3, "voice_item": {"text": "到家了"}}]}"#,
            )
            .unwrap(),
        );
        assert_eq!(m.key.as_deref(), Some("18446744073709551615"));
        assert_eq!(m.text.as_deref(), Some("到家了"));
        let pic = incoming(&json!({ "message_id": 1, "item_list": [{ "type": 2 }] }));
        assert_eq!(pic.text, None);
        // Without an id: who sent it when, or nothing at all to go by.
        let m = incoming(&json!({ "from_user_id": "u", "create_time_ms": 5 }));
        assert_eq!(m.key.as_deref(), Some("u@5"));
        assert_eq!(incoming(&json!({ "from_user_id": "u" })).key, None);
    }

    #[test]
    fn a_picture_is_found_with_its_key_written_any_of_the_ways_and_never_shown() {
        let key = *b"0123456789abcdef";
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let hex = janus_base::util::hex(&key);
        let of = |item: Value| media_of(&item);
        // `aeskey` (hex) first; else `media.aes_key`, base64 of the bytes or of their hex.
        let m = of(
            json!({ "aeskey": hex, "media": { "full_url": "https://a.qq.com/x?p=1", "aes_key": b64(b"fedcba9876543210") } }),
        );
        assert_eq!(m.as_ref().map(|m| (m.at.as_str(), m.key)), Some(("https://a.qq.com/x?p=1", Some(key))));
        assert_eq!(of(json!({ "media": { "full_url": "u", "aes_key": b64(&key) } })).unwrap().key, Some(key));
        assert_eq!(of(json!({ "media": { "full_url": "u", "aes_key": b64(hex.as_bytes()) } })).unwrap().key, Some(key));
        assert_eq!(of(json!({ "media": { "full_url": "u", "aes_key": b64(b"short") } })).unwrap().key, None);
        // No full address: the CDN's, with the encrypted query as it is named there.
        let m = of(json!({ "media": { "encrypt_query_param": "a b/c" } })).unwrap();
        assert_eq!(m.at, "https://novac2c.cdn.weixin.qq.com/c2c/download?encrypted_query_param=a%20b%2fc");
        assert!(of(json!({ "media": {} })).is_none(), "nothing to fetch");
        assert_eq!(format!("{m:?}"), "Media(..)", "where it is never shows");
        let m = incoming(
            &json!({ "item_list": [{ "type": 2, "image_item": { "media": { "full_url": "u" } } }, { "type": 2, "image_item": {} }] }),
        );
        assert_eq!((m.text, m.pictures.len()), (None, 1));
    }

    /// `data` unsealed, as it comes `step` bytes at a time.
    fn unsealed(data: &[u8], key: &[u8; 16], step: usize) -> Result<Vec<u8>> {
        let mut u = Unsealing::new(key);
        let mut out: Vec<u8> = data.chunks(step).flat_map(|c| u.more(c)).collect();
        out.extend(u.end()?);
        Ok(out)
    }

    /// However it is cut on the way, and whether or not its length is a whole number of blocks.
    #[test]
    fn what_comes_in_pieces_is_unsealed_whole() {
        use aes::cipher::{BlockCipherEncrypt, KeyInit};
        let key = *b"0123456789abcdef";
        for len in [0, 1, 15, 16, 17, 32, 1000] {
            let plain: Vec<u8> = (0..len).map(|i| i as u8).collect();
            let pad = 16 - len % 16;
            let mut sealed = [plain.clone(), vec![pad as u8; pad]].concat();
            for block in sealed.as_chunks_mut::<16>().0 {
                aes::Aes128::new((&key).into()).encrypt_block(block.into());
            }
            for step in [1, 7, 16, 33, 4096] {
                assert_eq!(unsealed(&sealed, &key, step).unwrap(), plain, "{len} in {step}s");
            }
        }
    }

    /// As `Unsealing` reads it, and as long as the CDN was told.
    #[test]
    fn what_goes_in_pieces_is_sealed_whole() {
        let key = *b"0123456789abcdef";
        for len in [0, 1, 15, 16, 17, 32, 1000] {
            let plain: Vec<u8> = (0..len).map(|i| i as u8).collect();
            for step in [1, 7, 16, 33, 4096] {
                let mut s = Sealing::new(&key);
                let mut sealed: Vec<u8> = plain.chunks(step).flat_map(|c| s.more(c, false)).collect();
                sealed.extend(s.more(&[], true));
                assert_eq!(sealed.len() as u64, Sealing::length(len));
                assert_eq!(unsealed(&sealed, &key, 64).unwrap(), plain, "{len} in {step}s");
            }
        }
    }

    #[test]
    fn a_file_is_listed_with_its_name_and_one_without_its_key_is_not_fetched() {
        let b64 = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let media = json!({ "full_url": "https://a.qq.com/x", "aes_key": b64(b"0123456789abcdef") });
        let m = incoming(&json!({ "item_list": [
            { "type": 4, "file_item": { "media": media, "file_name": "需求.pdf", "len": "1234" } },
            { "type": 5, "video_item": { "media": media } },
            { "type": 4, "file_item": { "media": { "full_url": "https://a.qq.com/y" }, "file_name": "b.txt" } },
        ] }));
        let of: Vec<_> = m.files.iter().map(|f| (f.name.as_str(), f.size, f.media.at.is_empty())).collect();
        assert_eq!(of, [("需求.pdf", Some(1234), false), ("video.mp4", None, false), ("b.txt", None, true)]);
    }

    #[test]
    fn pictures_come_only_from_tencent_and_decrypt_only_with_their_key() {
        let start = "https://ilinkai.weixin.qq.com";
        assert!(media_ok("https://novac2c.cdn.weixin.qq.com/c2c/download?encrypted_query_param=x", start));
        assert!(!media_ok("https://example.com/c2c/download?encrypted_query_param=x", start));
        assert!(!media_ok("http://novac2c.cdn.weixin.qq.com/c2c/download?x=1", start), "not over plain HTTP");
        assert!(!media_ok("https://u:p@novac2c.cdn.weixin.qq.com/x", start));
        assert!(!media_ok("http://127.0.0.1:9/x?y=1", start), "the loopback only for a stand-in");
        assert!(media_ok("http://127.0.0.1:9/x?y=1", "http://127.0.0.1:9"));

        use aes::cipher::{BlockCipherEncrypt, KeyInit};
        let key = *b"0123456789abcdef";
        let mut block = *b"hello\x0b\x0b\x0b\x0b\x0b\x0b\x0b\x0b\x0b\x0b\x0b";
        aes::Aes128::new((&key).into()).encrypt_block((&mut block).into());
        assert_eq!(unsealed(&block, &key, 16).unwrap(), b"hello");
        assert!(unsealed(&block, b"fedcba9876543210", 16).is_err(), "a wrong key leaves no good padding");
        assert!(unsealed(&block[..15], &key, 16).is_err() && unsealed(&[], &key, 16).is_err());
    }
}
