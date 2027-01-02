//! The steward over Telegram, against a stand-in on the loopback (`testkit::telegram`): binding with a token
//! and a code of ours, only the person heard, each message answered once, pictures, long and
//! formatted answers, and what stops receiving for a while or for good. With WeChat beside it, what nobody
//! asked for goes to one of them, and answers go where the question came from. What its buttons do is
//! tested with real runs (`tests/flow/steward_telegram.rs` of the service).

use super::wechat;
use crate::Steward;
use crate::store::StewardDb;
use crate::store::channels::{ChannelKind, ChannelsDb, Delivery, Lapse};
use crate::testkit::telegram::{ME, SECRET, STRANGER, TOKEN, Telegram, code_in, page};
use crate::testkit::{steward_with, typed};
use janus_base::lang::Lang;
use janus_base::testkit::until;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// A steward set up whose Telegram is `t` and whose WeChat is at `wechat`.
pub(super) fn over(home: &Path, t: &Telegram, wechat: &str) -> Arc<Steward> {
    let app = steward_with(home, |c| {
        c.steward.telegram_url = t.url.clone();
        if !wechat.is_empty() {
            c.steward.wechat_url = wechat.to_string();
        }
    });
    crate::testkit::stand_in_sidecar(&app);
    app
}

pub(super) fn ready(name: &str, t: &Telegram, wechat: &str) -> Arc<Steward> {
    let app = over(&janus_base::testkit::scratch::dir(&format!("telegram-{name}")).join("home"), t, wechat);
    crate::testkit::set_up(&app, json!({}));
    app
}

fn connect(app: &Arc<Steward>, token: &str) {
    app.channel_connect(ChannelKind::Telegram, typed(json!({ "way": "bot", "given": { "token": token } }))).unwrap();
}

async fn step_is(app: &Steward, step: &str) {
    until(step, || page(app)["binding"]["step"] == step).await;
}

/// The binding ended without a connection: what the page says of it.
async fn ended(app: &Steward) -> String {
    until("ended", || page(app)["problem"].is_object()).await;
    assert_eq!(page(app)["state"], "off");
    assert!(!app.k.cfg.layout.steward_channel("telegram").exists());
    page(app)["problem"].to_string()
}

pub(super) fn words(app: &Steward) -> Vec<String> {
    app.k.db.messages(0).unwrap().into_iter().map(|m| m.text).collect()
}

/// What became of the answer to the person's message `text`.
pub(super) fn became(app: &Steward, text: &str) -> Option<Delivery> {
    let m = app.k.db.messages(0).unwrap().into_iter().find(|m| m.text == text)?;
    app.k.db.outbox(&m.id).unwrap().map(|s| s.outcome)
}

/// Stop receiving, as the end of the process does.
pub(super) fn stop(app: &Steward) {
    let old = app.state.channels.of(ChannelKind::Telegram).receiving.lock().unwrap().take().unwrap();
    old.poll.abort();
    old.answer.abort();
}

