//! What the settings show of the channels, one at a time: which is in sight as the person comes, which have a
//! mark, and the one line each has. The connections are written down here, without a service behind them.

use crate::Steward;
use crate::channels::bind::{Bind, BindError, Binding, Stage};
use crate::channels::{Told, Trouble};
use crate::store::channels::{ChannelKind, ChannelLink, ChannelsDb, Delivery, Lapse, Lapsed};
use crate::store::files::{FilesDb, SentFile};
use crate::store::{Message, MessageKind, StewardDb, Via};
use crate::testkit::steward_with;
use janus_base::lang::Lang;
use janus_base::problem::Problem;
use janus_base::util::now_ms;
use serde_json::{Value, json};
use std::sync::Arc;

const ALL: [ChannelKind; 3] = [ChannelKind::Wechat, ChannelKind::Feishu, ChannelKind::Telegram];

fn ready(name: &str) -> Arc<Steward> {
    steward_with(&janus_base::testkit::scratch::dir(&format!("channels-view-{name}")).join("home"), |_| {})
}

/// `kind` is connected from now on, `after` others.
fn link(app: &Steward, kind: ChannelKind, after: i64) -> ChannelLink {
    let id = format!("link-{}", kind.as_str());
    let link = ChannelLink {
        channel: kind,
        id: id.clone(),
        bot_id: "cli_a".into(),
        bot_name: if kind == ChannelKind::Wechat { String::new() } else { "我的机器人".into() },
        user_id: "me".into(),
        user_name: if kind == ChannelKind::Telegram { "@alex".into() } else { String::new() },
        base_url: "https://open.feishu.cn".into(),
        protocol: "1".into(),
        consented_at: 1,
        connected_at: 1_000 + after,
        cursor: String::new(),
        last_in: None,
        lapse: None,
    };
    let secret = json!({ "link": id, "botId": "cli_a", "botToken": "t" });
    janus_agents::environment::write_secrets(&app.secret_file(kind), &secret).unwrap();
    app.k.db.put_channel_link(&link).unwrap();
    link
}

fn lapse(app: &Steward, link: &ChannelLink, how: Lapse) {
    app.k.db.set_channel_lapse(&link.id, Some(Lapsed { how, at: now_ms() })).unwrap();
}

fn view(app: &Steward, l: Lang) -> Value {
    app.channels_view(&app.k.clock(), l).unwrap()
}

/// The channel in sight as the person comes, and each one's mark, in the order of the tabs.
fn tabs(app: &Steward) -> (String, Vec<(String, Option<String>)>) {
    let v = view(app, Lang::Zh);
    let text = |v: &Value| v.as_str().map(str::to_string);
    let rows = v["rows"].as_array().unwrap();
    (text(&v["first"]).unwrap(), rows.iter().map(|r| (text(&r["id"]).unwrap(), text(&r["mark"]["tone"]))).collect())
}

fn is(app: &Steward, first: &str, marks: [Option<&str>; 3]) {
    let want = ALL.iter().zip(marks).map(|(k, m)| (k.as_str().to_string(), m.map(str::to_string))).collect();
    assert_eq!(tabs(app), (first.to_string(), want));
}

/// What a service said that the person has to see to.
fn told() -> Trouble {
    let words: Told = Arc::new(|_| Problem::user("收不到", "去看看"));
    Trouble::Told(words)
}

