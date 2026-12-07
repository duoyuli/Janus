//! Connecting accounts, against stand-ins of their servers (`testdata/fake_connector.py`) and of
//! `janus-apple` (`testdata/fake_apple.py`): signing in with OAuth, with an app password and with
//! macOS's permission, what is collected and what is left aside, the tools the steward may call,
//! and where the browser may come back.

use super::connectors::{AllowAsk, ConnectAsk, ConnectChoice};
use crate::orchestrator::{App, test_app_with};
use crate::steward::tests::typed;
use crate::testkit::until;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The stand-in servers on a free port, stopped when this is dropped.
struct Servers {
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
        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/fake_connector.py");
        let mut child = std::process::Command::new("python3")
            .arg(script)
            .arg(&log)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut ports = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap()).read_line(&mut ports).unwrap();
        let (http, imap) = ports.trim().split_once(' ').unwrap();
        Servers { child, base: format!("http://127.0.0.1:{http}"), mail: format!("imap://127.0.0.1:{imap}"), log }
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

/// A steward set up and consented, its connectors at the stand-ins.
fn ready(name: &str) -> (Arc<App>, Servers) {
    let dir = crate::scratch::dir(&format!("steward-connectors-{name}"));
    let servers = Servers::start(&dir.join("servers"));
    let (base, mail) = (servers.base.clone(), servers.mail.clone());
    let app = test_app_with(&dir.join("home"), |c| {
        c.connectors_url = base;
        c.mail_url = mail;
    });
    crate::testkit::set_up_steward(&app, json!({}));
    (app, servers)
}

fn ask(v: Value) -> ConnectAsk {
    serde_json::from_value(v).unwrap()
}

fn choice(v: Value) -> ConnectChoice {
    serde_json::from_value(v).unwrap()
}

fn flow_of(view: &Value) -> String {
    view["flow"].as_str().unwrap().to_string()
}

/// The items source `id` keeps, by title.
fn titles(app: &App, id: &str) -> Vec<String> {
    let mut t: Vec<String> = app.db.latest_items(id, 100).unwrap().into_iter().map(|i| i.title).collect();
    t.sort();
    t
}

/// What source `id` left aside, by title, with why.
fn skipped(app: &App, id: &str) -> Vec<(String, String)> {
    let mut s: Vec<(String, String)> = app
        .db
        .skipped(id, 0, 100)
        .unwrap()
        .into_iter()
        .map(|k| (k.title, serde_json::to_value(&k.why).unwrap()["why"].as_str().unwrap().to_string()))
        .collect();
    s.sort();
    s
}

