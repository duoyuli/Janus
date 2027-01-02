//! The steward over Feishu, against a stand-in on the loopback (`StandIn`): the platform's API over HTTP
//! and its long connection over a WebSocket of its own. Binding by a scanned code or an app filled in,
//! only the person who did heard and only alone with the bot, each message answered and each button done
//! once however often it is handed, the connection lost and opened again, limits, an app turned off, and
//! what an outsider could send.

use crate::Steward;
use crate::channels::feishu::Feishu;
use crate::channels::feishu::frame::{CONTROL, DATA, Frame};
use crate::channels::{Channel, ConnectAsk, Creds, Polled};
use crate::store::StewardDb;
use crate::store::channels::{ChannelKind, ChannelLink, ChannelsDb, Delivery, Lapse, Lapsed};
use crate::store::wiki::WikiDb;
use crate::testkit::{steward_with, typed};
use axum::body::Bytes;
use axum::extract::{OriginalUri, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use janus_base::lang::Lang;
use janus_base::testkit::until;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_stream::StreamExt;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response as Shaken};

const SECRET: &str = "app-secret-never-shown";
const TICKET: &str = "ticket-never-shown";
pub(super) const ME: &str = "ou_me";

/// What the stand-in answers and what it was asked.
#[derive(Default)]
pub(super) struct Script {
    /// The page a begun registration gives; the stand-in's own when none.
    page: Option<String>,
    /// The next answers to a poll of the registration, each with the HTTP status it comes with; pending when none.
    registers: VecDeque<Value>,
    /// Each registration request: where, and its form.
    registered: Vec<(String, String)>,
    /// How many tokens were given: each names its number.
    tokens: u32,
    /// What asking for a token or for the long connection's address is refused with, until taken away.
    token_error: Option<i64>,
    endpoint_error: Option<i64>,
    endpoints: u32,
    /// The address of the long connection given instead of the stand-in's own.
    elsewhere: Option<String>,
    /// How the platform wants the connection kept (`ClientConfig`).
    config: Value,
    /// The next answers to a message sent; taken when none.
    sends: VecDeque<(u16, Value, Option<u64>)>,
    /// Every try to send, with the token it came with.
    tried: Vec<(Value, String)>,
    /// Each message taken.
    sent: Vec<Value>,
    /// Each message changed: its id, and the card put in place of it.
    edited: Vec<(String, Value)>,
    /// What changing one is refused with next.
    edits: VecDeque<i64>,
    /// Reactions put and taken off, and how long putting one takes.
    reactions: Vec<String>,
    reaction_delay: u64,
    /// What a picture or a file is, or the code it is refused with.
    pub(super) picture: Vec<u8>,
    pub(super) no_file: Option<i64>,
    pub(super) fetched: Vec<String>,
    /// Each file put on the platform: where, its fields, what it is called and what it is.
    pub(super) put: Vec<Put>,
    /// The codes the next files put there are refused with, each with where.
    pub(super) puts: VecDeque<(&'static str, i64)>,
    /// Refuse the next openings of the WebSocket with this status, and what is said with it.
    handshakes: VecDeque<(u16, i64)>,
    /// How many WebSockets were opened, and how many are open.
    opened: u32,
    open: u32,
    /// What is pushed down the one open now.
    push: Option<mpsc::UnboundedSender<Message>>,
    pings: u32,
    /// Pings answered, which none is while `mute`.
    pongs: u32,
    mute: bool,
    /// The events answered, by the id each came under, with what was said.
    acks: Vec<(String, Value)>,
    socket: String,
}

/// A file put on the platform.
pub(super) struct Put {
    pub path: String,
    pub fields: Vec<(String, String)>,
    pub name: String,
    pub content: Vec<u8>,
}

pub(super) type Shared = Arc<Mutex<Script>>;

/// The platform's API, every path of it.
async fn api(State(s): State<Shared>, m: Method, uri: OriginalUri, h: HeaderMap, body: Bytes) -> Response {
    let path = uri.path().to_string();
    let text = String::from_utf8_lossy(&body).to_string();
    let v: Value = serde_json::from_slice(&body).unwrap_or_default();
    let (lark, rest) = path.strip_prefix("/lark").map_or((false, path.as_str()), |p| (true, p));
    if m == Method::POST && rest.ends_with("/reactions") {
        let delay = s.lock().unwrap().reaction_delay;
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
    let mut s = s.lock().unwrap();
    let auth = h.get("authorization").map(|a| a.to_str().unwrap().to_string()).unwrap_or_default();
    let ok = |data: Value| axum::Json(json!({ "code": 0, "msg": "ok", "data": data })).into_response();
    let no = |code: i64| {
        (StatusCode::BAD_REQUEST, axum::Json(json!({ "code": code, "msg": format!("no: {SECRET}") }))).into_response()
    };
    if rest == "/oauth/v1/app/registration" {
        s.registered.push((if lark { "lark" } else { "feishu" }.into(), text.clone()));
        if text.contains("action=begin") {
            let page = s.page.clone().unwrap_or_else(|| "http://127.0.0.1:1/page/launcher?user_code=UC".into());
            return axum::Json(
                json!({ "device_code": "dev-1", "verification_uri_complete": page, "interval": 0, "expires_in": 600 }),
            )
            .into_response();
        }
        let next = s.registers.pop_front().unwrap_or(json!({ "error": "authorization_pending" }));
        let status = if next["error"].is_string() { StatusCode::BAD_REQUEST } else { StatusCode::OK };
        return (status, axum::Json(next)).into_response();
    }
    if rest == "/open-apis/auth/v3/tenant_access_token/internal" {
        if let Some(code) = s.token_error {
            return no(code);
        }
        if v["app_secret"] != SECRET {
            return no(10014);
        }
        s.tokens += 1;
        return axum::Json(
            json!({ "code": 0, "tenant_access_token": format!("t-never-shown-{}", s.tokens), "expire": 7200 }),
        )
        .into_response();
    }
    if rest == "/callback/ws/endpoint" {
        s.endpoints += 1;
        if let Some(code) = s.endpoint_error {
            return axum::Json(json!({ "code": code, "msg": SECRET })).into_response();
        }
        let url = s.elsewhere.clone().unwrap_or(format!("{}?device_id=d&service_id=7&ticket={TICKET}", s.socket));
        return ok(json!({ "URL": url, "ClientConfig": s.config }));
    }
    if auth != format!("Bearer t-never-shown-{}", s.tokens) {
        return no(99991663);
    }
    if rest == "/open-apis/im/v1/files" || rest == "/open-apis/im/v1/images" {
        if let Some((_, code)) = s.puts.pop_front_if(|(at, _)| rest.ends_with(*at)) {
            return no(code);
        }
        let form = crate::testkit::form_of(&h, &body);
        let (mut files, fields): (Vec<_>, Vec<_>) = form.into_iter().partition(|f| f.file.is_some());
        let file = files.pop().unwrap();
        assert_eq!(file.name, if rest.ends_with("/files") { "file" } else { "image" });
        s.put.push(Put {
            path: rest.into(),
            fields: fields.iter().map(|f| (f.name.clone(), f.text())).collect(),
            name: file.file.unwrap(),
            content: file.content,
        });
        let key = format!("key_{}", s.put.len());
        return ok(if rest.ends_with("/files") { json!({ "file_key": key }) } else { json!({ "image_key": key }) });
    }
    if rest == "/open-apis/im/v1/messages" {
        assert_eq!(uri.query(), Some("receive_id_type=open_id"));
        s.tried.push((v.clone(), auth));
        if let Some((status, answer, reset)) = s.sends.pop_front() {
            let mut r = (StatusCode::from_u16(status).unwrap(), axum::Json(answer)).into_response();
            if let Some(n) = reset {
                r.headers_mut().insert("x-ogw-ratelimit-reset", n.into());
            }
            return r;
        }
        s.sent.push(v);
        let id = format!("om_sent_{}", s.sent.len());
        return ok(json!({ "message_id": id }));
    }
    if rest == "/open-apis/bot/v3/info" {
        return axum::Json(json!({ "code": 0, "bot": { "app_name": "我的管家", "activate_status": 2 } }))
            .into_response();
    }
    if m == Method::PATCH {
        if let Some(code) = s.edits.pop_front() {
            return no(code);
        }
        let card = serde_json::from_str(v["content"].as_str().unwrap()).unwrap();
        s.edited.push((rest.rsplit('/').next().unwrap().into(), card));
        return ok(json!({}));
    }
    if rest.contains("/reactions") {
        s.reactions.push(format!("{m} {rest}"));
        return ok(json!({ "reaction_id": "re_1" }));
    }
    if rest.contains("/resources/") {
        s.fetched.push(format!("{rest}?{}", uri.query().unwrap_or_default()));
        let refused = s.no_file.or(s.picture.is_empty().then_some(234003));
        return refused.map_or_else(|| s.picture.clone().into_response(), no);
    }
    StatusCode::NOT_FOUND.into_response()
}

/// One long connection, from the handshake on.
async fn socket(s: Shared, stream: TcpStream) {
    let refuse = s.lock().unwrap().handshakes.pop_front();
    let check = |req: &Request, res: Shaken| {
        assert!(req.uri().query().unwrap_or_default().contains(TICKET));
        match refuse {
            None => Ok(res),
            Some((status, why)) => {
                let mut r = ErrorResponse::new(None);
                *r.status_mut() = tokio_tungstenite::tungstenite::http::StatusCode::from_u16(status).unwrap();
                r.headers_mut().insert("Handshake-Status", status.into());
                r.headers_mut().insert("Handshake-Autherrcode", why.into());
                Err(r)
            }
        }
    };
    let Ok(mut ws) = tokio_tungstenite::accept_hdr_async(stream, check).await else { return };
    let (tx, mut rx) = mpsc::unbounded_channel();
    {
        let mut s = s.lock().unwrap();
        (s.push, s.opened, s.open) = (Some(tx), s.opened + 1, s.open + 1);
    }
    use futures_util::SinkExt;
    loop {
        tokio::select! {
            out = rx.recv() => match out {
                Some(m) if !matches!(m, Message::Close(None)) => ws.send(m).await.unwrap(),
                // Cut off, without a goodbye.
                _ => break,
            },
            got = ws.next() => {
                let Some(Ok(Message::Binary(b))) = got else { break };
                let f = Frame::decode(&b).unwrap();
                let back = {
                    let mut s = s.lock().unwrap();
                    assert_eq!(f.service, 7);
                    if f.method == CONTROL {
                        assert_eq!(f.header("type"), "ping");
                        s.pings += 1;
                        s.pongs += u32::from(!s.mute);
                        (!s.mute).then(|| Frame { headers: vec![("type".into(), "pong".into())], ..f })
                    } else {
                        assert!(!f.header("biz_rt").is_empty());
                        s.acks.push((f.header("message_id").into(), serde_json::from_slice(&f.payload).unwrap()));
                        None
                    }
                };
                if let Some(f) = back {
                    ws.send(Message::Binary(f.encode().into())).await.unwrap();
                }
            }
        }
    }
    s.lock().unwrap().open -= 1;
}

pub(super) async fn stand_in() -> (String, Shared) {
    let s: Shared = Default::default();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    {
        let mut s = s.lock().unwrap();
        s.socket = format!("ws://{}/ws/v2", listener.local_addr().unwrap());
        // Back at once: how long it waits is the platform's to say.
        s.config = json!({ "PingInterval": 60, "ReconnectInterval": 1, "ReconnectNonce": 0 });
    }
    let sockets = s.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(socket(sockets.clone(), stream));
        }
    });
    let router =
        axum::Router::new().fallback(api).layer(axum::extract::DefaultBodyLimit::disable()).with_state(s.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (url, s)
}