#[test]
fn the_tab_in_sight_is_the_one_that_needs_the_person() {
    let app = ready("first");
    is(&app, "wechat", [None, None, None]);
    assert!(view(&app, Lang::Zh)["push"].is_null(), "nowhere to send to");
    assert_eq!(view(&app, Lang::Zh)["bar"], json!({ "text": "连接聊天渠道", "lapsed": false }));

    // One connected: it is the one in sight, and named without a choice.
    link(&app, ChannelKind::Telegram, 0);
    is(&app, "telegram", [None, None, Some("gray")]);
    let push = view(&app, Lang::Zh)["push"].clone();
    assert_eq!((push["name"].as_str(), push["choices"].as_array().unwrap().len()), (Some("Telegram"), 0));
    assert_eq!(view(&app, Lang::Zh)["bar"]["text"], "Telegram · 已连接");

    // All connected, the last of the tabs first: the tabs and the choices keep their order, and what nobody asked
    // for goes on to the one connected first.
    let feishu = link(&app, ChannelKind::Feishu, 1);
    let wechat = link(&app, ChannelKind::Wechat, 2);
    is(&app, "wechat", [Some("gray"), Some("gray"), Some("gray")]);
    let push = view(&app, Lang::Zh)["push"].clone();
    let choices: Vec<&str> = push["choices"].as_array().unwrap().iter().map(|c| c["label"].as_str().unwrap()).collect();
    assert_eq!((push["value"].as_str(), choices), (Some("telegram"), vec!["微信", "飞书", "Telegram"]));
    assert_eq!(view(&app, Lang::Zh)["bar"], json!({ "text": "3 个聊天渠道已连接", "lapsed": false }));

    // It may not send files: the last file says so.
    let file = SentFile {
        id: "f".into(),
        asked: "m".into(),
        channel: ChannelKind::Feishu,
        name: "a.pdf".into(),
        size: 1,
        path: None,
        outcome: Delivery::Pending,
        at: feishu.connected_at,
    };
    let asked = Message {
        id: "m".into(),
        kind: MessageKind::User,
        text: "把 a.pdf 发给我".into(),
        at: 1,
        via: Via::Channel(ChannelKind::Feishu),
        images: vec![],
        files: vec![],
        forwarded: None,
        note: String::new(),
        looked: vec![],
        calls: vec![],
        pages: vec![],
    };
    app.k.db.add_message(&asked).unwrap();
    assert!(app.k.db.add_sent_file(&file).unwrap());
    app.k.db.set_sent_file("f", Delivery::NotAllowed, now_ms()).unwrap();
    is(&app, "feishu", [Some("gray"), Some("amber"), Some("gray")]);
    let v = view(&app, Lang::Zh);
    assert_eq!(
        (v["rows"][1]["title"].as_str(), v["rows"][1]["mark"]["label"].as_str()),
        (Some("已连接 · 我的机器人"), Some("要处理"))
    );
    assert_eq!(v["rows"][1]["problem"]["actions"][0]["label"], "打开权限页");
    assert_eq!(v["bar"], json!({ "text": "飞书 · 还不能发文件", "lapsed": true }));

    // Nothing comes from one for now, and another lapsed: the first of those in the tabs' order.
    *app.state.channels.of(ChannelKind::Telegram).trouble.lock().unwrap() = Some(told());
    is(&app, "feishu", [Some("gray"), Some("amber"), Some("amber")]);
    assert_eq!(view(&app, Lang::Zh)["rows"][2]["title"], "暂时收不到消息 · 我的机器人");
    lapse(&app, &wechat, Lapse::Paused);
    is(&app, "wechat", [Some("amber"), Some("amber"), Some("amber")]);
    let row = view(&app, Lang::Zh)["rows"][0].clone();
    assert_eq!((row["title"].as_str(), row["problem"]["title"].as_str()), (Some("连接失效"), Some("微信的连接失效了")));
    assert_eq!(row["problem"]["actions"], json!([{ "label": "重新连接", "to": { "kind": "retry" } }]));

    // Connecting it again came to nothing: that is said instead, and it can still be tried.
    let blocked: Told = Arc::new(|_| Problem::wait("数字输错太多次", "过一会儿再连接"));
    *app.state.channels.of(ChannelKind::Wechat).bind.lock().unwrap() = Bind::Failed(BindError::Told(blocked));
    let row = view(&app, Lang::Zh)["rows"][0].clone();
    assert_eq!(
        (row["problem"]["title"].as_str(), row["problem"]["actions"][0]["label"].as_str()),
        (Some("数字输错太多次"), Some("重新连接"))
    );
}