#[tokio::test]
async fn binding_takes_a_token_a_code_and_the_persons_yes() {
    let t = Telegram::start().await;
    let app = ready("bind", &t, "");
    let off = page(&app);
    assert_eq!((off["state"].as_str(), off["ways"][0]["inputs"][0]["secret"].as_bool()), (Some("off"), Some(true)));
    let intro = off["intro"].to_string();
    assert!(intro.contains("不是端到端加密") && intro.contains("Telegram 的服务器"), "{intro}");

    connect(&app, TOKEN);
    step_is(&app, "scan").await;
    let binding = page(&app)["binding"].clone();
    let first = code_in(&binding);
    assert_eq!(binding["qr"], binding["link"]["url"]);
    assert!(binding["qr"].as_str().unwrap().starts_with("https://t.me/my_janus_bot?start=") && first.len() == 32);

    // None of these is an answer: no code, a wrong one, in a group, and one that is over.
    t.says("/start");
    t.says("/start 00000000000000000000000000000000");
    t.message(ME, -100, json!({ "text": format!("/start {first}") }));
    until("another code", || !matches!(code_in(&page(&app)["binding"]), c if c == first || c.is_empty())).await;
    t.says(&format!("/start {first}"));
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(page(&app)["binding"]["step"], "scan", "a code that is over binds nobody");

    // Somebody with the code is shown by name, and is nobody until the person says so.
    answer_the_code(&app, &t).await;
    assert_eq!(page(&app)["binding"]["who"]["name"], "小明（@ming）");
    assert!(page(&app)["title"].as_str().unwrap().contains("小明（@ming）"));
    assert!(app.k.db.channel_link(ChannelKind::Telegram).unwrap().is_none(), "not before they say so");
    until("told on the phone", || t.script().texts().iter().any(|m| m.contains("确认是你"))).await;
    // Written before it was confirmed: answered once it is.
    t.says("在吗");
    app.channel_confirm(ChannelKind::Telegram).unwrap();
    until("connected", || page(&app)["state"] == "connected").await;
    assert!(app.channel_confirm(ChannelKind::Telegram).is_err(), "nothing to confirm any more");
    until("answered", || t.script().texts().last().is_some_and(|m| m == "收到")).await;
    assert!(t.script().sent.values().all(|m| m["chat_id"] == "42"), "{:?}", t.script().sent);
    assert_eq!(words(&app), ["在吗", "收到"]);

    let link = app.k.db.channel_link(ChannelKind::Telegram).unwrap().unwrap();
    assert_eq!((link.user_id.as_str(), link.bot_name.as_str()), ("42", "@my_janus_bot"));
    let shown = page(&app);
    assert_eq!(shown["title"], "已连接 · @my_janus_bot");
    assert!(shown["line"].as_str().unwrap().ends_with(" · 只认你的账号小明（@ming）"), "{shown}");

    // The token is in its file alone.
    let file = app.k.cfg.layout.steward_channel("telegram");
    assert!(janus_base::testkit::system::is_owner_only(&file));
    assert!(std::fs::read_to_string(&file).unwrap().contains(SECRET));
    assert!(!app.steward_view(Lang::Zh, None).unwrap().to_string().contains(SECRET));
    assert!(!format!("{link:?}").contains(SECRET));
    for file in walk(app.k.cfg.layout.home()).iter().filter(|f| !f.ends_with("telegram.json")) {
        let held = std::fs::read(file).unwrap_or_default();
        assert!(!held.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()), "{}", file.display());
    }
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    entries.flat_map(|p| if p.is_dir() && !p.is_symlink() { walk(&p) } else { vec![p] }).collect()
}

/// What is no token is not sent anywhere; one revoked, a bot with a webhook and one that another
/// program receives for are each said so, and nothing is changed at Telegram.
#[tokio::test]
async fn a_bot_that_cannot_be_used_is_said_so() {
    let t = Telegram::start().await;
    let app = ready("refused", &t, "");
    let ask = |given: Value| app.channel_connect(ChannelKind::Telegram, typed(json!({ "given": given })));
    assert!(ask(json!({})).unwrap_err().to_string().contains("先填上机器人的令牌"));
    assert!(ask(json!({ "token": "1".repeat(5000) })).is_err());
    let way = typed(json!({ "way": "other", "given": { "token": TOKEN } }));
    assert!(app.channel_connect(ChannelKind::Telegram, way).is_err());

    for bad in ["hello", "123:../getMe?x=AAEabcdefghijklmnopqrstuvwxyz"] {
        connect(&app, bad);
        assert!(ended(&app).await.contains("令牌不对"));
        app.channel_cancel(ChannelKind::Telegram).unwrap();
    }
    assert!(t.script().calls.is_empty(), "nothing went out");

    t.script().revoked = true;
    connect(&app, TOKEN);
    let said = ended(&app).await;
    assert!(said.contains("令牌不对") && !said.contains(SECRET), "{said}");
    t.script().revoked = false;

    t.script().webhook = "https://elsewhere.test/hook".into();
    connect(&app, TOKEN);
    step_or_end(&app).await;
    let said = ended(&app).await;
    assert!(said.contains("webhook") && !said.contains("elsewhere.test"), "{said}");
    t.script().webhook.clear();

    let taken =
        json!({ "ok": false, "error_code": 409, "description": "Conflict: terminated by other getUpdates request" });
    t.script().answers.insert("getUpdates", vec![(409, taken); 3].into());
    connect(&app, TOKEN);
    step_or_end(&app).await;
    assert!(ended(&app).await.contains("别的程序也在收"));

    t.script().down = true;
    connect(&app, TOKEN);
    step_or_end(&app).await;
    let said = ended(&app).await;
    assert!(said.contains("Telegram") && !said.contains(SECRET), "{said}");
    let asked: Vec<String> = t.script().calls.iter().map(|(m, _)| m.clone()).collect();
    assert!(asked.iter().all(|m| matches!(m.as_str(), "getMe" | "getWebhookInfo" | "getUpdates")), "{asked:?}");
}