pub(super) fn ready(name: &str, url: &str) -> Arc<Steward> {
    let home = janus_base::testkit::scratch::dir(&format!("feishu-{name}")).join("home");
    let url = url.to_string();
    let app = steward_with(&home, |c| c.steward.feishu_url = url);
    crate::testkit::stand_in_sidecar(&app);
    crate::testkit::set_up(&app, json!({}));
    app
}

/// Started again over the same home, once `app` stopped.
pub(super) fn again(app: &Steward, url: &str) -> Arc<Steward> {
    let old = app.state.channels.of(ChannelKind::Feishu).receiving.lock().unwrap().take().unwrap();
    old.stop_receiving();
    old.answer.abort();
    let again = steward_with(app.k.cfg.layout.home(), |c| c.steward.feishu_url = url.to_string());
    crate::testkit::stand_in_sidecar(&again);
    again
}

pub(super) fn feishu(app: &Steward) -> Value {
    let view = app.steward_view(Lang::Zh, None).unwrap();
    view["channels"]["rows"].as_array().unwrap().iter().find(|r| r["id"] == "feishu").unwrap().clone()
}

fn link(app: &Steward) -> Option<ChannelLink> {
    app.k.db.channel_link(ChannelKind::Feishu).unwrap()
}

fn made(person: Value) -> Value {
    json!({ "client_id": "cli_a", "client_secret": SECRET, "user_info": person })
}

/// Bind by scanning as `ME`, straight through to the long connection open; what the bot said hello with is
/// taken off `sent`.
pub(super) async fn connected(app: &Arc<Steward>, s: &Shared) {
    let open = s.lock().unwrap().opened;
    s.lock().unwrap().registers.push_back(made(json!({ "open_id": ME, "tenant_brand": "feishu" })));
    app.channel_connect(ChannelKind::Feishu, ConnectAsk::default()).unwrap();
    until("connected", || feishu(app)["state"] == "connected").await;
    until("listening", || s.lock().unwrap().opened > open).await;
    let mut s = s.lock().unwrap();
    assert_eq!(s.sent.len(), 1, "it said hello");
    s.sent.clear();
    s.tried.clear();
}

pub(super) fn event(id: &str, from: &str, text: &str) -> Value {
    json!({
        "schema": "2.0",
        "header": { "event_id": format!("ev-{id}"), "event_type": "im.message.receive_v1", "app_id": "cli_a" },
        "event": {
            "sender": { "sender_id": { "open_id": from }, "sender_type": "user" },
            "message": {
                "message_id": id, "create_time": janus_base::util::now_ms().to_string(), "chat_id": "oc_1",
                "chat_type": "p2p", "message_type": "text", "content": json!({ "text": text }).to_string(),
            },
        },
    })
}

fn frame(id: &str, sum: usize, seq: usize, payload: &[u8]) -> Message {
    let headers = [("type", "event"), ("message_id", id), ("sum", &sum.to_string()), ("seq", &seq.to_string())];
    let headers = headers.map(|(k, v)| (k.to_string(), v.to_string())).to_vec();
    let f = Frame {
        seq_id: 9,
        log_id: 8,
        service: 7,
        method: DATA,
        headers,
        payload: payload.to_vec(),
        ..Frame::default()
    };
    Message::Binary(f.encode().into())
}

