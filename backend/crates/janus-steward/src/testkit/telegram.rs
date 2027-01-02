//! A stand-in for Telegram on the loopback: one bot, what people send it, and what it was asked. It keeps
//! the rules Janus leans on (an update goes until a later `offset` is asked for, one program receives at a time,
//! HTML it cannot read is refused), as Telegram's Bot API documents them; the real one was not asked.

use crate::Steward;
use crate::store::channels::ChannelKind;
use crate::testkit::typed;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use janus_base::lang::Lang;
use janus_base::testkit::until;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// The bot's token, and the half of it that is secret.
pub const TOKEN: &str = "123456789:AAEabcdefghijklmnopqrstuvwxyz012345";
pub const SECRET: &str = "AAEabcdefghijklmnopqrstuvwxyz012345";
/// The person's account, and somebody else's.
pub const ME: i64 = 42;
pub const STRANGER: i64 = 666;

#[derive(Default)]
pub struct Script {
    /// The webhook set for the bot; none when empty.
    pub webhook: String,
    /// The token is revoked.
    pub revoked: bool,
    /// Telegram is not there: a page that is not its own answers.
    pub down: bool,
    /// What the next calls of a method get in place of its answer: the HTTP status and the body.
    pub answers: HashMap<&'static str, VecDeque<(u16, Value)>>,
    /// Whom a message is sent to without Telegram ever answering.
    pub unanswered: Option<i64>,
    /// Every call, in order: its method and what it carried.
    pub calls: Vec<(String, Value)>,
    /// Each message the bot sent, as it stands now, by its number.
    pub sent: BTreeMap<i64, Value>,
    /// What a picture or a file is.
    pub picture: Vec<u8>,
    /// How the next of them goes wrong half way.
    pub cut: Option<Cut>,
    /// Each file the bot sent: what it is called, and what it is.
    pub given: Vec<(String, Vec<u8>)>,
    /// How the next of them goes wrong half way.
    pub cut_given: Option<Cut>,
    /// How many that went silent are still being sent.
    pub held: usize,
    /// What was sent to the bot and no poll moved past yet.
    updates: Vec<Value>,
    /// The last number given to an update or a message.
    last: i64,
}

/// What stops a file half way.
#[derive(Clone, Copy, PartialEq)]
pub enum Cut {
    /// The connection is dropped.
    Dropped,
    /// Nothing more of it comes.
    Silent,
    /// A file fetched comes a byte at a time, and never ends.
    Dripping,
}

impl Script {
    fn number(&mut self) -> i64 {
        self.last += 1;
        self.last
    }

    /// Each call of `method`.
    pub fn asked(&self, method: &str) -> Vec<Value> {
        self.calls.iter().filter(|(m, _)| m == method).map(|(_, b)| b.clone()).collect()
    }

    /// The words of each message sent, as they stand.
    pub fn texts(&self) -> Vec<String> {
        self.sent.values().map(|m| m["text"].as_str().unwrap_or_default().to_string()).collect()
    }

    /// The buttons under the message that holds `text`: its number, and each one's words and what it gives back.
    pub fn buttons(&self, text: &str) -> Option<(i64, Vec<(String, String)>)> {
        let (id, m) = self.sent.iter().find(|(_, m)| m["text"].as_str().is_some_and(|t| t.contains(text)))?;
        let words = |b: &Value, k: &str| b[k].as_str().unwrap_or_default().to_string();
        let rows = m["reply_markup"]["inline_keyboard"].as_array().into_iter().flatten();
        let keys = rows.flat_map(|r| r.as_array().into_iter().flatten());
        Some((*id, keys.map(|b| (words(b, "text"), words(b, "callback_data"))).collect()))
    }
}

/// The stand-in and its script.
#[derive(Clone)]
pub struct Telegram {
    pub url: String,
    script: Arc<Mutex<Script>>,
}

/// A file being sent that nobody reads, until whoever sends it gives up.
struct Held(Telegram);

impl Held {
    fn new(t: &Telegram) -> Held {
        t.script().held += 1;
        Held(t.clone())
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.0.script().held -= 1;
    }
}

fn refused(code: u16, said: &str) -> Response {
    let body = json!({ "ok": false, "error_code": code, "description": said });
    (StatusCode::from_u16(code).unwrap(), axum::Json(body)).into_response()
}

