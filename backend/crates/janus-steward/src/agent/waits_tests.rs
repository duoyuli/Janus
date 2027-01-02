//! A run that waits for the model's provider: what the page says meanwhile, that it can be stopped and
//! written to, what it says once it gives up, and that no run waits longer than who asked for it does.

use crate::agent::model_error::Fault;
use crate::store::{MessageKind, StewardDb};
use crate::testkit::{idle, typed};
use crate::tests::ready;
use janus_base::lang::Lang;
use janus_base::testkit::until;
use serde_json::{Value, json};
use std::path::Path;

/// The line by which the stand-in says it waits after a 502.
pub(crate) const WAITING: &str =
    r#"waiting {"message":"502 <html>","status":502,"passing":true,"tries":1,"reason":"502","ms":60000}"#;

/// A file's words that hold the stand-in there until it is written.
fn hold(path: &Path) -> String {
    format!("wait {}", path.display())
}

fn replies(app: &crate::Steward) -> Vec<String> {
    let all = app.k.db.messages(0).unwrap();
    all.into_iter().filter(|m| m.kind == MessageKind::Reply).map(|m| m.text).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_says_what_it_waits_for_and_takes_more_meanwhile() {
    let (app, d) = ready("waits-said");
    let (back, done) = (d.join("back"), d.join("done"));
    let working = |l| app.steward_view(l, None).unwrap()["working"].clone();
    let text = format!("{WAITING}\n{}\nworking\n{}\ncall wiki_pages {{}}", hold(&back), hold(&done));
    app.steward_message(typed(json!({ "text": text }))).unwrap();
    until("it waits", || working(Lang::Zh) == "模型的服务商出错了，等它恢复就接着做…").await;
    assert_eq!(working(Lang::En), "The model's provider is failing; going on once it recovers…");
    assert!(app.steward_view(Lang::Zh, None).unwrap()["workingSince"].is_i64(), "and since when it is at it");
    app.steward_message(typed(json!({ "text": "再加一句" }))).unwrap();
    let steered = app.k.cfg.layout.steward_tmp().join("steered");
    until("the second is taken in", || steered.exists()).await;
    std::fs::write(&back, "").unwrap();
    until("it goes on", || working(Lang::Zh) == "正在想…").await;
    std::fs::write(&done, "").unwrap();
    idle(&app).await;
    until("one answer to both", || replies(&app).len() == 1).await;
    assert!(working(Lang::Zh).is_null());
}

/// Withdrawing the consent ends the wait at once, and nothing of it is left.
#[tokio::test(flavor = "multi_thread")]
async fn a_wait_is_stopped_at_once() {
    let (app, d) = ready("waits-stopped");
    app.steward_message(typed(json!({ "text": format!("{WAITING}\n{}", hold(&d.join("never"))) }))).unwrap();
    until("it waits", || app.state.talking.waits.borrow().fault == Some(Fault::Server(Some(502)))).await;
    app.steward_consent(typed(json!({ "agree": false }))).unwrap();
    idle(&app).await;
    assert!(app.state.talking.waits.borrow().fault.is_none());
    assert!(replies(&app).is_empty());
}

/// The brief is written by the same agent: its page says so too.
#[tokio::test]
async fn the_briefs_page_says_what_the_brief_waits_for() {
    let (app, _d) = ready("waits-brief");
    app.save_steward_settings(typed(json!({ "briefOn": true }))).unwrap();
    let _asked = app.state.briefing.raise().unwrap();
    app.state.doing.lock().unwrap().front =
        Some(crate::agent::work::Begun { job: crate::agent::work::Job::Brief, at: 1_000 });
    let over = app.awake(true);
    let row = || app.steward_view(Lang::Zh, None).unwrap()["briefRows"].to_string();
    assert!(row().contains("正在写…"), "{}", row());
    app.state.talking.waits.send_modify(|w| w.fault = Some(Fault::Limit));
    assert!(row().contains("模型的服务商限流了，等它放行就接着做…"), "{}", row());
    drop(over);
    assert!(app.state.talking.waits.borrow().fault.is_none());
}

#[tokio::test]
async fn giving_up_says_how_often_it_was_tried_and_the_last_reason() {
    let (app, _d) = ready("waits-given-up");
    let said =
        r#"fail {"message":"janus API error (502): <html>","status":502,"passing":true,"tries":9,"reason":"502"}"#;
    assert!(crate::testkit::answered(&app, typed(json!({ "text": said }))).await.is_err());
    idle(&app).await;
    let problem = app.steward_view(Lang::Zh, None).unwrap()["failure"].clone();
    assert!(problem["title"].as_str().unwrap().ends_with("回你的消息没做成：模型的服务商出错了（502）"), "{problem}");
    assert_eq!(problem["fix"], "试了 9 次都没成。这不是你的设置问题，稍后再试。");
}

/// The start line of the last run.
fn start_of(app: &crate::Steward) -> Value {
    let text = std::fs::read_to_string(app.k.cfg.layout.steward_tmp().join("start.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The conversation's agent and a wake of its own wait out what passes; a try of the settings, the person
/// there, says it at once.
#[tokio::test]
async fn every_run_waits_but_a_try_of_the_settings() {
    let (app, _d) = ready("waits-every");
    let start = || start_of(&app);
    let whole = json!({ "ms": 300_000, "firstMs": 1_000 });
    crate::tests::say(&app, "你好").await;
    assert_eq!(start()["patience"], whole);
    let mut wake = crate::agent::work::Wake::new(crate::agent::work::Task::Revisit, None, None);
    let one = app.state.busy.lock().await;
    app.wake_held(&one, &mut wake, "看看".into()).await.unwrap();
    assert_eq!((start()["prompt"].clone(), start()["patience"].clone()), (json!("看看"), whole));
    app.test_steward().await.unwrap();
    assert!(start()["patience"].is_null());
}

/// The apps end the request for a brief after 330 seconds: one asked for by hand waits a minute, by itself or
/// put into a run under way. The one Janus writes by its time waits as long as the conversation does.
#[tokio::test(flavor = "multi_thread")]
async fn a_brief_asked_for_by_hand_waits_a_minute_only() {
    let (app, d) = ready("waits-brief-by-hand");
    app.steward_brief().await.unwrap();
    assert_eq!(start_of(&app)["patience"]["ms"], 60_000);
    app.ask_brief(None).unwrap();
    until("the brief by its time", || !app.state.briefing.is_up()).await;
    assert_eq!(start_of(&app)["patience"]["ms"], 300_000);

    let go = d.join("go");
    app.steward_message(typed(json!({ "text": hold(&go) }))).unwrap();
    until("it answers", || start_of(&app)["prompt"].as_str().unwrap().contains("wait ")).await;
    assert_eq!(start_of(&app)["patience"]["ms"], 300_000);
    let b = app.clone();
    let brief = tokio::spawn(async move { b.steward_brief().await });
    let steered = app.k.cfg.layout.steward_tmp().join("steered");
    until("the brief is put in", || steered.exists()).await;
    std::fs::write(&go, "").unwrap();
    brief.await.unwrap().unwrap();
    assert_eq!(start_of(&app)["patience"]["ms"], 60_000);
}