/// The app's card of source `id`.
fn card(app: &App, id: &str) -> Value {
    let view = app.steward_view(crate::lang::Lang::Zh, None).unwrap();
    view["sources"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap()["connector"].clone()
}

/// Connect GitHub in the browser, as the sheet does; the source's id.
async fn connect_github(app: &Arc<App>) -> String {
    let view = app.connect_begin(ask(json!({ "preset": "github" }))).await.unwrap();
    let flow = flow_of(&view);
    let (code, state) = sign_in(app, &flow).await;
    assert!(app.oauth_callback(&code, &state, None).await);
    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    until("GitHub's first collection", || !titles(app, &id).is_empty()).await;
    id
}

/// Sign `flow` in in the browser: open the sign-in page, which approves at once, and come back
/// with its code and state. The state and code it carried.
async fn sign_in(app: &Arc<App>, flow: &str) -> (String, String) {
    let url = app.connect_login(flow).await.unwrap()["url"].as_str().unwrap().to_string();
    let browser = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let r = browser.get(&url).send().await.unwrap();
    let back = reqwest::Url::parse(r.headers()["location"].to_str().unwrap()).unwrap();
    assert!(back.as_str().starts_with(&app.oauth_redirect()), "back to Janus's callback: {back}");
    let q = |k: &str| back.query_pairs().find(|(n, _)| n == k).unwrap().1.into_owned();
    (q("code"), q("state"))
}

/// GitHub in the browser with Janus's own OAuth app, asking only for notifications: the tools that
/// write can't be turned on; it collects what concerns the person and leaves aside, with why, what
/// only watches, CI that passed and bots' updates; a kind left aside can be collected from then
/// on. The tokens stay in the source's sign-in file, nowhere the app reads.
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
    until("the first collection", || !titles(&app, &id).is_empty()).await;
    assert_eq!(titles(&app, &id), ["Add the Gmail connector", "Fix race in session pool"]);
    let pr = app.db.latest_items(&id, 10).unwrap().into_iter().find(|i| i.title.starts_with("Fix")).unwrap();
    assert_eq!(pr.link, "https://github.com/acme/shop/pull/482");
    assert_eq!(
        skipped(&app, &id),
        [
            ("Bump serde from 1.0.1 to 1.0.2".to_string(), "rule".to_string()),
            ("CI workflow run succeeded for main".to_string(), "rule".to_string()),
            ("Release v2.3".to_string(), "off".to_string()),
        ]
    );
    let c = card(&app, &id);
    assert_eq!(c["status"]["kind"], "ok");
    assert_eq!((c["status"]["tone"].as_str(), c["status"]["alert"].as_bool()), (Some("green"), Some(false)));
    assert_eq!(c["today"]["line"], "收进 2 · 跳过 3");
    assert!(!servers.log().contains("create_issue"), "nothing that writes is called");

    // What only watches, collected from now on.
    let watching = serde_json::from_value(json!({ "why": { "why": "off", "read": "watching" } })).unwrap();
    app.allow_skipped(&id, watching).unwrap();
    let row = |title: &str| {
        card(&app, &id)["today"]["skipped"].as_array().unwrap().iter().find(|r| r["title"] == title).unwrap().clone()
    };
    assert!(row("Release v2.3")["allow"].is_null(), "a kind collected from now on is not offered again");
    assert!(!row("Bump serde from 1.0.1 to 1.0.2")["allow"].is_null());
    app.steward.collected.lock().unwrap().remove(&id);
    app.collect_connector(&id, true).await.unwrap();
    assert!(titles(&app, &id).contains(&"Release v2.3".to_string()));
    let never: AllowAsk = serde_json::from_value(
        json!({ "why": { "why": "never", "never": { "rule": "builtin", "builtin": "codes" } } }),
    )
    .unwrap();
    assert!(app.allow_skipped(&id, never).is_err(), "a rule of what is never read is changed in the settings");

    // The tokens are in the sign-in file only, readable by the person alone.
    let file = app.cfg.layout.steward_source_secrets(&id);
    let secrets = std::fs::read_to_string(&file).unwrap();
    let token = secrets.split("\"refresh_token\":\"").nth(1).unwrap().split('"').next().unwrap();
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    let shown = app.steward_view(crate::lang::Lang::Zh, None).unwrap().to_string();
    let stored = serde_json::to_string(&app.db.get::<super::Source>(&id).unwrap().unwrap()).unwrap();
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
    until("the first collection", || !titles(&app, &id).is_empty()).await;
    assert_eq!(titles(&app, &id), ["Q1 路线图", "客户访谈记录"]);
    assert_eq!(skipped(&app, &id), [("周会模板".to_string(), "rule".to_string())]);
    let secrets = std::fs::read_to_string(app.cfg.layout.steward_source_secrets(&id)).unwrap();
    assert!(secrets.contains("dcr-secret") && secrets.contains("refresh_token"), "kept to refresh later");
    // Who the person is, for the rules and the steward.
    let me = app.steward_view(crate::lang::Lang::Zh, None).unwrap()["setup"]["privacy"]["me"].clone();
    assert!(me.as_array().unwrap().iter().any(|m| m["text"] == "王磊" && m["auto"] == true), "{me}");

    reqwest::Client::new().post(format!("{}/control/revoke", servers.base)).send().await.unwrap();
    // Due again: the minute's tick collects it.
    app.steward.collected.lock().unwrap().get_mut(&id).unwrap().at -= 20 * 60 * 1000;
    app.collect_steward(super::work::CONNECTOR_SOURCES).await.unwrap();
    let c = card(&app, &id);
    assert_eq!(c["status"]["kind"], "login");
    assert_eq!(
        (c["status"]["tone"].as_str(), c["status"]["alert"].as_bool()),
        (Some("red"), Some(true)),
        "it asks for the person"
    );
    assert_eq!(titles(&app, &id).len(), 2, "what it collected stays");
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
    assert!(view["error"].as_str().is_some_and(|e| e.contains("503")), "{view}");
    assert!(view["signedLine"].is_null() && view["tools"].as_array().unwrap().is_empty());
    assert!(app.connect_preview(&flow, choice(json!({}))).await.is_err());
    assert!(app.connect_finish(&flow, choice(json!({}))).is_err(), "nothing is saved unreached");
    assert!(
        app.steward_view(crate::lang::Lang::Zh, None).unwrap()["sources"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["connector"].is_null())
    );

    down(false).await;
    let (code, state) = sign_in(&app, &flow).await;
    assert!(app.oauth_callback(&code, &state, None).await);
    let view = app.connect_view(&flow).unwrap();
    assert_eq!((view["signed"].as_str(), view["error"].as_str()), (Some("done"), None));
    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    let saved = |app: &App| app.db.get::<super::Source>(&id).unwrap().unwrap().connector.unwrap();
    let c = saved(&app);
    assert!(c.known.contains(&"create_issue".to_string()) && c.tools.contains(&"list_notifications".to_string()));
    assert_eq!(c.account, "@wanglei");

    // A source signing in again first tries the sign-in it has: not reached, it stays as it was.
    down(true).await;
    let view = app.connect_begin(ask(json!({ "source": id }))).await.unwrap();
    let again = flow_of(&view);
    assert_eq!(view["signed"], "needed", "{view}");
    assert!(view["error"].as_str().is_some_and(|e| e.contains("503")), "{view}");
    assert!(app.connect_finish(&again, choice(json!({}))).is_err());
    assert_eq!(saved(&app), c, "the source is as it was");
    down(false).await;
    let view = app.connect_update(&again, ask(json!({}))).await.unwrap();
    assert_eq!(view["signed"], "done", "{view}");
    app.connect_finish(&again, choice(json!({}))).unwrap();
    assert_eq!(saved(&app).known, c.known);
}

