//! The steward over WeChat, against a stand-in for iLink on the loopback (`StandIn`): binding
//! (a number to type, codes renewed, a redirect, a bot bound already), only the person who
//! scanned heard, each message answered once and back in its context, the 24 hours, a lapsed
//! token, and disconnecting from every way it ends.

use crate::Steward;
use crate::channels::receive::{Batch, Conn};
use crate::channels::wechat::ilink::{Ilink, incoming};
use crate::channels::{Bound, Creds};
use crate::store::StewardDb;
use crate::store::channels::{ChannelKind, ChannelsDb, Lapse, Lapsed, Sent};
use crate::store::projects::StewardProjectsDb;
use crate::store::wiki::WikiDb;
use crate::testkit::TestStewardDb;
use crate::testkit::steward_with as test_app_with;
use crate::testkit::typed;
use axum::extract::{RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use janus_base::lang::Lang;
use janus_base::testkit::until;
use janus_kernel::records::RecordsDb;
use janus_kernel::testkit::TestRecords;
use janus_model::record::RecordKind;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the stand-in answers and what it was asked.
#[derive(Default)]
pub(super) struct Script {
    /// The next answers to a status poll; `wait` when none.
    statuses: VecDeque<Value>,
    /// Each status poll's query.
    polls: Vec<String>,
    /// How many codes were asked for.
    codes: u32,
    /// The headers of the last code asked for, and of the last status poll.
    code_headers: Option<HeaderMap>,
    poll_headers: Option<HeaderMap>,
    /// The next answers to a poll for messages; nothing new when none.
    pub(super) updates: VecDeque<Value>,
    /// The cursor each poll for messages sent.
    cursors: Vec<String>,
    /// Each message sent, and the headers it came with.
    pub(super) sent: Vec<Value>,
    sent_headers: Option<HeaderMap>,
    /// How many sends to fail with HTTP 500 first.
    send_fails: u32,
    /// The `client_id` of every try to send, failed ones too.
    send_ids: Vec<String>,
    typing: Vec<i64>,
    /// How many typing tickets were asked for.
    tickets: u32,
    /// How long each next `notifystop` takes, in milliseconds; 100 when none.
    stop_delays: VecDeque<u64>,
    notices: Vec<&'static str>,
    /// What the CDN serves for a picture, and the query of each fetch.
    pub(super) picture: Vec<u8>,
    pub(super) fetched: Vec<String>,
    /// Each upload asked for, and the query and the content of each that came.
    pub(super) asked_up: Vec<Value>,
    pub(super) put: Vec<(String, Vec<u8>)>,
    /// What the next uploads are answered instead.
    pub(super) puts: VecDeque<StatusCode>,
    /// The address an upload goes to instead of the stand-in's own.
    pub(super) put_at: Option<String>,
}

pub(super) type Shared = Arc<Mutex<Script>>;

async fn body(b: axum::body::Bytes) -> Value {
    serde_json::from_slice(&b).unwrap_or(Value::Null)
}

/// A stand-in iLink on the loopback: its address and its script.
pub(super) async fn stand_in() -> (String, Shared) {
    let s: Shared = Default::default();
    let router = axum::Router::new()
        .route(
            "/ilink/bot/get_bot_qrcode",
            post(|State(s): State<Shared>, h: HeaderMap| async move {
                let mut s = s.lock().unwrap();
                s.codes += 1;
                s.code_headers = Some(h);
                axum::Json(json!({ "qrcode": format!("q{}", s.codes), "qrcode_img_content": format!("https://qr.test/{}", s.codes) }))
            }),
        )
        .route(
            "/ilink/bot/get_qrcode_status",
            get(|State(s): State<Shared>, RawQuery(q): RawQuery, h: HeaderMap| async move {
                let next = {
                    let mut s = s.lock().unwrap();
                    s.polls.push(q.unwrap_or_default());
                    s.poll_headers = Some(h);
                    s.statuses.pop_front()
                };
                if next.is_none() {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
                axum::Json(next.unwrap_or(json!({ "status": "wait" })))
            }),
        )
        .route(
            "/ilink/bot/getupdates",
            post(|State(s): State<Shared>, b: axum::body::Bytes| async move {
                let b = body(b).await;
                let next = {
                    let mut s = s.lock().unwrap();
                    s.cursors.push(b["get_updates_buf"].as_str().unwrap_or_default().to_string());
                    s.updates.pop_front()
                };
                if next.is_none() {
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
                axum::Json(next.unwrap_or(json!({ "ret": 0, "msgs": [], "get_updates_buf": "" })))
            }),
        )
        .route(
            "/ilink/bot/sendmessage",
            post(|State(s): State<Shared>, h: HeaderMap, b: axum::body::Bytes| async move {
                let b = body(b).await;
                let mut s = s.lock().unwrap();
                s.send_ids.push(b["msg"]["client_id"].as_str().unwrap_or_default().to_string());
                if s.send_fails > 0 {
                    s.send_fails -= 1;
                    return (StatusCode::INTERNAL_SERVER_ERROR, axum::Json(json!({})));
                }
                s.sent.push(b);
                s.sent_headers = Some(h);
                (StatusCode::OK, axum::Json(json!({ "ret": 0 })))
            }),
        )
        .route(
            "/ilink/bot/getconfig",
            post(|State(s): State<Shared>| async move {
                s.lock().unwrap().tickets += 1;
                axum::Json(json!({ "ret": 0, "typing_ticket": "tk" }))
            }),
        )
        .route(
            "/ilink/bot/sendtyping",
            post(|State(s): State<Shared>, b: axum::body::Bytes| async move {
                let b = body(b).await;
                s.lock().unwrap().typing.push(b["status"].as_i64().unwrap_or(0));
                axum::Json(json!({ "ret": 0 }))
            }),
        )
        .route(
            "/c2c/download",
            get(|State(s): State<Shared>, RawQuery(q): RawQuery| async move {
                let mut s = s.lock().unwrap();
                s.fetched.push(q.unwrap_or_default());
                s.picture.clone()
            }),
        )
        .route(
            "/ilink/bot/getuploadurl",
            post(|State(s): State<Shared>, h: HeaderMap, b: axum::body::Bytes| async move {
                let b = body(b).await;
                let mut s = s.lock().unwrap();
                s.asked_up.push(b);
                let here = format!("http://{}/c2c/upload?encrypted_query_param=up", h["host"].to_str().unwrap());
                let at = s.put_at.clone().unwrap_or(here);
                axum::Json(json!({ "ret": 0, "upload_full_url": at }))
            }),
        )
        .route(
            "/c2c/upload",
            post(|State(s): State<Shared>, RawQuery(q): RawQuery, h: HeaderMap, b: axum::body::Bytes| async move {
                assert_eq!(h["content-type"], "application/octet-stream");
                assert_eq!(h["content-length"].to_str().unwrap(), b.len().to_string());
                assert!(h.get("authorization").is_none(), "the CDN is not given the token");
                let mut s = s.lock().unwrap();
                s.put.push((q.unwrap_or_default(), b.to_vec()));
                match s.puts.pop_front() {
                    Some(status) => (status, HeaderMap::new()),
                    None => (StatusCode::OK, [("x-encrypted-param".parse().unwrap(), "down".parse().unwrap())].into_iter().collect()),
                }
            }),
        )
        .layer(axum::extract::DefaultBodyLimit::disable())
        .route(
            "/ilink/bot/msg/notifystart",
            post(|State(s): State<Shared>| async move {
                s.lock().unwrap().notices.push("start");
                axum::Json(json!({ "ret": 0 }))
            }),
        )
        .route(
            "/ilink/bot/msg/notifystop",
            post(|State(s): State<Shared>| async move {
                // Slow, as over the internet: a new connection's start still comes after it.
                let delay = s.lock().unwrap().stop_delays.pop_front().unwrap_or(100);
                tokio::time::sleep(Duration::from_millis(delay)).await;
                s.lock().unwrap().notices.push("stop");
                axum::Json(json!({ "ret": 0 }))
            }),
        )
        .with_state(s.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (url, s)
}

/// A steward set up (model, key, consent, the stand-in sidecar) whose WeChat starts at `url`.
pub(super) fn ready(name: &str, url: &str) -> Arc<Steward> {
    let home = janus_base::testkit::scratch::dir(&format!("wechat-{name}")).join("home");
    let url = url.to_string();
    let app = test_app_with(&home, |c| c.steward.wechat_url = url);
    crate::testkit::stand_in_sidecar(&app);
    crate::testkit::set_up(&app, json!({}));
    app
}

fn wechat(app: &Steward) -> Value {
    app.steward_view(Lang::Zh, None).unwrap()["channels"]["rows"][0].clone()
}

async fn step_is(app: &Steward, step: &str) {
    until(step, || wechat(app)["binding"]["step"] == step).await;
}

fn confirmed(url: &str, user: &str) -> Value {
    json!({ "status": "confirmed", "bot_token": "bt-very-secret", "ilink_bot_id": "bot-1", "baseurl": url, "ilink_user_id": user })
}

/// Bind the stand-in's ClawBot for `me`, straight through.
pub(super) async fn connected(app: &Arc<Steward>, url: &str, s: &Shared) {
    s.lock().unwrap().statuses.extend([json!({ "status": "scaned" }), confirmed(url, "me")]);
    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    until("connected", || wechat(app)["state"] == "connected").await;
}

pub(super) fn said(id: u64, from: &str, text: &str, context: &str) -> Value {
    json!({ "message_id": id, "from_user_id": from, "to_user_id": "bot-1", "message_type": 1, "message_state": 2,
            "create_time_ms": janus_base::util::now_ms(), "context_token": context,
            "item_list": [{ "type": 1, "text_item": { "text": text } }] })
}

#[tokio::test]
async fn binding_shows_the_code_then_keeps_the_token_secret_and_receives() {
    let (url, s) = stand_in().await;
    let app = ready("bind", &url);
    assert_eq!((wechat(&app)["state"].as_str(), wechat(&app)["mark"].is_null()), (Some("off"), true));
    let intro = wechat(&app)["intro"].as_array().unwrap().clone();
    assert!(intro.len() >= 4, "what goes through WeChat is said before connecting");
    assert!(
        intro.iter().any(|line| line.as_str().unwrap().contains("超过时等你下次在微信里说话再发")),
        "what was not asked for goes too, within the 24 hours or when the person next writes: {intro:?}"
    );
    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    step_is(&app, "scan").await;
    assert!(wechat(&app)["mark"].is_null(), "not connected yet");
    assert_eq!(wechat(&app)["binding"]["qr"], "https://qr.test/1", "the app draws what iLink gave");
    s.lock().unwrap().statuses.push_back(json!({ "status": "scaned" }));
    step_is(&app, "scanned").await;
    s.lock().unwrap().statuses.push_back(confirmed(&url, "me"));
    until("connected", || wechat(&app)["state"] == "connected").await;
    assert_eq!(wechat(&app)["mark"], json!({ "tone": "gray", "label": "已连接" }));
    assert!(wechat(&app)["line"].as_str().unwrap().contains("你在微信里发一句后，24 小时内能回你"));
    until("receiving", || s.lock().unwrap().notices.contains(&"start")).await;

    let link = app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap();
    assert_eq!((link.user_id.as_str(), link.bot_id.as_str(), link.protocol.as_str()), ("me", "bot-1", "2.4.10"));
    assert!(link.consented_at <= link.connected_at, "the consent is when the person clicked to connect");
    let file = app.k.cfg.layout.steward_channel("wechat");
    assert!(janus_base::testkit::system::is_owner_only(&file));
    assert!(std::fs::read_to_string(&file).unwrap().contains("bt-very-secret"));
    let view = app.steward_view(Lang::Zh, None).unwrap().to_string();
    assert!(!view.contains("bt-very-secret"), "the view never carries the token");
    assert!(!format!("{link:?}").contains("bt-very-secret"), "nor does the database");

    let st = s.lock().unwrap();
    let code = st.code_headers.as_ref().unwrap();
    assert_eq!(code["AuthorizationType"], "ilink_bot_token");
    assert!(code.get("X-WECHAT-UIN").is_some() && code.get("Authorization").is_none());
    assert_eq!(code["iLink-App-ClientVersion"], ((2 << 16) | (4 << 8) | 10).to_string());
    let poll = st.poll_headers.as_ref().unwrap();
    assert_eq!(poll["iLink-App-Id"], "bot");
    assert!(poll.get("Authorization").is_none(), "a status poll carries the app's headers only");
    drop(st);
    assert!(app.channel_connect(ChannelKind::Wechat, Default::default()).is_err(), "one connection at a time");
}

#[tokio::test]
async fn the_number_goes_with_the_next_poll_and_a_wrong_one_is_asked_again() {
    let (url, s) = stand_in().await;
    let app = ready("pin", &url);
    s.lock().unwrap().statuses.push_back(json!({ "status": "need_verifycode" }));
    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    step_is(&app, "code").await;
    assert_eq!(wechat(&app)["binding"]["wrong"], false);
    assert!(app.channel_pin(ChannelKind::Wechat, "12a").is_err(), "digits only");
    let polled = s.lock().unwrap().polls.len();
    s.lock().unwrap().statuses.push_back(json!({ "status": "need_verifycode" }));
    app.channel_pin(ChannelKind::Wechat, "123456").unwrap();
    step_is(&app, "code").await;
    assert_eq!(wechat(&app)["binding"]["wrong"], true, "asked again: the number was wrong");
    assert!(s.lock().unwrap().polls[polled].ends_with("verify_code=123456"), "the next poll carries it");
    s.lock().unwrap().statuses.extend([json!({ "status": "scaned" }), confirmed(&url, "me")]);
    let polled = s.lock().unwrap().polls.len();
    app.channel_pin(ChannelKind::Wechat, "654321").unwrap();
    until("connected", || wechat(&app)["state"] == "connected").await;
    let polls = s.lock().unwrap().polls.clone();
    assert!(polls[polled].ends_with("verify_code=654321"));
    assert!(!polls[polled + 1].contains("verify_code"), "once accepted it is not sent again");
    assert!(!wechat(&app).to_string().contains("654321"), "nor kept");
}

#[tokio::test]
async fn codes_are_renewed_three_times_at_most() {
    let (url, s) = stand_in().await;
    let app = ready("expired", &url);
    s.lock().unwrap().statuses.extend([
        json!({ "status": "expired" }),
        json!({ "status": "verify_code_blocked" }),
        json!({ "status": "expired" }),
    ]);
    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    until("given up", || wechat(&app)["problem"].is_object()).await;
    assert_eq!(s.lock().unwrap().codes, 3, "the first code and two new ones");
    assert_eq!(wechat(&app)["state"], "off");
    assert!(wechat(&app)["problem"].to_string().contains("过期"));
}

#[tokio::test]
async fn a_redirect_moves_the_polls_and_a_bound_bot_is_said_so() {
    let (url, s) = stand_in().await;
    let (other, s2) = stand_in().await;
    let app = ready("redirect", &url);
    let host = other.strip_prefix("http://").unwrap();
    s.lock().unwrap().statuses.push_back(json!({ "status": "scaned_but_redirect", "redirect_host": host }));
    s2.lock().unwrap().statuses.push_back(confirmed(&other, "me"));
    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    until("connected", || wechat(&app)["state"] == "connected").await;
    assert!(!s2.lock().unwrap().polls.is_empty(), "polled where it was sent");
    assert_eq!(app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap().base_url, other);
    app.channel_disconnect(ChannelKind::Wechat).unwrap();

    s.lock().unwrap().statuses.push_back(json!({ "status": "binded_redirect" }));
    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    until("refused", || wechat(&app)["problem"].is_object()).await;
    assert!(wechat(&app)["problem"].to_string().contains("已经连在别处"));
    assert!(!app.k.cfg.layout.steward_channel("wechat").exists());

    // A confirmation whose address is not HTTPS is not kept.
    s.lock().unwrap().statuses.push_back(confirmed("http://ilinkai.example.test", "me"));
    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    until("refused", || wechat(&app)["problem"].is_object()).await;
    assert!(app.k.db.channel_link(ChannelKind::Wechat).unwrap().is_none());
}

#[tokio::test]
async fn only_the_person_who_scanned_is_answered_in_wechat() {
    let (url, s) = stand_in().await;
    let app = ready("answer", &url);
    connected(&app, &url, &s).await;
    let mut bots = said(7, "bot-1", "我自己", "ctx-x");
    bots["message_type"] = json!(2);
    // The answer waits until "typing" shows: one that comes sooner shows none.
    let go = app.k.cfg.layout.home().join("go");
    let slow = format!("wait {}", go.display());
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "get_updates_buf": "c1", "msgs": [
        said(5, "stranger", "call add_follow_up {\"text\":\"陌生人的跟进\"}", "ctx-x"),
        bots,
        said(6, "me", &slow, "ctx-me"),
    ]}));
    until("typing shown", || s.lock().unwrap().typing.contains(&1)).await;
    std::fs::write(&go, "").unwrap();
    until("answered", || !s.lock().unwrap().sent.is_empty()).await;
    let sent = s.lock().unwrap().sent[0]["msg"].clone();
    assert_eq!(sent["to_user_id"], "me");
    assert_eq!(sent["context_token"], "ctx-me", "back in the context of the message it answers");
    assert_eq!(sent["item_list"][0]["text_item"]["text"], "收到");
    assert_eq!(sent["message_type"], 2);
    let base = s.lock().unwrap().sent[0]["base_info"].clone();
    assert!(base["channel_version"].as_str().unwrap().starts_with("2.4.10/janus-"));
    assert_eq!(s.lock().unwrap().sent_headers.as_ref().unwrap()["Authorization"], "Bearer bt-very-secret");

    let texts: Vec<String> = app.k.db.messages(0).unwrap().into_iter().map(|m| m.text).collect();
    assert_eq!(texts, [slow.as_str(), "收到"], "nobody else's words reach the steward");
    assert!(app.k.db.follow_ups(0).unwrap().is_empty(), "nor wake it");
    let prompt = std::fs::read_to_string(app.k.cfg.layout.steward_tmp().join("start.json")).unwrap();
    assert!(prompt.contains("微信"), "it is told to answer in plain text for WeChat");
    until("typing hidden", || s.lock().unwrap().typing.ends_with(&[2])).await;

    until("delivered", || wechat_messages(&app).last().is_some_and(|m| m["delivery"].is_object())).await;
    let msgs = wechat_messages(&app);
    assert_eq!(msgs[0]["via"], "wechat");
    assert_eq!(msgs[0]["viaLabel"], "微信");
    assert_eq!(msgs[1]["delivery"]["text"], "已发回微信");
    assert_eq!(app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap().cursor, "c1");
    assert!(wechat(&app)["line"].as_str().unwrap().contains("，之后 24 小时内能回你"));
}

fn wechat_messages(app: &Steward) -> Vec<Value> {
    app.steward_view(Lang::Zh, None).unwrap()["messages"].as_array().unwrap().clone()
}

#[tokio::test]
async fn a_message_fetched_again_is_answered_once_and_receiving_resumes_from_the_cursor() {
    let (url, s) = stand_in().await;
    let app = ready("replay", &url);
    connected(&app, &url, &s).await;
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c1", "msgs": [said(9, "me", "第一句", "ctx")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    // Sent as far as Janus knows too: stopped before that, the answer is still `sending`, and the
    // restart sends it again by design (as a loaded machine showed, 2026-12-07).
    let said_id = app.k.db.messages(0).unwrap().into_iter().find(|m| m.text == "第一句").unwrap().id;
    until("recorded as sent", || {
        app.k.db.outbox(&said_id).unwrap().map(|s| s.outcome) == Some(crate::store::channels::Delivery::Sent)
    })
    .await;
    // A restart: the same home, receiving again from where it was kept.
    let again = test_app_with(app.k.cfg.layout.home(), |c| c.steward.wechat_url = url.clone());
    crate::testkit::stand_in_sidecar(&again);
    let old = app.state.channels.of(ChannelKind::Wechat).receiving.lock().unwrap().take().unwrap();
    old.poll.abort();
    old.answer.abort();
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c2", "msgs": [said(9, "me", "第一句", "ctx")] }));
    let before = s.lock().unwrap().cursors.len();
    again.channels_resume().unwrap();
    until("polled again", || s.lock().unwrap().cursors.len() > before + 1).await;
    assert_eq!(s.lock().unwrap().cursors[before], "c1", "it goes on from the cursor kept");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(s.lock().unwrap().sent.len(), 1, "the same message is not answered twice");
    assert_eq!(again.k.db.messages(0).unwrap().iter().filter(|m| m.text == "第一句").count(), 1);
}

#[tokio::test]
async fn what_cannot_be_read_is_said_so_and_a_late_answer_stays_on_the_mac() {
    let (url, s) = stand_in().await;
    let app = ready("late", &url);
    connected(&app, &url, &s).await;
    let mut odd = said(11, "me", "", "ctx");
    odd["item_list"] = json!([{ "type": 9, "place_item": {} }]);
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [odd] }));
    until("said so", || s.lock().unwrap().sent.len() == 1).await;
    assert!(s.lock().unwrap().sent[0].to_string().contains("暂时只能看文字、语音、图片和文件"));
    assert!(app.k.db.messages(0).unwrap().is_empty(), "nothing woke the steward");

    let mut old = said(12, "me", "昨天的问题", "ctx");
    old["create_time_ms"] = json!(janus_base::util::now_ms() - 25 * 3600 * 1000);
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [old] }));
    until("kept on the Mac", || wechat_messages(&app).last().is_some_and(|m| m["delivery"].is_object())).await;
    assert_eq!(wechat_messages(&app).last().unwrap()["delivery"]["text"], "没发回微信：已超过 24 小时");
    assert_eq!(s.lock().unwrap().sent.len(), 1, "nothing is sent past the 24 hours");
    let s = s.lock().unwrap();
    assert!(s.tickets == 0 && s.typing.is_empty(), "nor is typing shown, or its ticket asked for");
}

