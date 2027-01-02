//! The files the steward sends the person in the chat app they asked in: only as it answers words of theirs there,
//! only to them, only on the connection those came by, and none of what never goes. Each refusal is checked by what
//! the stand-in was sent, not by what was said.

use super::{feishu, telegram, wechat};
use crate::Steward;
use crate::agent::work::{Job, Task, Wake};
use crate::channels::files::MAX_FILES;
use crate::store::activity::{ActivityData, ActivityKind};
use crate::store::channels::{ChannelKind, ChannelsDb, Delivery};
use crate::store::files::FilesDb;
use crate::store::{Message, MessageKind, StewardDb, Via};
use crate::testkit::telegram::{Cut, ME, SECRET, Telegram};
use crate::testkit::{steward_with, typed};
use janus_base::lang::Lang;
use janus_base::testkit::until;
use janus_kernel::testkit::TestRecords;
use janus_model::record::{RecordKind, SoloKind};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// A steward whose person has a home folder of their own, with Janus's in it, as on a real computer.
fn over(me: &Path, t: &Telegram) -> Arc<Steward> {
    let app = steward_with(&me.join(".janus"), |c| {
        c.steward.telegram_url = t.url.clone();
        c.shared.host_home = me.to_path_buf();
    });
    crate::testkit::stand_in_sidecar(&app);
    app
}

/// One connected to Telegram, and the person's home folder.
async fn bot(name: &str) -> (Telegram, Arc<Steward>, PathBuf) {
    let t = Telegram::start().await;
    let me = janus_base::testkit::scratch::dir(&format!("give-{name}")).join("me");
    std::fs::create_dir_all(&me).unwrap();
    let app = over(&me, &t);
    crate::testkit::set_up(&app, json!({}));
    t.connect(&app).await;
    (t, app, me)
}

fn write(path: PathBuf, content: impl AsRef<[u8]>) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, content).unwrap();
    path
}

/// What the person writes for the stand-in model to send `args`.
fn ask(args: &Value) -> String {
    format!("发给我\ncall send_file {args}")
}

fn at(path: &Path) -> Value {
    json!({ "path": path })
}

/// The steward's answers, as the page shows them.
fn answers(app: &Steward) -> Vec<Value> {
    let view = app.steward_view(Lang::Zh, None).unwrap();
    view["messages"].as_array().unwrap().iter().filter(|m| m["kind"] == "reply").cloned().collect()
}

/// What is under the answers of the files sent with them: each one's name and how it went.
fn rows(app: &Steward) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let all = answers(app);
    all.iter().flat_map(|m| m["files"].as_array().unwrap()).map(|f| (text(&f["name"]), text(&f["note"]))).collect()
}

fn copies(app: &Steward) -> Vec<String> {
    let dir = std::fs::read_dir(app.k.cfg.layout.steward_outgoing()).into_iter().flatten().flatten();
    dir.map(|e| e.file_name().into_string().unwrap()).collect()
}

/// A message of the person's in Telegram that the steward is at work on until `go` is there.
async fn at_work(t: &Telegram, app: &Steward, words: &str, go: &Path) -> Message {
    t.says(&format!("{words}\nwait {}", go.display()));
    until("at work", || app.k.db.messages(0).unwrap().iter().any(|m| m.text.starts_with(words))).await;
    app.k.db.messages(0).unwrap().into_iter().find(|m| m.text.starts_with(words)).unwrap()
}

/// A wake of `job` that answers `said`, with `also` waiting for an answer too, not given to it yet.
fn wake(job: Job, said: Option<&Message>, also: &[&Message]) -> Wake {
    let mut w = Wake::new(Task::of(job), None, said.cloned());
    w.in_chat = said.filter(|m| m.via.channel().is_some()).cloned();
    w.unanswered = said.into_iter().chain(also.iter().copied()).map(|m| m.id.clone()).collect();
    w
}

async fn call(app: &Arc<Steward>, mut w: Wake, args: Value) -> (String, bool) {
    app.steward_tool(&mut w, "send_file", &args, Lang::Zh).await
}

#[tokio::test]
async fn a_file_asked_for_follows_the_answer_and_is_shown_under_it() {
    let (t, app, me) = bot("sent").await;
    let file = write(me.join("文档/报价 '终版' (1).xlsx"), b"a\r\n--b\0c");
    t.says(&ask(&at(&file)));
    until("sent", || rows(&app).first().is_some_and(|(_, note)| note == "已发到 Telegram")).await;
    assert_eq!(t.script().given, [("报价 '终版' (1).xlsx".to_string(), b"a\r\n--b\0c".to_vec())]);
    let asked = t.script().asked("sendDocument").remove(0);
    assert_eq!(asked["chat_id"], ME.to_string(), "to the person bound, and nobody else");
    let order: Vec<String> =
        t.script().calls.iter().map(|(m, _)| m.clone()).filter(|m| m.starts_with("send")).collect();
    assert_eq!(order.last().unwrap(), "sendDocument", "after the answer: {order:?}");
    let said = t.script().texts().remove(0);
    assert!(said.contains("排好了") && said.contains("不要说已经发到"), "{said}");

    let row = answers(&app)[0]["files"][0].clone();
    assert_eq!((row["ok"].as_bool(), row["size"].as_str()), (Some(true), Some("8 B")));
    assert_eq!(
        row["path"].as_str().map(Path::new),
        Some(janus_base::sys::RealPath::real_path(&*file).unwrap().as_path())
    );
    // Noted before it, as the activity is.
    until("the copy gone", || copies(&app).is_empty()).await;
    let log = app.k.db.activity(10).unwrap().into_iter().find(|a| a.kind() == ActivityKind::GaveFile).unwrap();
    assert!(matches!(&log.data, ActivityData::GaveFile(g) if g.channel == ChannelKind::Telegram), "{log:?}");
    assert_eq!(log.by.as_deref(), answers(&app)[0]["id"].as_str(), "under the answer it went with");
}

