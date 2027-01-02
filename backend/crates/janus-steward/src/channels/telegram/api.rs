//! Telegram's Bot API (<https://core.telegram.org/bots/api>, as of 9.4), over HTTPS and JSON, with long polls
//! started from here. What to watch for (the two kinds of 409, `retry_after`, text sent again plain when its
//! HTML is refused) follows OpenClaw's Telegram channel (MIT), at its commit dfb3c3df.
//!
//! The bot's token is part of every address. So no address ever goes into an error: errors drop it
//! (`without_url`), what they say is looked over for the token once more (`hidden`), and nothing here logs
//! a request.

use crate::channels::{Giving, Taking, Unfetched};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Telegram's own address, the only one talked to but for a stand-in on the loopback (`JANUS_TELEGRAM_URL`).
pub const TELEGRAM: &str = "https://api.telegram.org";
/// How long a call waits for its answer, beyond the long poll it asks for.
const ANSWER: Duration = Duration::from_secs(15);
/// How long is waited when Telegram says to wait and not how long.
const WAIT: Duration = Duration::from_secs(5);

/// Why Telegram did not do what was asked.
#[derive(Debug)]
pub enum Fault {
    /// The token is none of a bot's (any more).
    Token,
    /// Somebody else receives for the bot: another program, or a webhook is set.
    Taken { webhook: bool },
    /// Only after this long.
    Wait(Duration),
    /// It does not do it, whenever it is asked.
    Refused(String),
    /// A file larger than it takes of a bot.
    TooBig,
    /// It could not be reached, or answered something else.
    Failed(String),
}

impl Fault {
    /// What the log says of it.
    pub fn why(&self) -> String {
        match self {
            Fault::Token => "令牌无效".into(),
            Fault::Taken { webhook: true } => "设了 webhook".into(),
            Fault::Taken { webhook: false } => "别的程序也在收".into(),
            Fault::Wait(d) => format!("要等 {} 秒", d.as_secs()),
            Fault::TooBig => "文件太大".into(),
            Fault::Refused(why) | Fault::Failed(why) => why.clone(),
        }
    }
}

/// `text` without `token`, whole or its secret half: the part before the colon is the bot's public number.
fn hidden(text: &str, token: &str) -> String {
    let secret = token.split_once(':').map_or(token, |(_, s)| s);
    if secret.is_empty() { text.to_string() } else { text.replace(secret, "…") }
}