/// Gmail over IMAP with the address and an app password (spaces as Google shows it dropped): a
/// wrong password is refused and said so; it only looks; it collects the Primary inbox and what
/// was sent, a reply in the conversation it answers, and leaves aside promotions, GitHub's mail
/// while GitHub is connected, and a code, whose text is never fetched. Once the password is
/// revoked, the card says to sign in again.
#[tokio::test(flavor = "multi_thread")]
async fn gmail_signs_in_with_an_app_password_and_reads_what_concerns_the_person() {
    let (app, servers) = ready("gmail");
    connect_github(&app).await;
    let view = app.connect_begin(ask(json!({ "preset": "gmail" }))).await.unwrap();
    let flow = flow_of(&view);
    assert_eq!((view["login"].as_str(), view["signed"].as_str()), (Some("password"), Some("needed")));
    assert!(app.connect_login(&flow).await.is_err(), "nothing to open in the browser");
    let view = app
        .connect_update(&flow, ask(json!({ "address": "me@example.com", "password": "wrong-password" })))
        .await
        .unwrap();
    assert_eq!(view["signed"], "needed");
    assert!(view["error"].as_str().unwrap().contains("应用专用密码"), "{view}");
    let view = app
        .connect_update(&flow, ask(json!({ "address": " me@example.com ", "password": "abcd efgh ijkl mnop" })))
        .await
        .unwrap();
    assert_eq!((view["signed"].as_str(), view["account"].as_str()), (Some("done"), Some("me@example.com")));
    assert!(view["signedLine"].as_str().unwrap().contains("me@example.com"));

    let preview = app.connect_preview(&flow, choice(json!({}))).await.unwrap();
    assert!(preview["line"].as_str().unwrap().contains("收进 2，跳过 3"), "{preview}");
    assert!(!servers.log().contains("imap fetch body"), "a preview reads no text");

    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    until("the first collection", || !titles(&app, &id).is_empty()).await;
    assert_eq!(titles(&app, &id), ["周五评审改到下午", "回复：季度计划"]);
    let review = app.db.latest_items(&id, 10).unwrap().into_iter().find(|i| i.title.starts_with("周五")).unwrap();
    assert!(review.body.contains("三点见"), "the newest message's text: {}", review.body);
    assert!(review.link.starts_with("https://mail.google.com/mail/u/me%40example.com/#search/rfc822msgid"));
    let why: Vec<String> = skipped(&app, &id).into_iter().map(|(t, w)| format!("{t}:{w}")).collect();
    assert_eq!(
        why,
        ["[acme/shop] Fix race in session pool (#482):duplicate", "双十二大促:off", "您的登录验证码:never"]
    );
    let log = servers.log();
    assert!(log.contains("imap examine \"[Gmail]/All Mail\""), "{log}");
    assert!(!log.contains("imap refused"), "it only looks: {log}");
    let bodies: Vec<&str> = log.lines().filter(|l| l.starts_with("imap fetch body")).collect();
    assert!(bodies.iter().all(|l| !l.contains('4')), "what is never read is not fetched: {bodies:?}");
    let c = card(&app, &id);
    assert!(c["dedupe"][0]["line"].as_str().unwrap().contains("GitHub"), "{c}");
    assert_eq!(c["status"]["kind"], "ok");
    let secrets = std::fs::read_to_string(app.cfg.layout.steward_source_secrets(&id)).unwrap();
    assert!(secrets.contains("abcdefghijklmnop"));
    let shown = app.steward_view(crate::lang::Lang::Zh, None).unwrap().to_string();
    assert!(!shown.contains("abcdefghijklmnop"));

    reqwest::Client::new().post(format!("{}/control/revoke", servers.base)).send().await.unwrap();
    app.steward.collected.lock().unwrap().get_mut(&id).unwrap().at -= 20 * 60 * 1000;
    app.collect_steward(super::work::CONNECTOR_SOURCES).await.unwrap();
    assert_eq!(card(&app, &id)["status"]["kind"], "login");
}

