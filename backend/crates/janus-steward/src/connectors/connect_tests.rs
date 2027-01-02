//! Connecting accounts, against stand-ins of their servers (`testdata/fake_connector.py`) and of
//! `janus-apple` (`testdata/fake_apple.py`): signing in with OAuth, with an app password and with
//! macOS's permission; what the collecting agent (the stand-in model, `testdata/fake_pi.py`)
//! keeps and leaves aside, the tools the steward may call, and where the browser may come back.

use crate::Steward;
use crate::connectors::{ConnectAsk, ConnectChoice};
use crate::sources::Pace;
use crate::store::StewardDb;
use crate::testkit::steward_with as test_app_with;
use crate::testkit::typed;
use janus_base::process::Start;
use janus_base::testkit::until;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The stand-in servers on a free port, stopped when this is dropped.
pub(super) struct Servers {
    child: std::process::Child,
    base: String,
    mail: String,
    log: PathBuf,
}

impl Servers {
    fn start(dir: &Path) -> Servers {
        use std::io::BufRead;
        std::fs::create_dir_all(dir).unwrap();
        let log = dir.join("connector.log");
        let script = janus_base::testkit::testdata("fake_connector.py");
        let mut child = std::process::Command::new("python3")
            .arg(script)
            .arg(&log)
            .stdout(std::process::Stdio::piped())
            .start()
            .unwrap();
        let mut ports = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut ports).unwrap();
        let (http, imap) = ports.trim().split_once(' ').unwrap();
        Servers { child, base: format!("http://127.0.0.1:{http}"), mail: format!("imap://127.0.0.1:{imap}"), log }
    }

    /// Nothing answers at the stand-ins from now on.
    pub(super) fn stop(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }

    fn log(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

impl Drop for Servers {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

/// A steward over the data in `home`, its connectors at the stand-ins.
pub(super) fn over(home: &Path, servers: &Servers) -> Arc<Steward> {
    let (base, mail) = (servers.base.clone(), servers.mail.clone());
    test_app_with(home, |c| {
        c.steward.connectors_url = base;
        c.steward.mail_url = mail;
    })
}

/// A steward set up and consented, its connectors at the stand-ins.
pub(super) fn ready(name: &str) -> (Arc<Steward>, Servers) {
    let dir = janus_base::testkit::scratch::dir(&format!("steward-connectors-{name}"));
    let servers = Servers::start(&dir.join("servers"));
    let app = over(&dir.join("home"), &servers);
    crate::testkit::stand_in_sidecar(&app);
    crate::testkit::set_up(&app, json!({}));
    (app, servers)
}

pub(super) fn ask(v: Value) -> ConnectAsk {
    serde_json::from_value(v).unwrap()
}

pub(super) fn choice(v: Value) -> ConnectChoice {
    serde_json::from_value(v).unwrap()
}

pub(super) fn flow_of(view: &Value) -> String {
    view["flow"].as_str().unwrap().to_string()
}

/// The items source `id` keeps, by title.
pub(super) fn titles(app: &Steward, id: &str) -> Vec<String> {
    let mut t: Vec<String> = app.k.db.latest_items(id, 100).unwrap().into_iter().map(|i| i.title).collect();
    t.sort();
    t
}

/// What source `id` left aside, by title, with the agent's reason.
fn skipped(app: &Steward, id: &str) -> Vec<(String, String)> {
    let mut s: Vec<(String, String)> =
        app.k.db.skipped(id, 0, 100).unwrap().into_iter().map(|k| (k.title, k.reason)).collect();
    s.sort();
    s
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

/// The app's card of source `id`.
pub(super) fn card(app: &Steward, id: &str) -> Value {
    let view = app.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    view["sources"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap()["connector"].clone()
}

/// Source `id`'s first collection, begun as it was connected, is over: noted, and the source let go.
/// What it keeps is there a moment before.
pub(crate) async fn first_collected(app: &Steward, id: &str) {
    let noted = || app.k.db.checks().unwrap().get(id).is_some_and(|c| c.went.is_some());
    until("the first collection", || noted() && !app.state.sources.is_held(id)).await;
}

/// Sign `flow` in in the browser: open the sign-in page, which approves at once, and come back
/// with its code and state. The state and code it carried.
async fn sign_in(app: &Arc<Steward>, flow: &str) -> (String, String) {
    let url = app.connect_login(flow).await.unwrap()["url"].as_str().unwrap().to_string();
    let browser = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let r = browser.get(&url).send().await.unwrap();
    let back = reqwest::Url::parse(r.headers()["location"].to_str().unwrap()).unwrap();
    assert!(back.as_str().starts_with(&app.oauth_redirect()), "back to Janus's callback: {back}");
    let q = |k: &str| back.query_pairs().find(|(n, _)| n == k).unwrap().1.into_owned();
    (q("code"), q("state"))
}

/// GitHub in the browser with Janus's own OAuth app, asking only for notifications: the tools that
/// write can't be turned on; the collecting agent keeps what concerns the person and leaves aside,
/// with why, what only watches, CI that passed and bots' updates; a kind left aside is collected
/// from then on once the person says so, a sentence added to what they want. What it keeps it
/// must have read: something no tool returned is refused. The tokens stay in the source's
/// sign-in file, nowhere the app reads.
#[tokio::test(flavor = "multi_thread")]
async fn github_signs_in_in_the_browser_and_collects_what_concerns_the_person() {
    let (app, servers) = ready("github");
    let view = app.connect_begin(ask(json!({ "preset": "github" }))).await.unwrap();
    let flow = flow_of(&view);
    assert_eq!((view["login"].as_str(), view["signed"].as_str()), (Some("oauth"), Some("needed")));
    assert_eq!(view["loginLine"], "在浏览器里登录 GitHub");
    let (code, state) = sign_in(&app, &flow).await;
    let log = servers.log();
    assert!(
        log.contains("authorize Ov23liBI986NLPyKNDmL notifications\n"),
        "Janus's own app, notifications only: {log}"
    );
    assert!(!log.contains("register"), "no client registered");
    assert!(app.oauth_callback(&code, &state, None).await);
    let view = app.connect_view(&flow).unwrap();
    assert_eq!((view["signed"].as_str(), view["account"].as_str()), (Some("done"), Some("@wanglei")));
    let tool = |name: &str| view["tools"].as_array().unwrap().iter().find(|t| t["name"] == name).unwrap().clone();
    assert_eq!(
        (tool("list_notifications")["on"].as_bool(), tool("create_issue")["on"].as_bool()),
        (Some(true), Some(false))
    );
    assert!(view["lockedLine"].as_str().is_some());
    let refused = app.connect_finish(&flow, choice(json!({ "tools": ["create_issue"] })));
    assert!(refused.unwrap_err().to_string().contains("没有标只读"));

    let preview = app.connect_preview(&flow, choice(json!({}))).await.unwrap();
    assert!(preview["line"].as_str().unwrap().contains("收进 2，跳过 3"), "{preview}");

    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    first_collected(&app, &id).await;
    assert_eq!(titles(&app, &id), ["Add the Gmail connector", "Fix race in session pool"]);
    let pr = app.k.db.latest_items(&id, 10).unwrap().into_iter().find(|i| i.title.starts_with("Fix")).unwrap();
    // GitHub's notifications give the API's address: kept as the page it stands for.
    assert_eq!(pr.link, "https://github.com/acme/shop/pull/482");
    assert!(pr.body.contains("\"mention\"") && pr.body.contains("pulls/482"), "its entry in the answer: {}", pr.body);
    assert_eq!(pr.summary, "mention：Fix race in session pool");
    assert_eq!(
        skipped(&app, &id),
        pairs(&[
            ("Bump serde from 1.0.1 to 1.0.2", "机器人升级依赖"),
            ("CI workflow run succeeded for main", "CI 通过了，没什么要做的"),
            ("Release v2.3", "只是关注的仓库发版"),
        ])
    );
    let c = card(&app, &id);
    assert_eq!(c["status"]["kind"], "ok");
    assert_eq!((c["status"]["tone"].as_str(), c["status"]["alert"].as_bool()), (Some("green"), Some(false)));
    assert_eq!(c["today"]["line"], "今天收进 2 条");
    assert_eq!(c["want"]["text"], c["want"]["default"], "{c}");
    assert!(!servers.log().contains("create_issue"), "nothing that writes is called");

    // What only watches, collected from now on: a sentence added to what the person wants.
    let rows = c["today"]["skipped"].as_array().unwrap().clone();
    let release = rows.iter().find(|r| r["title"] == "Release v2.3").unwrap();
    assert_eq!(
        (release["reason"].as_str(), release["collectKind"].as_str()),
        (Some("只是关注的仓库发版"), Some("以后收这类"))
    );
    let key = release["key"].as_str().unwrap();
    app.collect_kind(&id, serde_json::from_value(json!({ "key": key })).unwrap()).unwrap();
    let c = card(&app, &id);
    assert!(
        c["want"]["text"]
            .as_str()
            .unwrap()
            .ends_with("像「Release v2.3」这类也要收（之前因为「只是关注的仓库发版」跳过了）。"),
        "{c}"
    );
    assert!(c["today"]["skipped"].as_array().unwrap().iter().all(|r| r["title"] != "Release v2.3"), "{c}");
    assert!(app.collect_kind(&id, serde_json::from_value(json!({ "key": key })).unwrap()).is_err(), "once");
    app.forget_collected(Some(&id)).unwrap();
    assert_eq!(app.collect_accounts(Some(&id), Pace::Now).await.unwrap().len(), 1);
    assert_eq!(card(&app, &id)["status"]["kind"], "ok");
    assert!(titles(&app, &id).contains(&"Release v2.3".to_string()));

    // What it keeps it must have read this run.
    let want = |text: &str| app.update_steward_source(&id, typed(json!({ "want": text }))).unwrap();
    want("编一条看看");
    app.forget_collected(Some(&id)).unwrap();
    app.collect_accounts(Some(&id), Pace::Now).await.unwrap();
    assert!(!titles(&app, &id).contains(&"编的".to_string()), "nothing no tool returned is kept");
    want(" ");
    assert_eq!(card(&app, &id)["want"]["text"], card(&app, &id)["want"]["default"], "emptied, the default again");
    // Only a server of the person's own switches between looking into and collecting.
    assert!(app.update_steward_source(&id, typed(json!({ "uses": "lookup" }))).is_err());
    assert!(card(&app, &id)["use"].is_null());

    // The tokens are in the sign-in file only, readable by the person alone.
    let file = app.k.cfg.layout.steward_source_secrets(&id);
    let secrets = std::fs::read_to_string(&file).unwrap();
    let token = secrets.split("\"refresh_token\":\"").nth(1).unwrap().split('"').next().unwrap();
    assert!(janus_base::testkit::system::is_owner_only(&file));
    let shown = app.steward_view(janus_base::lang::Lang::Zh, None).unwrap().to_string();
    let stored = serde_json::to_string(&app.k.db.get::<crate::Source>(&id).unwrap().unwrap()).unwrap();
    assert!(!shown.contains(token) && !stored.contains(token));

    // Removing the source removes its sign-in.
    assert!(app.remove_steward_source(&id).unwrap());
    assert!(!file.exists());
}

/// Notion over OAuth: Janus registers its own client, the browser comes back with the state Janus
/// gave, which is taken once; the pages are collected, an empty one left aside. Once the person
/// revokes the access, the card says to sign in again.
#[tokio::test(flavor = "multi_thread")]
async fn notion_signs_in_with_oauth_and_the_state_is_taken_once() {
    let (app, servers) = ready("notion");
    let view = app.connect_begin(ask(json!({ "preset": "notion" }))).await.unwrap();
    let flow = flow_of(&view);
    assert_eq!((view["login"].as_str(), view["signed"].as_str()), (Some("oauth"), Some("needed")));
    let (code, state) = sign_in(&app, &flow).await;
    assert!(servers.log().contains("register client-"), "a client of Janus's own");
    assert!(!app.oauth_callback(&code, "a-state-never-given", None).await);
    assert!(app.oauth_callback(&code, &state, None).await);
    assert!(!app.oauth_callback(&code, &state, None).await, "a state is taken once");
    let view = app.connect_view(&flow).unwrap();
    assert_eq!((view["signed"].as_str(), view["account"].as_str()), (Some("done"), Some("王磊 · Acme")));

    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    first_collected(&app, &id).await;
    assert_eq!(titles(&app, &id), ["Q1 路线图", "客户访谈记录"]);
    assert_eq!(skipped(&app, &id), pairs(&[("周会模板", "空白的模板页")]));
    let roadmap = app.k.db.latest_items(&id, 10).unwrap().into_iter().find(|i| i.title == "Q1 路线图").unwrap();
    assert_eq!(roadmap.link, "https://www.notion.so/p1");
    assert!(
        roadmap.body.contains("连接器、隐私规则"),
        "the fullest answer about it, the page fetched: {}",
        roadmap.body
    );
    let secrets = std::fs::read_to_string(app.k.cfg.layout.steward_source_secrets(&id)).unwrap();
    assert!(secrets.contains("dcr-secret") && secrets.contains("refresh_token"), "kept to refresh later");
    // Who the person is, for the rules and the steward.
    let me = app.steward_view(janus_base::lang::Lang::Zh, None).unwrap()["setup"]["privacy"]["me"].clone();
    assert!(me.as_array().unwrap().iter().any(|m| m["text"] == "王磊" && m["auto"] == true), "{me}");

    reqwest::Client::new().post(format!("{}/control/revoke", servers.base)).send().await.unwrap();
    // Due again: the minute's tick collects it.
    crate::testkit::collection_ages(&app, &id, 20 * 60 * 1000);
    app.collect_steward(crate::agent::work::CONNECTOR_SOURCES, Pace::WhenDue).await.unwrap();
    let c = card(&app, &id);
    assert_eq!(c["status"]["kind"], "login");
    assert_eq!(
        (c["status"]["tone"].as_str(), c["status"]["alert"].as_bool()),
        (Some("red"), Some(true)),
        "it asks for the person"
    );
    assert_eq!(titles(&app, &id).len(), 2, "what it collected stays");
    // What its note says to choose is what the card's button is called.
    for lang in [janus_base::lang::Lang::Zh, janus_base::lang::Lang::En] {
        let view = app.steward_view(lang, None).unwrap();
        let source = view["sources"].as_array().unwrap().iter().find(|s| s["id"] == id.as_str()).unwrap();
        let card = &source["connector"];
        let (note, button) = (&card["status"]["problem"], card["signInAgain"].as_str().unwrap());
        assert!(note["fix"].as_str().unwrap().contains(button), "{note} names the button {button}");
        assert!(note["actions"][0]["label"].as_str().unwrap().contains(button), "{note}");
    }
}

/// Signed in, but the server could not be reached after: not connected, and nothing to save,
/// with why on the sheet; tried again and reached, it is saved with the tools the server listed.
/// The same when a source signs in again.
#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_whose_server_was_not_reached_cannot_be_saved() {
    let (app, servers) = ready("unreached");
    let down = |down: bool| {
        let url = format!("{}/control/down", servers.base);
        async move { reqwest::Client::new().post(url).json(&json!({ "down": down })).send().await.unwrap() }
    };
    let view = app.connect_begin(ask(json!({ "preset": "github" }))).await.unwrap();
    let flow = flow_of(&view);
    let (code, state) = sign_in(&app, &flow).await;
    down(true).await;
    assert!(app.oauth_callback(&code, &state, None).await, "the browser sign-in itself went");
    let view = app.connect_view(&flow).unwrap();
    assert_eq!(view["signed"], "needed", "{view}");
    assert!(view["problem"].to_string().contains("503"), "{view}");
    assert!(view["signedLine"].is_null() && view["tools"].as_array().unwrap().is_empty());
    assert!(app.connect_preview(&flow, choice(json!({}))).await.is_err());
    assert!(app.connect_finish(&flow, choice(json!({}))).is_err(), "nothing is saved unreached");
    assert!(
        app.steward_view(janus_base::lang::Lang::Zh, None).unwrap()["sources"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["connector"].is_null())
    );

    down(false).await;
    let (code, state) = sign_in(&app, &flow).await;
    assert!(app.oauth_callback(&code, &state, None).await);
    let view = app.connect_view(&flow).unwrap();
    assert_eq!((view["signed"].as_str(), view["problem"].as_str()), (Some("done"), None));
    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    let saved = |app: &Steward| app.k.db.get::<crate::Source>(&id).unwrap().unwrap().connector().unwrap().clone();
    let c = saved(&app);
    assert!(c.known.contains(&"create_issue".to_string()) && c.tools.contains(&"list_notifications".to_string()));
    assert_eq!(c.account, "@wanglei");

    // A source signing in again first tries the sign-in it has: not reached, it stays as it was.
    down(true).await;
    let view = app.connect_begin(ask(json!({ "source": id }))).await.unwrap();
    let again = flow_of(&view);
    assert_eq!(view["signed"], "needed", "{view}");
    assert!(view["problem"].to_string().contains("503"), "{view}");
    assert!(app.connect_finish(&again, choice(json!({}))).is_err());
    assert_eq!(saved(&app), c, "the source is as it was");
    down(false).await;
    let view = app.connect_update(&again, ask(json!({}))).await.unwrap();
    assert_eq!(view["signed"], "done", "{view}");
    app.connect_finish(&again, choice(json!({}))).unwrap();
    assert_eq!(saved(&app).known, c.known);
}

/// Gmail over IMAP with the address and an app password (spaces as Google shows it dropped): a
/// wrong password is refused and said so; it only looks, with Janus's own search and read tools;
/// the agent keeps the Primary inbox and what was sent, a conversation once with its newest
/// message, and leaves aside promotions and GitHub's mail, whose texts it never reads. Once the
/// password is revoked, the card says to sign in again.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_signs_in_with_an_app_password_and_reads_what_concerns_the_person() {
    let (app, servers) = ready("gmail");
    let view = app.connect_begin(ask(json!({ "preset": "gmail" }))).await.unwrap();
    let flow = flow_of(&view);
    assert_eq!((view["login"].as_str(), view["signed"].as_str()), (Some("password"), Some("needed")));
    assert!(app.connect_login(&flow).await.is_err(), "nothing to open in the browser");
    let refused = app
        .connect_update(&flow, ask(json!({ "address": "me-at-example.com", "password": "wrong-password" })))
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("邮箱地址不对"), "the server says the address is not one: {refused}");
    let view = app
        .connect_update(&flow, ask(json!({ "address": "me@example.com", "password": "wrong-password" })))
        .await
        .unwrap();
    assert_eq!(view["signed"], "needed");
    assert!(view["problem"].to_string().contains("应用专用密码"), "{view}");
    let view = app
        .connect_update(&flow, ask(json!({ "address": " me@example.com ", "password": "abcd efgh ijkl mnop" })))
        .await
        .unwrap();
    assert_eq!((view["signed"].as_str(), view["account"].as_str()), (Some("done"), Some("me@example.com")));
    assert!(view["signedLine"].as_str().unwrap().contains("me@example.com"));

    let preview = app.connect_preview(&flow, choice(json!({}))).await.unwrap();
    assert!(preview["line"].as_str().unwrap().contains("收进 2，跳过 2"), "{preview}");
    assert_eq!(preview["skipped"][0]["reason"], "促销邮件", "{preview}");

    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    first_collected(&app, &id).await;
    assert_eq!(titles(&app, &id), ["周五评审改到下午", "回复：季度计划"]);
    let review = app.k.db.latest_items(&id, 10).unwrap().into_iter().find(|i| i.title.starts_with("周五")).unwrap();
    assert!(review.body.contains("三点见"), "the newest message's text: {}", review.body);
    assert!(review.link.starts_with("https://mail.google.com/mail/u/me%40example.com/#search/rfc822msgid"));
    assert_eq!(
        skipped(&app, &id),
        pairs(&[
            ("[acme/shop] Fix race in session pool (#482)", "GitHub 的通知邮件，GitHub 那边已经收了"),
            ("双十二大促", "促销邮件"),
        ])
    );
    let log = servers.log();
    assert!(log.contains("imap examine \"[Gmail]/All Mail\""), "{log}");
    assert!(log.contains("imap search category:primary newer_than:7d"), "Gmail's own search: {log}");
    assert!(!log.contains("imap refused"), "it only looks: {log}");
    let bodies: Vec<&str> = log.lines().filter(|l| l.starts_with("imap fetch body")).collect();
    assert!(
        bodies.iter().all(|l| !l.contains('2') && !l.contains('3')),
        "what is left aside is not fetched: {bodies:?}"
    );
    assert_eq!(card(&app, &id)["status"]["kind"], "ok");
    let secrets = std::fs::read_to_string(app.k.cfg.layout.steward_source_secrets(&id)).unwrap();
    assert!(secrets.contains("abcdefghijklmnop"));
    let shown = app.steward_view(janus_base::lang::Lang::Zh, None).unwrap().to_string();
    assert!(!shown.contains("abcdefghijklmnop"));

    reqwest::Client::new().post(format!("{}/control/revoke", servers.base)).send().await.unwrap();
    crate::testkit::collection_ages(&app, &id, 20 * 60 * 1000);
    app.collect_steward(crate::agent::work::CONNECTOR_SOURCES, Pace::WhenDue).await.unwrap();
    assert_eq!(card(&app, &id)["status"]["kind"], "login");
}

/// How often an account is collected is the person's to pick on its card, from the choices only:
/// what its preset was collected at until they do, the card and the accounts' line saying so.
/// Changed, it counts from the next collection: an hour picked, five minutes after the last is
/// not due, an hour after is; collecting now does not wait for it.
#[tokio::test]
async fn an_account_is_collected_as_often_as_its_card_says() {
    let (app, _servers) = ready("every");
    let flow = flow_of(&app.connect_begin(ask(json!({ "preset": "gmail" }))).await.unwrap());
    app.connect_update(&flow, ask(json!({ "address": "me@example.com", "password": "abcd efgh ijkl mnop" })))
        .await
        .unwrap();
    let preview = app.connect_preview(&flow, choice(json!({}))).await.unwrap();
    assert!(preview["note"].as_str().unwrap().contains("连上之后每 5 分钟收一次新的"), "{preview}");
    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    first_collected(&app, &id).await;
    let accounts = || {
        let view = app.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
        let parts = view["setup"]["parts"].as_array().unwrap();
        parts.iter().find(|p| p["title"] == "账号").unwrap()["how"].as_str().unwrap().to_string()
    };
    let c = card(&app, &id);
    assert_eq!(c["every"]["every"], "5m", "Gmail's as it was: {c}");
    let labels: Vec<&str> =
        c["every"]["choices"].as_array().unwrap().iter().map(|x| x["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["每 5 分钟", "每 15 分钟", "每 30 分钟", "每小时", "每 2 小时", "每 4 小时"]);
    assert!(c["status"]["line"].as_str().unwrap().ends_with(" · 每 5 分钟收一次"), "{c}");
    assert_eq!(accounts(), "Gmail 每 5 分钟看一遍；只请求读的权限");

    for refused in [json!("10m"), json!(60), json!("")] {
        assert!(serde_json::from_value::<crate::SourceEdit>(json!({ "every": refused })).is_err(), "{refused}");
    }
    app.update_steward_source(&id, typed(json!({ "every": "1h" }))).unwrap();
    let c = card(&app, &id);
    assert_eq!(c["every"]["every"], "1h");
    assert!(c["status"]["line"].as_str().unwrap().ends_with(" · 每小时收一次"), "{c}");
    assert_eq!(accounts(), "Gmail 每小时看一遍；只请求读的权限");

    let went = || app.k.db.checks().unwrap()[&id].went.unwrap();
    let c = app.k.db.get::<crate::Source>(&id).unwrap().unwrap().connector().cloned().unwrap();
    let due = |pace| app.connector_due(&id, &c, pace).unwrap().is_some();
    crate::testkit::collection_ages(&app, &id, 6 * 60 * 1000);
    let before = went();
    assert!(!due(Pace::WhenDue), "six minutes after: not due an hour on");
    app.collect_steward(crate::agent::work::CONNECTOR_SOURCES, Pace::WhenDue).await.unwrap();
    assert_eq!(went(), before, "not collected");
    assert!(due(Pace::Now), "collecting now does not wait for it");
    crate::testkit::collection_ages(&app, &id, 60 * 60 * 1000);
    app.collect_steward(crate::agent::work::CONNECTOR_SOURCES, Pace::WhenDue).await.unwrap();
    assert!(went() > before, "an hour after: collected");
}

/// A server of the person's own is looked into at first: the steward may call the read-only
/// tools they turned on, nothing else. Chosen to collect, the collecting agent reads it like any
/// account, a preview first.
#[tokio::test(flavor = "multi_thread")]
async fn a_custom_server_is_looked_into_or_collected_with_the_tools_turned_on_only() {
    let (app, servers) = ready("custom");
    let far = app.connect_begin(ask(json!({ "preset": "custom", "url": "http://kb.example.com/mcp" }))).await;
    assert!(far.is_err(), "a server elsewhere is reached over HTTPS only");
    let url = format!("{}/custom", servers.base);
    let view = app.connect_begin(ask(json!({ "preset": "custom", "url": url }))).await.unwrap();
    let flow = flow_of(&view);
    assert_eq!(view["signed"], "done");
    assert!(app.connect_preview(&flow, choice(json!({}))).await.is_err(), "looked into only: nothing to preview");
    assert!(app.connect_finish(&flow, choice(json!({ "tools": ["kb_delete"] }))).is_err());
    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    assert!(app.has_source_tools());

    let l = janus_base::lang::Lang::Zh;
    let mut w = crate::agent::work::Wake::new(crate::agent::work::Task::Reply, None, None);
    let listed = app.connector_tool(&mut w, crate::agent::tools::Tool::SourceTools, &json!({}), l).await.unwrap();
    assert!(listed.contains("kb_search") && !listed.contains("kb_delete"), "{listed}");
    let refused = app
        .connector_tool(&mut w, crate::agent::tools::Tool::UseSource, &json!({ "source": id, "tool": "kb_delete" }), l)
        .await;
    assert!(refused.is_err());
    let found = app
        .connector_tool(
            &mut w,
            crate::agent::tools::Tool::UseSource,
            &json!({ "source": id, "tool": "kb_search", "arguments": { "q": "发布" } }),
            l,
        )
        .await
        .unwrap();
    assert!(found.contains("wiki/release.md"), "{found}");
    assert_eq!(w.looked[0].count, 1);
    assert!(titles(&app, &id).is_empty(), "looked into, nothing kept");

    // Paused, it is not looked into.
    app.update_steward_source(&id, typed(json!({ "enabled": false }))).unwrap();
    assert!(
        app.connector_tool(
            &mut w,
            crate::agent::tools::Tool::UseSource,
            &json!({ "source": id, "tool": "kb_search" }),
            l
        )
        .await
        .is_err()
    );
    assert!(!app.has_source_tools());

    // Opened again from its card, the sheet is named for it, not added again.
    app.update_steward_source(&id, typed(json!({ "enabled": true }))).unwrap();
    let view = app.connect_begin(ask(json!({ "source": id }))).await.unwrap();
    assert!(view["title"].as_str().unwrap().starts_with("修改「"), "named, not added again: {view}");
    app.connect_cancel(&flow_of(&view));

    // Its card's switch turns it to collect: the collecting agent goes at once, by what the
    // person wants, which the card now shows to change.
    let c = card(&app, &id);
    assert_eq!((c["use"]["collect"].as_bool(), c["want"].is_null()), (Some(false), true), "{c}");
    assert!(c["use"]["line"].as_str().unwrap().starts_with("只查不收") && c["collects"].is_null(), "{c}");
    app.update_steward_source(&id, typed(json!({ "uses": "collect", "want": "团队知识库里的发布流程" }))).unwrap();
    first_collected(&app, &id).await;
    assert_eq!(titles(&app, &id), ["发布流程"]);
    let c = card(&app, &id);
    assert_eq!(
        (c["use"]["collect"].as_bool(), c["want"]["text"].as_str()),
        (Some(true), Some("团队知识库里的发布流程"))
    );
    assert!(c["collects"].is_null() && c["status"]["kind"] != "lookup", "{c}");

    // And back: only looked into, what it wants kept for the next time it collects.
    app.update_steward_source(&id, typed(json!({ "uses": "lookup" }))).unwrap();
    let c = card(&app, &id);
    assert_eq!((c["use"]["collect"].as_bool(), c["status"]["kind"].as_str()), (Some(false), Some("lookup")), "{c}");
    assert!(c["want"].is_null() && c["today"].is_null(), "{c}");
    let saved = app.k.db.get::<crate::Source>(&id).unwrap().unwrap().connector().unwrap().clone();
    assert_eq!(saved.want, "团队知识库里的发布流程");
    assert!(!servers.log().contains("kb_delete"));
}

/// How a server of the person's own speaks MCP is found out as it is connected and kept with it: a
/// later use asks nothing. One connected before this was kept, and one that changed since, are
/// found out by the use itself, which works.
#[tokio::test(flavor = "multi_thread")]
async fn how_a_connected_server_speaks_is_kept_with_it() {
    use crate::agent::tools::Tool;
    use crate::connectors::Way;
    use janus_library::mcp::era::Era;
    use std::io::BufRead;
    /// The stand-in, ended with the test.
    struct Ended(std::process::Child);
    impl Drop for Ended {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let (app, _servers) = ready("eras");
    let dir = janus_base::testkit::scratch::dir("steward-connectors-eras-server");
    std::fs::create_dir_all(&dir).unwrap();
    let (log, kind) = (dir.join("log"), dir.join("kind"));
    std::fs::write(&kind, "legacy").unwrap();
    let mut child = std::process::Command::new("python3")
        .arg(janus_base::testkit::testdata("fake_mcp_eras.py"))
        .arg("http")
        .args([&log, &kind])
        .stdout(std::process::Stdio::piped())
        .start()
        .unwrap();
    let mut port = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut port).unwrap();
    let server = Ended(child);
    let url = format!("http://127.0.0.1:{}/mcp", port.trim());

    let view = app.connect_begin(ask(json!({ "preset": "custom", "url": url }))).await.unwrap();
    assert_eq!(view["signed"], "done", "{view}");
    let id = app.connect_finish(&flow_of(&view), choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    let stored = || app.k.db.get::<crate::Source>(&id).unwrap().unwrap();
    let era = || match &stored().connector().unwrap().way {
        Way::Mcp { era, .. } => *era,
        other => panic!("{other:?}"),
    };
    assert_eq!(era(), Some(Era::Legacy), "found out as it was connected");

    let l = janus_base::lang::Lang::Zh;
    let look = async || {
        std::fs::write(&log, "").unwrap();
        let mut w = crate::agent::work::Wake::new(crate::agent::work::Task::Reply, None, None);
        let args = json!({ "source": id, "tool": "echo", "arguments": { "text": "发布" } });
        let said = app.connector_tool(&mut w, Tool::UseSource, &args, l).await;
        let asked = std::fs::read_to_string(&log).unwrap().lines().filter(|m| *m == "server/discover").count();
        (said, asked)
    };
    let (said, asked) = look().await;
    assert!(said.unwrap().contains("发布"));
    assert_eq!(asked, 0, "what is kept is gone by");

    std::fs::write(&kind, "modern").unwrap();
    let (said, asked) = look().await;
    assert!(said.unwrap().contains("发布"), "the use that finds out works");
    assert_eq!((asked, era()), (1, Some(Era::Modern)));
    assert_eq!(look().await.1, 0);

    // Stored before this was kept.
    let mut old = stored();
    if let Way::Mcp { era, .. } = &mut old.connector_mut().unwrap().way {
        *era = None;
    }
    app.k.db.replace(&old, janus_base::util::now_ms()).unwrap();
    assert_eq!(era(), None);
    let (said, asked) = look().await;
    assert!(said.unwrap().contains("发布"));
    assert_eq!((asked, era()), (1, Some(Era::Modern)));

    // A login that is due says nothing of how it speaks.
    std::fs::write(&kind, "login").unwrap();
    assert!(look().await.0.is_err());
    assert_eq!(era(), Some(Era::Modern));
    drop(server);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The presets the add menu offers say where things go and what never happens.
#[test]
fn the_presets_say_what_they_read_and_never_do() {
    let dir = janus_base::testkit::scratch::dir("steward-connectors-presets");
    let app = test_app_with(&dir, |c| c.shared.features.apple_apps = true);
    let s = app.steward_settings().unwrap();
    let presets = app.connector_presets(&s, janus_base::lang::Lang::Zh).unwrap();
    let names: Vec<&str> = presets.as_array().unwrap().iter().map(|p| p["preset"].as_str().unwrap()).collect();
    assert_eq!(names, ["github", "gmail", "notion", "calendar", "reminders", "notes", "custom"]);
    // The add menu puts Apple's apps together, the accounts apart from the person's own servers.
    let menu = crate::sources::parts(&[], &presets, true, janus_base::lang::Lang::Zh);
    let part = |i: usize| -> Vec<&str> {
        menu[i]["items"].as_array().unwrap().iter().map(|p| p["preset"].as_str().unwrap_or("-")).collect()
    };
    assert_eq!(
        (part(1), part(2), part(3)),
        (vec!["-", "calendar", "reminders", "notes"], vec!["github", "gmail", "notion"], vec!["custom"])
    );
    assert!(presets[3]["say"].as_array().unwrap().iter().any(|r| r["v"].as_str().unwrap().contains("不读通讯录")));
    assert!(
        presets[1]["say"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["no"] == true && r["v"].as_str().unwrap().contains("发信"))
    );
}

/// Without Apple's apps the menu has none of them and no part for them, and asking for one anyway is
/// refused in words the person can use; what is there still connects.
#[tokio::test]
async fn where_there_are_no_apple_apps_none_is_offered_or_taken() {
    let dir = janus_base::testkit::scratch::dir("steward-no-apple-apps");
    let app = test_app_with(&dir, |c| c.shared.features.apple_apps = false);
    crate::testkit::set_up(&app, json!({}));
    let l = janus_base::lang::Lang::Zh;
    let presets = app.connector_presets(&app.steward_settings().unwrap(), l).unwrap();
    let names: Vec<&str> = presets.as_array().unwrap().iter().map(|p| p["preset"].as_str().unwrap()).collect();
    assert_eq!(names, ["github", "gmail", "notion", "custom"]);
    let menu = crate::sources::parts(&[], &presets, false, l);
    assert_eq!(menu.as_array().unwrap().len(), 3);
    assert!(!menu.to_string().contains("notifications") && !menu.to_string().contains("Apple"), "{menu}");
    for preset in ["calendar", "reminders", "notes"] {
        let refused = app.connect_begin(ask(json!({ "preset": preset }))).await.unwrap_err().to_string();
        assert!(refused.contains("只能在 Mac 上连接"), "{refused}");
    }
    let refused = app.add_steward_source(typed(json!({ "kind": "notifications" }))).unwrap_err().to_string();
    assert!(refused.contains("只能在 Mac 上收"), "{refused}");
    app.connect_begin(ask(json!({ "preset": "gmail" }))).await.unwrap();
}

/// Where Janus can move nothing to a Trash, no folder is set to be tidied; it is still read.
#[test]
fn without_a_trash_no_folder_is_tidied() {
    let dir = janus_base::testkit::scratch::dir("steward-no-trash");
    let app = test_app_with(&dir, |c| {
        c.shared.features.trash = false;
        c.steward.trash_dir = String::new();
    });
    let folder = |tidy: &str| app.add_steward_source(typed(json!({ "kind": "folder", "path": dir, "tidy": tidy })));
    assert!(folder("daily").unwrap_err().to_string().contains("还不能收拾文件夹"));
    folder("off").unwrap();
}

/// A steward set up and consented, reading Calendar, Reminders and Notes through the stand-in of
/// `janus-apple` on `data` (what the apps hold and what macOS says); and the file it logs its calls to.
#[cfg(target_os = "macos")]
pub(crate) fn ready_on_this_mac(name: &str, data: &Value) -> (Arc<Steward>, PathBuf, PathBuf) {
    let dir = janus_base::testkit::scratch::dir(&format!("steward-apple-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("apple.json");
    std::fs::write(&file, data.to_string()).unwrap();
    let script = janus_base::testkit::testdata("fake_apple.py");
    let helper = dir.join("janus-apple");
    std::fs::write(&helper, format!("#!/bin/sh\nexec python3 '{}' '{}' \"$@\"\n", script.display(), file.display()))
        .unwrap();
    janus_base::sys::make_executable(&helper).unwrap();
    let path = helper.display().to_string();
    let app = test_app_with(&dir.join("home"), |c| c.steward.apple_helper = path);
    crate::testkit::set_up(&app, json!({}));
    let log = PathBuf::from(format!("{}.log", file.display()));
    (app, file, log)
}

/// Connect Gmail as the sheet does, once its first collection is done. The source's id.
pub(super) async fn connect_gmail(app: &Arc<Steward>) -> String {
    let flow = flow_of(&app.connect_begin(ask(json!({ "preset": "gmail" }))).await.unwrap());
    let signed = json!({ "address": "me@example.com", "password": "abcd efgh ijkl mnop" });
    app.connect_update(&flow, ask(signed)).await.unwrap();
    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    first_collected(app, &id).await;
    id
}

/// Connect `preset` on this Mac as the sheet does: begin, ask macOS, finish. The source's id.
#[cfg(target_os = "macos")]
pub(crate) async fn connect_on_this_mac(app: &Arc<Steward>, preset: &str) -> String {
    let flow = flow_of(&app.connect_begin(ask(json!({ "preset": preset }))).await.unwrap());
    let view = app.connect_update(&flow, ask(json!({ "allow": true }))).await.unwrap();
    assert_eq!(view["signed"], "done", "{view}");
    app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string()
}

/// Calendar is read only once macOS allowed it, and only once the person asked macOS: each
/// occurrence of an event in the two weeks ahead is an item, invitations declined and holidays left
/// out by its fixed rules, with no model. Nothing is kept to sign in with, and there is no signing out: once macOS takes
/// the permission back, the card says to allow it again and keeps what came in.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread")]
async fn calendar_is_read_once_macos_allows_it() {
    let now = janus_base::util::now_ms();
    let h = 3600 * 1000;
    let event = |id: &str, title: &str, start: i64, extra: Value| {
        let mut e = json!({ "id": id, "title": title, "start": start, "end": start + h, "allDay": false,
            "location": "", "notes": "", "calendar": "工作", "subscribed": false, "declined": false,
            "attendees": 0, "organizer": "", "modified": now - h });
        e.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        e
    };
    let data = json!({ "calendar": { "events": [
        event("W", "产品周会", now + 24 * h, json!({ "attendees": 8, "organizer": "王磊", "location": "3F" })),
        event("W", "产品周会", now + 8 * 24 * h, json!({ "attendees": 8, "organizer": "王磊" })),
        event("D", "供应商路演", now + 48 * h, json!({ "declined": true })),
        event("H", "元旦", now + 72 * h, json!({ "calendar": "中国节假日", "subscribed": true, "allDay": true })),
        event("F", "明年的事", now + 40 * 24 * h, json!({})),
    ]}});
    let (app, file, log) = ready_on_this_mac("calendar", &data);
    let view = app.connect_begin(ask(json!({ "preset": "calendar" }))).await.unwrap();
    let flow = flow_of(&view);
    assert_eq!((view["login"].as_str(), view["signed"].as_str()), (Some("system"), Some("needed")));
    assert!(view["allow"]["line"].as_str().unwrap().contains("日历"), "{view}");
    assert!(!log.exists(), "macOS is asked only once the person says so");
    assert!(app.connect_login(&flow).await.is_err(), "nothing to open in the browser");
    let view = app.connect_update(&flow, ask(json!({ "allow": true }))).await.unwrap();
    assert_eq!(view["signed"], "done");
    assert!(view["signedLine"].as_str().unwrap().contains("macOS 已允许"), "{view}");

    let preview = app.connect_preview(&flow, choice(json!({}))).await.unwrap();
    assert_eq!(preview["line"], "过去一天和之后两周：收进 2", "{preview}");
    assert!(!preview["note"].as_str().unwrap().contains("模型"), "{preview}");
    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    first_collected(&app, &id).await;
    assert_eq!(titles(&app, &id), ["产品周会", "产品周会"], "each occurrence, none a month on");
    let c = card(&app, &id);
    assert!(c["want"].is_null() && c["collects"].as_str().unwrap().contains("不收拒绝了的邀请"), "{c}");
    // Read by fixed rules, with no model: how often is not the person's to pick.
    assert!(c["every"].is_null() && !c["status"]["line"].as_str().unwrap().contains("收一次"), "{c}");
    let refused = app.update_steward_source(&id, typed(json!({ "every": "1h" }))).unwrap_err();
    assert!(refused.to_string().contains("本机应用按固定的间隔收"), "{refused}");
    let first = app.k.db.latest_items(&id, 10).unwrap().into_iter().find(|i| i.body.contains("3F")).unwrap();
    assert!(first.body.contains("8 人参加 · 组织者王磊"), "{}", first.body);
    assert!(skipped(&app, &id).is_empty(), "left out by rule, not listed");
    assert!(!app.k.cfg.layout.steward_source_secrets(&id).exists(), "nothing kept to sign in with");
    let c = card(&app, &id);
    assert_eq!((c["status"]["kind"].as_str(), c["canSignOut"].as_bool()), (Some("ok"), Some(false)));
    assert!(c["revoke"].as_str().unwrap().contains("隐私与安全性 › 日历"), "{c}");
    let calls = std::fs::read_to_string(&log).unwrap();
    assert_eq!(calls.lines().filter(|l| l.starts_with("calendar allow")).count(), 1, "{calls}");
    // There is one calendar: the add menu greys it, and a second is refused.
    let view = app.steward_view(janus_base::lang::Lang::Zh, None).unwrap();
    let apple = &view["setup"]["parts"][1]["items"];
    let row = |i: usize| {
        (apple[i]["preset"].as_str().unwrap(), apple[i]["sub"].as_str().unwrap(), apple[i]["added"].as_bool().unwrap())
    };
    assert_eq!(apple[0]["kind"], "notifications", "notifications sit with Apple's apps");
    assert_eq!(row(1), ("calendar", "已添加", true));
    assert_eq!(row(2), ("reminders", "没完成的和最近完成的", false));
    assert_eq!(view["setup"]["parts"][1]["hint"], "还能加");
    assert!(apple[1]["suggest"] == false && apple[2]["suggest"] == true, "the page offers what is not there yet");
    let err = app.connect_begin(ask(json!({ "preset": "calendar" }))).await.unwrap_err();
    assert!(err.to_string().contains("日历已经加过了"), "{err}");

    // The person turns Janus off in System Settings.
    let mut off = data.clone();
    off["calendar"]["allowed"] = json!(false);
    std::fs::write(&file, off.to_string()).unwrap();
    crate::testkit::collection_ages(&app, &id, 20 * 60 * 1000);
    app.collect_steward(crate::agent::work::CONNECTOR_SOURCES, Pace::WhenDue).await.unwrap();
    let c = card(&app, &id);
    assert_eq!((c["status"]["kind"].as_str(), c["status"]["label"].as_str()), (Some("login"), Some("需要允许")));
    assert!(c["status"]["line"].as_str().unwrap().contains("macOS 没有允许 Janus 读日历 · 2 条留着"), "{c}");
    assert_eq!(c["signInAgain"], "重新允许");
}

/// Reminders open and done lately, and Notes changed lately: a note's folder and text, an empty
/// note left out, an old one not read. When macOS refuses, the sheet says where
/// to allow it and offers to check again.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread")]
async fn reminders_and_notes_are_read_once_macos_allows_them() {
    let now = janus_base::util::now_ms();
    let h = 3600 * 1000;
    let reminder = |id: &str, title: &str, done: bool| {
        json!({ "id": id, "title": title, "notes": "", "list": "工作", "due": now + 6 * h, "dueHasTime": true,
            "completed": done, "completedAt": if done { json!(now - h) } else { json!(null) }, "priority": 1, "modified": now - h })
    };
    let note = |id: &str, title: &str, text: &str, modified: i64| json!({ "id": id, "title": title, "folder": "个人", "text": text, "modified": modified });
    let data = json!({
        "reminders": { "reminders": [reminder("R1", "给小王回合同意见", false), reminder("R2", "买猫粮", true)] },
        "notes": { "allowed": false, "notes": [
            note("N1", "2027 年计划", "2027 年计划\n1. 跑一次半马", now - h),
            note("N2", "空的", "空的", now - 2 * h),
            note("N3", "去年的清单", "去年的清单\n很久没改", now - 30 * 24 * h),
        ]},
    });
    let (app, file, log) = ready_on_this_mac("reminders-notes", &data);

    let id = connect_on_this_mac(&app, "reminders").await;
    first_collected(&app, &id).await;
    let open = app.k.db.latest_items(&id, 10).unwrap().into_iter().find(|i| i.title == "给小王回合同意见").unwrap();
    assert!(open.body.starts_with("工作 · 截止 "), "{}", open.body);
    assert!(open.body.contains("优先级高"));

    let flow = flow_of(&app.connect_begin(ask(json!({ "preset": "notes" }))).await.unwrap());
    let view = app.connect_update(&flow, ask(json!({ "allow": true }))).await.unwrap();
    assert_eq!(view["signed"], "needed");
    assert!(view["problem"].to_string().contains("自动化 › Janus"), "{view}");
    assert_eq!(view["allow"]["line"], "再检查一次");
    assert!(view["allow"]["settings"]["url"].as_str().unwrap().ends_with("Privacy_Automation"));
    assert!(view["allow"]["note"].as_str().unwrap().contains("控制"), "{view}");

    // The person allows it in System Settings and checks again.
    let mut on = data.clone();
    on["notes"]["allowed"] = json!(true);
    std::fs::write(&file, on.to_string()).unwrap();
    let view = app.connect_update(&flow, ask(json!({ "allow": true }))).await.unwrap();
    assert_eq!(view["signed"], "done", "{view}");
    assert!(view["allow"]["settings"].is_null());
    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    first_collected(&app, &id).await;
    assert_eq!(titles(&app, &id), ["2027 年计划"]);
    assert_eq!(app.k.db.latest_items(&id, 10).unwrap()[0].body, "个人\n\n1. 跑一次半马");
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.lines().any(|l| l.starts_with("notes read ") && l.ends_with(" 50")), "{calls}");
}

/// Collect source `id` again as if for the first time: whether it is on record that it went well by
/// the time the source is let go.
async fn noted_once_let_go(app: &Arc<Steward>, id: &str) -> bool {
    app.forget_collected(Some(id)).unwrap();
    let collecting = tokio::spawn({
        let (app, id) = (app.clone(), id.to_string());
        async move { app.collect_steward_one(&id).await }
    });
    until("the collection to begin", || app.k.db.checks().unwrap().contains_key(id)).await;
    let noted = tokio::task::spawn_blocking({
        let (app, id) = (app.clone(), id.to_string());
        move || {
            let _held = app.state.sources.hold(&id);
            app.k.db.checks().unwrap()[&id].went.is_some()
        }
    });
    let noted = noted.await.unwrap();
    collecting.await.unwrap().unwrap();
    noted
}

/// A collection that went well is on record before its source is let go: begun, neither under way
/// nor noted, it would show as one that came to nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_collection_is_noted_before_its_source_is_let_go() {
    let (app, _servers) = ready("noted");
    let id = connect_gmail(&app).await;
    assert!(noted_once_let_go(&app, &id).await);
    assert_eq!(card(&app, &id)["status"]["kind"], "ok");
}

/// The same for an app on this Mac.
#[cfg(target_os = "macos")]
#[tokio::test(flavor = "multi_thread")]
async fn an_app_on_this_mac_is_noted_before_it_is_let_go() {
    let (app, _file, _log) = ready_on_this_mac("noted", &json!({ "calendar": { "events": [], "allowed": true } }));
    let id = connect_on_this_mac(&app, "calendar").await;
    first_collected(&app, &id).await;
    assert!(noted_once_let_go(&app, &id).await);
    assert_eq!(card(&app, &id)["status"]["kind"], "ok");
}

/// The model's provider fails while the person waits for a preview or a collection they asked for: they read
/// it at once, not after the apps gave the request up; the account's card says it too, and not that the
/// account was not reached. What Janus collects by itself waits for the provider to recover.
#[tokio::test(flavor = "multi_thread")]
async fn a_provider_that_fails_is_told_at_once_to_who_waits() {
    async fn soon<T>(what: impl Future<Output = T>) -> T {
        let most = std::time::Duration::from_secs(20);
        tokio::time::timeout(most, what).await.expect("told while the person still waits")
    }
    const WHY: &str = "模型的服务商出错了（502）";
    let (app, servers) = ready("provider-down");
    let url = format!("{}/custom", servers.base);
    let flow = flow_of(&app.connect_begin(ask(json!({ "preset": "custom", "url": url }))).await.unwrap());
    let down = json!({ "uses": "collect", "want": "服务商出错" });
    let why = soon(app.connect_preview(&flow, choice(down.clone()))).await.unwrap_err();
    assert!(why.to_string().starts_with(WHY), "{why:#}");

    let well = json!({ "uses": "collect", "want": "发布" });
    let id = app.connect_finish(&flow, choice(well)).unwrap()["id"].as_str().unwrap().to_string();
    first_collected(&app, &id).await;
    app.update_steward_source(&id, typed(json!({ "want": "服务商出错" }))).unwrap();
    crate::testkit::collection_ages(&app, &id, 10 * 60 * 1000);
    let why = soon(app.collect_steward_now()).await.unwrap_err();
    assert!(why.to_string().starts_with(WHY), "{why:#}");
    let c = card(&app, &id);
    assert_eq!(c["status"]["problem"]["title"], WHY, "{c}");
    assert_eq!(c["status"]["label"], "没收成", "{c}");
    assert!(c["status"]["line"].as_str().unwrap().contains(&format!(" 没收成：{WHY}")), "{c}");
    let why = soon(app.collect_steward_now()).await.expect_err("asked again at once: tried again, not nothing new");
    assert!(why.to_string().starts_with(WHY), "{why:#}");

    // What is in the background waits on; the person, whose collection would come after it, does not.
    crate::testkit::collection_ages(&app, &id, 10 * 60 * 1000);
    let a = app.clone();
    let wake = tokio::spawn(async move {
        let one = a.state.busy.lock().await;
        let mut wake = crate::agent::work::Wake::new(crate::agent::work::Task::Revisit, None, None);
        let text = format!("{}\nwait /never/there", crate::agent::waits_tests::WAITING);
        a.wake_held(&one, &mut wake, text).await
    });
    until("the background waits", || app.state.back.waits.borrow().is_some()).await;
    let why = soon(app.collect_steward_now()).await.unwrap_err();
    assert!(why.to_string().starts_with(WHY), "{why:#}");
    assert!(!wake.is_finished() && app.state.back.waits.borrow().is_some(), "the background still waits");
    app.stop_back();
    wake.await.unwrap().unwrap_err();
    assert!(app.state.back.waits.borrow().is_none());

    // The account is being collected already, as it is once connected: why that waits, not that nothing is new.
    let a = app.clone();
    let of = id.clone();
    let first = tokio::spawn(async move { a.collect_accounts(Some(&of), Pace::First).await });
    until("the first collection waits", || app.state.back.waits.borrow().is_some()).await;
    let why = soon(app.collect_steward_now()).await.unwrap_err();
    assert!(why.to_string().starts_with(WHY), "{why:#}");
    assert!(!first.is_finished(), "it still waits");
    app.stop_back();
    first.await.unwrap().unwrap();
}