/// Whether `token` looks like one of @BotFather's: the bot's number, a colon, then its secret.
pub fn is_token(token: &str) -> bool {
    token.split_once(':').is_some_and(|(id, secret)| {
        !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_digit())
            && secret.len() >= 30
            && secret.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

pub struct Api {
    /// Made again after it could not reach Telegram: what proxy the system uses is read as it is made.
    http: Mutex<reqwest::Client>,
    start: String,
    /// The last call did not get through: the next poll does not wait, so it is seen at once that it does.
    down: AtomicBool,
}

fn client(start: &str) -> Result<reqwest::Client> {
    let http = reqwest::Client::builder()
        .min_tls_version(reqwest::tls::Version::TLS_1_2)
        .redirect(reqwest::redirect::Policy::none());
    // A stand-in on this computer is behind no proxy.
    let http = if start == TELEGRAM { http } else { http.no_proxy() };
    Ok(http.build()?)
}

impl Api {
    /// Telegram at `start`: its own address, or this computer's.
    pub fn new(start: &str) -> Result<Api> {
        let start = start.trim_end_matches('/');
        let local = |u: reqwest::Url| {
            u.scheme() == "http" && u.host_str().is_some_and(|h| matches!(h, "127.0.0.1" | "localhost" | "[::1]"))
        };
        if start != TELEGRAM && !reqwest::Url::parse(start).is_ok_and(local) {
            bail!("Telegram 的地址只能是 {TELEGRAM}，或者这台电脑上的替身");
        }
        Ok(Api { http: Mutex::new(client(start)?), start: start.to_string(), down: AtomicBool::new(false) })
    }

    /// Where it is talked to.
    pub fn start(&self) -> &str {
        &self.start
    }

    fn http(&self) -> reqwest::Client {
        self.http.lock().unwrap().clone()
    }

    /// It could not be reached: the next call goes by what proxy the system has then.
    fn unreached(&self) {
        self.down.store(true, Ordering::SeqCst);
        if let Ok(new) = client(&self.start) {
            *self.http.lock().unwrap() = new;
        }
    }

    /// Ask `method` of the bot with `token`, and its `result`; `wait` is how long Telegram may take on purpose.
    pub async fn call(&self, token: &str, method: &str, body: &Value, wait: Duration) -> Result<Value, Fault> {
        let asked = self
            .http()
            .post(format!("{}/bot{token}/{method}", self.start))
            .timeout(wait + ANSWER)
            .header("Content-Type", "application/json")
            .body(body.to_string());
        let failed = |e: reqwest::Error| {
            self.unreached();
            let e = anyhow::Error::new(e.without_url()).context(format!("连不上 Telegram（{method}）"));
            Fault::Failed(hidden(&format!("{e:#}"), token))
        };
        let res = asked.send().await.map_err(failed)?;
        let status = res.status();
        let bytes = res.bytes().await.map_err(failed)?;
        self.read(token, method, status.as_u16(), &bytes)
    }

    /// What Telegram answered `method` with: its `result`, or why not.
    fn read(&self, token: &str, method: &str, status: u16, bytes: &[u8]) -> Result<Value, Fault> {
        self.down.store(false, Ordering::SeqCst);
        // What is not Telegram's answer (a hotel's sign-in page) says nothing of the token.
        let Some(v) = serde_json::from_slice::<Value>(bytes).ok().filter(|v| v["ok"].is_boolean()) else {
            self.down.store(true, Ordering::SeqCst);
            return Err(Fault::Failed(format!("Telegram 返回 HTTP {status}（{method}）")));
        };
        if v["ok"] == true {
            return Ok(v["result"].clone());
        }
        let said = hidden(v["description"].as_str().unwrap_or_default(), token);
        Err(match v["error_code"].as_i64().unwrap_or(status.into()) {
            401 | 404 => Fault::Token,
            409 => Fault::Taken { webhook: said.contains("webhook") },
            429 => {
                let long = v["parameters"]["retry_after"].as_u64().map_or(WAIT, Duration::from_secs);
                Fault::Wait(long.max(Duration::from_secs(1)))
            }
            413 => Fault::TooBig,
            code @ 400..=499 => Fault::Refused(format!("{code} {said}")),
            code => Fault::Failed(format!("Telegram 返回 {code} {said}（{method}）")),
        })
    }

    /// Send `file` to the chat `to` as a document: what it is stays as it is, a picture's size too.
    pub async fn give(&self, token: &str, to: &str, file: &Giving<'_>) -> Result<(), Fault> {
        const METHOD: &str = "sendDocument";
        let failed = |e: anyhow::Error| Fault::Failed(hidden(&format!("没传上去：{e:#}"), token));
        let asked = self.http().post(format!("{}/bot{token}/{METHOD}", self.start));
        // A picture or a video is sent as the file it is, not made into another.
        let fields = [("chat_id", to), ("disable_content_type_detection", "true")];
        let asked = file.put_in_form(asked, &fields, "document").map_err(failed)?;
        let said = file.sent(asked).await.map_err(|e| {
            self.unreached();
            failed(e)
        })?;
        // What stands before Telegram's API says so in its own words.
        if said.status == reqwest::StatusCode::PAYLOAD_TOO_LARGE {
            return Err(Fault::TooBig);
        }
        self.read(token, METHOD, said.status.as_u16(), &said.body).map(drop)
    }

    /// What was sent to the bot, or pressed, since `cursor` (the number of the next, empty for what is there),
    /// waited for up to `wait`.
    pub async fn updates(&self, token: &str, cursor: &str, wait: Duration) -> Result<Vec<Value>, Fault> {
        let wait = if self.down.load(Ordering::SeqCst) { Duration::ZERO } else { wait };
        let mut ask = json!({ "timeout": wait.as_secs(), "allowed_updates": ["message", "callback_query"] });
        if let Ok(next) = cursor.parse::<i64>() {
            ask["offset"] = json!(next);
        }
        let got = self.call(token, "getUpdates", &ask, wait).await?;
        Ok(got.as_array().cloned().unwrap_or_default())
    }

    /// Fetch what Telegram calls `file_id` into `into`. Errors say which step failed, never where from.
    pub async fn fetch(&self, token: &str, file_id: &str, into: &mut Taking<'_>) -> Result<(), Unfetched> {
        let file = self.call(token, "getFile", &json!({ "file_id": file_id }), Duration::ZERO).await;
        let file = file.map_err(|f| match f {
            Fault::Refused(why) if why.contains("too big") => Unfetched::TooBig,
            f => anyhow::anyhow!("取不到文件的地址（{}）", f.why()).into(),
        })?;
        let path = file["file_path"].as_str().filter(|p| !p.is_empty() && !p.contains("..") && !p.contains(['?', '#']));
        let path = path.context("取不到文件的地址")?;
        let asked = self.http().get(format!("{}/file/bot{token}/{path}", self.start)).send();
        let sent = tokio::time::timeout(ANSWER, asked).await.ok().context("下载超时")?;
        let res = sent.ok().filter(|r| r.status().is_success()).context("下载失败")?;
        into.pour(res, 0, |into, bytes| into.take(bytes)).await
    }
}

/// The number after those of `updates`; none when there are none.
pub fn after(updates: &[Value]) -> Option<String> {
    updates.iter().filter_map(|u| u["update_id"].as_i64()).max().map(|id| (id + 1).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_telegram_or_this_computer_is_talked_to() {
        assert!(Api::new("https://api.telegram.org/").is_ok());
        assert!(Api::new("http://127.0.0.1:8080").is_ok());
        for bad in [
            "http://api.telegram.org",
            "https://api.telegram.org.evil.test",
            "https://evil.test",
            "http://evil.test",
            "http://127.0.0.1.evil.test",
            "https://api.telegram.org@evil.test",
            "",
        ] {
            assert!(Api::new(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_token_is_told_from_what_is_not_one_and_taken_out_of_words() {
        let token = "123456789:AAEabcdefghijklmnopqrstuvwxyz012345";
        assert!(is_token(token));
        for bad in [
            "",
            "123456789",
            "abc:AAEabcdefghijklmnopqrstuvwxyz012345",
            "1:short",
            "1:AAEabcdefghijklmnop/qrstuvwxyz012345",
        ] {
            assert!(!is_token(bad), "{bad}");
        }
        let said = hidden(&format!("error for url (https://api.telegram.org/bot{token}/getMe)"), token);
        assert!(!said.contains("AAEabc"), "{said}");
    }

    /// The token is in the address of every request: none of what goes wrong says it.
    #[tokio::test]
    async fn no_failure_says_the_token() {
        let token = "123456789:AAEabcdefghijklmnopqrstuvwxyz012345";
        let clean = |said: String| assert!(!said.contains("AAEabc") && !said.contains("/bot"), "{said}");
        // Nothing listens there; then something that is not Telegram, sending on to a web page.
        let gone = Api::new("http://127.0.0.1:9").unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let elsewhere = axum::Router::new().fallback(|uri: axum::http::Uri| async move {
            (axum::http::StatusCode::FOUND, [("location", "http://127.0.0.1:9/")], format!("<a>{uri}</a>"))
        });
        tokio::spawn(async move { axum::serve(listener, elsewhere).await.unwrap() });
        for api in [gone, Api::new(&url).unwrap()] {
            let f = api.call(token, "getMe", &json!({}), Duration::ZERO).await.unwrap_err();
            assert!(matches!(f, Fault::Failed(_)), "nothing of it says the token is bad: {f:?}");
            clean(format!("{f:?} {}", f.why()));
            clean(format!("{:?}", api.updates(token, "", Duration::ZERO).await.unwrap_err()));
            let (mut to, still) = (vec![], || true);
            let fetched = api.fetch(token, "f", &mut Taking::new(&mut to, 9, &still)).await;
            clean(format!("{:?}", fetched.unwrap_err()));
        }
    }
}