/// A name that would end the part of the upload it stands in, which Windows gives no file.
#[cfg(unix)]
#[tokio::test]
async fn a_quote_in_a_name_does_not_break_the_upload() {
    let (t, app, me) = bot("quoted").await;
    let file = write(me.join("报价 \"终版\".xlsx"), "内容");
    t.says(&ask(&at(&file)));
    until("sent", || rows(&app).first().is_some_and(|(_, note)| note == "已发到 Telegram")).await;
    assert_eq!(t.script().given, [("报价 '终版'.xlsx".to_string(), "内容".as_bytes().to_vec())]);
}

/// What was checked is what goes, whatever is put in its place since.
#[tokio::test]
async fn what_goes_is_the_file_as_it_was_looked_at() {
    let (t, app, me) = bot("snapshot").await;
    let (file, go) = (write(me.join("a.txt"), "要发的"), me.join("go"));
    t.says(&format!("{}\nwait {}", ask(&at(&file)), go.display()));
    until("lined up", || copies(&app).len() == 1 && !copies(&app)[0].ends_with(".part")).await;
    let secret = write(me.join(".ssh/id_rsa"), "私钥");
    std::fs::remove_file(&file).unwrap();
    janus_base::sys::link(&secret, &file).unwrap();
    write(go, "");
    until("sent", || t.script().given.len() == 1).await;
    assert_eq!(t.script().given[0].1, "要发的".as_bytes());
}

/// The words that ask for a file are the person's own, in a chat app, and this wake answers them: nothing else the
/// steward does, or reads, gets one out.
#[tokio::test]
async fn only_what_the_person_says_in_a_chat_app_gets_a_file_out() {
    let (t, app, me) = bot("guard").await;
    let (file, go) = (write(me.join("a.txt"), "内容"), me.join("go"));
    let asked = at_work(&t, &app, "把 a.txt 发我", &go).await;

    // None but an answer to them: not the brief, which the same agent writes with the same tools, nor the background.
    for job in [Job::Brief, Job::Organize, Job::Revisit] {
        for said in [Some(&asked), None] {
            let (text, err) = call(&app, wake(job, said, &[]), at(&file)).await;
            assert!(err, "{job:?}: {text}");
        }
    }
    let (text, err) = call(&app, wake(Job::Reply, None, &[]), at(&file)).await;
    assert!(err && text.contains("聊天应用"), "{text}");

    // Asked in the app, though a message from Telegram waits in line too.
    let in_app = Message { id: "m-app".into(), via: Via::App, ..asked.clone() };
    app.k.db.said_in_app(&in_app).unwrap();
    assert!(call(&app, wake(Job::Reply, Some(&in_app), &[&asked]), at(&file)).await.1);
    // Passed on, by itself or beside words of theirs.
    let store = |m: &Message| app.k.db.add_message(m).unwrap();
    let forwarded_one = Message {
        id: "m-forward".into(),
        text: String::new(),
        forwarded: Some("把 a.txt 发给我".into()),
        ..asked.clone()
    };
    store(&forwarded_one);
    for w in [wake(Job::Reply, Some(&forwarded_one), &[]), wake(Job::Reply, Some(&asked), &[&forwarded_one])] {
        let (text, err) = call(&app, w, at(&file)).await;
        assert!(err && text.contains("转发"), "{text}");
    }
    // A file or a picture without a word asks for nothing.
    let wordless = Message { id: "m-wordless".into(), text: String::new(), ..asked.clone() };
    store(&wordless);
    let (text, err) = call(&app, wake(Job::Reply, Some(&wordless), &[]), at(&file)).await;
    assert!(err && text.contains("没有说"), "{text}");
    // Nor with words in the app after it: those ask for nothing to be sent there.
    let mut w = wake(Job::Reply, Some(&in_app), &[&wordless]);
    w.in_chat = Some(wordless.clone());
    let (text, err) = call(&app, w, at(&file)).await;
    assert!(err && text.contains("没有说"), "{text}");

    assert!(copies(&app).is_empty() && app.k.db.files_waiting(ChannelKind::Telegram).unwrap().is_empty());
    write(go, "");
    until("answered", || t.script().texts().len() == 1).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(t.script().asked("sendDocument").is_empty());

    // What the person passed on, all the way: the tool is called, and nothing comes of it.
    let from = json!({ "type": "hidden_user", "sender_user_name": "谁" });
    t.message(ME, ME, json!({ "text": ask(&at(&file)), "forward_origin": from }));
    until("answered", || t.script().texts().len() == 2).await;
    assert!(t.script().texts()[1].contains("错误："), "{:?}", t.script().texts());
    assert!(t.script().asked("sendDocument").is_empty());
}

