//! Feishu's long connection: a WebSocket started from here, over which the platform hands the app's
//! events. The address is asked for with the app's id and secret, each time anew; frames
//! (`frame`) carry an event, whole or in parts, and an event is handed again until it is answered.
//! As `WSClient` of `@larksuiteoapi/node-sdk` 1.77.0 and `ws` of `oapi-sdk-go` 3.17.0 do it, but for
//! two things: an event is answered only once it is kept (`Socket::answered`), and the connection
//! counts as gone when a ping brings nothing back.

use super::api::{App, Trouble};
use super::frame::{CONTROL, DATA, Frame};
use anyhow::{Context, Result, bail};
use reqwest::header::{CONNECTION, UPGRADE};
use reqwest::{StatusCode, Url};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;
use tokio::time::{Instant, timeout, timeout_at};
use tokio_stream::StreamExt;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};

const OPEN_TIMEOUT: Duration = Duration::from_secs(20);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a ping may go without anything coming back.
const PONG_WITHIN: Duration = if cfg!(test) { Duration::from_secs(2) } else { Duration::from_secs(30) };
/// How often it is looked whether the computer slept.
const LOOK_EVERY: Duration = Duration::from_secs(15);
/// The largest frame, and the largest event put together from parts: a message's words are 150 KB at most.
const EVENT_MAX: usize = 4 << 20;
/// An event's parts: how many, how long they wait for the rest, and how many events may wait.
const PARTS_MAX: usize = 128;
const PARTS_WAIT: Duration = Duration::from_secs(10);
const PARTIAL_MAX: usize = 16;

/// The platform's codes for an app that may not connect: refused, and not signed in.
const MAY_NOT: [i64; 2] = [403, 514];
/// It may, but too many connections are open.
const TOO_MANY: i64 = 1000040350;

/// How the platform wants the connection kept, which it says with the address and in each pong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pace {
    ping: Duration,
    /// How long between two tries to connect, and up to how long before the first, at random: all
    /// that were cut off at once do not come back at once. How many tries it allows
    /// (`ReconnectCount`) is not kept: the person's steward goes on trying as long as it is connected.
    pub retry: Duration,
    pub spread: Duration,
}

impl Default for Pace {
    /// The SDKs' own, until the platform says.
    fn default() -> Pace {
        let secs = Duration::from_secs;
        Pace { ping: secs(120), retry: secs(120), spread: secs(30) }
    }
}

impl Pace {
    /// As `v` (a `ClientConfig`) says, within bounds; what it does not say stays.
    fn told(self, v: &Value) -> Pace {
        let secs = |k: &str, min: u64, max: u64, was: Duration| {
            v[k].as_u64().map_or(was, |n| Duration::from_secs(n.clamp(min, max)))
        };
        Pace {
            ping: secs("PingInterval", if cfg!(test) { 1 } else { 10 }, 600, self.ping),
            retry: secs("ReconnectInterval", 1, 600, self.retry),
            spread: secs("ReconnectNonce", 0, 120, self.spread),
        }
    }
}

/// The clocks as last looked at: one that runs through sleep and one that does not.
pub(super) struct Awake((i64, std::time::Instant));

impl Awake {
    pub(super) fn now() -> Awake {
        Awake((janus_base::util::now_ms(), std::time::Instant::now()))
    }

    /// Whether the computer slept since this was last asked.
    pub(super) fn slept(&mut self) -> bool {
        let was = std::mem::replace(self, Awake::now());
        janus_kernel::when::slept(was.0, self.0)
    }
}

/// An event the platform handed, to be answered with what came with it.
pub(super) struct Event {
    frame: Frame,
    came: Instant,
    pub payload: Vec<u8>,
}

/// What listening to the connection came to.
pub(super) enum Heard {
    Event(Event),
    /// Nothing until the time was up.
    Nothing,
    /// The connection is gone, and why; whether because the computer slept.
    Gone {
        why: String,
        slept: bool,
    },
}

/// The long connection, open.
pub(super) struct Socket {
    ws: WebSocketStream<reqwest::Upgraded>,
    service: i32,
    pub pace: Pace,
    ping_at: Instant,
    /// When a ping was sent that nothing came after yet, and has to by then.
    back_by: Option<Instant>,
    awake: Awake,
    parts: Parts,
}