/// Hand `v` over the connection open now, under `id`.
pub(super) fn hand(s: &Shared, id: &str, v: &Value) {
    push(s, frame(id, 1, 0, v.to_string().as_bytes()));
}

fn push(s: &Shared, m: Message) {
    s.lock().unwrap().push.as_ref().expect("a connection").send(m).unwrap();
}

fn acked(s: &Shared, id: &str) -> usize {
    s.lock().unwrap().acks.iter().filter(|(i, v)| i == id && *v == json!({ "code": 200 })).count()
}

pub(super) fn sent(s: &Shared) -> usize {
    s.lock().unwrap().sent.len()
}

/// Message `n` sent: its kind and its content.
pub(super) fn as_sent(s: &Script, n: usize) -> (String, Value) {
    let m = &s.sent[n];
    (m["msg_type"].as_str().unwrap().into(), serde_json::from_str(m["content"].as_str().unwrap()).unwrap())
}

/// The words of message `n` sent, and its kind.
pub(super) fn words(s: &Shared, n: usize) -> (String, String) {
    let m = s.lock().unwrap().sent[n].clone();
    let content: Value = serde_json::from_str(m["content"].as_str().unwrap()).unwrap();
    let text = match m["msg_type"].as_str().unwrap() {
        "post" => content["zh_cn"]["content"][0][0]["text"].clone(),
        _ => content["text"].clone(),
    };
    (m["msg_type"].as_str().unwrap().into(), text.as_str().unwrap().into())
}

fn messages(app: &Steward) -> Vec<String> {
    app.k.db.messages(0).unwrap().into_iter().map(|m| m.text).collect()
}

#[tokio::test]
async fn scanning_makes_an_app_that_hears_only_who_scanned_and_its_secret_stays_a_secret() {
    let (url, s) = stand_in().await;
    let app = ready("bind", &url);
    let before = feishu(&app);
    assert_eq!((before["state"].as_str(), before["name"].as_str()), (Some("off"), Some("飞书")));
    let intro = before["intro"].to_string();
    assert!(intro.contains("飞书的服务器") && intro.contains("管理员也可能看得到"), "said before connecting: {intro}");
    app.channel_connect(ChannelKind::Feishu, ConnectAsk::default()).unwrap();
    until("the code", || feishu(&app)["binding"]["step"] == "scan").await;
    let qr = feishu(&app)["binding"]["qr"].as_str().unwrap().to_string();
    assert!(qr.starts_with("http://127.0.0.1:1/page/launcher?user_code=UC&from=sdk&"), "{qr}");
    assert!(qr.contains("&createOnly=true") && qr.contains("&addons="), "{qr}");
    assert!(!qr.contains("dev-1"), "what is polled with is not in the code");
    until("polled", || s.lock().unwrap().registered.len() > 2).await;
    s.lock().unwrap().registers.push_back(made(json!({ "open_id": ME, "tenant_brand": "feishu" })));
    until("connected", || feishu(&app)["state"] == "connected").await;
    until("listening", || s.lock().unwrap().opened == 1).await;
    until("a ping at once", || s.lock().unwrap().pings == 1).await;
    {
        let s = s.lock().unwrap();
        assert!(s.registered[0].1.contains("request_user_info=open_id") && s.registered[0].1.contains("PersonalAgent"));
        assert!(s.registered[1].1.contains("action=poll") && s.registered[1].1.contains("device_code=dev-1"));
        assert_eq!((s.sent[0]["receive_id"].as_str(), s.sent[0]["msg_type"].as_str()), (Some(ME), Some("text")));
        assert!(s.sent[0]["content"].as_str().unwrap().contains("管家连上了"));
    }
    let link = link(&app).unwrap();
    assert_eq!((link.user_id.as_str(), link.bot_id.as_str(), link.base_url.as_str()), (ME, "cli_a", url.as_str()));
    let file = app.k.cfg.layout.steward_channel("feishu");
    assert!(janus_base::testkit::system::is_owner_only(&file));
    assert!(std::fs::read_to_string(&file).unwrap().contains(SECRET));
    let shown = format!("{}{link:?}", app.steward_view(Lang::Zh, None).unwrap());
    for hidden in [SECRET, TICKET, "t-never-shown"] {
        assert!(!shown.contains(hidden), "{hidden}");
    }
    let rows: Vec<String> = {
        let conn = app.k.db.conn();
        let mut q = conn.prepare("SELECT * FROM steward_channels").unwrap();
        let n = q.column_count();
        let row = |r: &rusqlite::Row<'_>| {
            (0..n).map(|i| r.get_ref(i).map(|v| format!("{v:?}"))).collect::<Result<String, _>>()
        };
        q.query_map([], row).unwrap().collect::<Result<_, _>>().unwrap()
    };
    assert!(!rows.concat().contains(SECRET) && rows.len() == 1);
    assert!(app.channel_connect(ChannelKind::Feishu, ConnectAsk::default()).is_err(), "one connection at a time");
}

#[tokio::test]
async fn someone_on_lark_is_answered_by_lark_alone() {
    let (url, s) = stand_in().await;
    let app = ready("lark", &url);
    s.lock().unwrap().registers.extend([
        json!({ "user_info": { "tenant_brand": "lark" } }),
        made(json!({ "open_id": ME, "tenant_brand": "lark" })),
    ]);
    app.channel_connect(ChannelKind::Feishu, ConnectAsk::default()).unwrap();
    until("connected", || feishu(&app)["state"] == "connected").await;
    let asked: Vec<String> = s.lock().unwrap().registered.iter().map(|(site, _)| site.clone()).collect();
    assert_eq!(asked, ["feishu", "feishu", "lark"], "asked there once it is known");
    assert_eq!(link(&app).unwrap().base_url, format!("{url}/lark"));
}

#[tokio::test]
async fn a_binding_that_cannot_be_trusted_or_is_declined_keeps_nothing() {
    let (url, s) = stand_in().await;
    let app = ready("declined", &url);
    for (answer, says) in [
        (json!({ "error": "access_denied" }), "没有同意"),
        (json!({ "error": "expired_token" }), "过期"),
        (json!({ "error": "invalid_client", "error_description": SECRET }), "没连上"),
    ] {
        s.lock().unwrap().registers.push_back(answer);
        app.channel_connect(ChannelKind::Feishu, ConnectAsk::default()).unwrap();
        until(says, || feishu(&app)["problem"].is_object()).await;
        let problem = feishu(&app)["problem"].to_string();
        assert!(problem.contains(says) && !problem.contains(SECRET), "{problem}");
        assert!(link(&app).is_none() && !app.k.cfg.layout.steward_channel("feishu").exists());
    }
    // A page elsewhere is not shown to scan.
    s.lock().unwrap().page = Some("https://evil.test/page?user_code=UC".into());
    app.channel_connect(ChannelKind::Feishu, ConnectAsk::default()).unwrap();
    until("refused", || feishu(&app)["problem"].is_object()).await;
    assert!(!feishu(&app).to_string().contains("evil.test"));
}