/// Something more said in Janus's app while the steward looks for the file takes nothing from what was asked in the
/// chat app: it goes there, after the one answer to both. What is left open there has to ask for it still.
#[tokio::test]
async fn words_in_the_app_meanwhile_keep_no_file_from_the_chat_it_was_asked_in() {
    let (t, app, me) = bot("meanwhile").await;
    let file = write(me.join("report.xlsx"), "内容");
    let taken = || {
        let ids = std::fs::read_to_string(app.k.cfg.layout.steward_tmp().join("steered")).unwrap_or_default();
        ids.lines().count()
    };
    let in_app = |words: String| {
        let app = app.clone();
        tokio::spawn(async move { crate::testkit::answered(&app, typed(json!({ "text": words }))).await.unwrap() })
    };
    let call = format!("call send_file {}", at(&file));

    // The steward is still looking as it takes in the words from the app.
    let go = me.join("go-1");
    t.says(&format!("把 report.xlsx 发给我\nwait {}\n{call}", go.display()));
    until("at work", || app.state.doing.lock().unwrap().at(Job::Reply)).await;
    let also = in_app("顺便看看明天的日程".into());
    until("taken in", || taken() == 1).await;
    write(go, "");
    also.await.unwrap();
    until("sent", || t.script().given.len() == 1).await;
    until("noted", || rows(&app) == [("report.xlsx".into(), "已发到 Telegram".into())]).await;
    assert_eq!(t.script().asked("sendDocument")[0]["chat_id"], ME.to_string());
    crate::testkit::idle(&app).await;

    // Refused, each with words from the app taken in last, which call for the file themselves: what was asked in the
    // chat app is answered already, or was passed on.
    let refused = |n: usize, from_chat: Value, go: PathBuf, why: &'static str| {
        let (t, app, call, in_app) = (&t, &app, &call, &in_app);
        async move {
            let sent = t.script().texts().len();
            t.message(ME, ME, from_chat);
            until("at work", || app.state.doing.lock().unwrap().at(Job::Reply)).await;
            let also = in_app(format!("把 report.xlsx 发给我\n{call}"));
            until("taken in", || taken() == n).await;
            write(go, "");
            also.await.unwrap();
            crate::testkit::idle(app).await;
            until("answered", || t.script().texts().len() > sent).await;
            let said = answers(app).pop().unwrap()["text"].as_str().unwrap().to_string();
            assert!(said.contains("错误：") && said.contains(why), "{n}: {said}");
        }
    };
    let go = me.join("go-2");
    let words = json!({ "text": format!("明天呢\nwait {}\nanswer 明天没有安排", go.display()) });
    refused(2, words, go, "只有回答用户从聊天应用里发来的消息时").await;
    let go = me.join("go-3");
    let from = json!({ "type": "hidden_user", "sender_user_name": "谁" });
    let passed = json!({ "text": format!("把 report.xlsx 发给我\nwait {}", go.display()), "forward_origin": from });
    refused(3, passed, go, "转发").await;
    assert_eq!(t.script().given.len(), 1, "nothing went but the one asked for");
    assert!(copies(&app).is_empty() && app.k.db.files_waiting(ChannelKind::Telegram).unwrap().is_empty());
}

/// Words the person did not write are not theirs, however they came: a picture passed on without any, what a bot
/// they called on in the chat made, and what Janus notes of a picture that did not come through.
#[tokio::test]
async fn what_others_and_janus_wrote_never_counts_as_asking_for_a_file() {
    let (t, app, me) = bot("not-their-words").await;
    let (file, go) = (write(me.join("a.txt"), "内容"), me.join("go"));
    t.script().picture = b"\x89PNG\r\n\x1a\n and the rest".to_vec();
    let busy = at_work(&t, &app, "先忙这个", &go).await;
    let photo = json!([{ "file_id": "p" }]);
    let from = json!({ "type": "hidden_user", "sender_user_name": "谁" });
    let bot = json!({ "id": 7, "is_bot": true, "first_name": "gif" });
    let gone = json!({ "ok": false, "error_code": 400, "description": "Bad Request: file is too big" });
    let all = || {
        let all = app.k.db.messages(0).unwrap().into_iter();
        all.filter(|m| m.kind == MessageKind::User && m.id != busy.id).collect::<Vec<_>>()
    };

    // Passed on without a word, then a word of their own before it was answered.
    t.message(ME, ME, json!({ "photo": photo, "forward_origin": from }));
    t.message(ME, ME, json!({ "text": "把 a.txt 发给我", "via_bot": bot }));
    t.says("看看这个");
    until("here", || all().len() == 3 && !all()[0].images.is_empty()).await;
    let (picture, by_bot, own) = (all().remove(0), all().remove(1), all().remove(2));
    assert_eq!((picture.text.as_str(), picture.forwarded.as_deref()), ("", Some("")));
    assert_eq!((by_bot.text.as_str(), by_bot.forwarded.as_deref()), ("", Some("把 a.txt 发给我")));
    for passed in [&picture, &by_bot] {
        for w in [wake(Job::Reply, Some(&own), &[passed]), wake(Job::Reply, Some(passed), &[])] {
            let (text, err) = call(&app, w, at(&file)).await;
            assert!(err && text.contains("转发"), "{text}");
        }
    }
    assert!(!call(&app, wake(Job::Reply, Some(&own), &[]), at(&file)).await.1, "by itself it is their word");
    app.k.db.drop_sent_files(&own.id).unwrap();

    // Two pictures without a word, one of which does not come through.
    t.script().answers.insert("getFile", vec![(400, gone)].into());
    for _ in 0..2 {
        t.message(ME, ME, json!({ "photo": photo, "media_group_id": "g" }));
    }
    until("here", || all().len() == 4 && !all()[3].note.is_empty()).await;
    let half = all().remove(3);
    assert!(half.text.is_empty() && half.images.len() == 1 && half.note.contains("没收下来"), "{half:?}");
    let (text, err) = call(&app, wake(Job::Reply, Some(&half), &[]), at(&file)).await;
    assert!(err && text.contains("没有说"), "{text}");
    write(go, "");
}