#[tokio::test]
async fn an_answer_wechat_cannot_take_is_tried_a_few_times_then_said_so() {
    let (url, s) = stand_in().await;
    let app = ready("network", &url);
    connected(&app, &url, &s).await;
    s.lock().unwrap().send_fails = 3;
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(21, "me", "在吗", "ctx")] }));
    until("said so", || wechat_messages(&app).last().is_some_and(|m| m["delivery"].is_object())).await;
    assert_eq!(wechat_messages(&app).last().unwrap()["delivery"]["text"], "没发回微信：连不上微信");
    assert!(s.lock().unwrap().sent.is_empty());
    let ids = s.lock().unwrap().send_ids.clone();
    assert_eq!(ids.len(), 3);
    assert!(ids.iter().all(|i| *i == ids[0]), "every try of one part is the same message to WeChat: {ids:?}");

    // Two tries fail, the third goes: one message, under the one id.
    s.lock().unwrap().send_fails = 2;
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(22, "me", "再试", "ctx")] }));
    until("sent", || s.lock().unwrap().sent.len() == 1).await;
    let ids = s.lock().unwrap().send_ids[3..].to_vec();
    assert_eq!(ids.len(), 3);
    assert!(ids.iter().all(|i| *i == ids[0]));
    assert_eq!(s.lock().unwrap().sent[0]["msg"]["client_id"], ids[0].as_str());
}

