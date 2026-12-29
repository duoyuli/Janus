//! A URL server over HTTP: its address and saved headers, the errors it refuses with, its event
//! streams, and one modern request with its answer (`Web::ask`).

use super::era::RpcError;
use anyhow::{Context, Result, anyhow, bail};
use janus_base::lang::Lang;
use janus_base::text::clip;
use janus_base::tr;
use reqwest::header::{ACCEPT, CONTENT_TYPE, HeaderMap, HeaderName, HeaderValue};
use serde_json::Value;
use std::time::Duration;

/// How long reaching a URL server may take before a request gives up on it.
const CONNECT_WAIT: Duration = Duration::from_secs(15);

/// A URL server's address and the headers saved on it.
pub(super) struct Web {
    client: reqwest::Client,
    pub url: reqwest::Url,
    headers: HeaderMap,
    lang: Lang,
}

impl Web {
    pub fn new(url: &str, values: Vec<(String, String)>, lang: Lang) -> Result<Web> {
        let url =
            reqwest::Url::parse(url).with_context(|| tr!(lang, "地址不对：{url}", "This is not an address: {url}"))?;
        if !matches!(url.scheme(), "http" | "https") {
            bail!(tr!(lang, "只支持 http 和 https 地址：{url}", "Only http and https addresses work: {url}"));
        }
        let mut headers = HeaderMap::new();
        for (k, v) in values {
            let name = HeaderName::from_bytes(k.as_bytes())
                .with_context(|| tr!(lang, "header 名不对：{k}", "This is not a header’s name: {k}"))?;
            let mut value = HeaderValue::from_str(&v)
                .with_context(|| tr!(lang, "header {k} 的值不对", "The value of header {k} does not work"))?;
            value.set_sensitive(true);
            headers.insert(name, value);
        }
        let client = reqwest::Client::builder().connect_timeout(CONNECT_WAIT).build()?;
        Ok(Web { client, url, headers, lang })
    }

    /// The server's answer to a GET for its event stream.
    pub async fn listen(&self) -> Result<reqwest::Response> {
        self.sent(self.client.get(self.url.clone()).headers(self.headers.clone()).header(ACCEPT, "text/event-stream"))
            .await
    }

    /// Its answer to `msg` posted to `to`, with `own` headers over the saved ones; a refusal is an
    /// error (`Refused`).
    pub async fn post(&self, to: &reqwest::Url, own: HeaderMap, msg: &Value) -> Result<reqwest::Response> {
        let mut headers = self.headers.clone();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json, text/event-stream"));
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.extend(own);
        self.sent(self.client.post(to.clone()).headers(headers).body(serde_json::to_vec(msg)?)).await
    }

    /// End the session named by `own` on the server, not waiting for it.
    pub fn end_session(&self, own: HeaderMap) {
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let end = self.client.delete(self.url.clone()).headers(self.headers.clone()).headers(own);
            rt.spawn(async move {
                let _ = end.send().await;
            });
        }
    }

    async fn sent(&self, req: reqwest::RequestBuilder) -> Result<reqwest::Response> {
        let resp = req.send().await.map_err(|e| {
            let said = if e.is_connect() {
                self.lang.pick("连不上服务器", "Could not reach the server")
            } else {
                cut_off(self.lang)
            };
            anyhow::Error::new(e).context(said)
        })?;
        let status = resp.status();
        if status.is_success() {
            return Ok(resp);
        }
        let challenge =
            resp.headers().get(reqwest::header::WWW_AUTHENTICATE).and_then(|v| v.to_str().ok()).map(str::to_string);
        let body = resp.text().await.unwrap_or_default();
        let error = serde_json::from_str::<Value>(&body).ok().and_then(|v| RpcError::of(&v, self.lang));
        Err(Refused { status: status.as_u16(), challenge, body: clip(body.trim(), 200), error, lang: self.lang }.into())
    }

    /// The whole body of `resp`, an answer that is not a stream.
    pub async fn body(&self, resp: reqwest::Response) -> Result<Vec<u8>> {
        Ok(resp.bytes().await.context(cut_off(self.lang))?.into())
    }

    /// One modern request and its reply, on a response of its own. Dropping this before it is done
    /// closes that response, which is how MCP cancels the request on the server.
    pub async fn ask(&self, own: HeaderMap, msg: &Value) -> Result<Value> {
        let resp = self.post(&self.url, own, msg).await?;
        if !is_stream(&resp) {
            let reply: Value = serde_json::from_slice(&self.body(resp).await?)
                .map_err(|_| Unlike(tr!(self.lang, "服务器的回应不是 JSON", "The server’s answer is not JSON")))?;
            // The only answer there is: one whose id is wrong is this request's all the same.
            return if reply.is_object() { Ok(reply) } else { Err(self.unlike().into()) };
        }
        let mut events = Events::new(resp);
        while let Some(e) = events.next().await.context(cut_off(self.lang))? {
            let Ok(msg_in) = serde_json::from_str::<Value>(&e.data) else { continue };
            let answers = msg_in["id"] == msg["id"] || msg_in["id"].is_null() && msg_in.get("error").is_some();
            if msg_in.get("method").is_none() && answers {
                return Ok(msg_in);
            }
        }
        Err(anyhow!(cut_off(self.lang)))
    }

    pub fn unlike(&self) -> Unlike {
        Unlike(tr!(self.lang, "看不懂服务器的回应", "The server’s answer makes no sense to Janus"))
    }
}