#[tokio::test]
async fn only_the_person_who_scanned_alone_with_the_bot_is_answered() {
    let (url, s) = stand_in().await;
    let app = ready("answer", &url);
    connected(&app, &s).await;
    let mut group = event("om_group", ME, "call add_follow_up {\"text\":\"群里的\"}");
    group["event"]["message"]["chat_type"] = json!("group");
    let mut bot = event("om_bot", ME, "机器人说的");
    bot["event"]["sender"]["sender_type"] = json!("bot");
    let mut other = event("om_app", ME, "别的应用的");
    other["header"]["app_id"] = json!("cli_b");
    let mut left = event("om_left", ME, "不是消息");
    left["header"]["event_type"] = json!("im.chat.member.bot.added_v1");
    for (id, v) in [
        ("e1", event("om_stranger", "ou_other", "call add_follow_up {\"text\":\"陌生人的\"}")),
        ("e2", group),
        ("e3", bot),
        ("e4", other),
        ("e5", left),
    ] {
        hand(&s, id, &v);
        until("told it arrived", || acked(&s, id) == 1).await;
    }
    let go = app.k.cfg.layout.home().join("go");
    let slow = format!("wait {}", go.display());
    hand(&s, "e6", &event("om_6", ME, &slow));
    until("at work", || s.lock().unwrap().reactions.len() == 1).await;
    assert_eq!(acked(&s, "e6"), 1, "told at once, not when it is answered");
    std::fs::write(&go, "").unwrap();
    until("answered", || sent(&s) == 1).await;
    assert_eq!(words(&s, 0), ("post".into(), "收到".into()));
    assert_eq!(s.lock().unwrap().sent[0]["receive_id"], ME);
    assert_eq!(messages(&app), [slow.as_str(), "收到"], "nobody else's words reach the steward");
    assert!(app.k.db.follow_ups(0).unwrap().is_empty(), "nor wake it");
    until("no longer at work", || s.lock().unwrap().reactions.len() == 2).await;
    let on = "/open-apis/im/v1/messages/om_6/reactions";
    assert_eq!(s.lock().unwrap().reactions, [format!("POST {on}"), format!("DELETE {on}/re_1")]);
    until("noted", || app.steward_view(Lang::Zh, None).unwrap()["messages"][1]["delivery"].is_object()).await;
    let shown = app.steward_view(Lang::Zh, None).unwrap()["messages"].clone();
    assert_eq!(
        (shown[0]["viaLabel"].as_str(), shown[1]["delivery"]["text"].as_str()),
        (Some("飞书"), Some("已发回飞书"))
    );
}

/// Answered before the platform put the reaction: it is taken off all the same.
#[tokio::test]
async fn a_reaction_put_late_does_not_stay() {
    let (url, s) = stand_in().await;
    let app = ready("late-reaction", &url);
    connected(&app, &s).await;
    s.lock().unwrap().reaction_delay = 1500;
    hand(&s, "e1", &event("om_1", ME, "在吗"));
    until("answered", || sent(&s) == 1).await;
    assert!(s.lock().unwrap().reactions.is_empty(), "not put yet");
    until("put and taken off", || s.lock().unwrap().reactions.len() == 2).await;
    assert!(s.lock().unwrap().reactions[1].starts_with("DELETE "));
}

#[tokio::test]
async fn a_message_handed_again_is_answered_once_over_a_restart_too() {
    let (url, s) = stand_in().await;
    let app = ready("replay", &url);
    connected(&app, &s).await;
    hand(&s, "e1", &event("om_1", ME, "第一句"));
    until("answered", || sent(&s) == 1).await;
    hand(&s, "e1b", &event("om_1", ME, "第一句"));
    until("told again", || acked(&s, "e1b") == 1).await;
    let id = app.k.db.messages(0).unwrap()[0].id.clone();
    until("recorded as sent", || app.k.db.outbox(&id).unwrap().map(|o| o.outcome) == Some(Delivery::Sent)).await;
    let opened = s.lock().unwrap().opened;
    let next = again(&app, &url);
    next.channels_resume().unwrap();
    until("open again", || s.lock().unwrap().opened > opened).await;
    hand(&s, "e1c", &event("om_1", ME, "第一句"));
    hand(&s, "e2", &event("om_2", ME, "第二句"));
    until("the next is answered", || sent(&s) == 2).await;
    assert_eq!((acked(&s, "e1c"), acked(&s, "e2")), (1, 1));
    assert_eq!(messages(&next), ["第一句", "收到", "第二句", "收到"]);
}

/// The platform is told a message arrived only once it is kept: the wait after says so by starting from its
/// cursor. One that could not be kept comes again.
#[tokio::test]
async fn a_message_is_acknowledged_only_once_it_is_kept() {
    let (url, s) = stand_in().await;
    let channel = Feishu::new(&url).unwrap();
    let c = creds(&url);
    let wait = Duration::from_millis(300);
    assert!(
        matches!(channel.poll(&c, "", wait).await, Polled::Batch(b) if b.messages.is_empty() && b.cursor.is_empty())
    );
    until("open", || s.lock().unwrap().push.is_some()).await;
    hand(&s, "e1", &event("om_1", ME, "记住"));
    let Polled::Batch(first) = channel.poll(&c, "", wait).await else { panic!("a message") };
    let Polled::Batch(second) = channel.poll(&c, "", wait).await else { panic!("it again") };
    assert_eq!((first.messages[0].key.as_deref(), &first.cursor), (Some("om_1"), &second.cursor));
    assert_eq!(acked(&s, "e1"), 0, "not kept, so not told");
    assert!(matches!(channel.poll(&c, &first.cursor, wait).await, Polled::Nothing));
    until("told", || acked(&s, "e1") == 1).await;
}

fn creds(url: &str) -> Creds {
    let link = ChannelLink {
        channel: ChannelKind::Feishu,
        id: "ch1".into(),
        bot_id: "cli_a".into(),
        bot_name: String::new(),
        user_id: ME.into(),
        user_name: String::new(),
        base_url: url.into(),
        protocol: String::new(),
        consented_at: 1,
        connected_at: 1,
        cursor: String::new(),
        last_in: None,
        lapse: None,
    };
    Creds { link, token: SECRET.into() }
}

#[tokio::test]
async fn a_lost_connection_is_opened_again_and_nothing_is_missed() {
    let (url, s) = stand_in().await;
    let app = ready("reconnect", &url);
    connected(&app, &s).await;
    push(&s, Message::Close(None));
    until("open again", || s.lock().unwrap().opened == 2).await;
    hand(&s, "e1", &event("om_1", ME, "断过以后"));
    until("answered", || sent(&s) == 1).await;
    assert_eq!(s.lock().unwrap().endpoints, 2, "with an address asked for anew");

    // A connection that brings nothing back to a ping is gone, though nobody closed it.
    {
        let mut s = s.lock().unwrap();
        s.mute = true;
        s.config["PingInterval"] = json!(1);
        s.push.as_ref().unwrap().send(Message::Close(None)).unwrap();
    }
    until("the quiet one is given up", || s.lock().unwrap().opened >= 4).await;
    // The one open now may answer yet, or be given up too: either way a ping is answered next.
    let pongs = {
        let mut s = s.lock().unwrap();
        s.mute = false;
        s.pongs
    };
    until("one that answers", || s.lock().unwrap().pongs > pongs).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    hand(&s, "e2", &event("om_2", ME, "还在吗"));
    until("answered", || sent(&s) == 2).await;
    assert_eq!(feishu(&app)["state"], "connected");
}