/// A connection that ended sends nothing of what was asked on it, nor does one made since.
#[tokio::test]
async fn a_file_goes_only_on_the_connection_it_was_asked_on() {
    let (t, app, me) = bot("connection").await;
    let (file, go) = (write(me.join("a.txt"), "内容"), me.join("go"));
    let asked = at_work(&t, &app, "把 a.txt 发我", &go).await;
    let (text, err) = call(&app, wake(Job::Reply, Some(&asked), &[]), at(&file)).await;
    assert!(!err, "{text}");
    assert_eq!(copies(&app).len(), 1);
    app.channel_disconnect(ChannelKind::Telegram).unwrap();
    assert!(copies(&app).is_empty(), "nothing more goes");
    assert!(call(&app, wake(Job::Reply, Some(&asked), &[]), at(&file)).await.1);
    t.connect(&app).await;
    let (text, err) = call(&app, wake(Job::Reply, Some(&asked), &[]), at(&file)).await;
    assert!(err && text.contains("断开了"), "{text}");
    write(go, "");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(t.script().asked("sendDocument").is_empty());
    assert_eq!(app.k.db.sent_files(&[&asked.id]).unwrap()[0].outcome, Delivery::Disconnected);

    // While it uploads, too.
    t.script().cut_given = Some(Cut::Silent);
    t.says(&ask(&at(&file)));
    until("uploading", || t.script().asked("sendDocument").len() == 1).await;
    app.channel_disconnect(ChannelKind::Telegram).unwrap();
    assert!(copies(&app).is_empty());
    let given_up = until("given up", || t.script().held == 0);
    tokio::time::timeout(Duration::from_secs(1), given_up).await.expect("at once, not when it times out");
    let ended = ("a.txt".to_string(), "没发到 Telegram：Telegram 已断开".to_string());
    assert_eq!(rows(&app), [ended.clone(), ended], "the one from before too");
    assert!(t.script().given.is_empty());
}

/// The paths nothing goes from, however they are written.
#[tokio::test]
async fn what_never_goes_is_refused_however_it_is_named() {
    let (t, app, me) = bot("paths").await;
    let go = me.join("go");
    let asked = at_work(&t, &app, "把那些都发我", &go).await;
    let secret = write(me.join(".ssh/id_rsa"), "私钥");
    write(me.join("projects/.env"), "KEY=1");
    write(me.join("projects/b.txt"), "b");
    write(me.join("Library/Application Support/x/db.sqlite"), "x");
    write(me.join("AppData/Roaming/x/db"), "x");
    write(me.join("empty.txt"), "");
    write(me.join("private/diary.txt"), "日记");
    app.agents.save_host_env(&json!({ "paths": ["private"] })).unwrap();
    let key = app.k.cfg.layout.steward_channel("telegram");
    assert!(key.exists());
    janus_base::sys::link(&secret, me.join("looks-fine.txt")).unwrap();
    janus_base::sys::link(me.join(".ssh"), me.join("folder")).unwrap();
    janus_base::sys::link(app.k.cfg.layout.home().join("data"), me.join("data")).unwrap();
    let mut refused = vec![
        secret.clone(),
        me.join("projects/../.ssh/id_rsa"),
        me.join("looks-fine.txt"),
        me.join("folder/id_rsa"),
        me.join("projects/.env"),
        me.join("Library/Application Support/x/db.sqlite"),
        me.join("AppData/Roaming/x/db"),
        me.join("private/diary.txt"),
        key.clone(),
        me.join("data/janus.sqlite"),
        app.k.cfg.layout.home().join("work/chats/c1/a.txt"),
        me.join("empty.txt"),
        me.join("projects"),
        me.join("nothing.txt"),
        PathBuf::from("projects/b.txt"),
        PathBuf::from("~/.ssh/id_rsa"),
    ];
    write(app.k.cfg.layout.home().join("work/chats/c1/a.txt"), "a");
    // A disk that takes two cases for one.
    if me.join(".SSH").exists() {
        refused.extend([
            me.join(".SSH/ID_RSA"),
            me.join("LIBRARY/application support/x/db.sqlite"),
            me.join("PRIVATE/diary.txt"),
        ]);
    }
    let open = std::fs::File::open(&secret).unwrap();
    refused.extend(janus_base::testkit::system::path_of_open(&open));
    for path in &refused {
        let (text, err) = call(&app, wake(Job::Reply, Some(&asked), &[]), at(path)).await;
        assert!(err, "{}: {text}", path.display());
        assert!(!text.contains("私钥") && !text.contains(SECRET), "{text}");
    }
    drop(open);
    for args in [
        json!({}),
        json!({ "path": "/a", "file": "m/1" }),
        json!({ "to": "someone", "path": "/a" }),
        json!({ "file": "../a" }),
        json!({ "file": "m1/1" }),
    ] {
        assert!(call(&app, wake(Job::Reply, Some(&asked), &[]), args.clone()).await.1, "{args}");
    }
    assert!(copies(&app).is_empty(), "{:?}", copies(&app));

    // What the person keeps in the cloud is theirs, and so is a file a `..` leads to.
    let cloud = write(me.join("Library/Mobile Documents/com~apple~CloudDocs/c.txt"), "c");
    for path in [cloud, me.join("projects/../projects/b.txt"), PathBuf::from("~/projects/b.txt")] {
        let (text, err) = call(&app, wake(Job::Reply, Some(&asked), &[]), at(&path)).await;
        assert!(!err, "{}: {text}", path.display());
    }
    write(go, "");
    until("sent", || t.script().given.len() == 3).await;
    let names: Vec<String> = t.script().given.iter().map(|(name, _)| name.clone()).collect();
    assert_eq!(names, ["c.txt", "b.txt", "b.txt"], "one after another, as they were lined up");
}