impl super::Feishu {
    /// Where the long connection of `app` is opened this time, and how the platform wants it kept.
    pub(super) async fn endpoint(&self, app: &App) -> Result<(Url, Pace), Trouble> {
        let site = self.api.places.site(&app.base).ok_or(Trouble::Away("接口地址不是飞书或 Lark 的".into()))?;
        let body = json!({ "AppID": app.id, "AppSecret": app.secret });
        let asked = self.api.sign_in(&app.base, "/callback/ws/endpoint", &body, "取长连接地址").await;
        let v = match asked {
            Ok(v) => v,
            Err(Trouble::Refused(c)) if MAY_NOT.contains(&c) => return Err(Trouble::Off(c)),
            // Which code says here that the app is gone or its secret is another is written nowhere: a new
            // token, asked for with the same two, is refused with one that is.
            Err(Trouble::Refused(c)) => {
                self.api.new_token(app).await?;
                return Err(Trouble::Away(refused(c)));
            }
            Err(t) => return Err(t),
        };
        let pace = Pace::default().told(&v["data"]["ClientConfig"]);
        let url = self.api.places.socket(site, v["data"]["URL"].as_str().unwrap_or_default());
        Ok((url.ok_or(Trouble::Away("给的长连接地址不是飞书或 Lark 的，不连接".into()))?, pace))
    }

    /// Open the long connection at `url`, which `endpoint` gave with `pace`.
    pub(super) async fn connect(&self, url: Url, pace: Pace) -> Result<Socket, Trouble> {
        match timeout(OPEN_TIMEOUT, self.open(url)).await {
            Ok(Ok((ws, service))) => Ok(Socket {
                ws,
                service,
                pace,
                // The first right away, as the SDKs.
                ping_at: Instant::now(),
                back_by: None,
                awake: Awake::now(),
                parts: Parts::default(),
            }),
            Ok(Err(t)) => Err(t),
            Err(_) => Err(Trouble::Away("长连接没有及时连上".into())),
        }
    }

    /// Open the WebSocket at `url`: the HTTP request goes the way every other does
    /// (TLS, the system's proxy, no redirect), and what it is upgraded to is the WebSocket.
    async fn open(&self, url: Url) -> Result<(WebSocketStream<reqwest::Upgraded>, i32), Trouble> {
        let away = |why: &str| Trouble::Away(why.to_string());
        let service = url.query_pairs().find(|(k, _)| k == "service_id").and_then(|(_, v)| v.parse().ok());
        let key = generate_key();
        let res = self
            .api
            .upgrades()
            .get(url)
            .header(CONNECTION, "Upgrade")
            .header(UPGRADE, "websocket")
            .header("Sec-WebSocket-Version", "13")
            .header("Sec-WebSocket-Key", &key)
            .send()
            .await
            .map_err(|_| {
                self.api.unreached();
                away("连不上长连接")
            })?;
        let said = |k: &str| res.headers().get(k).and_then(|v| v.to_str().ok());
        if res.status() != StatusCode::SWITCHING_PROTOCOLS {
            let number = |k: &str| said(k).and_then(|v| v.parse::<i64>().ok()).filter(|n| *n != 0);
            let code = number("Handshake-Status").unwrap_or(i64::from(res.status().as_u16()));
            let why = number("Handshake-Autherrcode");
            // Not signed in for a reason given is the ticket or the count of connections, as the SDKs
            // have it: a new ticket may do.
            return Err(match code {
                403 => Trouble::Off(code),
                _ => Trouble::Away(refused(why.unwrap_or(code))),
            });
        }
        if said("Sec-WebSocket-Accept") != Some(derive_accept_key(key.as_bytes()).as_str()) {
            return Err(away("长连接的握手不对"));
        }
        let stream = res.upgrade().await.map_err(|_| away("长连接的握手不对"))?;
        let limits = WebSocketConfig::default().max_message_size(Some(EVENT_MAX)).max_frame_size(Some(EVENT_MAX));
        Ok((WebSocketStream::from_raw_socket(stream, Role::Client, Some(limits)).await, service.unwrap_or(0)))
    }
}