/// How long it waits before it comes back is the platform's to say.
#[tokio::test]
async fn it_comes_back_no_sooner_than_the_platform_asks() {
    let (url, s) = stand_in().await;
    let app = ready("pace", &url);
    s.lock().unwrap().config["ReconnectNonce"] = json!(120);
    connected(&app, &s).await;
    push(&s, Message::Close(None));
    until("closed", || s.lock().unwrap().open == 0).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    // At random within two minutes: one in six hundred is sooner than this.
    assert_eq!(s.lock().unwrap().endpoints, 1);
}

#[tokio::test]
async fn broken_frames_and_events_stop_nothing() {
    let (url, s) = stand_in().await;
    let app = ready("broken", &url);
    connected(&app, &s).await;
    for bytes in [&b"\xff\xff\xff"[..], b"", b"\x42\xff\xff\xff\xff\x0f", &[0u8; 300]] {
        push(&s, Message::Binary(bytes.to_vec().into()));
    }
    push(&s, Message::Text("not a frame".into()));
    push(&s, frame("bad-seq", 2, 7, b"{}"));
    for (id, payload) in
        [("j1", &b"{not json"[..]), ("j2", b"[]"), ("j3", b"{\"header\":{},\"event\":null}"), ("j4", b"")]
    {
        push(&s, frame(id, 1, 0, payload));
        until("told, so it does not come again", || acked(&s, id) == 1).await;
    }
    let whole = event("om_1", ME, "分两段来的").to_string();
    let (a, b) = whole.as_bytes().split_at(200);
    push(&s, frame("two", 2, 1, b));
    push(&s, frame("two", 2, 0, a));
    until("answered", || sent(&s) == 1).await;
    assert_eq!(messages(&app)[0], "分两段来的");
    assert_eq!(s.lock().unwrap().opened, 1, "over the same connection");

    // A frame longer than any event costs the connection, not the steward.
    push(&s, Message::Binary(vec![0; (4 << 20) + 1].into()));
    until("open again", || s.lock().unwrap().opened == 2).await;
    hand(&s, "e2", &event("om_2", ME, "还在"));
    until("answered", || sent(&s) == 2).await;
}

#[tokio::test]
async fn an_address_of_someone_elses_is_not_connected_to() {
    let (url, s) = stand_in().await;
    for elsewhere in ["wss://evil.test/ws?service_id=7", "ws://10.0.0.1/ws", "https://127.0.0.1/ws", ""] {
        s.lock().unwrap().elsewhere = Some(elsewhere.into());
        let channel = Feishu::new(&url).unwrap();
        let Polled::Failed(why) = channel.poll(&creds(&url), "", Duration::from_secs(1)).await else {
            panic!("connected")
        };
        assert!(why.contains("不是飞书或 Lark 的") && !why.contains("evil"), "{why}");
    }
    // Nor is an API kept with the connection that is not one of theirs.
    let mut c = creds("http://127.0.0.1:1");
    c.link.base_url = "http://127.0.0.1:1".into();
    let channel = Feishu::new(&url).unwrap();
    assert!(matches!(channel.poll(&c, "", Duration::from_secs(1)).await, Polled::Failed(_)));
    assert_eq!(s.lock().unwrap().opened, 0);
}

/// The next answers to a send, and then how it ends.
#[tokio::test]
async fn a_limit_is_waited_out_and_markdown_it_cannot_show_goes_as_words() {
    let (url, s) = stand_in().await;
    let app = ready("limits", &url);
    connected(&app, &s).await;
    s.lock().unwrap().sends.push_back((400, json!({ "code": 99991400 }), Some(1)));
    let began = std::time::Instant::now();
    hand(&s, "e1", &event("om_1", ME, "answer **好**"));
    until("answered", || sent(&s) == 1).await;
    assert!(began.elapsed() >= Duration::from_secs(1), "as long as it asked for");
    {
        let s = s.lock().unwrap();
        assert_eq!(s.tried.len(), 2);
        assert_eq!(s.tried[0].0["uuid"], s.tried[1].0["uuid"], "under one name, so it goes once");
        assert!(s.tried[0].0["uuid"].as_str().unwrap().len() <= 48, "the platform takes 50 characters");
    }
    assert_eq!(words(&s, 0), ("post".into(), "**好**".into()));

    s.lock().unwrap().sends.push_back((400, json!({ "code": 230099 }), None));
    hand(&s, "e2", &event("om_2", ME, "answer **粗**"));
    until("as words", || sent(&s) == 2).await;
    assert_eq!(words(&s, 1), ("text".into(), "**粗**".into()));

    // Still on its way from the try before, and the limits of sending: again later, not given up.
    for (i, code) in [230049, 11232, 11233, 11247].into_iter().enumerate() {
        s.lock().unwrap().sends.push_back((400, json!({ "code": code }), Some(1)));
        hand(&s, &format!("l{i}"), &event(&format!("om_l{i}"), ME, &format!("answer 第{i}句")));
        until("sent after all", || sent(&s) == 3 + i).await;
        assert!(words(&s, 2 + i).1.contains(&format!("第{i}句")), "{code}");
    }

    // Refused for good: said so in the app, and not tried again.
    let tried = s.lock().unwrap().tried.len();
    s.lock().unwrap().sends.push_back((400, json!({ "code": 230028 }), None));
    hand(&s, "e3", &event("om_3", ME, "answer 敏感"));
    let refused = || {
        let last = app.steward_view(Lang::Zh, None).unwrap()["messages"].as_array().unwrap().last().cloned();
        last.filter(|m| m["delivery"].is_object() && m["text"] == "敏感")
    };
    until("refused", || refused().is_some()).await;
    assert_ne!(refused().unwrap()["delivery"]["text"], "已发回飞书");
    assert_eq!(s.lock().unwrap().tried.len(), tried + 1);

    // May it not send messages at all, nothing is said of files.
    s.lock().unwrap().sends.push_back((400, json!({ "code": 99991672 }), None));
    hand(&s, "e4", &event("om_4", ME, "answer 敏感"));
    until("refused", || s.lock().unwrap().tried.len() == tried + 2).await;
    until("noted", || refused().is_some_and(|m| m["delivery"]["ok"] == false)).await;
    let why = refused().unwrap()["delivery"]["text"].as_str().unwrap().to_string();
    assert!(why.contains("飞书没有收下") && !why.contains("文件"), "{why}");
    assert_eq!(feishu(&app)["tone"], "green");
}

#[tokio::test]
async fn a_long_answer_goes_in_parts() {
    let (url, s) = stand_in().await;
    let app = ready("long", &url);
    connected(&app, &s).await;
    let long = "长".repeat(9000);
    hand(&s, "e1", &event("om_1", ME, &format!("answer {long}")));
    until("all of it", || sent(&s) == 3).await;
    let whole: String = (0..3).map(|n| words(&s, n).1).collect();
    assert_eq!(whole, long, "nothing lost, nothing twice");
    for m in &s.lock().unwrap().sent {
        assert!(m.to_string().len() < 30 * 1024);
    }
}

/// A token the platform no longer takes is asked for anew, once.
#[tokio::test]
async fn a_token_gone_early_is_renewed() {
    let (url, s) = stand_in().await;
    let app = ready("token", &url);
    connected(&app, &s).await;
    s.lock().unwrap().tokens += 5;
    hand(&s, "e1", &event("om_1", ME, "在吗"));
    until("answered", || sent(&s) == 1).await;
    assert_eq!(s.lock().unwrap().tokens, 7, "one new one");
}