/// Whether Telegram reads `html`: its tags nest, and are ones it knows.
fn readable(html: &str) -> bool {
    let mut open = vec![];
    for part in html.split('<').skip(1) {
        let Some((tag, _)) = part.split_once('>') else { return false };
        let known = ["b", "i", "s", "u", "a", "code", "pre", "blockquote"];
        match tag.strip_prefix('/') {
            Some(name) if open.pop() == Some(name) => {}
            None if known.contains(&tag.split(' ').next().unwrap_or_default()) => {
                open.push(tag.split(' ').next().unwrap())
            }
            _ => return false,
        }
    }
    open.is_empty()
}

async fn asked(
    State(t): State<Telegram>,
    Path((bot, method)): Path<(String, String)>,
    h: HeaderMap,
    body: axum::body::Body,
) -> Response {
    let cut = if method == "sendDocument" { t.script().cut_given.take() } else { None };
    if let Some(cut) = cut {
        t.script().calls.push((method, json!("cut")));
        return match cut {
            // Answered without an end, the connection is closed with the rest of the file on its way.
            Cut::Dropped => {
                let gone = tokio_stream::once(Err::<Bytes, _>(std::io::Error::other("dropped")));
                axum::body::Body::from_stream(gone).into_response()
            }
            Cut::Silent | Cut::Dripping => {
                let _held = (body, Held::new(&t));
                std::future::pending().await
            }
        };
    }
    let Ok(raw) = axum::body::to_bytes(body, usize::MAX).await else { return StatusCode::BAD_REQUEST.into_response() };
    let form = super::form_of(&h, &raw);
    let body: Value = match &form[..] {
        [] => serde_json::from_slice(&raw).unwrap_or(Value::Null),
        fields => fields.iter().filter(|f| f.file.is_none()).map(|f| (f.name.clone(), json!(f.text()))).collect(),
    };
    let wait = {
        let mut s = t.script();
        s.calls.push((method.clone(), body.clone()));
        if s.down {
            return (StatusCode::BAD_GATEWAY, "<html>not here</html>").into_response();
        }
        if s.revoked || bot != format!("bot{TOKEN}") {
            return refused(401, "Unauthorized");
        }
        if let Some((code, body)) = s.answers.iter_mut().find(|(m, _)| **m == method).and_then(|(_, a)| a.pop_front()) {
            return (StatusCode::from_u16(code).unwrap(), axum::Json(body)).into_response();
        }
        if method == "getUpdates" {
            if !s.webhook.is_empty() {
                let said = "Conflict: can't use getUpdates method while webhook is active; use deleteWebhook first";
                return refused(409, said);
            }
            let from = body["offset"].as_i64().unwrap_or(0);
            s.updates.retain(|u| u["update_id"].as_i64() >= Some(from));
        }
        method == "getUpdates" && s.updates.is_empty() && body["timeout"] != 0
    };
    let unanswered = t.script().unanswered.filter(|_| method == "sendMessage").map(|who| who.to_string());
    if unanswered.is_some_and(|who| body["chat_id"] == who) {
        return std::future::pending().await;
    }
    if wait {
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_millis(20)).await;
            if !t.script().updates.is_empty() {
                break;
            }
        }
    }
    let mut s = t.script();
    let text = body["text"].as_str().unwrap_or_default();
    let writes = matches!(method.as_str(), "sendMessage" | "editMessageText");
    if writes && body["parse_mode"] == "HTML" && !readable(text) {
        return refused(400, "Bad Request: can't parse entities: Unsupported start tag");
    }
    if writes && text.encode_utf16().count() > 4096 + 400 {
        return refused(400, "Bad Request: message is too long");
    }
    let result = match method.as_str() {
        "getMe" => json!({ "id": 123456789, "is_bot": true, "first_name": "管家", "username": "my_janus_bot" }),
        "getWebhookInfo" => json!({ "url": s.webhook }),
        "getUpdates" => json!(s.updates),
        "sendMessage" => {
            let id = s.number();
            s.sent.insert(id, body);
            json!({ "message_id": id })
        }
        "editMessageText" => {
            let id = body["message_id"].as_i64().unwrap_or(0);
            let same = |a: &Value, b: &Value| a["text"] == b["text"] && a["reply_markup"] == b["reply_markup"];
            match s.sent.get(&id) {
                None => return refused(400, "Bad Request: message to edit not found"),
                Some(m) if same(m, &body) => return refused(400, "Bad Request: message is not modified"),
                Some(_) => s.sent.insert(id, body),
            };
            json!({ "message_id": id })
        }
        "sendDocument" => {
            let file = form.into_iter().find(|f| f.name == "document").unwrap();
            s.given.push((file.file.unwrap(), file.content));
            json!({ "message_id": s.number() })
        }
        "getFile" => json!({ "file_id": body["file_id"], "file_path": "photos/file_1.png" }),
        "answerCallbackQuery" | "sendChatAction" => json!(true),
        _ => return refused(404, "Not Found"),
    };
    axum::Json(json!({ "ok": true, "result": result })).into_response()
}