fn refused(code: i64) -> String {
    if code == TOO_MANY {
        "这个应用的长连接太多了".into()
    } else {
        format!("长连接没有连上，错误码 {code}")
    }
}

impl Socket {
    /// The next event, waited for until `until`; pings go out meanwhile.
    pub(super) async fn next(&mut self, until: Instant) -> Heard {
        let gone = |why: &str| Heard::Gone { why: why.into(), slept: false };
        loop {
            let now = Instant::now();
            if self.awake.slept() {
                return Heard::Gone { why: "电脑睡眠过".into(), slept: true };
            }
            if self.back_by.is_some_and(|by| by <= now) {
                return gone("对方没有回应");
            }
            if self.ping_at <= now {
                let ping = Frame {
                    service: self.service,
                    method: CONTROL,
                    headers: vec![("type".into(), "ping".into())],
                    ..Frame::default()
                };
                if self.write(&ping).await.is_err() {
                    return gone("发不出心跳");
                }
                self.ping_at = now + self.pace.ping;
                self.back_by.get_or_insert(now + PONG_WITHIN);
            }
            if until <= now {
                return Heard::Nothing;
            }
            let wake = [Some(until), Some(self.ping_at), self.back_by, Some(now + LOOK_EVERY)];
            let wake = wake.into_iter().flatten().min().unwrap_or(until);
            let bytes = match timeout_at(wake, self.ws.next()).await {
                Err(_) => continue,
                Ok(Some(Ok(Message::Binary(b)))) => b,
                Ok(Some(Ok(Message::Close(_))) | None) => return gone("对方关闭了连接"),
                Ok(Some(Ok(_))) => {
                    self.back_by = None;
                    continue;
                }
                Ok(Some(Err(_))) => return gone("连接断开"),
            };
            self.back_by = None;
            match Frame::decode(&bytes) {
                Ok(f) => {
                    if let Some(e) = self.take(f) {
                        return Heard::Event(e);
                    }
                }
                // Nothing says what it was: it is not answered, and the next is read.
                Err(e) => super::log(format!("收到一个坏的帧，跳过：{e:#}")),
            }
        }
    }

    /// What frame `f` completes, if anything.
    fn take(&mut self, f: Frame) -> Option<Event> {
        match f.method {
            CONTROL => {
                if f.header("type") == "pong"
                    && let Ok(v) = serde_json::from_slice::<Value>(&f.payload)
                {
                    self.pace = self.pace.told(&v);
                    self.ping_at = self.ping_at.min(Instant::now() + self.pace.ping);
                }
                None
            }
            DATA if f.header("type") == "event" => match self.parts.join(f) {
                Ok(e) => e,
                Err(e) => {
                    super::log(format!("收到一段不对的事件，跳过：{e:#}"));
                    None
                }
            },
            _ => None,
        }
    }

    /// Tell the platform `e` is taken: it does not hand it again.
    pub(super) async fn answered(&mut self, e: Event) -> Result<()> {
        let mut f = e.frame;
        f.headers.push(("biz_rt".into(), e.came.elapsed().as_millis().to_string()));
        f.payload = json!({ "code": 200 }).to_string().into_bytes();
        self.write(&f).await
    }

    async fn write(&mut self, f: &Frame) -> Result<()> {
        use futures_util::SinkExt;
        timeout(WRITE_TIMEOUT, self.ws.send(Message::Binary(f.encode().into()))).await?.context("长连接写不进去")
    }

    /// Say goodbye, so the platform hands what comes next to no connection that is gone.
    pub(super) async fn close(mut self) {
        use tokio_tungstenite::tungstenite::protocol::{CloseFrame, frame::coding::CloseCode};
        let bye = CloseFrame { code: CloseCode::Normal, reason: Utf8Bytes::default() };
        let _ = timeout(Duration::from_secs(2), self.ws.close(Some(bye))).await;
    }
}

/// Events that came in parts, until the last one does.
#[derive(Default)]
struct Parts(HashMap<String, Partial>);

struct Partial {
    since: Instant,
    parts: Vec<Option<Vec<u8>>>,
}