/// A picture is often the first thing asked for after the computer slept, when the token is over and its
/// clock has not moved: it is renewed for that too.
#[tokio::test]
async fn a_token_gone_early_is_renewed_for_a_picture() {
    let (url, s) = stand_in().await;
    let app = ready("token-picture", &url);
    connected(&app, &s).await;
    {
        let mut s = s.lock().unwrap();
        s.picture = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-a-photo".to_vec();
        s.tokens += 5;
    }
    let mut v = event("om_1", ME, "");
    v["event"]["message"]["message_type"] = json!("image");
    v["event"]["message"]["content"] = json!(json!({ "image_key": "img_v3_a" }).to_string());
    hand(&s, "e1", &v);
    until("answered", || sent(&s) == 1).await;
    assert_eq!(app.k.db.messages(0).unwrap()[0].images.len(), 1, "{:?}", words(&s, 0));
    assert_eq!(s.lock().unwrap().tokens, 7, "one new one");
}

/// Turned off on the platform, the page says where to look, and it comes back by itself once it is on again.
#[tokio::test]
async fn an_app_turned_off_says_so_and_comes_back_when_it_does() {
    let (url, s) = stand_in().await;
    let app = ready("off", &url);
    connected(&app, &s).await;
    {
        let mut s = s.lock().unwrap();
        s.endpoint_error = Some(10014);
        s.push.as_ref().unwrap().send(Message::Close(None)).unwrap();
    }
    until("said", || feishu(&app)["problem"].is_object()).await;
    let shown = feishu(&app);
    assert_eq!(shown["state"], "connected", "not lapsed: nothing is to be connected anew");
    let problem = shown["problem"].to_string();
    assert!(problem.contains("是不是停用了") && !shown.to_string().contains(SECRET), "{problem}");
    s.lock().unwrap().endpoint_error = None;
    until("back before anyone writes", || feishu(&app)["problem"].is_null()).await;
    hand(&s, "e1", &event("om_1", ME, "回来了"));
    until("answered", || sent(&s) == 1).await;
}

/// Turned off while the connection stays open, it is found out by what could not be sent: said on the page, and
/// sent once the app is on again.
#[tokio::test]
async fn an_app_turned_off_is_found_out_by_sending() {
    let (url, s) = stand_in().await;
    let app = ready("off-open", &url);
    connected(&app, &s).await;
    {
        let mut s = s.lock().unwrap();
        // Another secret: refused when a token is asked for, and under a code of its own at the connection.
        (s.token_error, s.endpoint_error) = (Some(10014), Some(1000040343));
        s.tokens += 5;
    }
    hand(&s, "e1", &event("om_1", ME, "在吗"));
    until("said", || feishu(&app)["problem"].is_object()).await;
    let problem = feishu(&app)["problem"].to_string();
    assert!(problem.contains("App Secret") && !problem.contains(SECRET), "{problem}");
    assert_eq!(sent(&s), 0);
    {
        let mut s = s.lock().unwrap();
        (s.token_error, s.endpoint_error) = (None, None);
    }
    until("sent after all", || sent(&s) == 1).await;
    until("well again", || feishu(&app)["problem"].is_null()).await;
}

/// What waited while the connection lapsed goes once connected again, before the person writes; and connecting again
/// offers the way by hand too, which may be the only one a company allows.
#[tokio::test]
async fn what_waited_out_a_lapse_goes_once_connected_again() {
    let (url, s) = stand_in().await;
    let app = ready("lapse-waits", &url);
    connected(&app, &s).await;
    app.save_steward_settings(typed(json!({ "briefPush": true }))).unwrap();
    {
        let mut s = s.lock().unwrap();
        s.endpoint_error = Some(20002);
        s.push.as_ref().unwrap().send(Message::Close(None)).unwrap();
    }
    until("lapsed", || feishu(&app)["state"] == "lapsed").await;
    let brief = app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string();
    let outcome = || app.k.db.outbox(&brief).unwrap().map(|s| s.outcome);
    until("waits", || outcome() == Some(Delivery::Pending)).await;
    let shown = feishu(&app);
    assert!(shown["button"].is_null() && shown["open"] == "重新连接", "the ways are shown first: {shown}");
    assert_eq!(shown["ways"].as_array().unwrap().len(), 2);
    s.lock().unwrap().endpoint_error = None;
    s.lock().unwrap().registers.push_back(made(json!({ "open_id": ME })));
    app.channel_connect(ChannelKind::Feishu, ConnectAsk::default()).unwrap();
    until("sent", || outcome() == Some(Delivery::Sent)).await;
}

/// An app that is gone is not asked for all the time: once more after an hour, and then no more.
#[tokio::test]
async fn an_app_that_is_gone_pauses_and_then_stops() {
    let (url, s) = stand_in().await;
    let app = ready("gone", &url);
    connected(&app, &s).await;
    {
        let mut s = s.lock().unwrap();
        s.endpoint_error = Some(20002);
        s.push.as_ref().unwrap().send(Message::Close(None)).unwrap();
    }
    until("lapsed", || feishu(&app)["state"] == "lapsed").await;
    let shown = feishu(&app).to_string();
    assert!(
        shown.contains("不认这个应用") && shown.contains("一小时后会自动再试") && !shown.contains(SECRET),
        "{shown}"
    );
    let asked = s.lock().unwrap().endpoints;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(s.lock().unwrap().endpoints, asked, "left alone meanwhile");

    let next = again(&app, &url);
    let long_ago = Lapsed { how: Lapse::Paused, at: janus_base::util::now_ms() - 3601 * 1000 };
    next.k.db.set_channel_lapse(&link(&next).unwrap().id, Some(long_ago)).unwrap();
    next.channels_resume().unwrap();
    until("stopped", || link(&next).unwrap().lapse.is_some_and(|l| l.how == Lapse::Stopped)).await;
    assert_eq!(s.lock().unwrap().endpoints, asked + 1);
}

/// Refused the connection itself, it asks again as often as the platform wants, and says when it may not.
#[tokio::test]
async fn refused_at_the_door_it_waits_or_says_what_to_look_at() {
    let (url, s) = stand_in().await;
    let app = ready("door", &url);
    // Not signed in, for too many connections: that may pass.
    s.lock().unwrap().handshakes.extend([(514, 1000040350), (514, 0)]);
    let began = std::time::Instant::now();
    connected(&app, &s).await;
    assert_eq!(s.lock().unwrap().endpoints, 3);
    assert!(began.elapsed() >= Duration::from_secs(2), "as far apart as it asked for");
    s.lock().unwrap().handshakes.extend([(403, 0), (403, 0)]);
    push(&s, Message::Close(None));
    until("said", || feishu(&app)["problem"].is_object()).await;
    until("let in again", || feishu(&app)["problem"].is_null()).await;
}