#[test]
fn the_one_being_connected_is_in_sight_without_a_mark() {
    let app = ready("binding");
    link(&app, ChannelKind::Wechat, 0);
    *app.state.channels.of(ChannelKind::Telegram).bind.lock().unwrap() =
        Bind::Under { binding: Binding::at(Stage::Scan), task: None };
    is(&app, "telegram", [Some("gray"), None, None]);
    let v = view(&app, Lang::Zh);
    assert_eq!(
        (v["rows"][2]["state"].as_str(), v["rows"][2]["binding"]["step"].as_str()),
        (Some("binding"), Some("scan"))
    );
    assert_eq!(v["bar"]["text"], "微信 · 已连接");
}

#[test]
fn one_that_could_not_be_connected_says_why_and_has_no_mark() {
    let app = ready("failed");
    *app.state.channels.of(ChannelKind::Feishu).bind.lock().unwrap() = Bind::Failed(BindError::TimedOut);
    is(&app, "wechat", [None, None, None]);
    let row = view(&app, Lang::Zh)["rows"][1].clone();
    assert_eq!((row["state"].as_str(), row["problem"]["title"].as_str()), (Some("off"), Some("等了太久没有连上")));
}

/// One line for each: when it last got something, how long it can answer by that, and whom it listens to.
#[test]
fn a_channel_connected_is_told_in_a_line() {
    let app = ready("line");
    let (wechat, telegram) = (link(&app, ChannelKind::Wechat, 0), link(&app, ChannelKind::Telegram, 1));
    let line = |at: usize, l: Lang| view(&app, l)["rows"][at]["line"].as_str().unwrap().to_string();
    assert_eq!(line(0, Lang::Zh), "还没收到过消息；你在微信里发一句后，24 小时内能回你");
    assert_eq!(line(2, Lang::Zh), "还没收到过消息 · 只认你的账号 @alex");
    let heard = |link: &ChannelLink, ago: i64| {
        app.k.db.put_channel_link(&ChannelLink { last_in: Some(now_ms() - ago), ..link.clone() }).unwrap();
    };
    heard(&wechat, 0);
    heard(&telegram, 0);
    assert!(line(0, Lang::Zh).starts_with("最近收到 今天 ") && line(0, Lang::Zh).ends_with("，之后 24 小时内能回你"));
    assert!(
        line(2, Lang::En).starts_with("Last message today at ")
            && line(2, Lang::En).ends_with(" · Only listens to you, @alex")
    );
    heard(&wechat, 25 * 3_600_000);
    assert!(line(0, Lang::Zh).ends_with("，已过 24 小时，等你在微信里再发一句"), "{}", line(0, Lang::Zh));
    // What they write no longer comes: nothing asks them to.
    lapse(&app, &wechat, Lapse::Stopped);
    assert!(
        line(0, Lang::Zh).starts_with("最近收到 ") && !line(0, Lang::Zh).contains("24 小时"),
        "{}",
        line(0, Lang::Zh)
    );
}

/// What goes without being asked for is said once, for all of them, with where it goes.
#[test]
fn what_goes_unasked_is_said_once() {
    let app = ready("once");
    let links = ALL.map(|k| link(&app, k, 0));
    let v = view(&app, Lang::Zh);
    let rows = v["rows"].to_string();
    assert!(v["line"].as_str().unwrap().contains("在哪边问，就在哪边回答"));
    assert!(v["push"]["line"].as_str().unwrap().contains("不是管家派出的也算"));
    for gone in ["otherRuns", "about", "note", "button", "tone\":\"green"] {
        assert!(!rows.contains(&format!("\"{gone}")), "{gone}: {rows}");
    }
    // Before connecting it is all told, each time.
    assert!(v["rows"][0]["intro"][1].as_str().unwrap().contains("不是它派出的任务"));
    for link in &links {
        lapse(&app, link, Lapse::Stopped);
    }
    let line = view(&app, Lang::Zh)["push"]["line"].as_str().unwrap().to_string();
    assert!(line.contains("简报") && line.ends_with("的连接失效了，现在都发不出去，重新连接后才会再发。"), "{line}");
}