impl Parts {
    /// The event `f` is, or completes. Each part names the event (`message_id`), how many there are
    /// (`sum`) and which it is (`seq`).
    fn join(&mut self, mut f: Frame) -> Result<Option<Event>> {
        let now = Instant::now();
        let payload = std::mem::take(&mut f.payload);
        let number = |k: &str| f.header(k).parse::<usize>().unwrap_or(0);
        let (sum, seq, id) = (number("sum"), number("seq"), f.header("message_id").to_string());
        if sum <= 1 {
            return Ok(Some(Event { frame: f, came: now, payload }));
        }
        if sum > PARTS_MAX || seq >= sum || id.is_empty() {
            bail!("第 {seq} 段，共 {sum} 段");
        }
        self.0.retain(|_, p| now - p.since < PARTS_WAIT);
        if self.0.len() >= PARTIAL_MAX && !self.0.contains_key(&id) {
            bail!("没收齐的事件太多");
        }
        let p = self.0.entry(id.clone()).or_insert_with(|| Partial { since: now, parts: vec![None; sum] });
        let whole: usize = p.parts.iter().flatten().map(Vec::len).sum();
        if p.parts.len() != sum || whole + payload.len() > EVENT_MAX {
            self.0.remove(&id);
            bail!("各段对不上，或者太长");
        }
        p.parts[seq] = Some(payload);
        if p.parts.iter().any(Option::is_none) {
            return Ok(None);
        }
        let whole = self.0.remove(&id).map(|p| p.parts.into_iter().flatten().flatten().collect());
        Ok(whole.map(|payload| Event { frame: f, came: now, payload }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: &str, sum: usize, seq: usize, payload: &str) -> Frame {
        let headers = [("type", "event"), ("message_id", id), ("sum", &sum.to_string()), ("seq", &seq.to_string())];
        Frame {
            method: DATA,
            headers: headers.map(|(k, v)| (k.to_string(), v.to_string())).to_vec(),
            payload: payload.into(),
            ..Frame::default()
        }
    }

    #[tokio::test]
    async fn an_event_in_parts_is_put_together_in_any_order() {
        let mut p = Parts::default();
        let whole = |r: Result<Option<Event>>| r.unwrap().map(|e| String::from_utf8(e.payload).unwrap());
        assert_eq!(whole(p.join(part("one", 1, 0, "整个"))).as_deref(), Some("整个"));
        assert!(whole(p.join(part("a", 3, 2, "3"))).is_none());
        assert!(whole(p.join(part("a", 3, 0, "1"))).is_none());
        assert!(whole(p.join(part("a", 3, 0, "1"))).is_none(), "one handed twice is one");
        assert_eq!(whole(p.join(part("a", 3, 1, "2"))).as_deref(), Some("123"));
        assert!(p.0.is_empty());
        for bad in [part("b", 2, 2, "x"), part("b", PARTS_MAX + 1, 0, "x"), part("", 2, 0, "x")] {
            assert!(p.join(bad).is_err());
        }
        assert!(p.join(part("c", 2, 0, "x")).unwrap().is_none());
        assert!(p.join(part("c", 3, 1, "x")).is_err(), "the parts do not agree");
        let half = "x".repeat(EVENT_MAX / 2 + 1);
        assert!(p.join(part("d", 2, 0, &half)).unwrap().is_none());
        assert!(p.join(part("d", 2, 1, &half)).is_err(), "too long together");
        for n in 0..PARTIAL_MAX {
            assert!(p.join(part(&format!("e{n}"), 2, 0, "x")).unwrap().is_none());
        }
        assert!(p.join(part("one more", 2, 0, "x")).is_err(), "what never ends does not pile up");
    }

    #[test]
    fn the_platforms_pace_is_kept_within_bounds() {
        let p = Pace::default().told(&json!({ "PingInterval": 90, "ReconnectInterval": 0, "ReconnectNonce": 9999 }));
        assert_eq!((p.ping.as_secs(), p.retry.as_secs(), p.spread.as_secs()), (90, 1, 120));
        assert_eq!(Pace::default().told(&Value::Null), Pace::default());
        assert_eq!(Pace::default().told(&json!({ "PingInterval": "x" })), Pace::default());
    }
}