/// A server of the person's own is only looked into: the steward may call the read-only tools
/// they turned on, nothing else, and what comes back counts as from outside.
#[tokio::test(flavor = "multi_thread")]
async fn a_custom_server_is_looked_into_with_the_tools_turned_on_only() {
    let (app, servers) = ready("custom");
    let far = app.connect_begin(ask(json!({ "preset": "custom", "url": "http://kb.example.com/mcp" }))).await;
    assert!(far.is_err(), "a server elsewhere is reached over HTTPS only");
    let view =
        app.connect_begin(ask(json!({ "preset": "custom", "url": format!("{}/custom", servers.base) }))).await.unwrap();
    let flow = flow_of(&view);
    assert_eq!(view["signed"], "done");
    assert!(app.connect_preview(&flow, choice(json!({}))).await.is_err(), "nothing collected: nothing to preview");
    assert!(app.connect_finish(&flow, choice(json!({ "uses": "collect" }))).is_err());
    assert!(app.connect_finish(&flow, choice(json!({ "tools": ["kb_delete"] }))).is_err());
    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    assert!(app.has_source_tools());

    let l = crate::lang::Lang::Zh;
    let mut w = super::work::Wake::new(super::work::Job::Reply, None, None);
    let listed = app.connector_tool(&mut w, "source_tools", &json!({}), l).await.unwrap();
    assert!(listed.contains("kb_search") && !listed.contains("kb_delete"), "{listed}");
    let refused = app.connector_tool(&mut w, "use_source_tool", &json!({ "source": id, "tool": "kb_delete" }), l).await;
    assert!(refused.is_err());
    w.outside = false;
    let found = app
        .connector_tool(
            &mut w,
            "use_source_tool",
            &json!({ "source": id, "tool": "kb_search", "arguments": { "q": "发布" } }),
            l,
        )
        .await
        .unwrap();
    assert!(found.contains("wiki/release.md"), "{found}");
    assert!(w.outside, "what came back is from outside");
    assert_eq!(w.looked[0].count, 1);
    assert!(!servers.log().contains("kb_delete"));

    // Paused, it is not looked into.
    app.update_steward_source(&id, typed(json!({ "enabled": false }))).unwrap();
    assert!(
        app.connector_tool(&mut w, "use_source_tool", &json!({ "source": id, "tool": "kb_search" }), l).await.is_err()
    );
    assert!(!app.has_source_tools());
}