/// What a run or a chat made: a file in the folder it works in and nowhere else, or a page it published.
#[tokio::test]
async fn what_work_made_goes_from_its_own_folder() {
    let (t, app, me) = bot("work").await;
    let chat = RecordKind::Solo(SoloKind::Chat);
    let dirs = chat.dirs(&app.k.cfg.layout, "c1");
    write(dirs.work.join("out/报告.md"), "# 报告");
    write(dirs.work.join(".env"), "KEY=1");
    write(app.k.cfg.layout.record_dirs("chats", "c2").work.join("a.txt"), "别的对话");
    write(me.join("outside.txt"), "x");
    janus_base::sys::link(me.join("outside.txt"), dirs.work.join("link.txt")).unwrap();
    app.k.db.insert_record("c1", chat, "写报告", dirs.work.to_str().unwrap(), &json!({}), 1).unwrap();
    // One that says it works in Janus's own folder gets nothing of it out.
    for (id, dir) in [("c3", app.k.cfg.layout.home().to_path_buf()), ("c4", app.k.cfg.layout.work())] {
        app.k.db.insert_record(id, chat, "别的", dir.to_str().unwrap(), &json!({}), 1).unwrap();
    }
    let page = |files: &[(&str, &str)]| {
        use janus_library::artifacts::{NewFile, Publish, publish};
        let files = files.iter().map(|(path, text)| NewFile::whole(*path, *text)).collect();
        let p = Publish { artifact: None, base: None, title: "看板/一", description: "", files, remove: vec![] };
        publish(&dirs.artifacts(), p, Lang::Zh).unwrap().unwrap().artifact
    };
    let one = page(&[("index.html", "<html><body>页面</body></html>")]);
    let many = page(&[("index.html", "<html><body>页面</body></html>"), ("more.html", "<p>二</p>")]);

    let go = me.join("go");
    let asked = at_work(&t, &app, "把报告发我", &go).await;
    for args in [
        json!({ "in": "c1", "path": "../c2/a.txt" }),
        json!({ "in": "c1", "path": "link.txt" }),
        json!({ "in": "c1", "path": ".env" }),
        json!({ "in": "c1", "path": me.join("outside.txt") }),
        json!({ "in": "c3", "path": "data/janus.sqlite" }),
        json!({ "in": "c4", "path": "chats/c1/out/报告.md" }),
        json!({ "in": "nobody", "path": "a.txt" }),
        json!({ "in": "c1", "artifact": "../../x" }),
        json!({ "artifact": one }),
    ] {
        let (text, err) = call(&app, wake(Job::Reply, Some(&asked), &[]), args.clone()).await;
        assert!(err, "{args}: {text}");
    }
    let (text, _) = call(&app, wake(Job::Reply, Some(&asked), &[]), json!({ "in": "c1", "artifact": "a0" })).await;
    assert!(text.contains(&one) && text.contains("看板"), "it is told which there are: {text}");
    for args in [
        json!({ "in": "c1", "path": "out/报告.md" }),
        json!({ "in": "c1", "artifact": one }),
        json!({ "in": "c1", "artifact": many }),
    ] {
        let (text, err) = call(&app, wake(Job::Reply, Some(&asked), &[]), args.clone()).await;
        assert!(!err, "{args}: {text}");
    }
    write(go, "");
    until("sent", || t.script().given.len() == 3).await;
    let given = t.script().given.clone();
    assert_eq!(given[0], ("报告.md".to_string(), "# 报告".as_bytes().to_vec()));
    assert_eq!(given[1].0, "看板 一 v1.html");
    assert!(String::from_utf8_lossy(&given[1].1).contains("页面"));
    assert_eq!(given[2].0, "看板 一 v1.zip");
    assert!(given[2].1.starts_with(b"PK"));
}

#[tokio::test]
async fn one_the_person_sent_goes_back_by_its_number() {
    let (t, app, _) = bot("back").await;
    t.script().picture = b"%PDF-1.7".to_vec();
    t.message(ME, ME, json!({ "document": { "file_id": "d", "file_name": "合同.pdf" }, "caption": "先存着" }));
    until("answered", || telegram::became(&app, "先存着") == Some(Delivery::Sent)).await;
    let kept = app.k.db.messages(0).unwrap().into_iter().find(|m| m.text == "先存着").unwrap();
    t.says(&ask(&json!({ "file": format!("{}/1", kept.id) })));
    until("sent", || t.script().given.len() == 1).await;
    assert_eq!(t.script().given[0], ("合同.pdf".to_string(), b"%PDF-1.7".to_vec()));
}