#[tokio::test]
async fn a_lapsed_token_pauses_an_hour_then_stops_after_one_more_try() {
    let (url, s) = stand_in().await;
    let app = ready("lapse", &url);
    connected(&app, &url, &s).await;
    s.lock().unwrap().updates.push_back(json!({ "ret": -14, "errmsg": "session timeout" }));
    until("lapsed", || wechat(&app)["state"] == "lapsed").await;
    let problem = wechat(&app)["problem"].clone();
    assert!(problem["fix"].as_str().unwrap().contains("一小时后会自动再试"), "{problem}");
    assert_eq!(problem["actions"][0]["to"]["kind"], "retry");
    let polled = s.lock().unwrap().cursors.len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(s.lock().unwrap().cursors.len(), polled, "nothing is asked during the hour");

    // The hour is over: one more try, which lapses again, and it stops.
    let id = app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap().id;
    app.k
        .db
        .set_channel_lapse(&id, Some(Lapsed { how: Lapse::Paused, at: janus_base::util::now_ms() - 2 * 3600 * 1000 }))
        .unwrap();
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "errcode": -14 }));
    app.channels_resume().unwrap();
    until("stopped", || {
        app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap().lapse.is_some_and(|x| x.how == Lapse::Stopped)
    })
    .await;
    let polled = s.lock().unwrap().cursors.len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(s.lock().unwrap().cursors.len(), polled, "stopped for good");
    assert!(wechat(&app)["problem"]["fix"].as_str().unwrap().contains("仍然失效"));

    // Connecting again replaces it.
    connected(&app, &url, &s).await;
    assert_eq!(app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap().lapse, None);
}

/// A lapse is kept with its time, both or neither: one stored without its time, or a lapse
/// Janus does not know, is an error where it is read, not a lapse of no time or none.
#[tokio::test]
async fn a_lapse_is_read_with_its_time_or_not_at_all() {
    let (url, s) = stand_in().await;
    let app = ready("lapse-pair", &url);
    connected(&app, &url, &s).await;
    let id = app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap().id;
    app.k.db.set_channel_lapse(&id, Some(Lapsed { how: Lapse::Paused, at: 7 })).unwrap();
    assert_eq!(
        app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap().lapse,
        Some(Lapsed { how: Lapse::Paused, at: 7 })
    );
    app.k.db.set_channel_lapse(&id, None).unwrap();
    let raw = |sql: &str| app.k.db.conn().query_row(sql, [], |r| r.get::<_, Option<i64>>(0)).unwrap();
    assert_eq!(raw("SELECT lapsed_at FROM steward_channels"), None, "no time left behind");
    app.k.db.conn().execute("UPDATE steward_channels SET lapse = 'paused'", []).unwrap();
    assert!(app.k.db.channel_link(ChannelKind::Wechat).is_err());
    app.k.db.conn().execute("UPDATE steward_channels SET lapse = 'gone', lapsed_at = 1", []).unwrap();
    assert!(app.k.db.channel_link(ChannelKind::Wechat).is_err());
}

#[tokio::test]
async fn disconnecting_withdrawing_consent_or_forgetting_stops_and_removes_the_token() {
    let (url, s) = stand_in().await;
    let app = ready("disconnect", &url);
    connected(&app, &url, &s).await;
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(31, "me", "记住这句", "ctx")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    until("told iLink", || s.lock().unwrap().notices.contains(&"stop")).await;
    assert!(!app.k.cfg.layout.steward_channel("wechat").exists());
    assert!(app.k.db.channel_link(ChannelKind::Wechat).unwrap().is_none());
    assert_eq!(wechat(&app)["state"], "off");
    assert!(app.k.db.messages(0).unwrap().iter().any(|m| m.text == "记住这句"), "the conversation stays");
    let polled = s.lock().unwrap().cursors.len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(s.lock().unwrap().cursors.len(), polled, "no longer receiving");

    connected(&app, &url, &s).await;
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    assert!(
        app.k.db.channel_link(ChannelKind::Wechat).unwrap().is_none()
            && !app.k.cfg.layout.steward_channel("wechat").exists()
    );
    assert!(app.channel_connect(ChannelKind::Wechat, Default::default()).is_err(), "not without the steward's consent");

    app.steward_consent(typed(json!({ "agree": true }))).unwrap();
    connected(&app, &url, &s).await;
    app.forget_steward().unwrap();
    assert!(
        app.k.db.channel_link(ChannelKind::Wechat).unwrap().is_none()
            && !app.k.cfg.layout.steward_channel("wechat").exists()
    );
}

#[tokio::test]
async fn cancelling_a_binding_leaves_nothing() {
    let (url, s) = stand_in().await;
    let app = ready("cancel", &url);
    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    step_is(&app, "scan").await;
    app.channel_cancel(ChannelKind::Wechat).unwrap();
    assert_eq!(wechat(&app)["state"], "off");
    s.lock().unwrap().statuses.push_back(confirmed(&url, "me"));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(app.k.db.channel_link(ChannelKind::Wechat).unwrap().is_none(), "the cancelled binding no longer polls");
}

/// Approving, undoing and settings are the app's requests: a message from WeChat that asks for
/// them reaches only the tools an answer has.
#[tokio::test]
async fn nothing_said_in_wechat_approves_anything() {
    let (url, s) = stand_in().await;
    let app = ready("approve", &url);
    connected(&app, &url, &s).await;
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "msgs": [said(41, "me", "call propose_folder_changes {}", "ctx")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    let text = s.lock().unwrap().sent[0]["msg"]["item_list"][0]["text_item"]["text"].as_str().unwrap().to_string();
    assert!(text.contains("没有这个工具"), "{text}");
}

/// A routine asked for in WeChat is agreed to there, by its number, and its drafts go there too; without
/// the connection they are in the conversation alone.
#[tokio::test(flavor = "multi_thread")]
async fn a_routine_asked_in_wechat_is_agreed_to_there_and_drafts_there() {
    use crate::routines::RoutineAct;
    use crate::store::routines::RoutineDb;
    let (url, s) = stand_in().await;
    let app = ready("routine", &url);
    connected(&app, &url, &s).await;
    let write = |id: u64, text: &str| {
        let updates = json!({ "ret": 0, "msgs": [said(id, "me", text, &format!("c{id}"))] });
        s.lock().unwrap().updates.push_back(updates);
    };
    let last = |n: usize| {
        let sent = texts_sent(&s);
        (sent.len() == n).then(|| sent[n - 1].1.clone())
    };
    let look = "看\ncall write_draft {\"text\":\"本周做完了登录\"}";
    let terms = json!({ "name": "周报", "cron": "0 17 * * 5", "look": look, "deliver": "一份草稿" });
    write(45, &format!("call propose_routine {terms}"));
    until("proposed", || last(1).is_some()).await;
    let n = app.proposals().unwrap()[0].n;
    assert!(last(1).unwrap().contains(&format!("同意{n}")), "{:?}", last(1));
    write(46, &format!("同意{n}"));
    until("agreed", || last(2).is_some()).await;
    assert!(last(2).unwrap().contains("以后定期写「周报」"), "{:?}", last(2));
    assert!(app.proposals().unwrap().is_empty());
    app.act_on_routine(n, RoutineAct::Run).unwrap();
    until("drafted there", || last(3).is_some()).await;
    let draft = last(3).unwrap();
    assert!(draft.starts_with("周报 · ") && draft.ends_with("本周做完了登录"), "{draft}");
    let shown =
        app.routine_drafts_view(n, None, Lang::Zh).unwrap().unwrap()["draft"]["meta"].as_str().unwrap().to_string();
    assert!(shown.contains("你让它写的，也放进了对话"), "{shown}");

    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    app.act_on_routine(n, RoutineAct::Run).unwrap();
    let drafts =
        || app.k.db.messages(0).unwrap().iter().filter(|m| m.kind == crate::store::MessageKind::Routine).count();
    until("drafted in the app", || drafts() == 2).await;
    assert_eq!(app.k.db.routine_runs(n, false, 9).unwrap().len(), 2);
    assert_eq!(texts_sent(&s).len(), 3, "nothing goes to WeChat any more");
}

/// Nobody but the person who scanned wakes the steward: a batch of only others' messages (and
/// the bot's own, from the person's id) is kept nowhere, answers nothing and sends nothing.
#[tokio::test]
async fn a_batch_of_strangers_wakes_nothing() {
    let (url, s) = stand_in().await;
    let app = ready("strangers", &url);
    connected(&app, &url, &s).await;
    let mut own = said(52, "me", "call add_follow_up {\"text\":\"机器人自己的\"}", "ctx");
    own["message_type"] = json!(2);
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "get_updates_buf": "c9", "msgs": [
        said(51, "stranger", "call add_follow_up {\"text\":\"陌生人的跟进\"}", "ctx-x"),
        own,
    ]}));
    until("kept the cursor", || app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap().cursor == "c9").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(app.k.db.messages(0).unwrap().is_empty());
    assert!(app.k.db.follow_ups(0).unwrap().is_empty());
    assert!(!app.k.cfg.layout.steward_tmp().join("start.json").exists(), "no wake at all");
    assert!(s.lock().unwrap().sent.is_empty() && s.lock().unwrap().typing.is_empty());
    assert_eq!(
        app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap().last_in,
        None,
        "nor does the 24 hours start"
    );
}