/// The browser comes back to the loopback listener only, with no token: on the network listener
/// the callback is not there; a state never given says only that it did not go.
#[tokio::test(flavor = "multi_thread")]
async fn the_browser_comes_back_to_this_mac_only() {
    let (app, _servers) = ready("callback");
    let serve = |via| {
        let app = app.clone();
        async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let service = crate::http::router(app, via).into_make_service_with_connect_info::<std::net::SocketAddr>();
            tokio::spawn(async move {
                let _ = axum::serve(listener, service).await;
            });
            base
        }
    };
    app.pretend_lan_listening();
    let local = serve(crate::http::Via::Local).await;
    let lan = serve(crate::http::Via::Lan).await;
    let path = "/oauth/steward/callback?code=c&state=never-given";
    let r = reqwest::get(format!("{lan}{path}")).await.unwrap();
    assert_eq!(r.status(), reqwest::StatusCode::NOT_FOUND);
    let r = reqwest::get(format!("{local}{path}")).await.unwrap();
    assert_eq!(r.status(), reqwest::StatusCode::OK);
    assert!(r.text().await.unwrap().contains("没有登录成功"));
    // The connect routes are the app's alone.
    let r = reqwest::Client::new().post(format!("{local}/api/steward/connect")).body("{}").send().await.unwrap();
    assert!(r.status().is_client_error());
}