/// Who was told how to connect, in order.
fn shown(t: &Telegram) -> Vec<i64> {
    let sent = t.script().asked("sendMessage");
    let told = sent.iter().filter(|m| m["text"].as_str().unwrap().contains("还没连上"));
    told.map(|m| m["chat_id"].as_str().unwrap().parse().unwrap()).collect()
}

/// Until a poll moved past all that was sent to the bot, and the one after it was asked for: what the
/// first of them brought was dealt with by then.
async fn taken_in(t: &Telegram) {
    let last = t.message(ME, -100, json!({ "text": "群里说的" })) + 1;
    let past = || t.script().asked("getUpdates").iter().any(|a| a["offset"].as_i64() > Some(last));
    until("all taken in", past).await;
    let asked = t.script().asked("getUpdates").len();
    until("asked again", || t.script().asked("getUpdates").len() > asked).await;
}

/// Whoever writes to a bot being bound without its code is told where the code is: once, in their own chat,
/// and only so many of them. It binds nobody, and says nothing of whose Janus it is.
#[tokio::test]
async fn who_writes_without_the_code_is_told_where_it_is() {
    let t = Telegram::start().await;
    let app = ready("shown", &t, "");
    connect(&app, TOKEN);
    step_is(&app, "scan").await;
    let over = code_in(&page(&app)["binding"]);
    until("another code", || !matches!(code_in(&page(&app)["binding"]), c if c == over || c.is_empty())).await;

    t.message(STRANGER, -100, json!({ "text": "/start" }));
    taken_in(&t).await;
    assert!(t.script().texts().is_empty(), "nothing goes to a group");

    t.says("/start");
    taken_in(&t).await;
    assert_eq!(shown(&t), [ME]);
    let said = t.script().texts().remove(0);
    assert!(said.contains("二维码或链接") && said.contains("code or link shown in Janus"), "{said}");
    for hidden in [over.as_str(), &code_in(&page(&app)["binding"]), SECRET, "小明", "t.me"] {
        assert!(!said.contains(hidden), "{said}");
    }

    // The same person again, in whatever way, is not told again.
    t.says("在吗");
    t.says(&format!("/start {over}"));
    t.says("/start 00000000000000000000000000000000");
    t.message(ME, ME, json!({ "photo": [{ "file_id": "a" }] }));
    taken_in(&t).await;
    assert_eq!(shown(&t), [ME]);

    // Others are, until there were enough of them.
    for who in 0..20 {
        t.message(STRANGER + who, STRANGER + who, json!({ "text": format!("/start {over}") }));
    }
    taken_in(&t).await;
    assert_eq!(shown(&t), [ME, STRANGER, STRANGER + 1, STRANGER + 2, STRANGER + 3]);
    let b = page(&app)["binding"].clone();
    assert_eq!((b["step"].as_str(), b["who"].is_null()), (Some("scan"), true), "nobody is being bound: {b}");

    // Connected, it is as before: a stranger hears nothing.
    answer_the_code(&app, &t).await;
    app.channel_confirm(ChannelKind::Telegram).unwrap();
    until("connected", || page(&app)["state"] == "connected").await;
    let before = t.script().asked("sendMessage").len();
    t.message(STRANGER + 9, STRANGER + 9, json!({ "text": "/start" }));
    t.message(STRANGER + 9, STRANGER + 9, json!({ "text": "在吗" }));
    t.says("在");
    until("answered", || became(&app, "在") == Some(Delivery::Sent)).await;
    let after = t.script().asked("sendMessage").split_off(before);
    assert!(after.iter().all(|m| m["chat_id"] == "42"), "{after:?}");
    assert_eq!(words(&app), ["在", "收到"]);
}