/// The app filled in by hand: the platform takes it, and then the one who sends the bot the number, alone, is
/// the person; nobody else's words make them so.
#[tokio::test]
async fn an_app_filled_in_is_bound_to_whoever_sends_the_number() {
    let (url, s) = stand_in().await;
    let app = ready("by-hand", &url);
    let way = feishu(&app)["ways"][1].clone();
    assert!(way["guide"].to_string().contains("im:message.p2p_msg:readonly"), "{way}");
    assert_eq!(way["inputs"][2]["secret"], true);
    let fill = |site: &str, id: &str, secret: &str| {
        typed::<ConnectAsk>(json!({ "way": "app", "given": { "site": site, "app": id, "secret": secret } }))
    };
    for (id, secret) in [("cli_a", "wrong"), ("../cli_a", SECRET)] {
        app.channel_connect(ChannelKind::Feishu, fill("feishu", id, secret)).unwrap();
        until("refused", || feishu(&app)["problem"].is_object()).await;
        let problem = feishu(&app)["problem"].to_string();
        assert!(problem.contains("不认这个 App ID") && !problem.contains(secret), "{problem}");
    }
    app.channel_connect(ChannelKind::Feishu, fill("lark", "cli_a", SECRET)).unwrap();
    until("listening", || s.lock().unwrap().opened == 1).await;
    let shown = feishu(&app);
    let b = &shown["binding"];
    let number = b["say"]["text"].as_str().unwrap().to_string();
    assert!(number.len() == 6 && b["qr"].is_null() && b["step"] == "scan", "{b}");
    assert_eq!(b["link"]["url"], format!("{url}/lark/app"));
    assert!(shown["line"].as_str().unwrap().contains("card.action.trigger") && !shown.to_string().contains(SECRET));

    let mut group = event("om_g", "ou_other", &number);
    group["event"]["message"]["chat_type"] = json!("group");
    hand(&s, "e1", &group);
    hand(&s, "e2", &event("om_2", "ou_other", "你好"));
    hand(&s, "e3", &event("om_3", "ou_other", if number == "000000" { "000001" } else { "000000" }));
    until("heard", || acked(&s, "e3") == 1).await;
    assert!(link(&app).is_none() && feishu(&app)["binding"].is_object());
    // Lost meanwhile, it is opened again and the number still holds.
    push(&s, Message::Close(None));
    until("open again", || s.lock().unwrap().opened == 2).await;
    hand(&s, "e4", &event("om_4", ME, &format!(" {number}\n")));
    until("connected", || feishu(&app)["state"] == "connected").await;
    assert_eq!(acked(&s, "e4"), 1, "so it does not come again as a message");
    until("its own connection", || s.lock().unwrap().opened == 3 && s.lock().unwrap().open == 1).await;
    let kept = link(&app).unwrap();
    assert_eq!((kept.user_id.as_str(), kept.bot_name.as_str()), (ME, "我的管家"));
    assert_eq!(kept.base_url, format!("{url}/lark"));
    hand(&s, "e5", &event("om_5", ME, "在吗"));
    until("answered", || sent(&s) == 2).await;
    assert_eq!(messages(&app), ["在吗", "收到"]);
}

#[tokio::test]
async fn a_number_guessed_wrong_too_often_ends_the_binding_and_a_cancel_closes_its_connection() {
    let (url, s) = stand_in().await;
    let app = ready("guessed", &url);
    let start = || {
        let ask = json!({ "way": "app", "given": { "app": "cli_a", "secret": SECRET } });
        app.channel_connect(ChannelKind::Feishu, typed(ask)).unwrap();
    };
    start();
    until("listening", || s.lock().unwrap().open == 1).await;
    let number = feishu(&app)["binding"]["say"]["text"].as_str().unwrap().to_string();
    for n in 0..5u32 {
        let other = (number.parse::<u32>().unwrap() + n + 1) % 1_000_000;
        hand(&s, &format!("g{n}"), &event(&format!("om_{n}"), "ou_other", &format!("{other:06}")));
    }
    until("stopped", || feishu(&app)["problem"].is_object()).await;
    assert!(feishu(&app)["problem"].to_string().contains("错了太多次"));
    until("closed", || s.lock().unwrap().open == 0).await;
    start();
    until("listening", || s.lock().unwrap().open == 1).await;
    assert_ne!(feishu(&app)["binding"]["say"]["text"], number.as_str());
    app.channel_cancel(ChannelKind::Feishu).unwrap();
    until("closed", || s.lock().unwrap().open == 0).await;
    assert!(link(&app).is_none() && !app.k.cfg.layout.steward_channel("feishu").exists());
}

/// The platform made the app but did not say for whom: the number says it.
#[tokio::test]
async fn scanned_by_nobody_named_it_asks_for_the_number() {
    let (url, s) = stand_in().await;
    let app = ready("nobody", &url);
    s.lock().unwrap().registers.push_back(made(json!({ "open_id": "../someone" })));
    app.channel_connect(ChannelKind::Feishu, ConnectAsk::default()).unwrap();
    until("listening", || s.lock().unwrap().open == 1).await;
    let b = feishu(&app)["binding"].clone();
    assert!(b["link"].is_null() && b["qr"].is_null());
    hand(&s, "e1", &event("om_1", ME, b["say"]["text"].as_str().unwrap()));
    until("connected", || feishu(&app)["state"] == "connected").await;
    assert_eq!(link(&app).unwrap().user_id, ME);
}

fn press(id: &str, from: &str, message: &str, data: &str) -> Value {
    json!({
        "schema": "2.0",
        "header": { "event_id": id, "event_type": "card.action.trigger", "app_id": "cli_a" },
        "event": {
            "operator": { "open_id": from },
            "action": { "tag": "button", "value": { "press": data } },
            "context": { "open_message_id": message, "open_chat_id": "oc_1" },
        },
    })
}

/// Ask for something that answers with draft `n` of the steward's: the card it comes as, and its buttons.
async fn drafted(app: &Steward, s: &Shared, n: i64) -> Value {
    use crate::store::Via;
    use crate::store::projects::{Asked, Dispatch, DispatchState, DispatchTo, Said, StewardProjectsDb};
    let go = app.k.cfg.layout.home().join(format!("go-{n}"));
    let words = format!("wait {}", go.display());
    let before = sent(s);
    hand(s, &format!("ask-{n}"), &event(&format!("om_ask_{n}"), ME, &words));
    let asked = || app.k.db.messages(0).unwrap().into_iter().find(|m| m.text == words);
    until("kept", || asked().is_some()).await;
    let said = Said { id: asked().unwrap().id, via: Via::Channel(ChannelKind::Feishu), at: 1, words: "修".into() };
    app.k
        .db
        .put_dispatch(&Dispatch {
            id: format!("d{n}"),
            asked: Asked::Message(said),
            to: DispatchTo { project: String::new(), who: janus_model::who::Who::Agent("cc".into()) },
            goal: "修登录".into(),
            state: DispatchState::Draft,
            code: Some(n),
            run: None,
            created_at: janus_base::util::now_ms(),
            decided_at: None,
            chat_sends: 0,
            files: vec![],
        })
        .unwrap();
    std::fs::write(&go, "").unwrap();
    until("answered", || sent(s) == before + 1).await;
    let m = s.lock().unwrap().sent[before].clone();
    json!({ "kind": m["msg_type"], "card": serde_json::from_str::<Value>(m["content"].as_str().unwrap()).unwrap() })
}