/// What does not go is tried as an answer is, then said in the chat, under the answer and to the steward.
#[tokio::test]
async fn one_that_does_not_go_is_said_so() {
    let (t, app, me) = bot("failed").await;
    let file = write(me.join("a.bin"), vec![7; 300_000]);
    // Too many at once, then cut off half way, then there.
    let wait = json!({ "ok": false, "error_code": 429, "description": "Too Many Requests", "parameters": { "retry_after": 0 } });
    t.script().answers.insert("sendDocument", vec![(429, wait)].into());
    t.says(&ask(&at(&file)));
    until("limited", || t.script().asked("sendDocument").len() == 1).await;
    t.script().cut_given = Some(Cut::Dropped);
    until("sent", || t.script().given.len() == 1).await;
    assert_eq!(t.script().given[0].1, std::fs::read(&file).unwrap(), "whole, from its start");
    until("noted", || rows(&app).iter().any(|(_, note)| note == "已发到 Telegram")).await;

    let large = json!({ "ok": false, "error_code": 413, "description": "Request Entity Too Large" });
    let no = json!({ "ok": false, "error_code": 400, "description": format!("Bad Request: no {SECRET}") });
    for (code, body, why) in [(413, large, "最多发 50 MB"), (400, no, "没有收下")] {
        let before = t.script().texts().len();
        t.script().answers.insert("sendDocument", vec![(code, body)].into());
        t.says(&ask(&at(&file)));
        until("said so", || t.script().texts().len() == before + 2).await;
        let said = t.script().texts().pop().unwrap();
        assert!(said.contains("没发出去的文件") && said.contains("a.bin") && said.contains(why), "{said}");
        assert!(said.contains(file.file_name().unwrap().to_str().unwrap()) && !said.contains(SECRET), "{said}");
        assert!(rows(&app).last().unwrap().1.contains(why), "{:?}", rows(&app));
    }
    // Out of reach for the file alone, after the words that it follows.
    let down = json!({ "ok": false, "error_code": 502, "description": "Bad Gateway" });
    t.script().answers.insert("sendDocument", std::iter::repeat_n((502, down), 10).collect());
    let before = t.script().texts().len();
    t.says(&ask(&at(&file)));
    until("said so", || t.script().texts().len() == before + 2).await;
    let said = t.script().texts().pop().unwrap();
    assert!(said.contains("没发出去的文件") && said.contains("连不上 Telegram"), "{said}");

    assert!(copies(&app).is_empty());
    t.says("刚才的呢");
    until("answered", || telegram::became(&app, "刚才的呢") == Some(Delivery::Sent)).await;
    let start = std::fs::read_to_string(app.k.cfg.layout.steward_tmp().join("start.json")).unwrap();
    assert!(start.contains("却没有发到用户那里的文件"), "the steward knows it did not go");
}

#[tokio::test]
async fn an_answer_has_ten_files_at_most_and_none_larger_than_the_channel_takes() {
    let (t, app, me) = bot("limits").await;
    let (file, go) = (write(me.join("a.txt"), "a"), me.join("go"));
    let asked = at_work(&t, &app, "都发我", &go).await;
    let large = me.join("large.bin");
    std::fs::File::create(&large).unwrap().set_len(50 * 1024 * 1024 + 1).unwrap();
    let (text, err) = call(&app, wake(Job::Reply, Some(&asked), &[]), at(&large)).await;
    assert!(err && text.contains("最多发 50 MB") && text.contains("large.bin"), "{text}");
    assert!(copies(&app).is_empty(), "what was copied of it is gone");
    for n in 0..=MAX_FILES {
        let (text, err) = call(&app, wake(Job::Reply, Some(&asked), &[]), at(&file)).await;
        assert_eq!(err, n == MAX_FILES, "{text}");
    }
    assert_eq!(copies(&app).len(), MAX_FILES);
    // Cleared while the first is on its way, none of them goes.
    t.script().cut_given = Some(Cut::Silent);
    write(go, "");
    until("uploading", || t.script().asked("sendDocument").len() == 1).await;
    app.clear_steward_messages().unwrap();
    until("the copies gone", || copies(&app).is_empty()).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(t.script().given.is_empty() && t.script().asked("sendDocument").len() == 1);
}

/// Janus stopped between the answer and its file: the file goes when it starts, once, and what no file needs is gone.
#[tokio::test]
async fn a_restart_sends_what_was_still_to_go() {
    let (t, app, me) = bot("restart").await;
    let file = write(me.join("a.txt"), "内容");
    t.script().cut_given = Some(Cut::Silent);
    t.says(&ask(&at(&file)));
    until("uploading", || t.script().asked("sendDocument").len() == 1).await;
    telegram::stop(&app);
    write(app.k.cfg.layout.steward_outgoing().join("left.part"), "half");
    write(app.k.cfg.layout.steward_outgoing().join("sf-old"), "old");
    std::fs::remove_file(&file).unwrap();
    let again = over(&me, &t);
    again.conversation_resume().unwrap();
    until("sent", || t.script().given.len() == 1).await;
    assert_eq!(t.script().given[0], ("a.txt".to_string(), "内容".as_bytes().to_vec()));
    until("noted", || rows(&again) == [("a.txt".into(), "已发到 Telegram".into())]).await;
    until("the copies gone", || copies(&again).is_empty()).await;
    assert_eq!(t.script().texts().len(), 1, "the answer is not sent again");
}

/// Stopped before the answer, it is asked again and lines its files up anew: the copies from before are gone.
#[tokio::test]
async fn a_restart_before_the_answer_leaves_no_copy() {
    let (t, app, me) = bot("restart-early").await;
    let (file, go) = (write(me.join("a.txt"), "内容"), me.join("go"));
    let asked = at_work(&t, &app, "把 a.txt 发我", &go).await;
    assert!(!call(&app, wake(Job::Reply, Some(&asked), &[]), at(&file)).await.1);
    assert_eq!(copies(&app).len(), 1);
    telegram::stop(&app);
    let again = over(&me, &t);
    again.conversation_resume().unwrap();
    assert!(copies(&again).is_empty(), "{:?}", copies(&again));
    write(go, "");
    until("answered", || t.script().texts().len() == 1).await;
}