/// Start with the code shown, again when another takes its place, until there is an account to confirm.
async fn answer_the_code(app: &Steward, t: &Telegram) {
    let mut last = String::new();
    until("the account", || {
        let b = page(app)["binding"].clone();
        let code = code_in(&b);
        if b["step"] == "scan" && code != last {
            t.says(&format!("/start {code}"));
            last = code;
        }
        b["step"] == "confirm"
    })
    .await;
}

/// Telling them how to connect may be refused, or never be answered: the code still binds.
#[tokio::test]
async fn a_way_that_cannot_be_told_does_not_end_a_binding() {
    let t = Telegram::start().await;
    let app = ready("shown-blocked", &t, "");
    let blocked = json!({ "ok": false, "error_code": 403, "description": "Forbidden: bot was blocked by the user" });
    t.script().answers.insert("sendMessage", vec![(403, blocked)].into());
    t.script().unanswered = Some(STRANGER);
    // Started before the token was even given here: met by the first look, and told then.
    t.says("/start");
    connect(&app, TOKEN);
    step_is(&app, "scan").await;
    t.message(STRANGER, STRANGER, json!({ "text": "/start" }));
    taken_in(&t).await;
    assert_eq!(shown(&t), [ME, STRANGER]);
    assert!(t.script().texts().is_empty(), "neither got there");
    assert_eq!(page(&app)["binding"]["step"], "scan", "{}", page(&app));
    t.connect(&app).await;
}

/// A new binding took the place of how the last one ended.
/// A wait for Start that fails once or twice ends nothing: the code shown still binds.
#[tokio::test]
async fn a_dropped_request_does_not_end_a_binding() {
    let t = Telegram::start().await;
    let app = ready("bind-blip", &t, "");
    connect(&app, TOKEN);
    step_is(&app, "scan").await;
    let asked = t.script().asked("getUpdates").len();
    let bad = || (502, json!("<html>not here</html>"));
    t.script().answers.insert("getUpdates", vec![bad(), bad()].into());
    until("asked again", || t.script().asked("getUpdates").len() > asked + 2).await;
    assert_eq!(page(&app)["binding"]["step"], "scan", "{}", page(&app));
    t.connect(&app).await;
}

async fn step_or_end(app: &Steward) {
    tokio::time::sleep(Duration::from_millis(50)).await;
    until("under way or ended", || page(app)["binding"].is_object() || page(app)["problem"].is_object()).await;
}

#[tokio::test]
async fn only_the_persons_own_chat_is_answered() {
    let t = Telegram::start().await;
    let app = ready("answer", &t, "");
    t.connect(&app).await;
    let go = app.k.cfg.layout.home().join("go");
    let slow = format!("wait {}", go.display());
    t.message(STRANGER, STRANGER, json!({ "text": "call add_follow_up {\"text\":\"陌生人的\"}" }));
    t.message(ME, -100, json!({ "text": "群里说的" }));
    t.message(STRANGER, -100, json!({ "text": "群里别人说的" }));
    t.message(STRANGER, ME, json!({ "text": "装成他的对话" }));
    t.update(json!({ "edited_message": { "text": "改过的" } }));
    t.says(&slow);
    until("typing shown", || t.script().asked("sendChatAction").len() > 1).await;
    std::fs::write(&go, "").unwrap();
    until("answered", || became(&app, &slow) == Some(Delivery::Sent)).await;
    assert_eq!(words(&app), [slow.as_str(), "收到"]);
    assert_eq!(t.script().texts(), ["收到"]);
    assert!(t.script().calls.iter().all(|(_, b)| b["chat_id"].is_null() || b["chat_id"] == "42"));
    let view = app.steward_view(Lang::Zh, None).unwrap();
    assert_eq!(view["messages"][0]["viaLabel"], "Telegram");
    assert_eq!(view["messages"][1]["delivery"]["text"], "已发回 Telegram");

    // What somebody else wrote, passed on, is told from the person's own words.
    t.message(ME, ME, json!({ "text": "好", "forward_origin": { "type": "user" } }));
    until("answered", || t.script().texts().len() == 2).await;
    let shown = app.steward_view(Lang::Zh, None).unwrap()["messages"][2]["text"].clone();
    assert_eq!(shown, "[转发 / Forwarded]\n好");

    // Starting it again is answered by Janus alone.
    let before = words(&app).len();
    t.says("/start");
    until("greeted", || t.script().texts().iter().any(|m| m.contains("已经连着"))).await;
    assert_eq!(words(&app).len(), before);
}