/// The presets the add menu offers say where things go and what never happens.
#[test]
fn the_presets_say_what_they_read_and_never_do() {
    let dir = crate::scratch::dir("steward-connectors-presets");
    let app = test_app_with(&dir, |_| {});
    let s = app.steward_settings().unwrap();
    let presets = app.connector_presets(&s, crate::lang::Lang::Zh).unwrap();
    let names: Vec<&str> = presets.as_array().unwrap().iter().map(|p| p["preset"].as_str().unwrap()).collect();
    assert_eq!(names, ["github", "gmail", "notion", "calendar", "reminders", "notes", "custom"]);
    // The add menu puts Apple's apps together, the accounts apart from the person's own servers.
    let menu = super::sources::parts(&[], &presets, crate::lang::Lang::Zh);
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

/// A steward set up and consented, reading Calendar, Reminders and Notes through the stand-in of
/// `janus-apple` on `data` (what the apps hold and what macOS says); and the file it logs its calls to.
fn ready_on_this_mac(name: &str, data: &Value) -> (Arc<App>, PathBuf, PathBuf) {
    let dir = crate::scratch::dir(&format!("steward-apple-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("apple.json");
    std::fs::write(&file, data.to_string()).unwrap();
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/fake_apple.py");
    let helper = dir.join("janus-apple");
    std::fs::write(&helper, format!("#!/bin/sh\nexec python3 '{}' '{}' \"$@\"\n", script.display(), file.display()))
        .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = helper.display().to_string();
    let app = test_app_with(&dir.join("home"), |c| c.apple_helper = path);
    crate::testkit::set_up_steward(&app, json!({}));
    let log = PathBuf::from(format!("{}.log", file.display()));
    (app, file, log)
}

/// Connect `preset` on this Mac as the sheet does: begin, ask macOS, finish. The source's id.
async fn connect_on_this_mac(app: &Arc<App>, preset: &str) -> String {
    let flow = flow_of(&app.connect_begin(ask(json!({ "preset": preset }))).await.unwrap());
    let view = app.connect_update(&flow, ask(json!({ "allow": true }))).await.unwrap();
    assert_eq!(view["signed"], "done", "{view}");
    app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string()
}

/// Calendar is read only once macOS allowed it, and only once the person asked macOS: each
/// occurrence of an event in the two weeks ahead is an item, invitations declined and holidays left
/// aside with why. Nothing is kept to sign in with, and there is no signing out: once macOS takes
/// the permission back, the card says to allow it again and keeps what came in.
#[tokio::test(flavor = "multi_thread")]
async fn calendar_is_read_once_macos_allows_it() {
    let now = crate::util::now_ms();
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
    assert!(preview["line"].as_str().unwrap().contains("收进 2，跳过 2"), "{preview}");
    let id = app.connect_finish(&flow, choice(json!({}))).unwrap()["id"].as_str().unwrap().to_string();
    until("the first collection", || !titles(&app, &id).is_empty()).await;
    assert_eq!(titles(&app, &id), ["产品周会", "产品周会"], "each occurrence, none a month on");
    let first = app.db.latest_items(&id, 10).unwrap().into_iter().find(|i| i.body.contains("3F")).unwrap();
    assert!(first.body.contains("8 人参加 · 组织者 王磊"), "{}", first.body);
    assert_eq!(skipped(&app, &id), [("供应商路演".into(), "rule".into()), ("元旦".into(), "rule".into())]);
    assert!(!app.cfg.layout.steward_source_secrets(&id).exists(), "nothing kept to sign in with");
    let c = card(&app, &id);
    assert_eq!((c["status"]["kind"].as_str(), c["canSignOut"].as_bool()), (Some("ok"), Some(false)));
    assert!(c["revoke"].as_str().unwrap().contains("隐私与安全性 › 日历"), "{c}");
    let calls = std::fs::read_to_string(&log).unwrap();
    assert_eq!(calls.lines().filter(|l| l.starts_with("calendar allow")).count(), 1, "{calls}");
    // There is one calendar: the add menu greys it, and a second is refused.
    let view = app.steward_view(crate::lang::Lang::Zh, None).unwrap();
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
    app.steward.collected.lock().unwrap().get_mut(&id).unwrap().at -= 20 * 60 * 1000;
    app.collect_steward(super::work::CONNECTOR_SOURCES).await.unwrap();
    let c = card(&app, &id);
    assert_eq!((c["status"]["kind"].as_str(), c["status"]["label"].as_str()), (Some("login"), Some("需要允许")));
    assert!(c["status"]["line"].as_str().unwrap().contains("macOS 没有允许 Janus 读日历 · 2 条留着"), "{c}");
    assert_eq!(c["signInAgain"], "重新允许");
}

/// Reminders open and done lately, and Notes changed lately: a note's text without its title
/// again, an empty note left aside, an old one not read. When macOS refuses, the sheet says where
/// to allow it and offers to check again.
#[tokio::test(flavor = "multi_thread")]
async fn reminders_and_notes_are_read_once_macos_allows_them() {
    let now = crate::util::now_ms();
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
    until("the first collection", || titles(&app, &id).len() == 2).await;
    let open = app.db.latest_items(&id, 10).unwrap().into_iter().find(|i| i.title == "给小王回合同意见").unwrap();
    assert!(open.body.starts_with("工作 · 截止 "), "{}", open.body);
    assert!(open.body.contains("优先级高"));

    let flow = flow_of(&app.connect_begin(ask(json!({ "preset": "notes" }))).await.unwrap());
    let view = app.connect_update(&flow, ask(json!({ "allow": true }))).await.unwrap();
    assert_eq!(view["signed"], "needed");
    assert!(view["error"].as_str().unwrap().contains("自动化 › Janus"), "{view}");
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
    until("the first collection", || !titles(&app, &id).is_empty()).await;
    assert_eq!(titles(&app, &id), ["2027 年计划"]);
    assert_eq!(app.db.latest_items(&id, 10).unwrap()[0].body, "1. 跑一次半马");
    assert_eq!(skipped(&app, &id), [("空的".into(), "rule".into())]);
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(calls.lines().any(|l| l.starts_with("notes read ") && l.ends_with(" 50")), "{calls}");
}