/// Two messages that come together go to the steward together and are answered together: one
/// answer, sent once, in the context of the newer, and noted as sent for both. A message after
/// that goes on from both and their answer.
#[tokio::test]
async fn messages_that_come_together_are_answered_together() {
    let (url, s) = stand_in().await;
    let app = ready("follow", &url);
    connected(&app, &url, &s).await;
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "msgs": [said(61, "me", "甲", "c1"), said(62, "me", "乙", "c2")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    assert_eq!(texts_sent(&s), [("c2".to_string(), "收到".to_string())], "once, where the newer came");
    until("noted for both", || {
        let msgs = wechat_messages(&app);
        msgs.len() == 3 && msgs[2]["delivery"]["text"] == "已发回微信"
    })
    .await;
    let texts: Vec<String> = wechat_messages(&app).iter().map(|m| m["text"].as_str().unwrap().to_string()).collect();
    assert_eq!(texts, ["甲", "乙", "收到"]);
    for m in app.k.db.messages(0).unwrap().iter().filter(|m| m.kind == crate::store::MessageKind::User) {
        assert_eq!(
            app.k.db.outbox(&m.id).unwrap().map(|s| s.outcome),
            Some(crate::store::channels::Delivery::Sent),
            "{}",
            m.text
        );
    }
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(63, "me", "丙", "c3")] }));
    until("answered again", || s.lock().unwrap().sent.len() == 2).await;
    let start: Value =
        serde_json::from_str(&std::fs::read_to_string(app.k.cfg.layout.steward_tmp().join("start.json")).unwrap())
            .unwrap();
    let history: Vec<&str> = start["history"].as_array().unwrap().iter().map(|m| m["text"].as_str().unwrap()).collect();
    assert_eq!(history.len(), 3, "both and their answer: {history:?}");
    assert!(history[0].ends_with("甲") && history[1].ends_with("乙") && history[2] == "收到", "{history:?}");
}

/// A cleared conversation stays cleared: WeChat sending the same messages again does not bring
/// them back, and a message waiting when it was cleared is not answered.
#[tokio::test]
async fn a_cleared_conversation_does_not_come_back_from_wechat() {
    let (url, s) = stand_in().await;
    let app = ready("clear", &url);
    connected(&app, &url, &s).await;
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(71, "me", "旧话", "ctx")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    until("idle", || *app.state.doing.lock().unwrap() == crate::agent::work::Doing::default()).await;
    app.clear_steward_messages().unwrap();
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(71, "me", "旧话", "ctx")] }));
    let polled = s.lock().unwrap().cursors.len();
    until("polled", || s.lock().unwrap().cursors.len() > polled + 1).await;
    assert!(app.k.db.messages(0).unwrap().is_empty(), "the replay stays out");
    assert_eq!(s.lock().unwrap().sent.len(), 1);

    // A message is kept, then the conversation is cleared before it is answered.
    let said_now = Steward::steward_said("清空前的", crate::store::Via::Channel(ChannelKind::Wechat), 0).unwrap();
    app.k.db.add_message(&said_now).unwrap();
    app.k.db.clear_conversation().unwrap();
    assert!(
        app.steward_answer(&said_now, || true).await.unwrap().is_none(),
        "not answered into a cleared conversation"
    );
    assert!(app.k.db.messages(0).unwrap().is_empty());
}

/// Whatever Janus was still to tell in WeChat goes with the conversation it was told in.
#[test]
fn what_waits_for_wechat_goes_with_a_cleared_conversation() {
    use crate::store::channels::{Delivery, OutboxKind, put_outbox_in};
    use crate::store::{Message, MessageKind, Via};
    let app = ready("clear-outbox", "http://127.0.0.1:9");
    let told = [
        (OutboxKind::Team, MessageKind::Team),
        (OutboxKind::Due, MessageKind::Due),
        (OutboxKind::Trouble, MessageKind::Trouble),
        (OutboxKind::Upgrade, MessageKind::Upgrade),
        (OutboxKind::Routine, MessageKind::Routine),
    ];
    let id = |k: OutboxKind| format!("m-{}", k.as_str());
    for (kind, as_message) in told {
        let m = Message {
            kind: as_message, id: id(kind), ..Steward::steward_said("说给用户的", Via::App, 0).unwrap()
        };
        app.k.db.add_message(&m).unwrap();
        put_outbox_in(&app.k.db.conn(), &m.id, ChannelKind::Wechat, kind, Delivery::Pending, m.at).unwrap();
        assert!(app.k.db.outbox_to_go(&m.id, ChannelKind::Wechat).unwrap().is_some(), "{kind:?} waits to go");
    }
    app.clear_steward_messages().unwrap();
    for (kind, _) in told {
        assert!(app.k.db.outbox_to_go(&id(kind), ChannelKind::Wechat).unwrap().is_none(), "{kind:?} no longer goes");
    }
}

/// Disconnecting while an answer is being written: it is kept on the Mac, not sent, and says why.
#[tokio::test]
async fn an_answer_half_written_when_disconnected_stays_on_the_mac() {
    let (url, s) = stand_in().await;
    let app = ready("half", &url);
    connected(&app, &url, &s).await;
    let go = app.k.cfg.layout.home().join("go");
    let slow = format!("wait {}", go.display());
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(81, "me", &slow, "c1")] }));
    until("answering", || app.state.doing.lock().unwrap().front_job() == Some(crate::agent::work::Job::Reply)).await;
    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    std::fs::write(&go, "").unwrap();
    until("kept", || wechat_messages(&app).len() == 2 && wechat_messages(&app)[1]["delivery"].is_object()).await;
    let msgs = wechat_messages(&app);
    let texts: Vec<&str> = msgs.iter().map(|m| m["text"].as_str().unwrap()).collect();
    assert_eq!(texts, [slow.as_str(), "收到"], "the answer under way is kept");
    assert_eq!(msgs[1]["delivery"]["text"], "没发回微信：微信已断开");
    assert!(msgs[0]["delivery"].is_null(), "the one answered says so under its answer");
}

/// A restart with a message waiting: it is answered after, in the context of the person's latest
/// message, while WeChat still takes a reply; past that, it is said on the Mac that it was not.
#[tokio::test]
async fn a_message_waiting_when_janus_stops_is_answered_after() {
    let (url, s) = stand_in().await;
    let app = ready("restart", &url);
    connected(&app, &url, &s).await;
    let go = app.k.cfg.layout.home().join("go");
    let slow = format!("wait {}", go.display());
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(91, "me", &slow, "c1")] }));
    until("answering", || app.state.doing.lock().unwrap().front_job() == Some(crate::agent::work::Job::Reply)).await;
    // Janus stops: the next start reads what was left.
    let old = app.state.channels.of(ChannelKind::Wechat).receiving.lock().unwrap().take().unwrap();
    old.poll.abort();
    old.answer.abort();
    app.end_steward_conversation();
    let again = test_app_with(app.k.cfg.layout.home(), |c| c.steward.wechat_url = url.clone());
    again.channels_resume().unwrap();
    std::fs::write(&go, "").unwrap();
    until("answered after the restart", || !s.lock().unwrap().sent.is_empty()).await;
    assert_eq!(texts_sent(&s)[0], ("c1".to_string(), "收到".to_string()));
    until("noted", || wechat_messages(&again).len() == 2).await;
    until("delivered", || wechat_messages(&again)[1]["delivery"]["text"] == "已发回微信").await;

    // Its 24 hours over by the next start, a message waiting is not answered. The hold goes
    // before the message comes: a wake that began first would answer it.
    std::fs::remove_file(&go).unwrap();
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(92, "me", &slow, "c2")] }));
    // This message's answer, not the last one's still settling.
    until("answering", || {
        wechat_messages(&again).len() == 3
            && again.state.doing.lock().unwrap().front_job() == Some(crate::agent::work::Job::Reply)
    })
    .await;
    let old = again.state.channels.of(ChannelKind::Wechat).receiving.lock().unwrap().take().unwrap();
    old.poll.abort();
    old.answer.abort();
    again.end_steward_conversation();
    let file = again.k.cfg.layout.steward_channel("wechat");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    v["contextAt"] = json!(janus_base::util::now_ms() - 25 * 3600 * 1000);
    janus_agents::environment::write_secrets(&file, &v).unwrap();
    let third = test_app_with(app.k.cfg.layout.home(), |c| c.steward.wechat_url = url.clone());
    third.channels_resume().unwrap();
    let msgs = wechat_messages(&third);
    assert_eq!(msgs.last().unwrap()["delivery"]["text"], "没回答：Janus 中途停了，这条不再回答");
    std::fs::write(&go, "").unwrap();
}

/// A restart after an answer was kept and before WeChat took it: the answer goes after, in the
/// context of the person's latest message and before the messages still waiting for theirs;
/// past the 24 hours, it is said under it that it was not sent. It never stays on its way.
#[tokio::test]
async fn an_answer_kept_but_not_sent_when_janus_stops_goes_after() {
    use crate::store::Via;
    use crate::store::channels::{Delivery, OutboxKind};
    let (url, s) = stand_in().await;
    let app = ready("restart-kept", &url);
    connected(&app, &url, &s).await;
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(95, "me", "早", "c1")] }));
    until("delivered", || wechat_messages(&app).get(1).is_some_and(|m| m["delivery"]["text"] == "已发回微信")).await;
    // A message whose answer is kept, then one still waiting for its answer; Janus stops.
    let stop_with_answer_kept = |app: &Arc<Steward>| {
        let old = app.state.channels.of(ChannelKind::Wechat).receiving.lock().unwrap().take().unwrap();
        old.poll.abort();
        old.answer.abort();
        let mut kept = Steward::steward_said("帮我查一下", Via::Channel(ChannelKind::Wechat), 0).unwrap();
        kept.at -= 2;
        app.k.db.add_message(&kept).unwrap();
        app.k.db.put_outbox(&kept.id, ChannelKind::Wechat, OutboxKind::Answer, Delivery::Pending, kept.at).unwrap();
        kept
    };
    let kept = stop_with_answer_kept(&app);
    let reply = app.steward_answer(&kept, || true).await.unwrap().unwrap();
    assert_eq!(app.k.db.outbox(&kept.id).unwrap().map(|s| s.outcome), Some(Delivery::Sending));
    let waiting = Steward::steward_said("还在吗", Via::Channel(ChannelKind::Wechat), 0).unwrap();
    app.k.db.add_message(&waiting).unwrap();
    app.k.db.put_outbox(&waiting.id, ChannelKind::Wechat, OutboxKind::Answer, Delivery::Pending, waiting.at).unwrap();

    let again = test_app_with(app.k.cfg.layout.home(), |c| c.steward.wechat_url = url.clone());
    again.channels_resume().unwrap();
    until("both sent", || s.lock().unwrap().sent.len() == 3).await;
    let texts = texts_sent(&s);
    assert_eq!(texts[1], ("c1".to_string(), reply.reply.text.clone()), "the answer kept goes first");
    assert_eq!(texts[2].0, "c1", "then the message waiting is answered");
    until("noted", || {
        [&kept.id, &waiting.id]
            .iter()
            .all(|id| again.k.db.outbox(id).unwrap().map(|s| s.outcome) == Some(Delivery::Sent))
    })
    .await;
    let under = |app: &Steward, id: &str| {
        wechat_messages(app).into_iter().find(|m| m["id"] == id).map(|m| m["delivery"]["text"].clone())
    };
    assert_eq!(under(&again, &reply.reply.id), Some(json!("已发回微信")));

    // Its 24 hours over by the next start, an answer kept does not go, and says so.
    let kept = stop_with_answer_kept(&again);
    let reply = again.steward_answer(&kept, || true).await.unwrap().unwrap();
    context_aged(&again, 25);
    let third = test_app_with(app.k.cfg.layout.home(), |c| c.steward.wechat_url = url.clone());
    third.channels_resume().unwrap();
    assert_eq!(third.k.db.outbox(&kept.id).unwrap().map(|s| s.outcome), Some(Delivery::Interrupted));
    assert_eq!(under(&third, &reply.reply.id), Some(json!("没发回微信：Janus 中途停了")));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(s.lock().unwrap().sent.len(), 3, "nothing more went");
}

