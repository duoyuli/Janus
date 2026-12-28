//! The steward on Janus itself, from a session on: an Agent whose sign-in is refused while it works is
//! known to be, the person is told once, the overview says why it does not work, and it is right again
//! once it answers. What is told when is in `janus-steward` (`health_tests.rs`).

use super::steward::{say as ask_steward, with_steward};
use super::*;
use janus_session::action::ActionReply;
use janus_session::testkit::flow::stored_agent;
use janus_solos::testkit::chat;
use janus_steward::store::{MessageKind, StewardDb};

fn told(app: &App) -> Vec<String> {
    let all = app.k.db.messages(0).unwrap().into_iter();
    all.filter(|m| m.kind == MessageKind::Trouble).map(|m| m.text).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_refused_in_a_chat_is_told_once_until_it_answers() {
    let h = harness("steward-health", &[("lead", false)], json!({}));
    with_steward(&h);
    let id = chat(&h.app.solos, "lead", "你好").await;
    wait_until(&h.app, &id, "the first reply", |e| replied(e, "你好")).await;
    h.app.steward.steward_tick().await.unwrap();
    assert!(told(&h.app).is_empty(), "all is well: {:?}", told(&h.app));

    let expired = h.dir.join("fake/signed-out-fake");
    std::fs::write(&expired, "").unwrap();
    act(&h, &id, json!({ "type": "message", "member": "lead", "text": "还有别的吗" }));
    let refused = || stored_agent(&h, "fake")["signedOutAt"].is_i64();
    assert!(settle(&h.app, Duration::from_secs(20), refused).await, "{}", stored_agent(&h, "fake"));
    let (_, setup) = get(&h.app, "/api/setup?lang=zh").await;
    let setup: Value = serde_json::from_str(&setup).unwrap();
    let shown = setup["agents"].as_array().unwrap().iter().find(|a| a["id"] == "fake").unwrap().clone();
    assert_eq!((&shown["phase"], &shown["pill"]["text"]), (&json!("ok"), &json!("登录失效")));
    let title = shown["problem"]["title"].as_str().expect("the settings say what to do").to_string();

    h.app.steward.steward_tick().await.unwrap();
    h.app.steward.steward_tick().await.unwrap();
    let said = told(&h.app);
    assert!(said.len() == 1 && said[0].contains(&title), "in the settings' own words, once: {said:?}");
    let seen = ask_steward(&h.app, "call overview {}").await;
    let janus = seen.split_once("Janus 自身").map(|(_, part)| part).unwrap_or_default();
    assert!(janus.contains("登录失效") && janus.contains(&title), "{seen}");

    // The person signed in elsewhere: its next answer is the proof.
    std::fs::remove_file(&expired).unwrap();
    // The refusal ended the chat's session: the message opens it again.
    let again = json!({ "type": "message", "member": "lead", "text": "现在呢" });
    assert!(matches!(h.app.holding.request_action(&id, &req(again)).await, Ok(ActionReply::Done)));
    wait_until(&h.app, &id, "it answers", |e| replied(e, "现在呢")).await;
    assert!(settle(&h.app, Duration::from_secs(20), || !refused()).await, "{}", stored_agent(&h, "fake"));
    h.app.steward.steward_tick().await.unwrap();
    assert_eq!(told(&h.app).len(), 1);
    let _ = std::fs::remove_dir_all(&h.dir);
}