/// What is said of a request that was sent and whose connection ended before its answer was all
/// there, wherever that happened: the server may have done what was asked, so it is not made again.
pub(super) fn cut_off(lang: Lang) -> &'static str {
    lang.pick(
        "连接断了，没有收到服务器的回应，它可能已经执行了请求",
        "The connection dropped without an answer; the server may have done what was asked",
    )
}

/// Whether the answer comes as an event stream.
pub(super) fn is_stream(resp: &reqwest::Response) -> bool {
    resp.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.starts_with("text/event-stream"))
}

/// An answer that is none of those the way of speaking MCP it was asked in has.
#[derive(Debug)]
pub(crate) struct Unlike(pub String);

impl std::fmt::Display for Unlike {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unlike {}

/// A server that answered with an HTTP error: its status, what it asked for when it wants a login
/// (`WWW-Authenticate`, on a 401 or 403), the MCP error it carries if it does, and the start of
/// its body. A connector tells a login that is due from a server that is down by it
/// (`steward::connectors`).
#[derive(Debug)]
pub struct Refused {
    pub status: u16,
    pub challenge: Option<String>,
    pub(crate) error: Option<RpcError>,
    pub(crate) body: String,
    pub(crate) lang: Lang,
}

impl Refused {
    /// Whether it says the request was wrong for this server, not that a login is due or that it
    /// is down or busy.
    pub(super) fn of_the_request(&self) -> bool {
        (400..500).contains(&self.status) && !matches!(self.status, 401 | 403 | 407 | 408 | 429)
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let said = self.error.as_ref().map_or(self.body.as_str(), |e| e.message.as_str()).trim();
        f.write_str(&tr!(self.lang, "服务器返回 HTTP {}", "The server answered HTTP {}", self.status))?;
        match said {
            "" => Ok(()),
            _ => f.write_str(&tr!(self.lang, "：{said}", ": {said}")),
        }
    }
}

impl std::error::Error for Refused {}

/// One server-sent event.
#[derive(Debug, PartialEq)]
pub(super) struct Event {
    pub event: String,
    pub data: String,
}

/// The events of a response body, as they arrive.
pub(super) struct Events {
    resp: reqwest::Response,
    buf: Vec<u8>,
}

impl Events {
    pub fn new(resp: reqwest::Response) -> Events {
        Events { resp, buf: vec![] }
    }

    pub async fn next(&mut self) -> Result<Option<Event>> {
        let (mut event, mut data) = (String::new(), Vec::<String>::new());
        loop {
            while let Some(end) = self.buf.iter().position(|b| *b == b'\n') {
                let raw: Vec<u8> = self.buf.drain(..=end).collect();
                if let Some(e) = event_line(&String::from_utf8_lossy(&raw), &mut event, &mut data) {
                    return Ok(Some(e));
                }
            }
            match self.resp.chunk().await? {
                Some(chunk) => self.buf.extend_from_slice(&chunk),
                None => return Ok(None),
            }
        }
    }
}

/// Take one line of an event stream; a blank line ends the event, if it carried data.
fn event_line(raw: &str, event: &mut String, data: &mut Vec<String>) -> Option<Event> {
    let line = raw.trim_end_matches(['\n', '\r']);
    if line.is_empty() {
        let done = (!data.is_empty()).then(|| Event {
            event: if event.is_empty() { "message".into() } else { event.clone() },
            data: data.join("\n"),
        });
        event.clear();
        data.clear();
        return done;
    }
    if line.starts_with(':') {
        return None;
    }
    let (field, value) = line.split_once(':').map(|(f, v)| (f, v.strip_prefix(' ').unwrap_or(v))).unwrap_or((line, ""));
    match field {
        "event" => *event = value.to_string(),
        "data" => data.push(value.to_string()),
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Events end at a blank line; comments and unknown fields are skipped, data lines join, and a
    /// line may end in CRLF.
    #[test]
    fn event_streams_split_into_events() {
        let (mut event, mut data) = (String::new(), vec![]);
        let mut out = vec![];
        for line in [
            ": hi\n",
            "event: endpoint\r\n",
            "data: /messages?s=1\n",
            "\n",
            "id: 7\n",
            "data: {\"a\":\n",
            "data: 1}\n",
            "\n",
            "\n",
        ] {
            out.extend(event_line(line, &mut event, &mut data));
        }
        assert_eq!(
            out,
            [
                Event { event: "endpoint".into(), data: "/messages?s=1".into() },
                Event { event: "message".into(), data: "{\"a\":\n1}".into() },
            ]
        );
    }
}