/// A binding that was cancelled or replaced, or whose consent was withdrawn, keeps nothing even
/// when its confirmation comes after; nor does a confirmation that names someone no one scanned.
#[tokio::test]
async fn a_late_confirmation_of_an_old_binding_keeps_nothing() {
    let (url, s) = stand_in().await;
    let app = ready("late-confirm", &url);
    let bound = || -> Bound { Ilink::new(&url).unwrap().confirmed(&confirmed(&url, "me"), &url).unwrap() };
    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    step_is(&app, "scan").await;
    let first = app.state.channels.binding_era(ChannelKind::Wechat).unwrap();
    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    let e = app.bound(ChannelKind::Wechat, first, bound()).unwrap_err();
    assert!(format!("{e:#}").contains("取消"), "{e:#}");
    let second = app.state.channels.binding_era(ChannelKind::Wechat).unwrap();
    app.channel_cancel(ChannelKind::Wechat).unwrap();
    assert!(app.bound(ChannelKind::Wechat, second, bound()).is_err());

    app.channel_connect(ChannelKind::Wechat, Default::default()).unwrap();
    let third = app.state.channels.binding_era(ChannelKind::Wechat).unwrap();
    let mut settings = app.steward_settings().unwrap();
    settings.consented_at = None;
    app.k.db.put_app_setting(&settings, janus_base::util::now_ms()).unwrap();
    let e = app.bound(ChannelKind::Wechat, third, bound()).unwrap_err();
    assert!(format!("{e:#}").contains("同意"), "{e:#}");
    assert!(
        app.k.db.channel_link(ChannelKind::Wechat).unwrap().is_none()
            && !app.k.cfg.layout.steward_channel("wechat").exists()
    );
    assert!(s.lock().unwrap().notices.is_empty(), "nothing started receiving");
}

/// Janus stopped after the consent was withdrawn and before WeChat was disconnected: the next
/// start does not receive, and removes the row and the token.
#[tokio::test]
async fn a_start_after_the_consent_went_does_not_receive() {
    let (url, s) = stand_in().await;
    let app = ready("resume-withdrawn", &url);
    connected(&app, &url, &s).await;
    let mut settings = app.steward_settings().unwrap();
    settings.consented_at = None;
    app.k.db.put_app_setting(&settings, janus_base::util::now_ms()).unwrap();
    let old = app.state.channels.of(ChannelKind::Wechat).receiving.lock().unwrap().take().unwrap();
    old.poll.abort();
    old.answer.abort();
    let again = test_app_with(app.k.cfg.layout.home(), |c| c.steward.wechat_url = url.clone());
    again.channels_resume().unwrap();
    assert!(again.state.channels.of(ChannelKind::Wechat).receiving.lock().unwrap().is_none(), "nothing receives");
    assert!(
        again.k.db.channel_link(ChannelKind::Wechat).unwrap().is_none()
            && !again.k.cfg.layout.steward_channel("wechat").exists(),
        "both removed"
    );
}

/// The token's file and the row go together: a file of another bot, or one that cannot be read,
/// is no connection, is removed when Janus starts, and never stops a disconnect.
#[tokio::test]
async fn a_token_and_a_row_that_do_not_match_are_no_connection() {
    let (url, s) = stand_in().await;
    let app = ready("mismatch", &url);
    connected(&app, &url, &s).await;
    let file = app.k.cfg.layout.steward_channel("wechat");
    janus_agents::environment::write_secrets(&file, &json!({ "botId": "another-bot", "botToken": "t" })).unwrap();
    assert_eq!(wechat(&app)["state"], "off", "a token of another bot is not this connection's");
    let again = test_app_with(app.k.cfg.layout.home(), |c| c.steward.wechat_url = url.clone());
    again.channels_resume().unwrap();
    assert!(again.k.db.channel_link(ChannelKind::Wechat).unwrap().is_none() && !file.exists(), "both removed");

    connected(&app, &url, &s).await;
    std::fs::write(&file, "not json").unwrap();
    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    assert!(
        app.k.db.channel_link(ChannelKind::Wechat).unwrap().is_none() && !file.exists(),
        "an unreadable file is removed too"
    );
}

/// A batch as iLink sends it, holding message `id` from the person who scanned.
fn batch_of(id: u64) -> Batch {
    Batch {
        messages: vec![incoming(&said(id, "me", "旧连接收到的", "ctx"))],
        presses: vec![],
        cursor: "old-cursor".into(),
        next_wait: None,
    }
}

/// What receiving for a connection does after it was disconnected or replaced lands nowhere:
/// its batch, its cursor, its lapse, and starting it again.
#[tokio::test]
async fn an_old_connection_writes_nothing_once_it_is_gone() {
    let (url, s) = stand_in().await;
    let app = ready("stale", &url);
    connected(&app, &url, &s).await;
    let old = app.channel_creds(ChannelKind::Wechat).unwrap().unwrap();
    let old_conn = Conn { era: 0, channel: app.channel(ChannelKind::Wechat).unwrap(), creds: old };
    app.forget_steward().unwrap();
    assert!(app.keep_received(&old_conn, batch_of(101)).unwrap().is_none());
    assert!(app.k.db.messages(0).unwrap().is_empty(), "nothing comes back after everything was deleted");

    // The same ClawBot connected again: the earlier connection's batch, lapse and start do nothing.
    let app = ready("stale-2", &url);
    connected(&app, &url, &s).await;
    let now = app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap();
    let earlier = crate::store::channels::ChannelLink { id: "wx-earlier".into(), ..now.clone() };
    let old_conn = Conn { creds: Creds { link: earlier.clone(), ..old_conn.creds }, ..old_conn };
    assert!(app.keep_received(&old_conn, batch_of(102)).unwrap().is_none());
    app.k.db.set_channel_lapse(&earlier.id, Some(Lapsed { how: Lapse::Stopped, at: 1 })).unwrap();
    let after = app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap();
    assert_eq!((after.cursor.as_str(), after.lapse), (now.cursor.as_str(), None), "the new connection is untouched");
    assert!(app.k.db.messages(0).unwrap().is_empty());

    let era = app.state.channels.of(ChannelKind::Wechat).receiving.lock().unwrap().as_ref().unwrap().era;
    app.start_receiving(Creds { link: earlier, token: "t".into() }).unwrap();
    assert_eq!(
        app.state.channels.of(ChannelKind::Wechat).receiving.lock().unwrap().as_ref().unwrap().era,
        era,
        "a late start replaces nothing"
    );
    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    app.start_receiving(Creds { link: now, token: "t".into() }).unwrap();
    assert!(
        app.state.channels.of(ChannelKind::Wechat).receiving.lock().unwrap().is_none(),
        "nor starts after a disconnect"
    );
}

/// "Typing" stops with the answer: withdrawing consent while it thinks stops both, and what
/// waited says why.
#[tokio::test]
async fn typing_stops_when_the_answer_is_stopped() {
    let (url, s) = stand_in().await;
    let app = ready("typing", &url);
    connected(&app, &url, &s).await;
    let go = app.k.cfg.layout.home().join("go");
    let slow = format!("wait {}", go.display());
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "msgs": [said(111, "me", &slow, "c1"), said(112, "me", "后面的", "c2")] }));
    until("typing again", || s.lock().unwrap().typing.iter().filter(|t| **t == 1).count() >= 2).await;
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    let typed = s.lock().unwrap().typing.len();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(s.lock().unwrap().typing.len(), typed, "no more typing after the answer stopped");
    std::fs::write(&go, "").unwrap();
    let msgs = wechat_messages(&app);
    assert_eq!(msgs.len(), 2, "the answer under way was stopped");
    assert!(msgs.iter().all(|m| m["delivery"]["text"] == "没回答：微信已断开"), "{msgs:?}");
    until("idle", || *app.state.doing.lock().unwrap() == crate::agent::work::Doing::default()).await;
}

/// A message is decided when its turn comes: kept a day before it is answered (the conversation
/// goes on across days), it is answered; not when its caller no longer wants it.
#[tokio::test]
async fn an_answer_is_decided_when_its_turn_comes() {
    let (url, _s) = stand_in().await;
    let app = ready("turn", &url);
    let mut old = Steward::steward_said("昨天的", crate::store::Via::Channel(ChannelKind::Wechat), 0).unwrap();
    old.at -= 30 * 3600 * 1000;
    app.k.db.add_message(&old).unwrap();
    app.k.db.begin_conversation_at(old.at);
    assert!(app.steward_answer(&old, || true).await.unwrap().is_some(), "a message from a day before is answered");
    let later = Steward::steward_said("断开前收到的", crate::store::Via::Channel(ChannelKind::Wechat), 0).unwrap();
    app.k.db.add_message(&later).unwrap();
    assert!(app.steward_answer(&later, || false).await.unwrap().is_none(), "not when the caller no longer wants it");
}

/// Connecting again right after disconnecting: iLink hears the old connection stop before the
/// new one start, even when telling it the first takes a while.
#[tokio::test]
async fn a_quick_reconnect_says_stop_before_start() {
    let (url, s) = stand_in().await;
    let app = ready("reconnect", &url);
    connected(&app, &url, &s).await;
    until("started", || s.lock().unwrap().notices == ["start"]).await;
    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    connected(&app, &url, &s).await;
    until("started again", || s.lock().unwrap().notices.len() == 3).await;
    assert_eq!(s.lock().unwrap().notices, ["start", "stop", "start"]);

    // Three in a row, the first stop slower than the second: the last start waits for both.
    s.lock().unwrap().stop_delays.extend([1500, 0]);
    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    connected(&app, &url, &s).await;
    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    connected(&app, &url, &s).await;
    until("started a third time", || s.lock().unwrap().notices.len() == 6).await;
    assert_eq!(s.lock().unwrap().notices[3..], ["stop", "stop", "start"]);
}