#[tokio::test]
async fn a_restart_goes_on_from_where_it_was_and_answers_nothing_twice() {
    let t = Telegram::start().await;
    let app = ready("restart", &t, "");
    t.connect(&app).await;
    t.says("第一句");
    until("answered", || became(&app, "第一句") == Some(Delivery::Sent)).await;
    stop(&app);
    let kept = app.k.db.channel_link(ChannelKind::Telegram).unwrap().unwrap().cursor;
    t.says("停着时说的");
    let calls = t.script().calls.len();
    let again = over(app.k.cfg.layout.home(), &t, "");
    again.channels_resume().unwrap();
    until("answered", || became(&again, "停着时说的") == Some(Delivery::Sent)).await;
    let first = t.script().calls[calls..].iter().find(|(m, _)| m == "getUpdates").unwrap().1.clone();
    assert_eq!(first["offset"].to_string(), kept);
    assert_eq!(t.script().texts(), ["收到", "收到"]);
    assert_eq!(words(&again), ["第一句", "收到", "停着时说的", "收到"]);
}

#[tokio::test]
async fn pictures_come_with_their_words_and_an_album_is_one_message() {
    let t = Telegram::start().await;
    let app = ready("pictures", &t, "");
    t.connect(&app).await;
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-a-photo".to_vec();
    t.script().picture = png.clone();
    let sizes = json!([{ "file_id": "small", "file_size": 10 }, { "file_id": "big", "file_size": 2000 }, { "file_id": "huge", "file_size": 900_000_000 }]);
    t.message(ME, ME, json!({ "photo": sizes, "caption": "这是什么" }));
    until("answered", || became(&app, "这是什么") == Some(Delivery::Sent)).await;
    assert_eq!(t.script().asked("getFile")[0]["file_id"], "big", "the largest that is taken");
    let asked = app.k.db.messages(0).unwrap().remove(0);
    assert_eq!(app.steward_image(&asked.id, 1).unwrap(), Some(("image/png", png)));

    t.message(ME, ME, json!({ "photo": [{ "file_id": "a" }], "media_group_id": "g", "caption": "一组" }));
    t.message(ME, ME, json!({ "document": { "file_id": "b", "mime_type": "image/png" }, "media_group_id": "g" }));
    until("answered", || became(&app, "一组") == Some(Delivery::Sent)).await;
    let album = app.k.db.messages(0).unwrap().into_iter().find(|m| m.text == "一组").unwrap();
    assert_eq!(album.images.len(), 2);

    // Each of an album may have words, and none is lost; passed on, they are not the person's.
    let of = |album: &str, words: Option<&str>| {
        let picture = json!({ "file_id": "b", "mime_type": "image/png" });
        json!({ "document": picture, "media_group_id": album, "caption": words })
    };
    for words in [Some("按这份合同核对"), None, Some("这是报价")] {
        t.message(ME, ME, of("h", words));
    }
    until("answered", || became(&app, "按这份合同核对\n这是报价") == Some(Delivery::Sent)).await;
    for words in [None, Some("甲"), Some("乙")] {
        let mut m = of("i", words);
        m["forward_origin"] = json!({ "type": "user" });
        t.message(ME, ME, m);
    }
    let passed = || app.k.db.messages(0).unwrap().into_iter().find_map(|m| m.forwarded.map(|p| (m.text, p)));
    until("here", || passed().is_some()).await;
    assert_eq!(passed().unwrap(), (String::new(), "甲\n乙".to_string()));
    until("answered", || became(&app, "") == Some(Delivery::Sent)).await;

    // Alone and not coming through, it is said so, without an address.
    let gone = json!({ "ok": false, "error_code": 400, "description": "Bad Request: file is too big" });
    t.script().answers.insert("getFile", vec![(400, gone)].into());
    t.message(ME, ME, json!({ "photo": [{ "file_id": "c" }] }));
    until("said so", || t.script().texts().iter().any(|m| m.contains("图片没收下来"))).await;
    assert!(!words(&app).concat().contains("http"), "{:?}", words(&app));

    // What cannot be read is answered by Janus alone.
    let before = words(&app).len();
    t.message(ME, ME, json!({ "voice": { "file_id": "v" } }));
    t.message(ME, ME, json!({ "sticker": { "file_id": "d" } }));
    let said = || t.script().texts().iter().filter(|m| m.contains("暂时只能看文字、图片和文件")).count();
    until("said so twice", || said() == 2).await;
    assert_eq!(words(&app).len(), before);
}