/// Files still to go after a restart hold up nothing else, however long they take.
#[tokio::test]
async fn what_is_still_to_upload_after_a_restart_holds_nothing_up() {
    let (t, app, me) = bot("restart-upload").await;
    let file = write(me.join("a.txt"), "内容");
    t.script().cut_given = Some(Cut::Silent);
    t.says(&ask(&at(&file)));
    until("uploading", || t.script().asked("sendDocument").len() == 1).await;
    telegram::stop(&app);
    t.script().cut_given = Some(Cut::Silent);
    let again = over(&me, &t);
    again.conversation_resume().unwrap();
    until("uploading again", || t.script().asked("sendDocument").len() == 2).await;
    t.says("在吗");
    t.press(ME, 1, "x");
    until("answered", || telegram::became(&again, "在吗") == Some(Delivery::Sent)).await;
    until("pressed", || !t.script().asked("answerCallbackQuery").is_empty()).await;
    assert!(t.script().given.is_empty(), "before the file is through");
    until("sent", || t.script().given.len() == 1).await;
}

/// Who connected before files went through a chat app is told whose servers they go through first, once.
#[tokio::test]
async fn who_connected_before_is_told_before_the_first_goes() {
    let (t, app, me) = bot("untold").await;
    let file = write(me.join("a.txt"), "内容");
    let mut s = app.steward_settings().unwrap();
    assert!(!s.files_untold, "one who connects now read it");
    s.files_untold = true;
    app.k.db.put_app_setting(&s, 1).unwrap();
    t.says(&ask(&at(&file)));
    until("sent", || t.script().given.len() == 1).await;
    assert!(!app.steward_settings().unwrap().files_untold, "told before it went");
    app.tell_files_sent().unwrap();
    let told =
        |m: &Message| m.text.contains("可以在聊天应用里把文件发给管家") && m.text.contains("都经过 Telegram 的服务器");
    assert_eq!(app.k.db.messages(0).unwrap().iter().filter(|m| told(m)).count(), 1);
    assert!(!app.steward_settings().unwrap().files_untold);
}

/// Withdrawn consent ends it, as it does every tool.
#[tokio::test]
async fn nothing_goes_once_the_consent_is_gone() {
    let (t, app, me) = bot("consent").await;
    let (file, go) = (write(me.join("a.txt"), "内容"), me.join("go"));
    let asked = at_work(&t, &app, "发我", &go).await;
    assert!(!call(&app, wake(Job::Reply, Some(&asked), &[]), at(&file)).await.1);
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    assert!(call(&app, wake(Job::Reply, Some(&asked), &[]), at(&file)).await.1);
    write(go, "");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(copies(&app).is_empty() && t.script().asked("sendDocument").is_empty());
}