/// Disconnecting lets the answer under way finish; withdrawing consent or forgetting the
/// steward after still stops it, and nothing of it is kept.
#[tokio::test]
async fn an_answer_left_by_a_disconnect_stops_when_consent_goes() {
    for forget in [false, true] {
        let (url, s) = stand_in().await;
        let app = ready(if forget { "left-forget" } else { "left-consent" }, &url);
        connected(&app, &url, &s).await;
        let go = app.k.cfg.layout.home().join("go");
        let slow = format!("wait {}", go.display());
        s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [said(121, "me", &slow, "c1")] }));
        until("answering", || app.state.doing.lock().unwrap().front_job() == Some(crate::agent::work::Job::Reply))
            .await;
        app.channel_disconnect(ChannelKind::Wechat).unwrap();
        if forget {
            app.forget_steward().unwrap();
        } else {
            app.steward_consent(typed(json!({ "agree": false }))).unwrap();
        }
        until("stopped", || *app.state.doing.lock().unwrap() == crate::agent::work::Doing::default()).await;
        std::fs::write(&go, "").unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let msgs = app.k.db.messages(0).unwrap();
        assert!(msgs.iter().all(|m| m.kind != crate::store::MessageKind::Reply), "no answer is kept: {msgs:?}");
    }
}

/// Clearing the conversation just as an answer begins: the answer has begun (it holds the
/// steward), so the clear is refused, never the answer let on with a message cleared.
#[tokio::test]
async fn a_clear_as_an_answer_begins_waits_for_it() {
    let (url, _s) = stand_in().await;
    let app = ready("clear-begin", &url);
    let said = Steward::steward_said("清空前", crate::store::Via::App, 0).unwrap();
    app.k.db.add_message(&said).unwrap();
    let clearing = Arc::new(Mutex::new(None));
    let (a, c) = (app.clone(), clearing.clone());
    let still = move || {
        // The clear comes while the answer checks whether to begin.
        let app = a.clone();
        c.lock().unwrap().replace(std::thread::spawn(move || app.clear_steward_messages().is_ok()));
        std::thread::sleep(Duration::from_millis(100));
        true
    };
    assert!(app.steward_answer(&said, still).await.unwrap().is_some(), "the answer begun is kept");
    let cleared = clearing.lock().unwrap().take().unwrap().join().unwrap();
    assert!(!cleared, "the clear was refused while it answered");
}

/// Two messages without an id, from the same person in the same millisecond, read as one: the
/// trade-off of naming them by sender and time (iLink's messages carry an id).
#[tokio::test]
async fn two_messages_without_an_id_in_one_millisecond_are_one() {
    let (url, s) = stand_in().await;
    let app = ready("no-id", &url);
    connected(&app, &url, &s).await;
    let mut a = said(0, "me", "第一句", "c1");
    let mut b = said(0, "me", "第二句", "c2");
    for m in [&mut a, &mut b] {
        m.as_object_mut().unwrap().remove("message_id");
        m["create_time_ms"] = json!(1_700_000_000_000_i64);
    }
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [a, b] }));
    until("kept", || !app.k.db.messages(0).unwrap().is_empty()).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let texts: Vec<String> = app
        .k
        .db
        .messages(0)
        .unwrap()
        .into_iter()
        .filter(|m| m.kind == crate::store::MessageKind::User)
        .map(|m| m.text)
        .collect();
    assert_eq!(texts, ["第一句"]);
}

/// Forgetting the steward while a tool is at work, and a binding confirmed meanwhile: once it
/// returns, no token, row or receiving is left of either connection.
#[tokio::test]
async fn forgetting_while_a_binding_completes_leaves_no_token() {
    let (url, s) = stand_in().await;
    let app = ready("forget-bind", &url);
    connected(&app, &url, &s).await;
    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    // A tool at work: a thread holds `acting` until told to let go.
    let (held, release) = (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
    let tool = {
        let (app, held) = (app.clone(), held.0);
        let release = release.1;
        std::thread::spawn(move || {
            let _acting = app.state.acting.lock().unwrap();
            held.send(()).unwrap();
            release.recv().ok();
        })
    };
    held.1.recv().unwrap();
    let forgetting = {
        let app = app.clone();
        std::thread::spawn(move || app.forget_steward().is_ok())
    };
    connected(&app, &url, &s).await;
    assert!(!forgetting.is_finished(), "forgetting waits for the tool at work");
    release.0.send(()).unwrap();
    tool.join().unwrap();
    assert!(tokio::task::spawn_blocking(move || forgetting.join().unwrap()).await.unwrap());
    assert!(!app.k.cfg.layout.steward_channel("wechat").exists(), "the token kept meanwhile is removed");
    assert!(app.k.db.channel_link(ChannelKind::Wechat).unwrap().is_none());
    assert!(app.state.channels.of(ChannelKind::Wechat).receiving.lock().unwrap().is_none());
    assert!(app.channel_connect(ChannelKind::Wechat, Default::default()).is_err(), "nothing connects after");
}

/// `data` encrypted the way the CDN keeps pictures: AES-128-ECB, PKCS7 padding.
pub(super) fn encrypted(data: &[u8], key: &[u8; 16]) -> Vec<u8> {
    use aes::cipher::{BlockCipherEncrypt, KeyInit};
    let pad = 16 - data.len() % 16;
    let mut out = data.to_vec();
    out.extend(std::iter::repeat_n(pad as u8, pad));
    let cipher = aes::Aes128::new(key.into());
    for block in out.as_chunks_mut::<16>().0 {
        cipher.encrypt_block(block.into());
    }
    out
}

#[tokio::test]
async fn a_picture_is_fetched_from_the_cdn_decrypted_and_shown_with_its_message() {
    use base64::Engine;
    let (url, s) = stand_in().await;
    let app = ready("pictures", &url);
    connected(&app, &url, &s).await;
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-a-photo".to_vec();
    let key = *b"0123456789abcdef";
    s.lock().unwrap().picture = encrypted(&png, &key);
    let picture = |media: Value, aeskey: Option<String>| {
        let mut item = json!({ "type": 2, "image_item": { "media": media } });
        if let Some(k) = aeskey {
            item["image_item"]["aeskey"] = json!(k);
        }
        item
    };
    let mut m = said(21, "me", "这是什么", "ctx");
    m["item_list"] = json!([
        { "type": 1, "text_item": { "text": "这是什么" } },
        picture(json!({ "full_url": format!("{url}/c2c/download?encrypted_query_param=p1") }), Some(janus_base::util::hex(&key))),
    ]);
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [m] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    assert_eq!(s.lock().unwrap().fetched, ["encrypted_query_param=p1"]);
    let start: Value =
        serde_json::from_str(&std::fs::read_to_string(app.k.cfg.layout.steward_tmp().join("start.json")).unwrap())
            .unwrap();
    let data = base64::engine::general_purpose::STANDARD.encode(&png);
    assert_eq!(start["images"], json!([{ "type": "image", "mimeType": "image/png", "data": data }]));
    let asked = app.k.db.messages(0).unwrap().into_iter().find(|m| m.text == "这是什么").unwrap();
    assert_eq!(app.steward_image(&asked.id, 1).unwrap(), Some(("image/png", png.clone())));

    // Pictures alone that do not come through: a wrong key (base64 of the raw 16 bytes) and an
    // address off Tencent's. Said so in WeChat without waking the steward, each named on the
    // Mac by the step that failed, never by where it was.
    let wrong = base64::engine::general_purpose::STANDARD.encode(b"fedcba9876543210");
    let mut m = said(22, "me", "", "ctx");
    m["item_list"] = json!([
        picture(json!({ "full_url": format!("{url}/c2c/download?encrypted_query_param=p2"), "aes_key": wrong }), None),
        picture(json!({ "full_url": "https://example.com/c2c/download?encrypted_query_param=p3" }), None),
    ]);
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [m] }));
    until("said so", || s.lock().unwrap().sent.len() == 2).await;
    assert!(s.lock().unwrap().sent[1].to_string().contains("图片没收下来"));
    assert_eq!(s.lock().unwrap().fetched.len(), 2, "nothing is fetched off Tencent's addresses");
    let last = app.k.db.messages(0).unwrap().into_iter().last().unwrap();
    assert!(last.images.is_empty());
    assert_eq!(last.text, "", "none of it is the person's word");
    assert!(last.note.contains("解密失败") && last.note.contains("地址不是微信的"), "{}", last.note);
    assert!(!last.note.contains("example.com") && !last.note.contains("p2"), "{}", last.note);
    assert!(!app.k.cfg.layout.steward_images().join(&last.id).exists());
}

/// The brief page's word on whether brief `id` went to WeChat, at the end of its line.
fn brief_sent(app: &Steward, id: &str) -> Option<String> {
    let view = app.steward_view(Lang::Zh, Some(id)).unwrap();
    let meta = view["brief"]["meta"].as_str().unwrap();
    ["已发到微信", "还没发到微信", "没发到微信"].iter().find_map(|w| meta.find(w)).map(|at| meta[at..].to_string())
}

fn texts_sent(s: &Shared) -> Vec<(String, String)> {
    let st = s.lock().unwrap();
    st.sent
        .iter()
        .map(|m| {
            let text = m["msg"]["item_list"][0]["text_item"]["text"].as_str().unwrap_or_default().to_string();
            (m["msg"]["context_token"].as_str().unwrap_or_default().to_string(), text)
        })
        .collect()
}

/// Make the person's latest message, as the brief knows it, `hours` old.
pub(super) fn context_aged(app: &Steward, hours: i64) {
    let file = app.k.cfg.layout.steward_channel("wechat");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    v["contextAt"] = json!(janus_base::util::now_ms() - hours * 3600 * 1000);
    janus_agents::environment::write_secrets(&file, &v).unwrap();
}