async fn file(State(t): State<Telegram>, Path((bot, path)): Path<(String, String)>) -> Response {
    let mut s = t.script();
    s.calls.push(("file".into(), json!(path)));
    if bot != format!("bot{TOKEN}") || s.down {
        return StatusCode::NOT_FOUND.into_response();
    }
    let (whole, Some(cut)) = (s.picture.clone(), s.cut.take()) else { return s.picture.clone().into_response() };
    let half = Bytes::copy_from_slice(&whole[..whole.len() / 2]);
    let body = futures_util::stream::unfold(Some(half), move |half| async move {
        match (half, cut) {
            (Some(half), _) => Some((Ok::<_, std::io::Error>(half), None)),
            (None, Cut::Dropped) => Some((Err(std::io::Error::other("dropped")), None)),
            (None, Cut::Silent) => std::future::pending().await,
            (_, Cut::Dripping) => {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                Some((Ok(Bytes::from_static(b"x")), None))
            }
        }
    });
    axum::body::Body::from_stream(body).into_response()
}

impl Telegram {
    /// A stand-in listening on the loopback.
    pub async fn start() -> Telegram {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let t = Telegram { url, script: Arc::default() };
        let routes = axum::Router::new().route("/{bot}/{method}", post(asked)).route("/file/{bot}/{*path}", get(file));
        let routes = routes.with_state(t.clone());
        tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
        t
    }

    pub fn script(&self) -> MutexGuard<'_, Script> {
        self.script.lock().unwrap()
    }

    /// `of` comes to the bot, as Telegram numbers it.
    pub fn update(&self, of: Value) {
        let mut s = self.script();
        let mut of = of;
        of["update_id"] = json!(s.number());
        s.updates.push(of);
    }

    /// A message of `user` in `chat` (their own with the bot when the same) with what is in `more`.
    pub fn message(&self, user: i64, chat: i64, more: Value) -> i64 {
        let id = self.script().number();
        let (first, name) = if user == ME { ("小明", "ming") } else { ("别人", "stranger") };
        let mut m = json!({
            "message_id": id,
            "from": { "id": user, "is_bot": false, "first_name": first, "username": name },
            "chat": { "id": chat, "type": if user == chat { "private" } else { "group" } },
            "date": janus_base::util::now_ms() / 1000,
        });
        for (k, v) in more.as_object().unwrap() {
            m[k] = v.clone();
        }
        self.update(json!({ "message": m }));
        id
    }

    /// The person writes `text` to the bot.
    pub fn says(&self, text: &str) {
        self.message(ME, ME, json!({ "text": text }));
    }

    /// `user` presses what gives back `data` under `message` of the person's chat.
    pub fn press(&self, user: i64, message: i64, data: &str) {
        let id = self.script().number();
        self.update(json!({ "callback_query": {
            "id": format!("q{id}"), "data": data,
            "from": { "id": user, "is_bot": false, "first_name": "谁" },
            "message": { "message_id": message, "chat": { "id": ME, "type": "private" } },
        } }));
    }

    /// Bind the bot to the person on `steward`, as they do it: the token, Start with the code shown, and
    /// yes to the account.
    pub async fn connect(&self, steward: &Arc<Steward>) {
        let ask = json!({ "way": "bot", "given": { "token": TOKEN } });
        steward.channel_connect(ChannelKind::Telegram, typed(ask)).unwrap();
        let mut last = String::new();
        until("the account to confirm", || {
            let binding = page(steward)["binding"].clone();
            let code = code_in(&binding);
            // A new code took the place of one that was not answered in time.
            if !code.is_empty() && code != last && binding["step"] == "scan" {
                self.says(&format!("/start {code}"));
                last = code;
            }
            binding["step"] == "confirm"
        })
        .await;
        steward.channel_confirm(ChannelKind::Telegram).unwrap();
        until("connected", || page(steward)["state"] == "connected").await;
        self.script().sent.clear();
    }
}

/// Telegram's part of the steward's page.
pub fn page(steward: &Steward) -> Value {
    let view = steward.steward_view(Lang::Zh, None).unwrap();
    let rows = view["channels"]["rows"].as_array().unwrap();
    rows.iter().find(|r| r["id"] == "telegram").unwrap().clone()
}

/// The code in the link `binding` shows; empty when it shows none.
pub fn code_in(binding: &Value) -> String {
    let link = binding["link"]["url"].as_str().unwrap_or_default();
    link.split_once("?start=").map_or(String::new(), |(_, code)| code.to_string())
}