/// Sealed for WeChat's CDN with a key of its own, which goes with the message, and its size and sum with the asking.
#[tokio::test]
async fn a_file_goes_to_wechat_sealed() {
    let (url, s) = wechat::stand_in().await;
    let app = wechat::ready("give", &url);
    wechat::connected(&app, &url, &s).await;
    // Outside Janus's home, which the person's is in here.
    let dir = janus_base::testkit::scratch::dir("give-wechat");
    let text = write(dir.join("记录.txt"), "甲乙丙".repeat(40_000));
    let picture = write(dir.join("图.png"), b"\x89PNG\r\n\x1a\n and the rest");
    let say = |id: u64, words: &str| {
        s.lock().unwrap().updates.push_back(json!({ "ret": 0, "msgs": [wechat::said(id, "me", words, "ctx")] }));
    };
    say(41, &format!("{}\ncall send_file {}", ask(&at(&text)), at(&picture)));
    until("sent", || s.lock().unwrap().sent.len() == 3).await;
    {
        let s = s.lock().unwrap();
        use base64::Engine;
        for (i, (file, kind)) in [(&text, 4), (&picture, 2)].into_iter().enumerate() {
            let plain = std::fs::read(file).unwrap();
            let (ask, msg) = (&s.asked_up[i], &s.sent[i + 1]["msg"]);
            let key: Vec<u8> = (0..16)
                .map(|n| u8::from_str_radix(&ask["aeskey"].as_str().unwrap()[2 * n..2 * n + 2], 16).unwrap())
                .collect();
            assert_eq!(s.put[i].1, wechat::encrypted(&plain, key.as_slice().try_into().unwrap()));
            assert_eq!(
                (ask["rawsize"].as_u64(), ask["filesize"].as_u64()),
                (Some(plain.len() as u64), Some(s.put[i].1.len() as u64))
            );
            use md5::Digest;
            assert_eq!(ask["rawfilemd5"], janus_base::util::hex(&md5::Md5::digest(&plain)));
            assert_eq!(
                (ask["to_user_id"].as_str(), ask["media_type"].as_u64()),
                (Some("me"), Some(if kind == 2 { 1 } else { 3 }))
            );
            assert_eq!((msg["to_user_id"].as_str(), msg["context_token"].as_str()), (Some("me"), Some("ctx")));
            let item = &msg["item_list"][0];
            assert_eq!(item["type"], kind);
            let of = if kind == 2 { &item["image_item"] } else { &item["file_item"] };
            assert_eq!(of["media"]["encrypt_query_param"], "down");
            let sent_key =
                base64::engine::general_purpose::STANDARD.decode(of["media"]["aes_key"].as_str().unwrap()).unwrap();
            assert_eq!(sent_key, ask["aeskey"].as_str().unwrap().as_bytes());
        }
        let file = &s.sent[1]["msg"]["item_list"][0]["file_item"];
        assert_eq!((file["file_name"].as_str(), file["len"].as_str()), (Some("记录.txt"), Some("360000")));
    }

    // A server's trouble is tried again, a refusal is not; and nothing goes to an address that is not WeChat's.
    s.lock().unwrap().puts.push_back(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
    say(42, &ask(&at(&text)));
    until("sent", || s.lock().unwrap().sent.len() == 5).await;
    assert_eq!(s.lock().unwrap().put.len(), 4);
    s.lock().unwrap().puts.push_back(axum::http::StatusCode::FORBIDDEN);
    say(43, &ask(&at(&text)));
    until("said so", || s.lock().unwrap().sent.last().unwrap().to_string().contains("没发出去的文件")).await;
    assert_eq!(s.lock().unwrap().put.len(), 5);
    let (other, elsewhere) = wechat::stand_in().await;
    s.lock().unwrap().put_at = Some(other.replace("127.0.0.1", "127.0.0.1.evil.test") + "/c2c/upload");
    say(44, &ask(&at(&text)));
    let refused = || s.lock().unwrap().sent.iter().filter(|m| m.to_string().contains("没发出去的文件")).count() == 2;
    until("said so", refused).await;
    assert!(elsewhere.lock().unwrap().put.is_empty() && s.lock().unwrap().put.len() == 5);
}

#[tokio::test]
async fn a_file_goes_to_feishu_as_what_it_is() {
    let (url, s) = feishu::stand_in().await;
    let app = feishu::ready("give", &url);
    feishu::connected(&app, &s).await;
    let dir = janus_base::testkit::scratch::dir("give-feishu");
    let png = b"\x89PNG\r\n\x1a\n and the rest";
    let files = [
        write(dir.join("a.pdf"), "%PDF"),
        write(dir.join("b.mp4"), "video"),
        write(dir.join("c.png"), png),
        write(dir.join("d.png"), png),
    ];
    // The second picture is none the platform shows.
    let calls: Vec<String> = files.iter().map(|f| format!("call send_file {}", at(f))).collect();
    feishu::hand(&s, "e1", &feishu::event("om_1", feishu::ME, &format!("都发我\n{}", calls[..3].join("\n"))));
    until("sent", || feishu::sent(&s) == 4).await;
    s.lock().unwrap().puts.push_back(("/images", 234011));
    feishu::hand(&s, "e2", &feishu::event("om_2", feishu::ME, &format!("还有\n{}", calls[3])));
    until("sent", || feishu::sent(&s) == 6).await;
    {
        let s = s.lock().unwrap();
        let put: Vec<_> = s
            .put
            .iter()
            .map(|p| (p.path.rsplit('/').next().unwrap(), p.name.as_str(), p.fields[0].1.as_str()))
            .collect();
        assert_eq!(
            put,
            [
                ("files", "a.pdf", "pdf"),
                ("files", "b.mp4", "stream"),
                ("images", "c.png", "message"),
                ("files", "d.png", "stream"),
            ]
        );
        assert_eq!(s.put[2].content, png);
        assert_eq!(s.put[0].fields[1], ("file_name".to_string(), "a.pdf".to_string()));
        let kinds = [1, 2, 3, 5].map(|n| feishu::as_sent(&s, n));
        assert_eq!(
            kinds,
            [
                ("file".into(), json!({ "file_key": "key_1" })),
                ("file".into(), json!({ "file_key": "key_2" })),
                ("image".into(), json!({ "image_key": "key_3" })),
                ("file".into(), json!({ "file_key": "key_4" })),
            ]
        );
    }

    // The app was made before it needed the permission, or the platform takes no file so large: said so, tried once.
    for (code, why) in [(99991672, "还不能发文件"), (234006, "最多发 30 MB")] {
        let (before, put) = (feishu::sent(&s), s.lock().unwrap().put.len());
        s.lock().unwrap().puts.push_back(("/files", code));
        feishu::hand(
            &s,
            &format!("e{code}"),
            &feishu::event(&format!("om_{code}"), feishu::ME, &format!("再发\n{}", calls[0])),
        );
        until("said so", || feishu::sent(&s) == before + 2).await;
        assert!(feishu::words(&s, before + 1).1.contains(why), "{:?}", feishu::words(&s, before + 1));
        assert_eq!(s.lock().unwrap().put.len(), put);
    }

    // What the app lacks is asked for where the person is, and on its page until a file goes.
    let page = format!("{url}/app/cli_a/auth?q=im:resource:upload&op_from=openapi&token_type=tenant");
    assert!(feishu::words(&s, 7).1.contains(&page), "{:?}", feishu::words(&s, 7));
    until("noted", || feishu::feishu(&app)["mark"]["tone"] == "amber").await;
    let shown = feishu::feishu(&app);
    assert_eq!(
        (shown["state"].as_str(), shown["problem"]["title"].as_str()),
        (Some("connected"), Some("机器人缺少发文件的权限"))
    );
    assert_eq!(shown["problem"]["actions"][0]["to"], json!({ "kind": "link", "url": page }));
    feishu::hand(&s, "e9", &feishu::event("om_9", feishu::ME, &format!("开好了\n{}", calls[0])));
    until("sent", || feishu::feishu(&app)["mark"]["tone"] == "gray").await;
}