#[tokio::test]
async fn a_brief_goes_to_wechat_only_when_chosen_within_24_hours_and_else_when_the_person_next_writes() {
    use crate::store::channels::Delivery;
    let (url, s) = stand_in().await;
    let app = ready("brief", &url);
    let to = |app: &Steward| app.steward_view(Lang::Zh, None).unwrap()["setup"]["briefTo"][0].clone();
    assert_eq!((to(&app)["field"].as_str(), to(&app)["enabled"].as_bool()), (Some("briefPush"), Some(false)));
    assert!(app.save_steward_settings(typed(json!({ "briefPush": true }))).is_err(), "not before WeChat is connected");

    connected(&app, &url, &s).await;
    assert_eq!(to(&app)["enabled"], true);
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c1", "msgs": [said(1, "me", "你好", "ctx-1")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    let file = std::fs::read_to_string(app.k.cfg.layout.steward_channel("wechat")).unwrap();
    assert!(file.contains("ctx-1"), "the latest message's context is kept with the token");
    assert!(!app.steward_view(Lang::Zh, None).unwrap().to_string().contains("ctx-1"), "never in the view");

    // Off, as it starts: the brief stays on the Mac.
    let first = app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(app.k.db.outbox(&first).unwrap().map(|s| s.outcome), None);
    assert!(brief_sent(&app, &first).is_none());

    // Chosen, within the 24 hours: it goes at once, in the latest message's context.
    app.save_steward_settings(typed(json!({ "briefPush": true }))).unwrap();
    let second = app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string();
    until("the brief sent", || s.lock().unwrap().sent.len() == 2).await;
    let (context, text) = texts_sent(&s)[1].clone();
    let brief = app.k.db.message(&second).unwrap().unwrap();
    assert_eq!(context, "ctx-1");
    assert!(text.starts_with("今天的简报 · ") && text.ends_with(&brief.text), "named, then whole: {text}");
    until("noted", || brief_sent(&app, &second).as_deref() == Some("已发到微信")).await;

    // Past them: it waits, and goes first when the person next writes, then the answer.
    context_aged(&app, 25);
    let third = app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(app.k.db.outbox(&third).unwrap().map(|s| s.outcome), Some(Delivery::Pending));
    assert!(brief_sent(&app, &third).unwrap().starts_with("还没发到微信"));
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c2", "msgs": [said(2, "me", "在吗", "ctx-2")] }));
    until("the brief and the answer", || s.lock().unwrap().sent.len() == 4).await;
    let sent = texts_sent(&s);
    assert_eq!(sent[2].0, "ctx-2");
    assert!(sent[2].1.ends_with(&app.k.db.message(&third).unwrap().unwrap().text), "the brief first");
    assert_eq!(sent[3], ("ctx-2".to_string(), "收到".to_string()), "then the answer");
    until("noted", || {
        app.k.db.outbox(&third).unwrap().map(|s| s.outcome) == Some(crate::store::channels::Delivery::Sent)
    })
    .await;

    // Turned off: what waited does not go.
    context_aged(&app, 25);
    let fourth = app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string();
    app.save_steward_settings(typed(json!({ "briefPush": false }))).unwrap();
    assert_eq!(app.k.db.outbox(&fourth).unwrap().map(|s| s.outcome), None);
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c3", "msgs": [said(3, "me", "早", "ctx-3")] }));
    until("answered", || s.lock().unwrap().sent.len() == 5).await;
    assert_eq!(texts_sent(&s)[4].1, "收到", "only the answer");

    // Disconnected: one waiting is noted as not sent, and the kept context goes with the file.
    app.save_steward_settings(typed(json!({ "briefPush": true }))).unwrap();
    context_aged(&app, 25);
    let fifth = app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string();
    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    assert_eq!(app.k.db.outbox(&fifth).unwrap().map(|s| s.outcome), Some(Delivery::Disconnected));
    assert_eq!(brief_sent(&app, &fifth).as_deref(), Some("没发到微信：微信已断开"));
    assert!(!app.k.cfg.layout.steward_channel("wechat").exists());
    let sixth = app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string();
    assert_eq!(
        app.k.db.outbox(&sixth).unwrap().map(|s| s.outcome),
        Some(Delivery::Disconnected),
        "chosen but not connected"
    );
    assert_eq!(to(&app)["enabled"], true, "still chosen, so it can be turned off");
}

#[tokio::test]
async fn the_brief_written_again_today_is_the_one_that_goes_when_the_person_writes() {
    let (url, s) = stand_in().await;
    let app = ready("briefs-waiting", &url);
    connected(&app, &url, &s).await;
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c1", "msgs": [said(1, "me", "你好", "ctx-1")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    app.save_steward_settings(typed(json!({ "briefPush": true }))).unwrap();
    context_aged(&app, 30);
    let older = app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string();
    let newer = app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string();
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c2", "msgs": [said(2, "me", "在吗", "ctx-2")] }));
    until("the brief and the answer", || s.lock().unwrap().sent.len() == 3).await;
    assert!(texts_sent(&s)[1].1.ends_with(&app.k.db.message(&newer).unwrap().unwrap().text));
    assert!(
        app.k.db.outbox(&older).unwrap().is_none() && app.k.db.message(&older).unwrap().is_none(),
        "written again the same day, the earlier one is gone, and does not go"
    );

    // One waiting when Janus stopped goes when it starts again, while WeChat still takes it.
    context_aged(&app, 30);
    let waiting = app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string();
    context_aged(&app, 1);
    app.channels_resume().unwrap();
    until("sent after the start", || s.lock().unwrap().sent.len() == 4).await;
    assert_eq!(texts_sent(&s)[3].0, "ctx-2", "in the context kept");
    until("noted", || {
        app.k.db.outbox(&waiting).unwrap().map(|s| s.outcome) == Some(crate::store::channels::Delivery::Sent)
    })
    .await;
}

/// Project `ws`, there: of one that is not, what the steward sent there is not written back.
fn with_project(app: &Steward) {
    let ws = janus_library::project::Project { id: "ws".into(), name: "ws".into(), ..Default::default() };
    app.k.db.put(&ws, 0).unwrap();
}

/// A team of project `project`, as a dispatch goes to it.
fn to_team(project: &str) -> crate::store::projects::DispatchTo {
    crate::store::projects::DispatchTo { project: project.into(), who: janus_model::who::Who::Preset("p-ws".into()) }
}

/// What a team's run asked from WeChat delivers goes back to WeChat: at once within the 24 hours,
/// else when the person next writes; one asked from the app stays in the app.
#[tokio::test]
async fn a_team_delivery_goes_back_where_it_was_asked() {
    use crate::store::Via;
    use crate::store::channels::Delivery;
    use crate::store::projects::{Dispatch, DispatchState, TeamMessageKind};
    use janus_model::record::log::Event;
    let (url, s) = stand_in().await;
    let app = ready("team-notes", &url);
    with_project(&app);
    connected(&app, &url, &s).await;
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c1", "msgs": [said(1, "me", "你好", "ctx-1")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    let passed = |run: &str, via: Via| {
        app.k.db.insert_record(run, RecordKind::Goal, "修好白屏", "/tmp", &json!({}), 1).unwrap();
        let d = Dispatch {
            id: format!("d-{run}"),
            asked: crate::store::projects::Asked::Message(crate::store::projects::Said {
                id: "u1".into(),
                via,
                at: 1,
                words: "修白屏".into(),
            }),
            to: to_team("ws"),
            goal: "修好白屏".into(),
            state: DispatchState::Dispatched,
            code: None,
            run: Some(run.into()),
            created_at: 1,
            decided_at: Some(1),
            chat_sends: 0,
            files: vec![],
        };
        app.k.db.put_dispatch(&d).unwrap();
    };
    let delivered = |run: &str, seq: i64| Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: run.into(),
        seq,
        ts: 1,
        kind: "run.delivered".into(),
        actor: "janus".into(),
        to: None,
        subtask: None,
        attempt: None,
        text: "交付".into(),
        data: Some(json!({ "headline": "**修好了。**", "summary": "**修好了。**", "changed": ["a.js", "b.js"],
                          "decisions": ["要不要加进 `CI`？"], "merge": { "note": "已合并到 main。" } })),
    };
    let note_of = |run: &str| {
        let m = app.k.db.messages(0).unwrap().into_iter().find(|m| {
            app.k.db.team_message(&m.id).unwrap().is_some_and(|n| n.run == run && n.kind == TeamMessageKind::Delivered)
        });
        m.map(|m| (m.clone(), app.k.db.team_message(&m.id).unwrap().unwrap()))
    };

    passed("r-wx", Via::Channel(ChannelKind::Wechat));
    app.note_team_event(&delivered("r-wx", 5)).unwrap();
    until("sent to WeChat", || s.lock().unwrap().sent.len() == 2).await;
    let (m, _) = note_of("r-wx").unwrap();
    for part in ["**修好了。**", "已合并到 main。", "\n\n改了 2 个文件。\n\n", "\n\n- 要不要加进 `CI`？"]
    {
        assert!(m.text.contains(part), "{part}: {}", m.text);
    }
    // Where the rest is, only for who reads it away from the computer.
    let there = janus_base::here!("详情在 Mac 上的任务页。");
    assert!(!m.text.contains(&there), "{}", m.text);
    // WeChat draws no Markdown.
    let sent = |text: &str| format!("{}\n{there}", text.replace(['*', '`'], ""));
    assert_eq!(texts_sent(&s)[1], ("ctx-1".to_string(), sent(&m.text)));
    until("noted", || note_of("r-wx").unwrap().1.sent.map(|s| s.outcome) == Some(Delivery::Sent)).await;
    app.note_team_event(&delivered("r-wx", 5)).unwrap();
    assert_eq!(
        app.k.db.messages(0).unwrap().iter().filter(|m| m.kind == crate::store::MessageKind::Team).count(),
        1,
        "once"
    );

    // Past the 24 hours it waits for the person's next message.
    context_aged(&app, 30);
    passed("r-late", Via::Channel(ChannelKind::Wechat));
    app.note_team_event(&delivered("r-late", 5)).unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(note_of("r-late").unwrap().1.sent.map(|s| s.outcome), Some(Delivery::Pending));
    assert_eq!(s.lock().unwrap().sent.len(), 2);
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c2", "msgs": [said(2, "me", "在吗", "ctx-2")] }));
    until("the note, then the answer", || s.lock().unwrap().sent.len() == 4).await;
    assert_eq!(texts_sent(&s)[2].1, sent(&note_of("r-late").unwrap().0.text));

    // Asked from the app, it stays in the app.
    passed("r-app", Via::App);
    app.note_team_event(&delivered("r-app", 5)).unwrap();
    assert_eq!(note_of("r-app").unwrap().1.sent, None);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(s.lock().unwrap().sent.len(), 4);

    // The conversation cleared, an event seen again is not noted again, and numbers go on.
    let top = app.k.db.next_team_message().unwrap();
    app.clear_steward_messages().unwrap();
    app.note_team_event(&delivered("r-app", 5)).unwrap();
    assert!(note_of("r-app").is_none(), "not written again");
    assert_eq!(app.k.db.next_team_message().unwrap(), top);

    // Of a project removed since, nothing of what it sent there is noted.
    app.library.begin_deletion("ws").unwrap();
    passed("r-gone", Via::App);
    app.note_team_event(&delivered("r-gone", 5)).unwrap();
    assert!(note_of("r-gone").is_none());
}