/// Telegram drops what a later number is asked for after: the first of an album is not let go before the
/// album is kept, or Janus stopping meanwhile would lose it.
#[tokio::test]
async fn an_album_is_not_let_go_before_it_is_kept() {
    let t = Telegram::start().await;
    let app = ready("album", &t, "");
    t.connect(&app).await;
    t.script().picture = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-a-photo".to_vec();
    let calls = t.script().calls.len();
    let kept = || app.k.db.channel_link(ChannelKind::Telegram).unwrap().unwrap().cursor;
    let from = kept().parse::<i64>().unwrap_or(0);
    t.message(ME, ME, json!({ "photo": [{ "file_id": "a" }], "media_group_id": "g", "caption": "一组" }));
    tokio::time::sleep(Duration::from_millis(10)).await;
    t.message(ME, ME, json!({ "photo": [{ "file_id": "b" }], "media_group_id": "g" }));
    until("answered", || became(&app, "一组") == Some(Delivery::Sent)).await;
    let album = app.k.db.messages(0).unwrap().into_iter().find(|m| m.text == "一组").unwrap();
    assert_eq!(album.images.len(), 2);
    let end = kept().parse::<i64>().unwrap();
    let offsets: Vec<i64> = t.script().calls[calls..]
        .iter()
        .filter(|(m, _)| m == "getUpdates")
        .map(|(_, b)| b["offset"].as_i64().unwrap_or(0))
        .collect();
    assert!(
        offsets.iter().all(|o| *o <= from || *o == end),
        "asked from within the album: {offsets:?}, kept {from} then {end}"
    );
}

/// Formatting is shown; refused, the words go all the same. A long answer goes in parts, whole.
#[tokio::test]
async fn an_answer_is_formatted_or_plain_and_cut_when_long() {
    let t = Telegram::start().await;
    let app = ready("format", &t, "");
    t.connect(&app).await;
    t.says("answer **重点** 在 `a<b`");
    until("answered", || t.script().sent.len() == 1).await;
    let sent = t.script().sent.values().next().unwrap().clone();
    assert_eq!(
        (sent["text"].as_str(), sent["parse_mode"].as_str()),
        (Some("<b>重点</b> 在 <code>a&lt;b</code>"), Some("HTML"))
    );

    let bad = json!({ "ok": false, "error_code": 400, "description": "Bad Request: can't parse entities: x" });
    t.script().answers.insert("sendMessage", vec![(400, bad)].into());
    t.says("answer **还在**");
    until("answered", || t.script().sent.len() == 2).await;
    let sent = t.script().sent.values().last().unwrap().clone();
    assert_eq!((sent["text"].as_str(), sent["parse_mode"].as_str()), (Some("**还在**"), None));

    let long: String = (0..900).map(|i| format!("第{i}句😀 ")).collect();
    t.says(&format!("answer {long}"));
    until("all of it", || t.script().texts().last().is_some_and(|m| m.contains("第899句"))).await;
    let parts: Vec<String> = t.script().texts().split_off(2);
    assert!(parts.len() > 1 && parts.iter().all(|p| p.encode_utf16().count() <= 4096), "{}", parts.len());
    let whole = parts.concat();
    assert!((0..900).all(|i| whole.matches(&format!("第{i}句")).count() == 1), "nothing lost, nothing twice");
}