/// What a button of `card` gives back.
fn data(card: &Value, n: usize) -> String {
    card["card"]["body"]["elements"][n]["behaviors"][0]["value"]["press"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_button_does_what_it_says_once_and_only_for_the_person() {
    use crate::store::projects::{DispatchState, StewardProjectsDb};
    let (url, s) = stand_in().await;
    let app = ready("buttons", &url);
    connected(&app, &s).await;
    let state = |id: &str| app.k.db.dispatch(id).unwrap().unwrap().state;
    let card = drafted(&app, &s, 3).await;
    assert_eq!(card["kind"], "interactive");
    let shown = card["card"]["body"]["elements"].as_array().unwrap();
    assert_eq!(shown.len(), 3, "its words and two buttons: {card}");
    assert_eq!((shown[1]["type"].as_str(), shown[2]["type"].as_str()), (Some("primary"), Some("danger")));
    let drop = data(&card, 2);
    until("offered", || !app.k.db.offered(ChannelKind::Feishu).unwrap().is_empty()).await;

    let forged = drop.replacen(link(&app).unwrap().id.as_str(), "ch-old", 1);
    let mut elsewhere = press("p4", ME, "om_sent_1", &drop);
    elsewhere["header"]["app_id"] = json!("cli_b");
    for (id, v) in [
        ("p1", press("p1", "ou_other", "om_sent_1", &drop)),
        ("p2", press("p2", ME, "om_sent_9", &drop)),
        ("p3", press("p3", ME, "om_sent_1", &forged)),
        ("p4", elsewhere),
        ("p5", press("p5", ME, "om_sent_1", "x")),
    ] {
        hand(&s, id, &v);
        until("told it arrived", || acked(&s, id) == 1).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(state("d3"), DispatchState::Draft, "none of them does anything");
    assert!(s.lock().unwrap().edited.is_empty());
    // A button of the person's that is dead says so in words, as nothing changes under it.
    assert_eq!(sent(&s), 3);
    assert!(words(&s, 1).1.contains("已经失效") && words(&s, 2).1.contains("已经失效"));

    hand(&s, "p6", &press("p6", ME, "om_sent_1", &drop));
    until("changed", || s.lock().unwrap().edited.len() == 1).await;
    assert_ne!(state("d3"), DispatchState::Draft);
    let (of, now) = s.lock().unwrap().edited[0].clone();
    assert_eq!((of.as_str(), now["body"]["elements"].as_array().unwrap().len()), ("om_sent_1", 1), "no buttons: {now}");
    // Handed again, and pressed again on a phone that has not caught up: nothing more.
    let was = app.k.db.dispatch("d3").unwrap().unwrap().decided_at;
    for id in ["p6", "p7"] {
        hand(&s, &format!("{id}b"), &press(id, ME, "om_sent_1", &drop));
        until("told", || acked(&s, &format!("{id}b")) == 1).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(app.k.db.dispatch("d3").unwrap().unwrap().decided_at, was);
    assert_eq!((sent(&s), s.lock().unwrap().edited.len()), (3, 1));
}

/// A button is there to press as soon as its message is, though others are being put right, which waits out limits.
#[tokio::test]
async fn a_button_works_while_others_are_put_right() {
    let (url, s) = stand_in().await;
    let app = ready("buttons-busy", &url);
    connected(&app, &s).await;
    let others = app.state.channels.of(ChannelKind::Feishu).shown.lock().await;
    drafted(&app, &s, 3).await;
    until("offered", || !app.k.db.offered(ChannelKind::Feishu).unwrap().is_empty()).await;
    drop(others);
}

/// Dealt with on the computer, the card says so; one that can no longer be changed is left.
#[tokio::test]
async fn a_card_settled_elsewhere_changes_and_one_it_cannot_show_goes_as_words() {
    let (url, s) = stand_in().await;
    let app = ready("settled", &url);
    connected(&app, &s).await;
    drafted(&app, &s, 1).await;
    let offered = || app.k.db.offered(ChannelKind::Feishu).unwrap().len();
    until("offered", || offered() == 1).await;
    app.decline_steward_draft("d1").unwrap();
    until("changed", || s.lock().unwrap().edited.len() == 1).await;
    until("over", || offered() == 0).await;

    drafted(&app, &s, 2).await;
    until("offered", || offered() == 1).await;
    s.lock().unwrap().edits.push_back(230031);
    app.decline_steward_draft("d2").unwrap();
    until("left as it is", || offered() == 0).await;
    assert_eq!(s.lock().unwrap().edited.len(), 1);

    s.lock().unwrap().sends.push_back((400, json!({ "code": 230099 }), None));
    assert_eq!(drafted(&app, &s, 3).await["kind"], "text");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(offered(), 0, "nothing to press, nothing to change");
}

#[tokio::test]
async fn pictures_come_with_the_message_they_are_in() {
    let (url, s) = stand_in().await;
    let app = ready("pictures", &url);
    connected(&app, &s).await;
    s.lock().unwrap().picture = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-a-photo".to_vec();
    let mut v = event("om_1", ME, "");
    v["event"]["message"]["message_type"] = json!("image");
    v["event"]["message"]["content"] = json!(json!({ "image_key": "img_v3_a" }).to_string());
    hand(&s, "e1", &v);
    until("answered", || sent(&s) == 1).await;
    assert_eq!(s.lock().unwrap().fetched, ["/open-apis/im/v1/messages/om_1/resources/img_v3_a?type=image"]);
    assert_eq!(app.k.db.messages(0).unwrap()[0].images.len(), 1);

    s.lock().unwrap().picture = vec![];
    v["event"]["message"]["message_id"] = json!("om_2");
    hand(&s, "e2", &v);
    until("said so", || sent(&s) == 2).await;
    assert!(words(&s, 1).1.contains("图片没收下来"));
    v["event"]["message"]["message_id"] = json!("om_3");
    v["event"]["message"]["message_type"] = json!("file");
    hand(&s, "e3", &v);
    until("said what it can read", || sent(&s) == 3).await;
    assert_eq!(words(&s, 2), ("text".into(), "暂时只能看文字、图片和文件。".into()));
}

#[tokio::test]
async fn disconnecting_closes_the_connection_and_removes_the_secret() {
    let (url, s) = stand_in().await;
    let app = ready("disconnect", &url);
    connected(&app, &s).await;
    app.channel_disconnect(ChannelKind::Feishu).unwrap();
    until("closed", || s.lock().unwrap().open == 0).await;
    assert!(link(&app).is_none() && !app.k.cfg.layout.steward_channel("feishu").exists());
    connected(&app, &s).await;
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    until("closed", || s.lock().unwrap().open == 0).await;
    assert!(link(&app).is_none() && !app.k.cfg.layout.steward_channel("feishu").exists());
}

/// Nothing that lets anyone in is in what is logged, whatever fails.
#[tokio::test]
async fn what_fails_names_no_secret_token_or_ticket() {
    use crate::channels::{Part, ReplyTo, Unsent};
    let (url, s) = stand_in().await;
    let part = Part { text: "我写的话".into(), markdown: false, buttons: vec![] };
    let to = ReplyTo { context: "om_1".into(), at: 0 };
    let mut said = vec![];
    let nowhere = Feishu::new("http://127.0.0.1:9").unwrap();
    let channel = Feishu::new(&url).unwrap();
    for (channel, c) in [(&nowhere, creds("http://127.0.0.1:9")), (&channel, creds(&url))] {
        for (token, endpoint) in [(None, None), (Some(1), Some(1)), (Some(99991401), Some(1000040343))] {
            (s.lock().unwrap().token_error, s.lock().unwrap().endpoint_error) = (token, endpoint);
            s.lock().unwrap().handshakes = [(502, 0)].into();
            s.lock().unwrap().sends = [(500, json!({ "msg": SECRET }), None)].into();
            if let Err(Unsent::Failed(why) | Unsent::Refused(why)) = channel.send(&c, &to, "id", &part).await {
                said.push(why);
            }
            if let Polled::Failed(why) = channel.poll(&c, "", Duration::from_millis(50)).await {
                said.push(why);
            }
        }
    }
    assert!(said.len() >= 10, "{said:?}");
    for why in said {
        for hidden in [SECRET, TICKET, "t-never-shown", "127.0.0.1", "我写的话"] {
            assert!(!why.contains(hidden), "{why}");
        }
    }
}