/// A run's note written while the token is paused for its hour waits, and goes once WeChat
/// takes the token again.
#[tokio::test]
async fn a_note_waits_out_a_paused_token() {
    use crate::store::Via;
    use crate::store::channels::Delivery;
    use crate::store::projects::{Dispatch, DispatchState, TeamMessageKind};
    use janus_model::record::log::Event;
    let (url, s) = stand_in().await;
    let app = ready("paused-note", &url);
    with_project(&app);
    connected(&app, &url, &s).await;
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c1", "msgs": [said(1, "me", "你好", "ctx-1")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    s.lock().unwrap().updates.push_back(json!({ "ret": -14, "errmsg": "session timeout" }));
    until("lapsed", || wechat(&app)["state"] == "lapsed").await;

    app.k.db.insert_record("r-p", RecordKind::Goal, "修好白屏", "/tmp", &json!({}), 1).unwrap();
    let d = Dispatch {
        id: "d-p".into(),
        asked: crate::store::projects::Asked::Message(crate::store::projects::Said {
            id: "u1".into(),
            via: Via::Channel(ChannelKind::Wechat),
            at: 1,
            words: "修白屏".into(),
        }),
        to: to_team("ws"),
        goal: "修好白屏".into(),
        state: DispatchState::Dispatched,
        code: None,
        run: Some("r-p".into()),
        created_at: 1,
        decided_at: Some(1),
        chat_sends: 0,
        files: vec![],
    };
    app.k.db.put_dispatch(&d).unwrap();
    let e = Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: "r-p".into(),
        seq: 5,
        ts: 1,
        kind: "run.delivered".into(),
        actor: "janus".into(),
        to: None,
        subtask: None,
        attempt: None,
        text: "交付".into(),
        data: Some(json!({ "headline": "修好了。", "summary": "修好了。" })),
    };
    app.note_team_event(&e).unwrap();
    let note = || {
        let m = app.k.db.messages(0).unwrap().into_iter().find(|m| m.kind == crate::store::MessageKind::Team).unwrap();
        app.k.db.team_message(&m.id).unwrap().unwrap()
    };
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!((note().kind, note().sent.map(|s| s.outcome)), (TeamMessageKind::Delivered, Some(Delivery::Pending)));
    assert_eq!(s.lock().unwrap().sent.len(), 1, "nothing goes while paused");

    // The hour is over and WeChat takes the token again: the note goes.
    let id = app.k.db.channel_link(ChannelKind::Wechat).unwrap().unwrap().id;
    app.k
        .db
        .set_channel_lapse(&id, Some(Lapsed { how: Lapse::Paused, at: janus_base::util::now_ms() - 2 * 3600 * 1000 }))
        .unwrap();
    s.lock().unwrap().updates.push_back(json!({ "ret": 0, "get_updates_buf": "c2", "msgs": [] }));
    app.channels_resume().unwrap();
    until("sent after", || s.lock().unwrap().sent.len() == 2).await;
    until("noted", || note().sent.map(|s| s.outcome) == Some(Delivery::Sent)).await;
}

/// Teams' notes that waited while WeChat took nothing go as one message when the person next
/// writes: a line each, and how to answer one; a request dealt with meanwhile is not sent.
#[tokio::test]
async fn notes_that_waited_go_as_one_and_what_was_dealt_with_stays() {
    use crate::store::channels::Delivery;
    use crate::store::projects::{Dispatch, DispatchState, TeamMessage, TeamMessageKind};
    use crate::store::{Message, MessageKind, Via};
    use janus_model::record::log::Event;
    let (url, s) = stand_in().await;
    let app = ready("team-digest", &url);
    with_project(&app);
    connected(&app, &url, &s).await;
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c1", "msgs": [said(1, "me", "你好", "ctx-1")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    context_aged(&app, 30);
    for run in ["r-a", "r-b"] {
        app.k.db.insert_record(run, RecordKind::Goal, &format!("修 {run}"), "/tmp", &json!({}), 1).unwrap();
        let d = Dispatch {
            id: format!("d-{run}"),
            asked: crate::store::projects::Asked::Message(crate::store::projects::Said {
                id: "u1".into(),
                via: Via::Channel(ChannelKind::Wechat),
                at: 1,
                words: "修".into(),
            }),
            to: to_team("ws"),
            goal: format!("修 {run}"),
            state: DispatchState::Dispatched,
            code: None,
            run: Some(run.into()),
            created_at: 1,
            decided_at: Some(1),
            chat_sends: 0,
            files: vec![],
        };
        app.k.db.put_dispatch(&d).unwrap();
        let e = Event {
            owner: janus_model::record::LogOwner::Run,
            record_id: run.into(),
            seq: 5,
            ts: 1,
            kind: "run.failed".into(),
            actor: "janus".into(),
            to: None,
            subtask: None,
            attempt: None,
            text: "失败".into(),
            data: Some(json!({ "error": "坏了" })),
        };
        app.note_team_event(&e).unwrap();
    }
    // A question that was answered on the Mac before WeChat took anything: it asks no more.
    app.k.db.insert_record("r-q", RecordKind::Goal, "问", "/tmp", &json!({}), 1).unwrap();
    let n = app.k.db.next_team_message().unwrap();
    let m = Message {
        id: "n-q".into(),
        kind: MessageKind::Team,
        text: format!("「ws」项目的团队「临时队伍」 · 提问 #{n} · 问\n用 A 还是 B？"),
        at: janus_base::util::now_ms(),
        via: Via::Channel(ChannelKind::Wechat),
        images: vec![],
        files: vec![],
        forwarded: None,
        note: String::new(),
        looked: vec![],
        calls: vec![],
        pages: vec![],
    };
    let t = TeamMessage {
        message: m.id.clone(),
        run: "r-q".into(),
        seq: 3,
        kind: TeamMessageKind::Question,
        n,
        key: Some("q-1".into()),
        sent: Some(Sent { channel: ChannelKind::Wechat, outcome: Delivery::Pending, at: 1 }),
    };
    app.k.db.add_team_messages(&m, &[t]).unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(s.lock().unwrap().sent.len(), 1, "nothing goes past the 24 hours");

    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c2", "msgs": [said(2, "me", "在吗", "ctx-2")] }));
    until("the notes in one, then the answer", || s.lock().unwrap().sent.len() == 3).await;
    let (context, digest) = texts_sent(&s)[1].clone();
    assert_eq!(context, "ctx-2");
    assert!(
        digest.starts_with("期间有 2 件事：\n- 「ws」项目的团队「临时队伍」 · 失败 · 修 r-a\n- 「ws」项目的团队「临时队伍」 · 失败 · 修 r-b\n"),
        "{digest}"
    );
    assert!(!digest.contains("用 A 还是 B"), "{digest}");
    let outcome = |id: &str| app.k.db.outbox(id).unwrap().map(|s| s.outcome);
    until("noted", || {
        app.k
            .db
            .messages(0)
            .unwrap()
            .iter()
            .filter(|m| m.kind == MessageKind::Team && m.id != "n-q")
            .all(|m| outcome(&m.id) == Some(Delivery::Merged))
    })
    .await;
    assert_eq!(outcome("n-q"), Some(Delivery::Settled));
    let said =
        |id: &str| wechat_messages(&app).into_iter().find(|m| m["id"] == id).unwrap()["parts"]["delivery"].clone();
    let together = wechat_messages(&app)
        .into_iter()
        .filter(|m| m["kind"] == "team" && m["id"] != "n-q")
        .map(|m| m["parts"]["delivery"].clone());
    for card in together {
        assert_eq!(card, json!({ "ok": true, "text": "已和期间的其他消息合成一条发到微信" }));
    }
    assert_eq!(said("n-q"), json!({ "ok": false, "text": "没发到微信：已经处理过了" }));
    // A brief says it at the end of a line, a card on its own.
    let sent = Sent { channel: ChannelKind::Wechat, outcome: Delivery::Sent, at: 1 };
    assert_eq!(crate::view::brief_delivery(sent, Lang::En), "sent to WeChat");
    assert_eq!(crate::view::note_delivery(sent, Lang::En)["text"], "Sent to WeChat");
}

/// Teams' notes caught up after a restart: those told in WeChat go in one message, one told in
/// the app only goes apart and never to WeChat; when the person next writes, the digest of what
/// waited has a line for each thing the caught-up message tells of.
#[tokio::test]
async fn caught_up_notes_keep_wechat_and_the_app_apart() {
    use crate::store::channels::Delivery;
    use crate::store::projects::{Asked, Dispatch, DispatchState, Said};
    use crate::store::{MessageKind, Via};
    use janus_model::record::log::Event;
    let (url, s) = stand_in().await;
    let app = ready("team-catch-up", &url);
    with_project(&app);
    connected(&app, &url, &s).await;
    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c1", "msgs": [said(1, "me", "你好", "ctx-1")] }));
    until("answered", || s.lock().unwrap().sent.len() == 1).await;
    context_aged(&app, 30);
    let failed = |run: &str, ts: i64| Event {
        owner: janus_model::record::LogOwner::Run,
        record_id: run.into(),
        seq: 5,
        ts,
        kind: "run.failed".into(),
        actor: "janus".into(),
        to: None,
        subtask: None,
        attempt: None,
        text: "失败".into(),
        data: Some(json!({ "error": "坏了" })),
    };
    for (run, via) in [
        ("r-d", Via::Channel(ChannelKind::Wechat)),
        ("r-a", Via::Channel(ChannelKind::Wechat)),
        ("r-b", Via::Channel(ChannelKind::Wechat)),
        ("r-c", Via::App),
    ] {
        app.k.db.insert_record(run, RecordKind::Goal, &format!("修 {run}"), "/tmp", &json!({}), 1).unwrap();
        let d = Dispatch {
            id: format!("d-{run}"),
            asked: Asked::Message(Said { id: "u1".into(), via, at: 1, words: "修".into() }),
            to: to_team("ws"),
            goal: format!("修 {run}"),
            state: DispatchState::Dispatched,
            code: None,
            run: Some(run.into()),
            created_at: 1,
            decided_at: Some(1),
            chat_sends: 0,
            files: vec![],
        };
        app.k.db.put_dispatch(&d).unwrap();
    }
    // One told as it happened, the others written while nothing listened.
    app.note_team_event(&failed("r-d", 1)).unwrap();
    let now = janus_base::util::now_ms();
    for run in ["r-a", "r-b", "r-c"] {
        app.k.db.insert_event(&failed(run, now)).unwrap();
    }
    app.catch_up_team_messages(now - 1000).unwrap();
    let notes: Vec<_> = app.k.db.messages(0).unwrap().into_iter().filter(|m| m.kind == MessageKind::Team).collect();
    assert_eq!(notes.len(), 3, "{notes:?}");
    let both = notes.iter().find(|m| m.text.starts_with("期间有 2 件事：")).expect("the two told in WeChat as one");
    assert!(
        both.text.contains("修 r-a") && both.text.contains("修 r-b") && !both.text.contains("修 r-c"),
        "{}",
        both.text
    );
    assert_eq!(both.via, Via::Channel(ChannelKind::Wechat));
    let alone = notes.iter().find(|m| m.text.contains("修 r-c")).unwrap();
    assert!(alone.text.starts_with("「ws」项目的团队「临时队伍」 · 失败 · 修 r-c"), "{}", alone.text);
    assert_eq!((alone.via, app.k.db.outbox(&alone.id).unwrap()), (Via::App, None), "the app's alone, not to WeChat");

    s.lock()
        .unwrap()
        .updates
        .push_back(json!({ "ret": 0, "get_updates_buf": "c2", "msgs": [said(2, "me", "在吗", "ctx-2")] }));
    until("the notes in one, then the answer", || s.lock().unwrap().sent.len() == 3).await;
    let (_, digest) = texts_sent(&s)[1].clone();
    assert!(
        digest.starts_with(
            "期间有 3 件事：\n- 「ws」项目的团队「临时队伍」 · 失败 · 修 r-d\n- 「ws」项目的团队「临时队伍」 · 失败 · 修 r-a\n- 「ws」项目的团队「临时队伍」 · 失败 · 修 r-b\n"
        ),
        "{digest}"
    );
    assert!(!digest.contains("修 r-c") && !digest.contains("期间有 2 件事"), "{digest}");
    until("noted", || app.k.db.outbox(&both.id).unwrap().map(|s| s.outcome) == Some(Delivery::Merged)).await;
}