/// Told to wait, it waits that long, receiving and sending, and loses nothing.
#[tokio::test]
async fn told_to_wait_it_waits() {
    let t = Telegram::start().await;
    let app = ready("limits", &t, "");
    t.connect(&app).await;
    let wait = json!({ "ok": false, "error_code": 429, "description": "Too Many Requests: retry after 1", "parameters": { "retry_after": 1 } });
    t.script().answers.insert("sendMessage", vec![(429, wait.clone())].into());
    t.script().answers.insert("getUpdates", vec![(429, wait)].into());
    let began = std::time::Instant::now();
    t.says("等等");
    until("answered", || became(&app, "等等") == Some(Delivery::Sent)).await;
    assert!(began.elapsed() >= Duration::from_secs(1));
    assert_eq!(t.script().texts(), ["收到"]);
    assert_eq!(page(&app)["mark"]["tone"], "gray", "a limit is not trouble");
}

/// Telegram out of reach: said so on the page, and once it is back what was said and what was answered
/// meanwhile go, each once.
#[tokio::test]
async fn out_of_reach_it_says_so_and_goes_on_when_it_is_back() {
    let t = Telegram::start().await;
    let app = ready("down", &t, "");
    t.connect(&app).await;
    let go = app.k.cfg.layout.home().join("go");
    let slow = format!("wait {}", go.display());
    t.says(&slow);
    until("taken in", || words(&app).len() == 1).await;
    t.script().down = true;
    until("said so", || page(&app)["mark"]["tone"] == "amber").await;
    let shown = page(&app);
    assert_eq!(shown["state"], "connected");
    assert!(shown["problem"].to_string().contains("Telegram"), "{shown}");
    assert!(!shown.to_string().contains(SECRET));
    let bar = app.steward_view(Lang::Zh, None).unwrap()["channels"]["bar"].clone();
    assert_eq!(bar, json!({ "text": "Telegram · 暂时收不到消息", "lapsed": true }));
    std::fs::write(&go, "").unwrap();
    until("answered", || words(&app).len() == 2).await;
    t.says("断着时说的");
    tokio::time::sleep(Duration::from_millis(300)).await;
    t.script().down = false;
    until("both answered", || {
        became(&app, &slow) == Some(Delivery::Sent) && became(&app, "断着时说的") == Some(Delivery::Sent)
    })
    .await;
    assert_eq!(t.script().texts(), ["收到", "收到"]);
    until("well again", || page(&app)["mark"]["tone"] == "gray" && page(&app)["problem"].is_null()).await;
}

/// Another program receiving for the bot is said so, and it goes on once that one stops; Janus
/// never touches the webhook.
#[tokio::test]
async fn another_program_receiving_is_said_so() {
    let t = Telegram::start().await;
    let app = ready("taken", &t, "");
    t.connect(&app).await;
    t.script().webhook = "https://elsewhere.test/hook".into();
    until("said so", || page(&app)["problem"].to_string().contains("webhook")).await;
    t.script().webhook.clear();
    t.says("回来了");
    until("answered", || became(&app, "回来了") == Some(Delivery::Sent)).await;
    assert!(page(&app)["problem"].is_null());
    assert!(t.script().asked("deleteWebhook").is_empty());
}

/// A token revoked stops the connection for good; a new one connects again.
#[tokio::test]
async fn a_revoked_token_stops_it_until_connected_again() {
    let t = Telegram::start().await;
    let app = ready("revoked", &t, "");
    t.connect(&app).await;
    t.script().revoked = true;
    until("lapsed", || page(&app)["state"] == "lapsed").await;
    let link = app.k.db.channel_link(ChannelKind::Telegram).unwrap().unwrap();
    assert_eq!(link.lapse.map(|x| x.how), Some(Lapse::Stopped));
    let shown = page(&app);
    assert!(shown["problem"]["fix"].as_str().unwrap().contains("拿到新的令牌") && shown["ways"].is_array(), "{shown}");
    let polls = t.script().asked("getUpdates").len();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(t.script().asked("getUpdates").len(), polls, "no longer asked");
    t.script().revoked = false;
    t.connect(&app).await;
    t.says("又连上了");
    until("answered", || became(&app, "又连上了") == Some(Delivery::Sent)).await;
}

/// Disconnected, its file is gone and nothing more goes or comes.
#[tokio::test]
async fn disconnecting_removes_the_token() {
    let t = Telegram::start().await;
    let app = ready("off", &t, "");
    t.connect(&app).await;
    app.channel_disconnect(ChannelKind::Telegram).unwrap();
    assert!(!app.k.cfg.layout.steward_channel("telegram").exists());
    t.says("还在吗");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(words(&app).is_empty() && t.script().sent.is_empty());
    assert_eq!(page(&app)["state"], "off");
}

/// With both connected, an answer goes where the question came from, also when both asked at once,
/// and what nobody asked for goes to one: the first connected, or the one chosen, or the one left.
#[tokio::test]
async fn two_channels_do_not_cross() {
    let (url, wx) = wechat::stand_in().await;
    let t = Telegram::start().await;
    let app = ready("both", &t, &url);
    wechat::connected(&app, &url, &wx).await;
    t.connect(&app).await;
    let (wx_sent, tg_sent) = (|| wx.lock().unwrap().sent.len(), || t.script().texts());

    // Written while the steward is at something: each is answered on its own, there.
    let go = app.k.cfg.layout.home().join("go");
    t.says(&format!("wait {}", go.display()));
    until("at it", || words(&app).len() == 1).await;
    let said = wechat::said(1, "me", "answer 微信的回答", "ctx");
    wx.lock().unwrap().updates.push_back(json!({ "ret": 0, "get_updates_buf": "c1", "msgs": [said] }));
    until("heard", || words(&app).len() == 2).await;
    t.says("answer 电报的回答");
    until("heard", || words(&app).len() == 3).await;
    std::fs::write(&go, "").unwrap();
    until("all answered", || wx_sent() == 1 && tg_sent().len() == 2).await;
    assert!(wx.lock().unwrap().sent[0].to_string().contains("微信的回答"));
    assert!(tg_sent().iter().any(|m| m.contains("电报的回答")) && !tg_sent().concat().contains("微信的回答"));

    // A brief goes to WeChat, connected first; then to Telegram, once it is chosen.
    let push = |app: &Steward| app.steward_view(Lang::Zh, None).unwrap()["channels"]["push"].clone();
    assert_eq!((push(&app)["value"].as_str(), push(&app)["choices"].as_array().unwrap().len()), (Some("wechat"), 2));
    app.save_steward_settings(typed(json!({ "briefPush": true }))).unwrap();
    let brief =
        |app: Arc<Steward>| async move { app.steward_brief().await.unwrap()["id"].as_str().unwrap().to_string() };
    let sent = |app: &Steward, id: &str| app.k.db.outbox(id).unwrap().map(|s| (s.channel, s.outcome));
    let one = brief(app.clone()).await;
    until("sent", || sent(&app, &one) == Some((ChannelKind::Wechat, Delivery::Sent))).await;
    assert_eq!((wx_sent(), tg_sent().len()), (2, 2));
    app.save_steward_settings(typed(json!({ "pushTo": "telegram" }))).unwrap();
    assert_eq!(push(&app)["value"], "telegram");
    let two = brief(app.clone()).await;
    until("sent", || sent(&app, &two) == Some((ChannelKind::Telegram, Delivery::Sent))).await;
    assert_eq!((wx_sent(), tg_sent().len()), (2, 3));

    // The chosen one disconnected, the one left gets it, with what still waited.
    app.channel_disconnect(ChannelKind::Telegram).unwrap();
    assert_eq!(push(&app)["value"], "wechat");
    let three = brief(app.clone()).await;
    until("sent", || sent(&app, &three) == Some((ChannelKind::Wechat, Delivery::Sent))).await;
    assert_eq!((wx_sent(), tg_sent().len()), (3, 3));
    app.channel_disconnect(ChannelKind::Wechat).unwrap();
    assert!(push(&app).is_null());
}
